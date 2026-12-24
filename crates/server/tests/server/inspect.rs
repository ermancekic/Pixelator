//! The images agents look at.
use super::*;

#[tokio::test]
async fn creates_and_edits_canvases_beyond_4096_pixels_per_axis_and_inspects_them_at_a_valid_default_scale()
 {
    let app = TestApp::open();
    let (project, _) = setup(&app).await;
    let created = app.call("create_asset", json!({ "projectId": project.id, "name": "Wide prop", "type": "prop", "width": 5000, "height": 2 })).await;
    assert_ne!(created["isError"], json!(true));
    let detail = &created["structuredContent"];
    let points = (0..5000).map(|x| json!([x, 1, 1])).collect::<Vec<_>>();
    let edited = app
        .call(
            "apply_operations",
            json!({
                "assetId": detail["asset"]["id"], "expectedRevision": detail["revision"]["id"], "requestId": "wide-pixels",
                "editScope": { "layerIds": ["body"], "rect": { "x": 0, "y": 1, "width": 5000, "height": 1 } },
                "operations": [{ "op": "pixels", "layerId": "body", "points": points }],
            }),
        )
        .await;
    assert_ne!(edited["isError"], json!(true));
    assert_match(
        &edited["structuredContent"],
        &json!({ "diff": { "changedPixels": 5000 } }),
    );
    let inspected = app
        .call("inspect_asset", json!({ "assetId": detail["asset"]["id"] }))
        .await;
    assert_ne!(inspected["isError"], json!(true));
    assert_match(
        &inspected["structuredContent"],
        &json!({ "scale": 1, "imageWidth": 5000, "imageHeight": 2 }),
    );
    let png = image_of(&inspected);
    assert_eq!(png.data[(5000 + 4999) * 4..], [15, 56, 15, 255]);
}

