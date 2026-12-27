//! Drawing over MCP and what agents read back.
use super::*;

#[tokio::test]
async fn reads_compact_rows_that_the_rows_operation_reproduces_exactly_and_bounds_the_region_size()
{
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let drawn = app
        .call(
            "apply_operations",
            json!({
                "assetId": id, "expectedRevision": detail.revision.id, "requestId": "draw-rows", "editScope": { "layerIds": ["body", "sword"] },
                "operations": [{ "op": "rows", "layerId": "body", "x": 1, "y": 2, "rows": ["121", ".3."] }, { "op": "pixels", "layerId": "sword", "points": [[2, 3, 4]] }],
            }),
        )
        .await;
    assert_ne!(drawn["isError"], json!(true), "{}", drawn["content"]);
    let composite = app
        .call(
            "read_pixels",
            json!({ "assetId": id, "rect": { "x": 0, "y": 2, "width": 4, "height": 2 } }),
        )
        .await;
    assert_match(
        &composite["data"],
        &json!({ "source": "composite", "x": 0, "y": 2, "width": 4, "height": 2, "rows": [".121", "..4."], "legend": { ".": "transparent", "1": "#0F380F darkest" } }),
    );
    let layer = app
        .call("read_pixels", json!({ "assetId": id, "layerId": "body" }))
        .await;
    assert_json_eq(
        &layer["data"]["rows"],
        &json!([
            "........", "........", ".121....", "..3.....", "........", "........", "........",
            "........"
        ]),
    );
    let copy = app.call("create_asset", json!({ "projectId": project.id, "name": "Copy", "type": "item", "width": 8, "height": 8 })).await["data"].clone();
    app.call(
        "apply_operations",
        json!({
            "assetId": copy["asset"]["id"], "expectedRevision": copy["revision"]["id"], "requestId": "replay-rows", "editScope": { "layerIds": ["body"] },
            "operations": [{ "op": "rows", "layerId": "body", "x": 0, "y": 0, "rows": layer["data"]["rows"] }],
        }),
    )
    .await;
    let original = app
        .get(&format!("/api/assets/{id}"))
        .await
        .parse::<AssetDetail>()
        .revision
        .document;
    let copied = app
        .get(&format!("/api/assets/{}", text(&copy["asset"]["id"])))
        .await
        .parse::<AssetDetail>()
        .revision
        .document;
    assert_eq!(cel(&copied, 0, 0), cel(&original, 0, 0));
    let wide = app.call("create_asset", json!({ "projectId": project.id, "name": "Wide", "type": "prop", "width": 200, "height": 100 })).await["data"].clone();
    let too_large = app
        .call("read_pixels", json!({ "assetId": wide["asset"]["id"] }))
        .await;
    assert_eq!(too_large["isError"], true);
    assert_match(
        &error_of(&too_large),
        &json!({ "error": { "code": "REGION_TOO_LARGE" } }),
    );
    let outside = app
        .call(
            "read_pixels",
            json!({ "assetId": id, "rect": { "x": 7, "y": 0, "width": 2, "height": 1 } }),
        )
        .await;
    assert_match(
        &error_of(&outside),
        &json!({ "error": { "code": "INVALID_RECT" } }),
    );
    let unknown = app
        .call("read_pixels", json!({ "assetId": id, "layerId": "cape" }))
        .await;
    assert_match(
        &error_of(&unknown),
        &json!({ "error": { "code": "UNKNOWN_LAYER" } }),
    );
}

