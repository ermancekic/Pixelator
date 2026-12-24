//! Projects, assets and revisions over the REST API.
use super::*;

#[tokio::test]
async fn deletes_assets_and_projects_through_rest_and_returns_safe_errors_for_removed_content() {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let edited = app
        .post(&operations_url(id), paint(&detail.revision.id, "paint"))
        .await;
    assert_eq!(edited.status, 200);
    let variant: AssetDetail = app
        .post(
            &format!("/api/assets/{id}/variant"),
            json!({ "name": "Retained variant" }),
        )
        .await
        .parse();
    let stale = app
        .delete(&format!("/api/assets/{id}?expectedName=Previous"))
        .await;
    assert_eq!(stale.status, 409);
    assert_eq!(stale.json()["error"]["code"], "ASSET_RENAMED");
    let deleted = app.delete(&format!("/api/assets/{id}")).await;
    assert_eq!(deleted.status, 200, "{}", deleted.text());
    assert_json_eq(
        &deleted.json(),
        &json!({ "id": id, "projectId": project.id }),
    );
    assert_eq!(
        app.get(&format!("/api/assets/{}", variant.asset.id))
            .await
            .parse::<AssetDetail>()
            .asset
            .source_asset_id,
        None
    );
    assert_eq!(
        count(
            &app.get(&format!("/api/assets?projectId={}", project.id))
                .await
                .json()
        ),
        1
    );
    for suffix in [
        String::new(),
        "/revisions".into(),
        "/revisions?summary=true".into(),
        format!("/revisions/{}", detail.revision.id),
        "/png".into(),
        "/thumbnail".into(),
        "/export".into(),
    ] {
        let missing = app.get(&format!("/api/assets/{id}{suffix}")).await;
        assert_eq!(missing.status, 404, "{suffix}");
        assert_match(
            &missing.json(),
            &json!({ "error": { "code": "NOT_FOUND" } }),
        );
    }
    let replay = app
        .post(&operations_url(id), paint(&detail.revision.id, "paint"))
        .await;
    assert_eq!(replay.status, 404);
    let removed_project = app.delete(&format!("/api/projects/{}", project.id)).await;
    assert_eq!(removed_project.status, 200, "{}", removed_project.text());
    assert_json_eq(&removed_project.json(), &json!({ "id": project.id }));
    assert_json_eq(&app.get("/api/projects").await.json(), &json!([]));
    assert_eq!(
        app.get(&format!("/api/assets/{}", variant.asset.id))
            .await
            .status,
        404
    );
    assert_eq!(
        app.delete(&format!("/api/projects/{}", project.id))
            .await
            .status,
        404
    );
    assert_eq!(app.delete(&format!("/api/assets/{id}")).await.status, 404);
}

