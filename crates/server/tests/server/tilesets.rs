//! Tilesets: autotile templates, previews and the files for Tiled, Godot and Unity.
use super::*;

#[tokio::test]
async fn creates_a_tileset_completes_an_autotile_template_previews_it_and_exports_tiled_godot_and_unity_files()
 {
    let app = TestApp::open();
    let (project, _) = setup(&app).await;
    let created = app.post("/api/assets", json!({ "projectId": project.id, "name": "Wiese", "type": "tileset", "width": 16, "height": 12, "tileWidth": 2, "tileHeight": 2 })).await;
    assert_eq!(created.status, 200, "{}", created.text());
    let detail = created.json();
    let id = text(&detail["asset"]["id"]).to_string();
    assert_json_eq(
        &detail["revision"]["document"]["tileset"],
        &json!({ "tileWidth": 2, "tileHeight": 2, "terrainMode": "mixed", "terrains": [], "tiles": [] }),
    );
    assert_match(
        &app.post("/api/assets", json!({ "projectId": project.id, "name": "Falsch", "type": "tileset", "width": 5, "height": 4, "tileWidth": 2, "tileHeight": 2 })).await.json(),
        &json!({ "error": { "code": "INVALID_TILESET" } }),
    );
    let applied = app
        .call(
            "apply_operations",
            json!({ "assetId": id, "expectedRevision": detail["revision"]["id"], "requestId": "blob", "editScope": { "layerIds": ["body"], "allowLayerChanges": true }, "operations": [
                { "op": "rows", "layerId": "body", "x": 0, "y": 0, "rows": ["1122331122", "1122331122"] },
                { "op": "autotile", "layerId": "body", "template": "blob" },
                { "op": "tile_properties", "tiles": [{ "id": 4, "name": "Wiese", "collision": [{ "x": 0, "y": 0, "width": 2, "height": 2 }] }] },
            ] }),
        )
        .await;
    assert!(
        applied.get("isError").is_none(),
        "{}",
        applied["content"][0]["text"]
    );
    let run = app
        .ok(
            "start_run",
            json!({ "assetId": id, "projectId": project.id, "prompt": "Review tiles" }),
        )
        .await;
    let run_id = &run["structuredContent"]["id"];
    let terrain = app
        .call(
            "inspect_asset",
            json!({ "assetId": id, "preview": "terrain", "scale": 2, "runId": run_id }),
        )
        .await;
    assert_match(
        &terrain["content"][0],
        &json!({ "type": "image", "mimeType": "image/png" }),
    );
    assert_match(
        &terrain["structuredContent"],
        &json!({ "inspection":{"recorded":false}, "view": { "preview": "terrain", "terrain": 1, "columns": 14, "rows": 9, "missingCells": 0 }, "imageWidth": 56, "imageHeight": 36 }),
    );
    let tiles = app
        .call(
            "inspect_asset",
            json!({ "assetId": id, "preview": "tiles", "runId": run_id }),
        )
        .await;
    assert_match(
        &tiles["structuredContent"],
        &json!({ "inspection":{"recorded":true}, "view": { "preview": "tiles", "gutterColor": "#FF00FF" } }),
    );
    let wrap = app
        .call(
            "inspect_asset",
            json!({ "assetId": id, "preview": "wrap", "scales": [1] }),
        )
        .await;
    assert_match(
        &wrap["structuredContent"],
        &json!({ "imageWidth": 48, "imageHeight": 36 }),
    );
    assert_match(
        &error_of(
            &app.call(
                "inspect_asset",
                json!({ "assetId": id, "preview": "terrain", "terrain": 3 }),
            )
            .await,
        ),
        &json!({ "error": { "code": "UNKNOWN_TERRAIN" } }),
    );
    let tres = app
        .get(&format!("/api/assets/{id}/export?format=tres"))
        .await;
    assert_eq!(
        (
            tres.header("content-type"),
            tres.header("content-disposition")
        ),
        (
            Some("text/plain; charset=utf-8".to_string()),
            Some("attachment; filename=\"Wiese.tres\"".to_string())
        )
    );
    assert!(tres.text().contains("terrain_set_0/mode = 0"));
    assert_match(
        &app.get(&format!("/api/assets/{id}/export?format=unity"))
            .await
            .json(),
        &json!({ "texture": "Wiese.tileset.png", "tiles": [{ "sprite": "Wiese_4", "name": "Wiese" }] }),
    );
    let exported = app
        .call("export_asset", json!({ "assetId": id, "format": "godot" }))
        .await;
    let names = exported["structuredContent"]["files"]
        .as_array()
        .unwrap()
        .iter()
        .map(|file| file_name(text(&file["path"])))
        .collect::<Vec<_>>();
    assert!(
        names.len() == 2 && names[0].ends_with(".tileset.png") && names[1].ends_with(".tres"),
        "{names:?}"
    );
    let tiled = app
        .call(
            "export_asset",
            json!({ "assetId": id, "format": "tiled", "extrude": 1 }),
        )
        .await;
    let files = tiled["structuredContent"]["files"].as_array().unwrap();
    assert_eq!(
        files
            .iter()
            .map(|file| text(&file["path"]).rsplit('.').next().unwrap().to_string())
            .collect::<Vec<_>>(),
        ["png", "tsj", "tsx"]
    );
    assert!(text(&files[1]["downloadUrl"]).contains("extrude=1"));
    let plain: AssetDetail = app
        .post(
            "/api/assets",
            json!({ "projectId": project.id, "name": "Ohne", "type": "prop" }),
        )
        .await
        .parse();
    // An asset without a tile grid fails before the download is named.
    let refused = app
        .get(&format!("/api/assets/{}/export?format=tsj", plain.asset.id))
        .await;
    assert_eq!(refused.status, 400);
    assert_json_eq(
        &refused.json(),
        &json!({ "error": { "code": "NO_TILESET", "message": "This asset has no tile grid." } }),
    );
    assert_eq!(refused.header("content-disposition"), None);
}