#[tokio::test]
async fn creates_assets_with_up_to_255_colors_and_round_trips_them_through_hex_rows() {
    let app = TestApp::open();
    let (project, _) = setup(&app).await;
    let mut palette = vec!["#00000000".to_string()];
    palette.extend((1..=255).map(|index| format!("#{index:06X}")));
    let created = app
        .call("create_asset", json!({ "projectId": project.id, "name": "Many", "type": "prop", "width": 3, "height": 1, "palette": palette, "maxColors": 255, "layers": [{ "id": "base", "name": "Base" }] }))
        .await;
    assert_ne!(created["isError"], json!(true), "{}", created["content"]);
    let many = created["data"].clone();
    assert_eq!(many["revision"]["document"]["maxColors"], 255);
    let drawn = app
        .call(
            "apply_operations",
            json!({
                "assetId": many["asset"]["id"], "expectedRevision": many["revision"]["id"], "requestId": "hex-rows", "editScope": { "layerIds": ["base"] },
                "operations": [{ "op": "rows", "layerId": "base", "x": 0, "y": 0, "rows": ["..80ff"], "encoding": "hex" }],
            }),
        )
        .await;
    assert_ne!(drawn["isError"], json!(true), "{}", drawn["content"]);
    let read = app
        .call("read_pixels", json!({ "assetId": many["asset"]["id"] }))
        .await;
    assert_match(
        &read["data"],
        &json!({ "encoding": "hex", "rows": ["..80ff"], "legend": { "..": "transparent", "ff": "#0000FF" } }),
    );
    let gif = app
        .call(
            "export_asset",
            json!({ "assetId": many["asset"]["id"], "format": "gif" }),
        )
        .await;
    assert_ne!(gif["isError"], json!(true), "{}", gif["content"]);
}