#[tokio::test]
async fn serves_compact_revision_summaries_and_individual_history_while_preserving_the_full_history_endpoint()
 {
    let app = TestApp::open();
    let (_, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let painted = app
        .post(&operations_url(id), paint(&detail.revision.id, "paint"))
        .await
        .json();
    let original = json_of(&detail.revision);
    let response = app
        .get(&format!("/api/assets/{id}/revisions?summary=true"))
        .await;
    assert_eq!(response.status, 200, "{}", response.text());
    assert_json_eq(
        &response.json(),
        &json!([summary(&painted["revision"]), summary(&original)]),
    );
    assert_json_eq(
        &app.get(&format!(
            "/api/assets/{id}/revisions/{}",
            detail.revision.id
        ))
        .await
        .json(),
        &original,
    );
    assert_json_eq(
        &app.get(&format!("/api/assets/{id}/revisions")).await.json(),
        &json!([painted["revision"], original]),
    );
    assert_json_eq(
        &app.get(&format!("/api/assets/{id}/revisions?summary=false"))
            .await
            .json(),
        &json!([painted["revision"], original]),
    );
    assert_eq!(
        app.get(&format!("/api/assets/{id}/revisions?summary=invalid"))
            .await
            .status,
        400
    );
    let foreign: AssetDetail = app
        .post(
            "/api/assets",
            json!({ "projectId": detail.asset.project_id, "name": "Other", "type": "item" }),
        )
        .await
        .parse();
    assert_match(
        &app.get(&format!(
            "/api/assets/{}/revisions/{}",
            foreign.asset.id, detail.revision.id
        ))
        .await
        .json(),
        &json!({ "error": { "code": "WRONG_ASSET" } }),
    );
}

#[tokio::test]
async fn serves_bounded_thumbnails_for_large_assets_and_the_requested_historical_revision() {
    let app = TestApp::open();
    let (project, small) = setup(&app).await;
    let detail: AssetDetail = app.post("/api/assets", json!({ "projectId": project.id, "name": "Wide prop", "type": "prop", "width": 384, "height": 192 })).await.parse();
    let edited = app
        .post(
            &operations_url(&detail.asset.id),
            json!({
                "expectedRevision": detail.revision.id, "requestId": "thumbnail-paint", "editScope": { "layerIds": ["body"] },
                "operations": [{ "op": "rect", "layerId": "body", "x": 0, "y": 0, "width": 384, "height": 192, "color": 1, "filled": true }],
            }),
        )
        .await;
    assert_eq!(edited.status, 200, "{}", edited.text());
    let response = app
        .get(&format!("/api/assets/{}/thumbnail", detail.asset.id))
        .await;
    assert_eq!(response.status, 200);
    assert_eq!(
        response.header("content-type").as_deref(),
        Some("image/png")
    );
    let thumbnail = read_png(&response.body);
    assert_eq!((thumbnail.width, thumbnail.height), (96, 48));
    assert_eq!(thumbnail.data[..4], [15, 56, 15, 255]);
    let original = read_png(
        &app.get(&format!(
            "/api/assets/{}/thumbnail?revisionId={}",
            detail.asset.id, detail.revision.id
        ))
        .await
        .body,
    );
    assert!(original.data.iter().all(|&channel| channel == 0));
    let native = read_png(
        &app.get(&format!("/api/assets/{}/thumbnail", small.asset.id))
            .await
            .body,
    );
    assert_eq!((native.width, native.height), (8, 8));
    assert_match(
        &app.get(&format!(
            "/api/assets/{}/thumbnail?revisionId={}",
            small.asset.id, detail.revision.id
        ))
        .await
        .json(),
        &json!({ "error": { "code": "WRONG_ASSET" } }),
    );
}

#[tokio::test]
async fn shares_duplicate_layers_and_composite_global_fill_through_rest_mcp_and_project_import() {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    let outline = app
        .post(
            &operations_url(&detail.asset.id),
            json!({
                "expectedRevision": detail.revision.id, "requestId": "rest-outline",
                "editScope": { "layerIds": ["sword"] },
                "operations": [{ "op": "rect", "layerId": "sword", "x": 0, "y": 0, "width": 5, "height": 3, "color": 1, "filled": false }],
            }),
        )
        .await;
    assert_eq!(outline.status, 200, "{}", outline.text());
    let outlined: Applied = outline.parse();
    let operations = json!([
        { "op": "duplicate_layer", "layerId": "body", "id": "color-copy", "name": "Color copy" },
        { "op": "fill", "layerId": "color-copy", "x": 1, "y": 1, "color": 2, "reference": "composite", "contiguous": true },
        { "op": "fill", "layerId": "color-copy", "x": 1, "y": 1, "color": 3, "reference": "layer", "contiguous": false },
    ]);
    let server = app.listen().await;
    let message = json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "apply_operations", "arguments": {
        "assetId": detail.asset.id, "expectedRevision": outlined.revision.id, "requestId": "mcp-copy-fill",
        "editScope": { "layerIds": ["body", "sword"], "allowLayerChanges": true }, "operations": operations,
    } } });
    let response = http_request(
        server.port,
        "POST",
        "/mcp",
        &MCP_HEADERS,
        message.to_string().as_bytes(),
    )
    .await;
    assert_eq!(response.status, 200);
    let edited = response.json()["result"].clone();
    assert_ne!(edited["isError"], json!(true), "{}", edited["content"]);
    let current_json = app
        .get(&format!("/api/assets/{}", detail.asset.id))
        .await
        .json();
    let current: AssetDetail = serde_json::from_value(current_json.clone()).unwrap();
    let document = &current.revision.document;
    assert_eq!(
        document
            .layers
            .iter()
            .map(|layer| layer.id.as_str())
            .collect::<Vec<_>>(),
        ["body", "color-copy", "sword"]
    );
    assert_eq!(document.layers[0], detail.revision.document.layers[0]);
    assert_eq!(cel(document, 0, 0), cel(&detail.revision.document, 0, 0));
    assert_eq!(document.layers[2], outlined.revision.document.layers[1]);
    assert_eq!(cel(document, 2, 0), cel(&outlined.revision.document, 1, 0));
    assert_eq!(
        cel(document, 1, 0)
            .iter()
            .copied()
            .filter(|&color| color != 0)
            .collect::<Vec<_>>(),
        [3, 3, 3]
    );
    assert_json_eq(&json!(current.revision.operations), &operations);
    let bundle = app
        .get(&format!("/api/projects/{}/export", project.id))
        .await
        .json();
    let imported = app
        .post("/api/projects/import", json!({ "project": bundle }))
        .await;
    assert_eq!(imported.status, 200, "{}", imported.text());
    let assets = app
        .get(&format!(
            "/api/assets?projectId={}",
            imported.parse::<Project>().id
        ))
        .await
        .json();
    let copy: AssetDetail = app
        .get(&format!("/api/assets/{}", text(&assets[0]["id"])))
        .await
        .parse();
    assert_eq!(copy.revision.document, current.revision.document);
    assert_json_eq(&json!(copy.revision.operations), &operations);
    let invalid = app
        .post(
            &operations_url(&detail.asset.id),
            json!({
                "expectedRevision": current.revision.id, "requestId": "invalid-fill-option",
                "editScope": { "layerIds": ["body"] },
                "operations": [{ "op": "fill", "layerId": "body", "x": 0, "y": 0, "color": 1, "contiguous": "false" }],
            }),
        )
        .await;
    assert_eq!(invalid.status, 400);
    assert_json_eq(
        &app.get(&format!("/api/assets/{}", detail.asset.id))
            .await
            .json(),
        &current_json,
    );
    server.close().await;
}