#[tokio::test]
async fn initializes_advertises_agent_tools_and_delivers_the_actual_inspected_revision_as_png_image_content()
 {
    let app = TestApp::open();
    let (_, detail) = setup(&app).await;
    let edited = app
        .post(
            &operations_url(&detail.asset.id),
            paint(&detail.revision.id, "paint"),
        )
        .await;
    let painted: Applied = edited.parse();
    let initialized = app
        .rpc("initialize", json!({ "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "pixelator-integration-test", "version": "1.0.0" } }), 1)
        .await;
    assert_match(
        &initialized,
        &json!({ "protocolVersion": "2025-11-25", "serverInfo": { "name": "pixelator" } }),
    );
    let listing = app.rpc("tools/list", json!({}), 2).await;
    let names = listing["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| text(&tool["name"]).to_string())
        .collect::<Vec<_>>();
    for name in [
        "get_workflow",
        "apply_operations",
        "inspect_asset",
        "record_review",
    ] {
        assert!(names.iter().any(|listed| listed == name), "{name}");
    }
    // Clients may retry and parallelize calls that the annotations call repeatable.
    let hints = |name: &str| {
        listing["tools"]
            .as_array()
            .unwrap()
            .iter()
            .find(|tool| tool["name"] == name)
            .unwrap()["annotations"]
            .clone()
    };
    assert_match(
        &hints("apply_operations"),
        &json!({ "readOnlyHint": false, "idempotentHint": true, "destructiveHint": false }),
    );
    assert_match(
        &hints("get_asset"),
        &json!({ "readOnlyHint": true, "idempotentHint": true }),
    );
    assert_match(
        &hints("create_asset"),
        &json!({ "readOnlyHint": false, "idempotentHint": false }),
    );
    assert_match(&hints("record_review"), &json!({ "idempotentHint": false }));
    let inspected = app
        .rpc("tools/call", json!({ "name": "inspect_asset", "arguments": { "assetId": detail.asset.id, "revisionId": painted.revision.id, "scale": 2 } }), 3)
        .await;
    assert_ne!(inspected["isError"], json!(true));
    assert_match(
        &inspected["structuredContent"],
        &json!({ "id": painted.revision.id, "asset": { "id": detail.asset.id, "name": "Knight", "style": json_of(&detail.asset.style) }, "artistGuide": { "uri": "pixelator://artist-guide" }, "scale": 2, "imageWidth": 16, "imageHeight": 16 }),
    );
    let image = inspected["content"]
        .as_array()
        .unwrap()
        .iter()
        .find(|content| content["type"] == "image")
        .expect("image content");
    assert_match(image, &json!({ "mimeType": "image/png" }));
    assert!(image["data"].is_string());
    let png = read_png(&from_base64(text(&image["data"])));
    assert_eq!((png.width, png.height), (16, 16));
    assert_eq!(at(&png, 2, 2), [15, 56, 15, 255]);
    // Transparency shows on a checkerboard unless the agent asks for something else.
    assert_eq!(at(&png, 0, 0), [180, 180, 180, 255]);
    assert_match(
        &inspected["structuredContent"],
        &json!({ "view": { "background": "checker" } }),
    );
}

#[tokio::test]
async fn returns_native_and_enlarged_inspection_images_in_one_call_and_rejects_oversized_renders() {
    let app = TestApp::open();
    let (_, detail) = setup(&app).await;
    let inspected = app
        .call(
            "inspect_asset",
            json!({ "assetId": detail.asset.id, "scales": [1, 8] }),
        )
        .await;
    assert_ne!(inspected["isError"], json!(true));
    let sizes = images_of(&inspected)
        .iter()
        .map(|png| (png.width, png.height))
        .collect::<Vec<_>>();
    assert_eq!(sizes, [(8, 8), (64, 64)]);
    assert_match(
        &inspected["structuredContent"],
        &json!({ "scale": 1, "imageWidth": 8, "images": [{ "scale": 1, "width": 8, "height": 8 }, { "scale": 8, "width": 64, "height": 64 }] }),
    );
    let huge: AssetDetail = app.post("/api/assets", json!({ "projectId": detail.asset.project_id, "name": "Huge", "type": "prop", "width": 130, "height": 130 })).await.parse();
    let rejected = app
        .call(
            "inspect_asset",
            json!({ "assetId": huge.asset.id, "scales": [1, 32] }),
        )
        .await;
    assert_match(
        &error_of(&rejected),
        &json!({ "error": { "code": "RENDER_SIZE" } }),
    );
}

#[tokio::test]
async fn inspects_on_a_chosen_background_and_keeps_tile_gutters_distinct_from_it() {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    let id = &detail.asset.id;
    app.post(&operations_url(id), paint(&detail.revision.id, "paint"))
        .await;
    let plain = app
        .ok(
            "inspect_asset",
            json!({ "assetId": id, "scale": 1, "background": "none" }),
        )
        .await;
    assert_match(
        &plain["structuredContent"],
        &json!({ "view": { "background": "none" } }),
    );
    assert_eq!(at(&image_of(&plain), 0, 0), [0, 0, 0, 0]);
    let backed = app
        .ok(
            "inspect_asset",
            json!({ "assetId": id, "scale": 1, "background": "#203040" }),
        )
        .await;
    assert_match(
        &backed["structuredContent"],
        &json!({ "view": { "layout": "frame", "background": "#203040" } }),
    );
    assert_eq!(at(&image_of(&backed), 0, 0), [32, 48, 64, 255]);
    assert_eq!(at(&image_of(&backed), 1, 1), [15, 56, 15, 255]);
    assert!(
        invalid_input(
            &app,
            "inspect_asset",
            json!({ "assetId": id, "background": "black" })
        )
        .await
        .contains("background")
    );
    let tiles: AssetDetail = app
        .post("/api/assets", json!({ "projectId": project.id, "name": "Floor", "type": "tileset", "width": 4, "height": 2, "tileWidth": 2, "tileHeight": 2 }))
        .await
        .parse();
    let sheet = app.ok("inspect_asset", json!({ "assetId": tiles.asset.id, "preview": "tiles", "scale": 1, "background": "#ff00ff" })).await;
    assert_match(
        &sheet["structuredContent"],
        &json!({ "view": { "preview": "tiles", "gutterColor": "#00FFFF", "background": "#FF00FF" } }),
    );
    let png = image_of(&sheet);
    assert_eq!(
        [at(&png, 0, 0), at(&png, 2, 0)],
        [[255, 0, 255, 255], [0, 255, 255, 255]]
    );
}

#[tokio::test]
async fn shows_what_changed_since_an_earlier_revision_with_erased_pixels_marked() {
    let app = TestApp::open();
    let (_, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let before = app
        .ok(
            "apply_operations",
            json!({ "assetId": id, "expectedRevision": detail.revision.id, "requestId": "base", "editScope": { "layerIds": ["body"] },
                "operations": [{ "op": "rect", "layerId": "body", "x": 1, "y": 1, "width": 3, "height": 1, "color": 1 }] }),
        )
        .await["structuredContent"]["revisionId"]
        .clone();
    let after = app
        .ok(
            "apply_operations",
            json!({ "assetId": id, "expectedRevision": before, "requestId": "edit", "editScope": { "layerIds": ["body"] },
                "operations": [{ "op": "pixels", "layerId": "body", "points": [[2, 1, 2], [3, 1, 0]] }] }),
        )
        .await;
    assert_eq!(after["structuredContent"]["validation"]["valid"], true);
    let compared = app
        .ok(
            "inspect_asset",
            json!({ "assetId": id, "compareRevision": before, "scale": 1, "background": "#000000" }),
        )
        .await;
    assert_match(
        &compared["structuredContent"],
        &json!({ "view": { "compare": { "revisionId": before, "changedPixels": 2, "changedFrameIds": ["frame-1"], "boundingBox": { "x": 2, "y": 1, "width": 2, "height": 1 }, "erasedColor": "#FF00FF" } } }),
    );
    let png = image_of(&compared);
    // #0F380F faded toward white, #306230 at full strength, the erased pixel in magenta, the background untouched.
    assert_eq!(
        [
            at(&png, 1, 1),
            at(&png, 2, 1),
            at(&png, 3, 1),
            at(&png, 0, 0)
        ],
        [
            [159, 175, 159, 255],
            [48, 98, 48, 255],
            [255, 0, 255, 255],
            [0, 0, 0, 255]
        ]
    );
    let zoomed = app
        .ok(
            "inspect_asset",
            json!({ "assetId": id, "compareRevision": before, "rect": { "x": 2, "y": 0, "width": 4, "height": 4 }, "layerIds": ["body"], "scale": 2 }),
        )
        .await;
    assert_match(
        &zoomed["structuredContent"],
        &json!({ "view": { "compare": { "changedPixels": 2, "boundingBox": { "x": 2, "y": 1, "width": 2, "height": 1 } } } }),
    );
    let combined = app
        .error(
            "inspect_asset",
            json!({ "assetId": id, "compareRevision": before, "mode": "silhouette" }),
        )
        .await;
    assert_eq!(combined["code"], "INVALID_VIEW");
    let other: AssetDetail = app
        .post("/api/assets", json!({ "projectId": detail.asset.project_id, "name": "Other", "type": "prop", "width": 4, "height": 4 }))
        .await
        .parse();
    let foreign = app
        .error(
            "inspect_asset",
            json!({ "assetId": id, "compareRevision": other.revision.id }),
        )
        .await;
    assert_ne!(foreign["code"], json!(null));
}

#[tokio::test]
async fn zooms_to_about_1024_pixels_by_default_and_warns_about_square_images_a_client_would_shrink()
{
    let app = TestApp::open();
    let (project, _) = setup(&app).await;
    let large: AssetDetail = app
        .post("/api/assets", json!({ "projectId": project.id, "name": "Horse", "type": "prop", "width": 300, "height": 300 }))
        .await
        .parse();
    let fit = app
        .ok("inspect_asset", json!({ "assetId": large.asset.id }))
        .await;
    assert_match(
        &fit["structuredContent"],
        &json!({ "scale": 3, "imageWidth": 900, "imageHeight": 900, "view": { "background": "checker" } }),
    );
    assert!(fit["structuredContent"].get("notes").is_none());
    // 1200×1200 stays below 1568 px per edge but above about 1.2 megapixels.
    let square = app
        .ok(
            "inspect_asset",
            json!({ "assetId": large.asset.id, "scale": 4 }),
        )
        .await;
    assert!(
        text(&square["structuredContent"]["notes"][0]).starts_with("An image is 1200×1200 px.")
    );
}

#[tokio::test]
async fn zooms_into_a_region_with_rulers_shows_shape_and_brightness_and_records_only_full_views() {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let run = app.ok("start_run", json!({ "projectId": project.id, "assetId": id, "prompt": "Check details", "quality": "polished" })).await["structuredContent"].clone();
    assert_match(
        &run,
        &json!({ "quality": "polished", "budget": { "quality": "polished", "reviews": { "used": 0, "max": 8 }, "batches": { "used": 0, "max": 400 }, "targetMinutes": null } }),
    );
    let drawn = app
        .ok(
            "apply_operations",
            json!({ "assetId": id, "expectedRevision": detail.revision.id, "requestId": "detail", "runId": run["id"], "editScope": { "layerIds": ["body"] }, "operations": [{ "op": "rows", "layerId": "body", "x": 2, "y": 2, "rows": ["12", "34"] }] }),
        )
        .await["structuredContent"]
        .clone();

    let zoom = app
        .ok("inspect_asset", json!({ "assetId": id, "runId": run["id"], "rect": { "x": 2, "y": 2, "width": 4, "height": 2 }, "scales": [8], "grid": 2, "background": "#102030" }))
        .await;
    assert_match(
        &zoom["structuredContent"],
        &json!({
            "imageWidth": 46, "imageHeight": 32, "images": [{ "scale": 8, "width": 46, "height": 32, "margin": { "left": 14, "top": 16 } }],
            "view": { "layout": "frame", "rect": { "x": 2, "y": 2, "width": 4, "height": 2 }, "background": "#102030", "grid": { "spacing": 2, "color": "#00FFFF", "originX": 2, "originY": 2 } },
            "inspection": { "recorded": false },
        }),
    );
    let png = image_of(&zoom);
    assert_eq!(
        [at(&png, 18, 20), at(&png, 42, 20)],
        [[15, 56, 15, 255], [16, 32, 48, 255]]
    );
    let review = json!({ "runId": run["id"], "revisionId": drawn["revisionId"], "observations": "Only a detail was seen.", "issues": [] });
    assert_match(
        &app.error("record_review", review.clone()).await,
        &json!({ "code": "INSPECTION_REQUIRED" }),
    );

    let shape = app
        .ok(
            "inspect_asset",
            json!({ "assetId": id, "runId": run["id"], "mode": "silhouette", "scale": 1 }),
        )
        .await;
    assert_match(
        &shape["structuredContent"],
        &json!({ "view": { "mode": "silhouette" }, "inspection": { "recorded": false } }),
    );
    assert_eq!(
        image_of(&shape).data[(2 * 8 + 2) * 4..(2 * 8 + 2) * 4 + 8],
        [0, 0, 0, 255, 0, 0, 0, 255]
    );
    assert_eq!(at(&image_of(&shape), 0, 0), [255, 255, 255, 255]);
    let transparent = app
        .ok(
            "inspect_asset",
            json!({ "assetId": id, "mode": "silhouette", "scale": 1, "background": "none" }),
        )
        .await;
    assert_eq!(
        transparent["structuredContent"]["view"]["background"],
        "none"
    );
    let png = image_of(&transparent);
    assert_eq!(at(&png, 0, 0)[3], 0);
    assert_eq!(at(&png, 2, 2), [0, 0, 0, 255]);
    let body = app
        .ok(
            "inspect_asset",
            json!({ "assetId": id, "layerIds": ["sword"], "scale": 1, "background": "none" }),
        )
        .await;
    assert!(image_of(&body).data.iter().all(|&value| value == 0));
    let full = app.ok("inspect_asset", json!({ "assetId": id, "runId": run["id"], "scales": [1, 8], "grid": 4, "background": "checker" })).await;
    assert_match(
        &full["structuredContent"],
        &json!({ "inspection": { "recorded": true, "inspectedFrameIds": ["frame-1"], "missingFrameIds": [] } }),
    );
    let reviewed = app
        .ok("record_review", merged(review, json!({ "observations": "The four pixels sit at (2,2); checked with rulers.", "reviewer": "independent" })))
        .await;
    assert_match(
        &reviewed["structuredContent"],
        &json!({ "reviews": [{ "reviewer": "independent" }] }),
    );
    assert_match(
        &app.ok("get_run", json!({ "runId": run["id"] })).await["structuredContent"],
        &json!({ "budget": { "reviews": { "used": 1, "max": 8 }, "batches": { "used": 1, "max": 400 } } }),
    );

    assert_match(
        &app.error(
            "inspect_asset",
            json!({ "assetId": id, "preview": "wrap", "grid": 2 }),
        )
        .await,
        &json!({ "code": "INVALID_VIEW" }),
    );
    assert_match(
        &app.error(
            "inspect_asset",
            json!({ "assetId": id, "layerIds": ["cape"] }),
        )
        .await,
        &json!({ "code": "UNKNOWN_LAYER" }),
    );
    assert_match(
        &app.error(
            "inspect_asset",
            json!({ "assetId": id, "rect": { "x": 6, "y": 0, "width": 4, "height": 2 } }),
        )
        .await,
        &json!({ "code": "INVALID_RECT" }),
    );
    let tile = app.ok("inspect_asset", json!({ "assetId": id, "preview": "wrap", "rect": { "x": 2, "y": 2, "width": 2, "height": 2 }, "scale": 1 })).await;
    assert_match(
        &tile["structuredContent"],
        &json!({ "imageWidth": 6, "imageHeight": 6, "view": { "preview": "wrap", "rect": { "x": 2, "y": 2, "width": 2, "height": 2 } } }),
    );
}

#[tokio::test]
async fn adds_up_partial_inspections_of_a_long_animation_and_warns_about_images_a_client_would_shrink()
 {
    let app = TestApp::open();
    let (project, _) = setup(&app).await;
    let frame_ids = (1..=12)
        .map(|index| format!("f{index}"))
        .collect::<Vec<_>>();
    let frames = frame_ids
        .iter()
        .map(|id| json!({ "id": id }))
        .collect::<Vec<_>>();
    let run = app
        .ok(
            "start_run",
            json!({ "projectId": project.id, "prompt": "Wide banner animation" }),
        )
        .await["structuredContent"]
        .clone();
    let created = app
        .ok("create_asset", json!({ "projectId": project.id, "runId": run["id"], "name": "Banner", "type": "prop", "width": 400, "height": 40, "frames": frames }))
        .await["structuredContent"]
        .clone();
    let asset_id = created["asset"]["id"].clone();
    let drawn = app
        .ok(
            "apply_operations",
            json!({ "assetId": asset_id, "expectedRevision": created["revision"]["id"], "requestId": "banner", "runId": run["id"], "editScope": { "layerIds": ["body"] }, "operations": [{ "op": "rect", "layerId": "body", "frameIds": "all", "x": 10, "y": 10, "width": 20, "height": 4, "color": 2 }] }),
        )
        .await["structuredContent"]
        .clone();
    assert_match(
        &drawn,
        &json!({ "diff": { "changedPixels": 960, "changedFrames": frame_ids } }),
    );

    let whole = app
        .ok("inspect_asset", json!({ "assetId": asset_id, "scale": 2 }))
        .await;
    assert_match(
        &whole["structuredContent"],
        &json!({ "view": { "layout": "sheet", "columns": 3, "rows": 4 }, "imageWidth": 2404 }),
    );
    assert!(text(&whole["structuredContent"]["notes"][0]).contains("2404×"));
    let first = app
        .ok(
            "inspect_asset",
            json!({ "assetId": asset_id, "runId": run["id"], "frameIds": frame_ids[..6] }),
        )
        .await;
    assert_match(
        &first["structuredContent"],
        &json!({ "imageWidth": 1202, "inspection": { "recorded": true, "missingFrameIds": frame_ids[6..] } }),
    );
    assert!(first["structuredContent"].get("notes").is_none());
    app.ok("record_review", json!({ "runId": run["id"], "revisionId": drawn["revisionId"], "observations": "First half checked.", "issues": [] })).await;
    let failure = app
        .error(
            "finish_run",
            json!({ "runId": run["id"], "status": "completed" }),
        )
        .await;
    assert_eq!(failure["code"], "REVIEW_REQUIRED");
    assert!(
        text(&failure["message"]).contains("in several parts"),
        "{failure}"
    );
    let second = app
        .ok(
            "inspect_asset",
            json!({ "assetId": asset_id, "runId": run["id"], "frameIds": frame_ids[6..] }),
        )
        .await;
    assert_match(
        &second["structuredContent"],
        &json!({ "inspection": { "recorded": true, "inspectedFrameIds": frame_ids, "missingFrameIds": [] } }),
    );
    assert_match(
        &app.ok(
            "finish_run",
            json!({ "runId": run["id"], "status": "completed" }),
        )
        .await["structuredContent"],
        &json!({ "status": "completed" }),
    );
}

#[tokio::test]
async fn shows_a_family_of_assets_side_by_side_over_mcp_and_rest() {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    let id = &detail.asset.id;
    app.post(&operations_url(id), paint(&detail.revision.id, "paint"))
        .await;
    let tall = app.ok("create_asset", json!({ "projectId": project.id, "name": "Tower", "type": "prop", "width": 4, "height": 16 })).await["structuredContent"].clone();
    let sheet = app
        .ok(
            "inspect_assets",
            json!({ "assetIds": [id, tall["asset"]["id"]], "scale": 2, "background": "#204060" }),
        )
        .await;
    assert_match(
        &sheet["structuredContent"],
        &json!({
            "scale": 2, "imageWidth": 48, "imageHeight": 64, "background": "#204060",
            "assets": [
                { "label": 1, "assetId": id, "name": "Knight", "width": 8, "height": 8, "x": 8, "y": 24 },
                { "label": 2, "assetId": tall["asset"]["id"], "name": "Tower", "width": 4, "height": 16, "x": 32, "y": 8 },
            ],
        }),
    );
    let png = image_of(&sheet);
    assert_eq!(
        (png.width, png.height, at(&png, 0, 0), at(&png, 10, 26)),
        (48, 64, [32, 64, 96, 255], [15, 56, 15, 255])
    );
    let by_project = app
        .ok(
            "inspect_assets",
            json!({ "projectId": project.id, "type": "prop" }),
        )
        .await;
    assert_eq!(
        by_project["structuredContent"]["assets"]
            .as_array()
            .unwrap()
            .iter()
            .map(|asset| text(&asset["name"]))
            .collect::<Vec<_>>(),
        ["Tower"]
    );
    assert_match(
        &app.error(
            "inspect_assets",
            json!({ "assetIds": [id], "projectId": project.id }),
        )
        .await,
        &json!({ "code": "INVALID_INPUT" }),
    );
    assert_match(
        &app.error(
            "inspect_assets",
            json!({ "projectId": project.id, "q": "nothing-matches" }),
        )
        .await,
        &json!({ "code": "ASSET_REQUIRED" }),
    );

    let rest = app
        .get(&format!(
            "/api/projects/{}/contact-sheet?scale=2&background=%23204060",
            project.id
        ))
        .await;
    assert_eq!(
        (rest.status, rest.header("content-type")),
        (200, Some("image/png".to_string()))
    );
    let rest_png = read_png(&rest.body);
    assert_eq!((rest_png.width, rest_png.height), (48, 64));
    assert_eq!(
        app.get(&format!(
            "/api/projects/{}/contact-sheet?scale=99",
            project.id
        ))
        .await
        .status,
        400
    );
}

#[tokio::test]
async fn an_inspection_of_a_revision_that_is_no_longer_current_is_not_recorded() {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let run = app
        .ok(
            "start_run",
            json!({ "projectId": project.id, "assetId": id, "prompt": "Look" }),
        )
        .await["structuredContent"]["id"]
        .clone();
    app.post(&operations_url(id), paint(&detail.revision.id, "paint"))
        .await;
    let refused = app
        .error(
            "inspect_asset",
            json!({ "assetId": id, "runId": run, "revisionId": detail.revision.id }),
        )
        .await;
    assert_eq!(refused["code"], "REVISION_CONFLICT");
    let run = app.ok("get_run", json!({ "runId": run })).await;
    assert!(run["structuredContent"].get("inspectedFrameIds").is_none());
}