#[tokio::test]
async fn answers_apply_operations_compactly_by_default_and_in_full_on_request() {
    let app = TestApp::open();
    let (_, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let compact = app
        .call(
            "apply_operations",
            merged(
                json!({ "assetId": id }),
                paint(&detail.revision.id, "paint"),
            ),
        )
        .await;
    let current: AssetDetail = app.get(&format!("/api/assets/{id}")).await.parse();
    assert_json_eq(
        &compact["data"],
        &json!({
            "assetId": id, "revisionId": current.revision.id, "parentId": detail.revision.id, "label": "Pixels edited", "width": 8, "height": 8,
            "diff": { "changedPixels": 2, "changedLayers": ["body"], "changedFrames": ["frame-1"], "boundingBox": { "x": 1, "y": 1, "width": 2, "height": 1 } },
            "validation": {
                "valid": true, "colorCount": 2, "opaquePixels": 2, "boundingBox": { "x": 1, "y": 1, "width": 2, "height": 1 }, "isolatedPixels": 0, "strayPixels": 2,
                "issues": [{ "code": "STRAY_PIXELS", "severity": "warning", "message": "2 pixels have no pixel of their own color within two pixels (fine for intended details such as an eye or a highlight), at (1, 1), (2, 1)." }],
            },
            "layers": [{ "id": "body", "visible": true, "locked": false }, { "id": "sword", "visible": true, "locked": false }],
            "frames": [{ "id": "frame-1", "durationMs": 100 }], "tags": [],
        }),
    );
    assert!(!compact["data"].to_string().contains("palette"));
    let full = app
        .call(
            "apply_operations",
            merged(
                merged(json!({ "assetId": id }), paint(&current.revision.id, "full")),
                json!({ "response": "full", "operations": [{ "op": "pixels", "layerId": "body", "points": [[1, 1, 3]] }] }),
            ),
        )
        .await;
    assert_match(
        &full["data"],
        &json!({ "asset": { "id": id }, "revision": { "parentId": current.revision.id, "document": { "palette": current.revision.document.palette } }, "diff": { "changedPixels": 1 } }),
    );
}

#[tokio::test]
async fn requires_a_frame_for_drawing_in_animations_and_rejects_a_frame_layout_for_several_frames()
{
    let app = TestApp::open();
    let (project, _) = setup(&app).await;
    let created = app
        .call("create_asset", json!({ "projectId": project.id, "name": "Coin", "type": "item", "width": 2, "height": 2, "frames": [{ "id": "a" }, { "id": "b" }] }))
        .await["data"]
        .clone();
    let missing = app
        .call(
            "apply_operations",
            json!({ "assetId": created["asset"]["id"], "expectedRevision": created["revision"]["id"], "requestId": "no-frame", "editScope": { "layerIds": ["body"] }, "operations": [{ "op": "pixels", "layerId": "body", "points": [[0, 0, 1]] }] }),
        )
        .await;
    assert_match(
        &error_of(&missing),
        &json!({ "error": { "code": "FRAME_REQUIRED" } }),
    );
    let layout = app
        .call(
            "inspect_asset",
            json!({ "assetId": created["asset"]["id"], "layout": "frame" }),
        )
        .await;
    assert_match(
        &error_of(&layout),
        &json!({ "error": { "code": "INVALID_LAYOUT" } }),
    );
}

#[tokio::test]
async fn returns_safe_tool_errors_for_malformed_input_and_engine_rejection_without_adding_a_revision()
 {
    let app = TestApp::open();
    let (_, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let malformed = app
        .call(
            "apply_operations",
            merged(merged(json!({ "assetId": id }), paint(&detail.revision.id, "paint")), json!({ "operations": [{ "op": "pixels", "layerId": "body", "points": [[1, 1, 999]] }] })),
        )
        .await;
    assert_eq!(malformed["isError"], true);
    assert!(
        !Regex::new(r"\.rs\b|panicked")
            .unwrap()
            .is_match(&malformed.to_string()),
        "{malformed}"
    );
    let rejected = app
        .rpc(
            "tools/call",
            json!({ "name": "apply_operations", "arguments": merged(merged(json!({ "assetId": id }), paint(&detail.revision.id, "outside")), json!({ "operations": [{ "op": "pixels", "layerId": "body", "points": [[9, 1, 1]] }] })) }),
            2,
        )
        .await;
    assert_eq!(rejected["isError"], true);
    let message = rejected["content"]
        .as_array()
        .unwrap()
        .iter()
        .find(|content| content["type"] == "text")
        .map(|content| text(&content["text"]).to_string())
        .unwrap();
    assert_match(
        &serde_json::from_str(&message).unwrap(),
        &json!({ "error": { "code": "OUT_OF_BOUNDS", "status": 400 } }),
    );
    assert!(
        !Regex::new(r"\.rs\b|panicked").unwrap().is_match(&message),
        "{message}"
    );
    let current = app.get(&format!("/api/assets/{id}")).await;
    assert_json_eq(&current.json(), &json_of(&detail));
    let history = app.get(&format!("/api/assets/{id}/revisions")).await;
    assert_eq!(count(&history.json()), 1);
}

#[tokio::test]
async fn raises_the_color_budget_of_an_existing_asset_with_the_palette_operation() {
    let app = TestApp::open();
    let (_, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let mut colors = detail.revision.document.palette.clone();
    colors.push("#FFFFFF".into());
    let scope = json!({ "layerIds": ["body", "sword"], "allowPaletteChanges": true });
    let too_many = app
        .error("apply_operations", json!({ "assetId": id, "expectedRevision": detail.revision.id, "requestId": "too-many", "editScope": scope, "operations": [{ "op": "palette", "colors": colors }] }))
        .await;
    assert_eq!(too_many["code"], "INVALID_PALETTE");
    app.ok(
        "apply_operations",
        json!({ "assetId": id, "expectedRevision": detail.revision.id, "requestId": "budget", "editScope": scope, "operations": [{ "op": "palette", "colors": colors, "maxColors": 8 }] }),
    )
    .await;
    let current = app.ok("get_asset", json!({ "assetId": id })).await["data"].clone();
    assert_match(
        &current["revision"]["document"],
        &json!({ "maxColors": 8, "palette": colors }),
    );
}

#[tokio::test]
async fn revision_listing_reads_cached_validation_and_falls_back_for_older_rows() {
    let app = TestApp::open();
    let (_, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let edited = app
        .state
        .store()
        .apply(id, read(paint(&detail.revision.id, "paint")))
        .unwrap();
    {
        let store = app.state.store();
        let db = store.db();
        db.execute(
            "UPDATE revisions SET summary=json_remove(summary,'$.validation') WHERE id=?",
            [&detail.revision.id],
        )
        .unwrap();
        db.execute(
            "UPDATE revisions SET data='listing must not read the raster' WHERE id=?",
            [&edited.revision.id],
        )
        .unwrap();
    }
    let history = app.ok("list_revisions", json!({"assetId":id})).await;
    let revisions = &history["data"]["revisions"];
    assert_eq!(
        ids(revisions),
        [json!(edited.revision.id), json!(detail.revision.id)]
    );
    assert_eq!(
        revisions[0]["validation"],
        json!(edited.revision.validation)
    );
    assert_eq!(
        revisions[1]["validation"],
        json!(detail.revision.validation)
    );
    assert!(revisions[0].get("assetId").is_none());
}

#[tokio::test]
async fn filtered_tags_only_reference_the_frames_returned_by_get_asset() {
    let app = TestApp::open();
    let (project, _) = setup(&app).await;
    let created: AssetDetail = app
        .post(
            "/api/assets",
            json!({
                "projectId":project.id, "name":"Test", "type":"prop", "width":2, "height":1,
                "frames":[{"id":"a"},{"id":"b"},{"id":"c"}],
                "animationTags":[{"name":"all","from":0,"to":2},{"name":"end","from":1,"to":2}]
            }),
        )
        .await
        .parse();
    let result = app
        .ok(
            "get_asset",
            json!({"assetId":created.asset.id,"frameIds":["c","b"]}),
        )
        .await;
    let doc = &result["data"]["revision"]["document"];
    assert_eq!(ids(&doc["frames"]), [json!("b"), json!("c")]);
    assert_eq!(
        doc["tags"],
        json!([{"name":"end","from":0,"to":1,"direction":"forward","loop":true}])
    );
}

#[tokio::test]
async fn clips_shapes_on_request_and_repeats_the_warning_when_a_request_is_replayed() {
    let app = TestApp::open();
    let (_, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let request = json!({
        "assetId": id, "expectedRevision": detail.revision.id, "requestId": "clipped", "editScope": { "layerIds": ["body"] },
        "operations": [{ "op": "ellipse", "layerId": "body", "x": -2, "y": 4, "width": 6, "height": 6, "color": 1, "clip": true }],
    });
    let first = app.ok("apply_operations", request.clone()).await;
    let warning = "operations[0] (ellipse): 17 opaque pixels beyond the 8×8 canvas were clipped.";
    assert_match(&first["data"], &json!({ "warnings": [warning] }));
    let replayed = app.ok("apply_operations", request).await;
    assert_eq!(replayed["data"]["revisionId"], first["data"]["revisionId"]);
    assert_match(&replayed["data"], &json!({ "warnings": [warning] }));
    let refused = app
        .error(
            "apply_operations",
            json!({ "assetId": id, "expectedRevision": first["data"]["revisionId"], "requestId": "unclipped", "editScope": { "layerIds": ["body"] },
                "operations": [{ "op": "ellipse", "layerId": "body", "x": -2, "y": 4, "width": 6, "height": 6, "color": 1 }] }),
        )
        .await;
    assert_eq!(refused["code"], "INVALID_RECT");
}

#[tokio::test]
async fn rejected_drawing_fields_locate_the_same_operation_over_mcp_and_rest() {
    let app = TestApp::open();
    let (_, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let gradient =
        json!({ "op": "gradient", "x": 0, "y": 0, "width": 4, "height": 4, "colors": [1, 2] });
    let curve = json!({ "op": "curve", "color": 1 });
    for (invalid, code, reason) in [
        (
            merged(curve.clone(), json!({ "points": [[0, 0], [1, 1]] })),
            "INVALID_POINTS",
            "Curves need 3 points (quadratic) or 4 points (cubic).",
        ),
        (
            merged(curve.clone(), json!({ "points": [[0, 0], [1], [2, 0]] })),
            "INVALID_POINTS",
            "A curve point must contain x, y.",
        ),
        (
            merged(curve, json!({ "points": [[0, 0], [1, 1.5], [2, 0]] })),
            "INVALID_COORDINATE",
            "Coordinates must be safe integers.",
        ),
        (
            merged(gradient.clone(), json!({ "colors": [1] })),
            "INVALID_COLORS",
            "A gradient needs 2..16 colors.",
        ),
        (
            merged(gradient.clone(), json!({ "colors": vec![1; 17] })),
            "INVALID_COLORS",
            "A gradient needs 2..16 colors.",
        ),
        (
            merged(gradient.clone(), json!({ "direction": "in" })),
            "INVALID_OPERATION",
            "direction must be down, up, right or left.",
        ),
        (
            merged(gradient.clone(), json!({ "dither": 0 })),
            "INVALID_OPERATION",
            "dither must be boolean.",
        ),
        (
            merged(gradient.clone(), json!({ "preserveTransparency": 1 })),
            "INVALID_OPERATION",
            "preserveTransparency must be boolean.",
        ),
        (
            merged(gradient, json!({ "clip": "yes" })),
            "INVALID_OPERATION",
            "clip must be boolean.",
        ),
        (
            json!({ "op": "rows", "x": 0, "y": 0, "rows": ["12", "1z"] }),
            "INVALID_ROWS",
            "Unknown row symbol \"z\" in row 1, column 1. Use . for transparent and 1-9, a-w for palette indices 1-32; higher indices need encoding hex.",
        ),
        (
            json!({ "op": "rows", "x": 0, "y": 0, "rows": ["1A", "1z"] }),
            "INVALID_ROWS",
            "Unknown row symbol \"A\" in row 0, column 1. Use . for transparent and 1-9, a-w for palette indices 1-32; higher indices need encoding hex.",
        ),
        (
            json!({ "op": "outline", "darken": 0 }),
            "INVALID_OPERATION",
            "darken must be 1..15 ramp steps.",
        ),
        (
            json!({ "op": "outline", "darken": 16 }),
            "INVALID_OPERATION",
            "darken must be 1..15 ramp steps.",
        ),
        (
            json!({ "op": "fill", "x": 1, "y": 1, "color": 1, "pattern": "dots" }),
            "INVALID_OPERATION",
            "pattern must be one of solid, checker, bayer-12, bayer-25, bayer-75, lines-h, lines-v, diagonal.",
        ),
        (
            json!({ "op": "rows", "x": 0, "y": 0, "rows": ["11", "1"] }),
            "INVALID_ROWS",
            "Rows must be strings of equal length: row 1 has 1 characters, row 0 has 2.",
        ),
    ] {
        let message = format!("operations[1] ({}): {reason}", text(&invalid["op"]));
        let request = json!({
            "expectedRevision": detail.revision.id, "requestId": "invalid", "editScope": { "layerIds": ["body"] },
            "operations": [
                { "op": "pixels", "layerId": "body", "points": [[0, 0, 1]] },
                merged(invalid, json!({ "layerId": "body" })),
            ],
        });
        let rest = app.post(&operations_url(id), request.clone()).await;
        assert_eq!(rest.status, 400);
        let expected = json!({ "code": code, "message": message, "operationIndex": 1 });
        assert_json_eq(&rest.json()["error"], &expected);
        let mcp = app
            .error(
                "apply_operations",
                merged(request, json!({ "assetId": id })),
            )
            .await;
        assert_json_eq(&mcp, &merged(expected, json!({ "status": 400 })));
    }
    let current: AssetDetail = app.get(&format!("/api/assets/{id}")).await.parse();
    assert_eq!(current.revision.id, detail.revision.id);
}

#[tokio::test]
async fn points_to_the_failing_operation_reuses_art_across_assets_and_records_agent_restores() {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let located = app
        .error(
            "apply_operations",
            json!({ "assetId": id, "expectedRevision": detail.revision.id, "requestId": "located", "editScope": { "layerIds": ["body"] }, "operations": [
                { "op": "rect", "layerId": "body", "x": 0, "y": 0, "width": 2, "height": 2, "color": 1 },
                { "op": "rows", "layerId": "body", "x": 0, "y": 4, "rows": ["111", "1111"] },
            ] }),
        )
        .await;
    assert_json_eq(
        &located,
        &json!({ "code": "INVALID_ROWS", "message": "operations[1] (rows): Rows must be strings of equal length: row 1 has 4 characters, row 0 has 3.", "status": 400, "operationIndex": 1 }),
    );
    let painted = app
        .ok(
            "apply_operations",
            json!({ "assetId": id, "expectedRevision": detail.revision.id, "requestId": "named", "editScope": { "layerIds": ["body", "sword"], "allowLayerChanges": true }, "operations": [
                { "op": "rows", "layerId": "body", "x": 1, "y": 1, "rows": ["12", "21"] },
                { "op": "palette_names", "names": [{ "index": 1, "name": "outline" }], "ramps": [{ "name": "leaf", "indices": [1, 2, 3] }] },
            ] }),
        )
        .await["data"]
        .clone();
    let read = app
        .ok(
            "read_pixels",
            json!({ "assetId": id, "rect": { "x": 1, "y": 1, "width": 2, "height": 2 } }),
        )
        .await["data"]
        .clone();
    assert_match(
        &read,
        &json!({ "rows": ["12", "21"], "legend": { "1": "#0F380F outline", "2": "#306230 dark" } }),
    );
    assert_match(
        &app.ok("get_asset", json!({ "assetId": id })).await["data"],
        &json!({ "revision": { "document": { "ramps": [{ "name": "leaf", "indices": [1, 2, 3] }] } } }),
    );

    let scene = app.ok("create_asset", json!({ "projectId": project.id, "name": "Scene", "type": "prop", "width": 8, "height": 8 })).await["data"].clone();
    let reused = app
        .ok(
            "apply_operations",
            json!({ "assetId": scene["asset"]["id"], "expectedRevision": scene["revision"]["id"], "requestId": "reuse", "editScope": { "layerIds": ["body"] }, "operations": [{ "op": "stamp", "layerId": "body", "sourceAssetId": id, "rect": { "x": 1, "y": 1, "width": 2, "height": 2 }, "dx": 4, "dy": 5 }] }),
        )
        .await["data"]
        .clone();
    assert_match(
        &reused,
        &json!({ "diff": { "changedPixels": 4, "boundingBox": { "x": 5, "y": 6, "width": 2, "height": 2 } } }),
    );

    let restored = app
        .ok("restore_revision", json!({ "assetId": id, "revisionId": detail.revision.id, "expectedRevision": painted["revisionId"], "requestId": "undo" }))
        .await["data"]
        .clone();
    assert_match(
        &restored["revision"],
        &json!({ "actor": "agent", "label": "Restored: Asset created" }),
    );
    // An agent cannot pose as the human: the tool schema has no actor field.
    let spoofed = app
        .call("restore_revision", json!({ "assetId": id, "revisionId": detail.revision.id, "expectedRevision": restored["revision"]["id"], "requestId": "spoof", "actor": "human" }))
        .await;
    assert_eq!(spoofed["isError"], true);
    let spoofed = app
        .call("apply_operations", json!({ "assetId": id, "expectedRevision": restored["revision"]["id"], "requestId": "spoof", "actor": "human", "editScope": { "layerIds": ["body"] }, "operations": [{ "op": "pixels", "layerId": "body", "points": [[0, 0, 1]] }] }))
        .await;
    assert_eq!(spoofed["isError"], true);
    assert_eq!(
        count(&app.get(&format!("/api/assets/{id}/revisions")).await.json()),
        3
    );
}

#[tokio::test]
async fn shows_the_result_with_the_answer_and_records_only_frames_shown_in_full() {
    let app = TestApp::open();
    let (project, _) = setup(&app).await;
    let run = app
        .ok(
            "start_run",
            json!({ "projectId": project.id, "prompt": "Two boxes" }),
        )
        .await["data"]["id"]
        .clone();
    let created = app
        .ok(
            "create_asset",
            json!({
                "projectId": project.id, "runId": run, "name": "Boxes", "type": "prop", "width": 32, "height": 32,
                "frames": [{ "id": "a" }, { "id": "b" }],
            }),
        )
        .await["data"]
        .clone();
    let asset_id = created["asset"]["id"].clone();
    let batch = |revision: &Value, request: &str, view: &str, operations: Value| {
        json!({
            "assetId": asset_id, "expectedRevision": revision, "requestId": request, "runId": run, "view": view,
            "editScope": { "layerIds": ["body"] }, "operations": operations,
        })
    };
    let square = |frame: &str, x: i64| json!({ "op": "rect", "layerId": "body", "frameId": frame, "x": x, "y": 10, "width": 4, "height": 4, "color": 1 });

    // A detail: the square with four pixels around it, in the frame that changed.
    let first = batch(
        &created["revision"]["id"],
        "first",
        "changes",
        json!([square("a", 10)]),
    );
    let detail = app.ok("apply_operations", first.clone()).await;
    assert_match(
        &detail["data"]["shown"],
        &json!({ "scale": 16, "imageWidth": 192, "view": { "frameIds": ["a"], "rect": { "x": 6, "y": 6, "width": 12, "height": 12 } }, "inspection": ABSENT }),
    );
    let images = images_of(&detail);
    assert_eq!(images.len(), 1);
    assert_eq!((images[0].width, images[0].height), (192, 192));
    assert_eq!(at(&images[0], 4 * 16, 4 * 16), [15, 56, 15, 255]);
    assert_ne!(at(&images[0], 4 * 16 - 1, 4 * 16), [15, 56, 15, 255]);

    // The same request again answers the same, image included.
    let replayed = app.ok("apply_operations", first).await;
    assert_eq!(replayed["data"], detail["data"]);
    assert_eq!(images_of(&replayed), images);

    // In full: both frames, which is what the run asks for before a review.
    let full = batch(
        &detail["data"]["revisionId"],
        "second",
        "full",
        json!([square("b", 0)]),
    );
    let full = app.ok("apply_operations", full).await;
    assert_match(
        &full["data"]["shown"],
        &json!({ "view": { "layout": "sheet", "frameIds": ["a", "b"] }, "inspection": { "recorded": true, "missingFrameIds": [] } }),
    );
    let budget = app.ok("get_run", json!({ "runId": run })).await;
    assert_eq!(
        budget["data"]["inspectedRevisionId"],
        full["data"]["revisionId"]
    );

    // An image that cannot be recorded any more does not turn the saved batch into a failure.
    let old = batch(
        &created["revision"]["id"],
        "first",
        "full",
        json!([square("a", 10)]),
    );
    let old = app.ok("apply_operations", old).await;
    assert_eq!(old["data"]["revisionId"], detail["data"]["revisionId"]);
    assert!(images_of(&old).is_empty());
    assert_json_eq(
        &old["data"]["shown"],
        &json!({ "error": "Only the current revision can be inspected for completion.", "note": "The batch is saved. Look at it with inspect_asset." }),
    );

    // Nothing to show, and no image without asking.
    let same = batch(
        &full["data"]["revisionId"],
        "third",
        "changes",
        json!([square("b", 0)]),
    );
    let same = app.ok("apply_operations", same).await;
    assert!(images_of(&same).is_empty());
    assert_match(&same["data"]["shown"], &json!({ "note": ANY_STRING }));
    let mut removal = batch(
        &same["data"]["revisionId"],
        "removal",
        "changes",
        json!([{ "op": "remove_frame", "frameId": "b" }]),
    );
    removal["editScope"]["allowFrameChanges"] = json!(true);
    let removal = app.ok("apply_operations", removal).await;
    assert!(images_of(&removal).is_empty());
    assert_match(
        &removal["data"],
        &json!({ "diff": { "changedFrames": ["b"] }, "shown": { "note": "No remaining frame changed, so there is nothing to show." } }),
    );
    let mut silent = batch(
        &removal["data"]["revisionId"],
        "fourth",
        "full",
        json!([square("a", 1)]),
    );
    silent.as_object_mut().unwrap().remove("view");
    let silent = app.ok("apply_operations", silent).await;
    assert!(images_of(&silent).is_empty());
    assert!(silent["data"].get("shown").is_none());
}

#[tokio::test]
async fn counts_the_motion_of_an_animation_when_it_is_checked() {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    let still = app
        .ok("validate_asset", json!({ "assetId": detail.asset.id }))
        .await;
    assert!(still["data"].get("motion").is_none());
    let blink = app
        .ok(
            "create_asset",
            json!({
                "projectId": project.id, "name": "Blink", "type": "item", "width": 8, "height": 8,
                "frames": [{ "id": "a" }, { "id": "b" }, { "id": "c" }], "animationTags": [{ "name": "blink", "from": 0, "to": 2 }],
            }),
        )
        .await["data"]
        .clone();
    app.ok(
        "apply_operations",
        json!({
            "assetId": blink["asset"]["id"], "expectedRevision": blink["revision"]["id"], "requestId": "blink",
            "editScope": { "layerIds": ["body"] },
            "operations": [{ "op": "rect", "layerId": "body", "frameIds": ["a", "b"], "x": 0, "y": 0, "width": 2, "height": 3, "color": 1 }],
        }),
    )
    .await;
    let checked = app
        .ok("validate_asset", json!({ "assetId": blink["asset"]["id"] }))
        .await;
    assert_json_eq(
        &checked["data"]["motion"],
        &json!([{ "tag": "blink", "steps": [
            { "from": "a", "to": "b", "changedPixels": 0 }, { "from": "b", "to": "c", "changedPixels": 6 }, { "from": "c", "to": "a", "changedPixels": 6 },
        ] }]),
    );
}

#[tokio::test]
async fn poses_a_figure_over_mcp_and_names_what_a_request_gets_wrong() {
    let app = TestApp::open();
    let (project, _) = setup(&app).await;
    let made = app
        .ok(
            "create_asset",
            json!({
                "projectId": project.id, "name": "Arm", "type": "character", "width": 16, "height": 16,
                "layers": [{ "id": "arm", "name": "Arm" }], "frames": [{ "id": "rest" }, { "id": "up" }],
            }),
        )
        .await["data"]
        .clone();
    let request = |request: &str, moves: Value| {
        json!({
            "assetId": made["asset"]["id"], "expectedRevision": made["revision"]["id"], "requestId": request, "editScope": { "layerIds": ["arm"] },
            "operations": [
                { "op": "rect", "layerId": "arm", "frameId": "rest", "x": 7, "y": 8, "width": 2, "height": 6, "color": 1 },
                { "op": "pose", "sourceFrameId": "rest", "parts": [{ "layerId": "arm", "joint": [8, 8.0] }], "poses": [{ "frameId": "up", "moves": moves }] },
            ],
        })
    };
    let wrong = request("wrong", json!([{ "layerId": "arm", "degrees": 720 }]));
    let error = invalid_input(&app, "apply_operations", wrong).await;
    assert!(
        error.contains("degrees") && error.contains("-360 to 360"),
        "{error}"
    );
    let posed = request("posed", json!([{ "layerId": "arm", "degrees": 180 }]));
    let posed = app.ok("apply_operations", posed).await["data"].clone();
    assert_match(&posed["diff"], &json!({ "changedFrames": ["rest", "up"] }));
    let up = app
        .ok("read_pixels", json!({ "assetId": made["asset"]["id"], "frameId": "up", "rect": { "x": 6, "y": 1, "width": 4, "height": 8 } }))
        .await;
    assert_eq!(
        up["data"]["rows"],
        json!([
            "....", ".11.", ".11.", ".11.", ".11.", ".11.", ".11.", "...."
        ])
    );
}