#[tokio::test]
async fn creates_edits_and_round_trips_larger_rectangular_assets_and_project_defaults() {
    let app = TestApp::open();
    let (project, _) = setup(&app).await;
    let updated = app.patch(&format!("/api/projects/{}", project.id), json!({ "style": merged(json_of(&project.style), json!({ "width": 128, "height": 96 })) })).await;
    assert_eq!(updated.status, 200, "{}", updated.text());
    let created = app
        .post(
            "/api/assets",
            json!({ "projectId": project.id, "name": "Large prop", "type": "prop" }),
        )
        .await;
    assert_eq!(created.status, 200, "{}", created.text());
    let detail: AssetDetail = created.parse();
    assert_eq!(
        (
            detail.revision.document.width,
            detail.revision.document.height
        ),
        (128, 96)
    );
    let mut pixels = vec![0; 128 * 96];
    pixels[80 * 128 + 100] = 1;
    let edited = app
        .post(
            &operations_url(&detail.asset.id),
            json!({
                "expectedRevision": detail.revision.id, "requestId": "large-patch",
                "editScope": { "layerIds": ["body"], "allowLayerChanges": true },
                "operations": [
                    { "op": "patch", "layerId": "body", "x": 0, "y": 0, "width": 128, "height": 96, "pixels": pixels },
                    { "op": "move", "layerId": "body", "dx": -80, "dy": -80, "rect": { "x": 100, "y": 80, "width": 1, "height": 1 } },
                    { "op": "pivot", "x": 127.5, "y": 96 },
                ],
            }),
        )
        .await;
    assert_eq!(edited.status, 200, "{}", edited.text());
    let painted = edited.parse::<Applied>().revision.document;
    assert_eq!(cel(&painted, 0, 0)[20], 1);
    assert_eq!(cel(&painted, 0, 0)[80 * 128 + 100], 0);
    assert_json_eq(&json_of(&painted.pivot), &json!({ "x": 127.5, "y": 96 }));
    let png_response = app
        .get(&format!(
            "/api/assets/{}/export?format=png",
            detail.asset.id
        ))
        .await;
    assert_eq!(png_response.status, 200);
    let png = read_png(&png_response.body);
    assert_eq!((png.width, png.height), (128, 96));
    assert_eq!(png.data[20 * 4..20 * 4 + 4], [15, 56, 15, 255]);
    let png_import = app
        .post("/api/import", json!({ "projectId": project.id, "name": "Imported large prop", "type": "prop", "pngBase64": base64(&png_response.body) }))
        .await;
    assert_eq!(png_import.status, 200, "{}", png_import.text());
    assert_eq!(
        cel(&png_import.parse::<AssetDetail>().revision.document, 0, 0),
        cel(&painted, 0, 0)
    );
    let bundle = app
        .get(&format!(
            "/api/assets/{}/export?format=json",
            detail.asset.id
        ))
        .await
        .json();
    let imported = app
        .post("/api/projects/import", json!({ "project": bundle }))
        .await;
    assert_eq!(imported.status, 200, "{}", imported.text());
    let copies = app
        .get(&format!(
            "/api/assets?projectId={}",
            imported.parse::<Project>().id
        ))
        .await
        .json();
    assert_eq!(
        app.get(&format!("/api/assets/{}", text(&copies[0]["id"])))
            .await
            .parse::<AssetDetail>()
            .revision
            .document,
        painted
    );
}

#[tokio::test]
async fn creates_a_project_persists_an_atomic_revision_replays_retries_and_returns_exact_transparent_png_pixels()
 {
    let app = TestApp::open();
    let health = app.get("/api/health").await;
    assert_eq!(health.status, 200);
    assert_match(
        &health.json(),
        &json!({ "ok": true, "name": "Pixelator", "mode": "external-agent" }),
    );
    let (project, detail) = setup(&app).await;
    assert_json_eq(
        &json_of(&detail.asset.style),
        &merged(json_of(&project.style), json!({ "width": 8, "height": 8 })),
    );
    let id = &detail.asset.id;
    let payload = paint(&detail.revision.id, "paint");
    let response = app.post(&operations_url(id), payload.clone()).await;
    assert_eq!(response.status, 200, "{}", response.text());
    let painted_json = response.json();
    let painted: Applied = response.parse();
    assert_ne!(painted.revision.id, detail.revision.id);
    assert_eq!(painted.diff.changed_pixels, 2);
    assert_eq!(
        painted.revision.document.layers[1],
        detail.revision.document.layers[1]
    );
    assert_eq!(
        cel(&painted.revision.document, 1, 0),
        cel(&detail.revision.document, 1, 0)
    );

    let replay = app.post(&operations_url(id), payload.clone()).await;
    assert_eq!(replay.status, 200);
    assert_json_eq(&replay.json(), &painted_json);
    let stale = app
        .post(
            &operations_url(id),
            merged(payload, json!({ "requestId": "stale" })),
        )
        .await;
    assert_eq!(stale.status, 409);
    assert_match(
        &stale.json(),
        &json!({ "error": { "code": "REVISION_CONFLICT" } }),
    );
    let current = app.get(&format!("/api/assets/{id}")).await;
    assert_json_eq(&current.json()["revision"], &painted_json["revision"]);
    let history = app.get(&format!("/api/assets/{id}/revisions")).await;
    assert_eq!(count(&history.json()), 2);

    let png_response = app.get(&format!("/api/assets/{id}/png")).await;
    assert_eq!(png_response.status, 200);
    assert!(
        png_response
            .header("content-type")
            .unwrap_or_default()
            .contains("image/png")
    );
    assert_eq!(png_response.body[..8], [137, 80, 78, 71, 13, 10, 26, 10]);
    let png = read_png(&png_response.body);
    assert_eq!((png.width, png.height), (8, 8));
    assert_eq!(at(&png, 1, 1), [15, 56, 15, 255]);
    assert_eq!(png.data[..4], [0, 0, 0, 0]);
}

#[tokio::test]
async fn resizes_the_canvas_through_rest_and_keeps_the_asset_size_and_history_in_sync() {
    let app = TestApp::open();
    let (_, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let scope = json!({ "layerIds": ["body", "sword"], "allowLayerChanges": true });
    let resized = app
        .post(
            &operations_url(id),
            json!({ "expectedRevision": detail.revision.id, "requestId": "grow", "editScope": scope, "operations": [{ "op": "resize_canvas", "width": 12, "height": 10, "offsetX": 2, "offsetY": 2 }] }),
        )
        .await;
    assert_eq!(resized.status, 200, "{}", resized.text());
    let result: Applied = resized.parse();
    assert_eq!(
        (result.asset.style.width, result.asset.style.height),
        (12, 10)
    );
    assert_json_eq(
        &json_of(&result.revision.document.pivot),
        &json!({ "x": 6, "y": 10 }),
    );
    let listed: Vec<Asset> = app
        .get(&format!(
            "/api/assets?projectId={}",
            detail.asset.project_id
        ))
        .await
        .parse();
    assert_eq!((listed[0].style.width, listed[0].style.height), (12, 10));
    let restored: AssetDetail = app
        .post(&format!("/api/assets/{id}/restore"), json!({ "revisionId": detail.revision.id, "expectedRevision": result.revision.id, "requestId": "back" }))
        .await
        .parse();
    assert_eq!(
        (restored.asset.style.width, restored.asset.style.height),
        (8, 8)
    );
    let compact = app
        .call(
            "apply_operations",
            json!({ "assetId": id, "expectedRevision": restored.revision.id, "requestId": "crop", "editScope": scope, "operations": [{ "op": "resize_canvas", "width": 4, "height": 4, "offsetX": -2, "offsetY": -2 }] }),
        )
        .await;
    assert_match(
        &compact["structuredContent"],
        &json!({ "width": 4, "height": 4 }),
    );
}

#[tokio::test]
async fn renames_and_retags_assets_through_mcp_and_rest_without_adding_a_revision() {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let renamed = app
        .ok(
            "update_asset",
            json!({ "assetId": id, "name": "Knight hero", "tags": ["hero", "approved"] }),
        )
        .await;
    assert_match(
        &renamed["structuredContent"],
        &json!({ "asset": { "id": id, "name": "Knight hero", "tags": ["hero", "approved"], "headRevisionId": detail.revision.id } }),
    );
    let found = app
        .ok(
            "find_assets",
            json!({ "projectId": project.id, "q": "approved" }),
        )
        .await["structuredContent"]
        .clone();
    assert_eq!(ids(&found["assets"]), [json!(id)]);
    let patched = app
        .patch(&format!("/api/assets/{id}"), json!({ "tags": [] }))
        .await;
    assert_eq!(patched.status, 200, "{}", patched.text());
    assert_match(
        &patched.json(),
        &json!({ "name": "Knight hero", "tags": [] }),
    );
    assert_eq!(
        count(&app.get(&format!("/api/assets/{id}/revisions")).await.json()),
        1
    );
    assert_eq!(
        app.error("update_asset", json!({ "assetId": id })).await["code"],
        "NOTHING_TO_UPDATE"
    );
    assert_eq!(
        app.patch(&format!("/api/assets/{id}"), json!({ "name": " " }))
            .await
            .status,
        400
    );
    assert_eq!(
        app.patch("/api/assets/asset_missing", json!({ "name": "Ghost" }))
            .await
            .status,
        404
    );
}

#[tokio::test]
async fn lists_every_project_with_asset_count_latest_change_and_the_most_recently_changed_assets() {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    let empty: Project = app
        .post("/api/projects", json!({ "name": "Leer" }))
        .await
        .parse();
    for name in ["Schwert", "Schild", "Trank", "Schlüssel"] {
        assert_eq!(app.post("/api/assets", json!({ "projectId": project.id, "name": name, "type": "item", "width": 4, "height": 4 })).await.status, 200);
    }
    tokio::time::sleep(Duration::from_millis(5)).await;
    let painted: Applied = app
        .post(
            &operations_url(&detail.asset.id),
            paint(&detail.revision.id, "paint"),
        )
        .await
        .parse();
    let overview = app.get("/api/projects/overview").await;
    assert_eq!(
        overview.header("cache-control").as_deref(),
        Some("no-store")
    );
    let listed = overview.json();
    let (first, second) = (&listed[0], &listed[1]);
    assert_match(
        first,
        &json!({ "id": project.id, "name": "Game assets", "assetCount": 5, "updatedAt": painted.asset.updated_at, "style": { "preset": "game-boy" } }),
    );
    assert_eq!(count(&first["previews"]), 4);
    assert_json_eq(
        &first["previews"][0],
        &json!({ "id": detail.asset.id, "name": "Knight", "headRevisionId": painted.revision.id }),
    );
    assert_match(
        second,
        &json!({ "id": empty.id, "assetCount": 0, "updatedAt": empty.created_at, "previews": [] }),
    );
}
