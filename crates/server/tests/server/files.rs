//! Files that go in and out: project files, PNG imports, exports and their downloads.
use super::*;

#[tokio::test]
async fn restores_an_exported_project_larger_than_16_mib_while_keeping_the_ordinary_request_limit()
{
    let app = TestApp::open();
    let (project, mut detail) = {
        let store = app.state.store();
        let project = store
            .create_project(read(json!({ "name": "Layered project history" })))
            .unwrap();
        let layers = (0..16)
            .map(|index| json!({ "id": format!("part_{index}"), "name": format!("Part {index}") }))
            .collect::<Vec<_>>();
        let detail = store
            .create_asset(read(json!({ "projectId": project.id, "name": "Layered character", "type": "character", "width": 64, "height": 64, "layers": layers })))
            .unwrap();
        (project, detail)
    };
    for index in 0..132 {
        let result = app
            .state
            .store()
            .apply(
                &detail.asset.id,
                read(json!({
                    "expectedRevision": detail.revision.id, "requestId": format!("history_{index}"),
                    "editScope": { "layerIds": ["part_0"] },
                    "operations": [{ "op": "pixels", "layerId": "part_0", "points": [[0, 0, index % 2 + 1]] }],
                })),
            )
            .unwrap();
        detail = AssetDetail {
            asset: result.asset,
            revision: result.revision,
        };
    }
    let exported = app
        .get(&format!("/api/projects/{}/export", project.id))
        .await;
    assert_eq!(exported.status, 200);
    let payload = format!("{{\"project\":{}}}", exported.text());
    assert!(payload.len() > 16 * 1024 * 1024, "{} bytes", payload.len());
    assert!(payload.len() < 18 * 1024 * 1024, "{} bytes", payload.len());
    let imported = app
        .inject(
            "POST",
            "/api/projects/import",
            &[("content-type", "application/json")],
            payload.clone(),
        )
        .await;
    assert_eq!(imported.status, 200, "{}", imported.text());
    let copy_project: Project = imported.parse();
    {
        let store = app.state.store();
        let copy = store
            .list_assets(&copy_project.id, None, None)
            .unwrap()
            .remove(0);
        assert_eq!(
            store.get_asset(&copy.id).unwrap().revision.document,
            detail.revision.document
        );
        assert_eq!(store.list_revisions(&copy.id).unwrap().len(), 133);
    }
    let ordinary = app
        .inject(
            "POST",
            "/api/projects",
            &[("content-type", "application/json")],
            payload,
        )
        .await;
    assert_eq!(ordinary.status, 413);
    assert_eq!(app.state.store().list_projects().unwrap().len(), 2);
}

#[tokio::test]
async fn keeps_single_asset_exports_separate_from_other_assets_in_the_project() {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    app.post(
        "/api/assets",
        json!({ "projectId": project.id, "name": "Other asset", "type": "item" }),
    )
    .await;
    let exported = app
        .get(&format!(
            "/api/assets/{}/export?format=json",
            detail.asset.id
        ))
        .await;
    assert_eq!(exported.status, 200);
    let bundle = exported.json();
    assert_eq!(ids(&bundle["assets"]), [json!(detail.asset.id)]);
    assert!(
        bundle["revisions"]
            .as_array()
            .unwrap()
            .iter()
            .all(|revision| revision["assetId"] == json!(detail.asset.id))
    );
    let whole_project = app
        .get(&format!("/api/projects/{}/export", project.id))
        .await;
    assert_eq!(count(&whole_project.json()["assets"]), 2);
}

#[tokio::test]
async fn round_trips_project_history_and_editable_semantic_layers_through_export_import() {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    let edited = app
        .post(
            &operations_url(&detail.asset.id),
            paint(&detail.revision.id, "paint"),
        )
        .await;
    assert_eq!(edited.status, 200);
    let painted: Applied = edited.parse();
    let exported = app
        .get(&format!("/api/projects/{}/export", project.id))
        .await;
    assert_eq!(exported.status, 200);
    assert!(
        exported
            .header("content-disposition")
            .unwrap_or_default()
            .contains("attachment;")
    );
    assert_match(
        &exported.json(),
        &json!({ "kind": "pixelator-project", "schemaVersion": 2 }),
    );
    let imported = app
        .post(
            "/api/projects/import",
            json!({ "project": exported.json() }),
        )
        .await;
    assert_eq!(imported.status, 200, "{}", imported.text());
    let copy: Project = imported.parse();
    assert_ne!(copy.id, project.id);
    assert_eq!(copy.style, project.style);
    let assets: Vec<Asset> = app
        .get(&format!("/api/assets?projectId={}", copy.id))
        .await
        .parse();
    assert_eq!(assets.len(), 1);
    assert_ne!(assets[0].id, detail.asset.id);
    let loaded: AssetDetail = app
        .get(&format!("/api/assets/{}", assets[0].id))
        .await
        .parse();
    assert_eq!(loaded.revision.document, painted.revision.document);
    assert_eq!(
        count(
            &app.get(&format!("/api/assets/{}/revisions", assets[0].id))
                .await
                .json()
        ),
        2
    );
}

#[tokio::test]
async fn serves_each_export_file_under_its_download_name_and_type() {
    let app = TestApp::open();
    let (project, _) = setup(&app).await;
    let created: AssetDetail = app
        .post("/api/assets", json!({ "projectId": project.id, "name": "Coin", "type": "item", "width": 2, "height": 1, "frames": [{ "id": "a" }, { "id": "b" }] }))
        .await
        .parse();
    let id = &created.asset.id;
    app.post(
        &operations_url(id),
        json!({ "expectedRevision": created.revision.id, "requestId": "coin", "editScope": { "layerIds": ["body"] }, "operations": [{ "op": "rows", "layerId": "body", "frameId": "a", "x": 0, "y": 0, "rows": ["1."] }] }),
    )
    .await;
    let served = |query: &'static str| {
        let app = &app;
        async move {
            let response = app.get(&format!("/api/assets/{id}/export?{query}")).await;
            (
                response.status,
                response.header("content-type"),
                response.header("content-disposition"),
            )
        }
    };
    let expected = |mime: &str, name: &str| {
        (
            200,
            Some(mime.to_string()),
            Some(format!("attachment; filename=\"{name}\"")),
        )
    };
    assert_eq!(
        served("format=png&scale=4").await,
        expected("image/png", "Coin.png")
    );
    assert_eq!(
        served("format=sheet-json&scale=3").await,
        expected("application/json; charset=utf-8", "Coin.sheet.json")
    );
    assert_eq!(
        served("format=gpl").await,
        expected("text/plain; charset=utf-8", "Coin.gpl")
    );
    assert_match(
        &app.get(&format!(
            "/api/assets/{id}/export?format=sheet-json&scale=3"
        ))
        .await
        .json(),
        &json!({ "meta": { "image": "Coin.sheet.png", "scale": "3" } }),
    );
    assert!(
        app.get(&format!("/api/assets/{id}/export?format=gpl"))
            .await
            .text()
            .starts_with("GIMP Palette\nName: Coin\n")
    );
    assert_eq!(
        app.get(&format!("/api/assets/{id}/export?format=png&scale=17"))
            .await
            .status,
        400
    );
    let mcp_png = app
        .call(
            "export_asset",
            json!({ "assetId": id, "format": "png", "scale": 2 }),
        )
        .await;
    assert!(text(&mcp_png["data"]["downloadUrl"]).contains("scale=2"));
}

#[tokio::test]
async fn exports_gifs_and_re_imports_an_exported_sprite_sheet_as_frames() {
    let app = TestApp::open();
    let (project, _) = setup(&app).await;
    let created: AssetDetail = app
        .post(
            "/api/assets",
            json!({ "projectId": project.id, "name": "Coin", "type": "item", "width": 2, "height": 2, "frames": [{ "id": "a", "durationMs": 90 }, { "id": "b" }], "animationTags": [{ "name": "spin", "from": 0, "to": 1, "loop": false }] }),
        )
        .await
        .parse();
    let id = &created.asset.id;
    let drawn: Applied = app
        .post(
            &operations_url(id),
            json!({ "expectedRevision": created.revision.id, "requestId": "coin", "editScope": { "layerIds": ["body"] }, "operations": [
                { "op": "rows", "layerId": "body", "frameId": "a", "x": 0, "y": 0, "rows": ["11", ".1"] }, { "op": "rows", "layerId": "body", "frameId": "b", "x": 0, "y": 0, "rows": ["2.", "22"] },
            ] }),
        )
        .await
        .parse();
    let gif = app
        .get(&format!(
            "/api/assets/{id}/export?format=gif&tag=spin&scale=3"
        ))
        .await;
    assert_eq!(gif.status, 200);
    assert_eq!(gif.header("content-type").as_deref(), Some("image/gif"));
    assert_eq!(&gif.body[..6], b"GIF89a");
    let mcp_gif = app
        .call("export_asset", json!({ "assetId": id, "format": "gif" }))
        .await;
    assert!(text(&mcp_gif["data"]["path"]).ends_with(".gif"));
    let sheet = base64(
        &app.get(&format!("/api/assets/{id}/export?format=sheet"))
            .await
            .body,
    );
    let imported = app
        .post("/api/import", json!({ "projectId": project.id, "name": "Coin again", "type": "character", "pngBase64": sheet, "frameWidth": 2, "frameHeight": 2, "durationMs": 120 }))
        .await;
    assert_eq!(imported.status, 200, "{}", imported.text());
    let copy = imported.parse::<AssetDetail>().revision.document;
    assert_match(
        &json_of(&copy),
        &json!({ "width": 2, "height": 2, "pivot": { "x": 1, "y": 2 } }),
    );
    assert_eq!(
        copy.frames
            .iter()
            .map(|frame| (frame.id.as_str(), frame.duration_ms))
            .collect::<Vec<_>>(),
        [("frame-1", 120), ("frame-2", 120)]
    );
    let colors = |doc: &PixelDocument| {
        doc.frames
            .iter()
            .map(|frame| {
                frame.cels[doc.layers[0].id.as_str()]
                    .iter()
                    .map(|&index| doc.palette[index as usize].clone())
                    .collect::<Vec<_>>()
            })
            .collect::<Vec<_>>()
    };
    assert_eq!(colors(&copy), colors(&drawn.revision.document));
    let half = app.post("/api/import", json!({ "projectId": project.id, "name": "Bad", "type": "item", "pngBase64": sheet, "frameWidth": 2 })).await;
    assert_eq!(half.status, 400);
    let uneven = app.post("/api/import", json!({ "projectId": project.id, "name": "Bad", "type": "item", "pngBase64": sheet, "frameWidth": 3, "frameHeight": 2 })).await;
    assert_match(
        &uneven.json(),
        &json!({ "error": { "code": "SHEET_SIZE" } }),
    );
}

#[tokio::test]
async fn imports_pngs_from_a_local_path_or_base64_cuts_sheets_and_rejects_unclear_sources() {
    let app = TestApp::open();
    let (project, _) = setup(&app).await;
    let dir = TempDir::new("pixelator-import-");
    let mut strip = vec![0u8; 4 * 2 * 4];
    strip[..4].copy_from_slice(&[15, 56, 15, 255]);
    strip[(4 + 3) * 4..(4 + 3) * 4 + 4].copy_from_slice(&[155, 188, 15, 255]);
    let png = write_png(4, 2, &strip);
    let file = dir.join("strip.png");
    std::fs::write(&file, &png).unwrap();
    let file = file.to_string_lossy().into_owned();
    let imported = app
        .ok("import_png", json!({ "projectId": project.id, "name": "Strip", "type": "character", "tags": ["imported"], "path": file, "frameWidth": 2, "frameHeight": 2, "durationMs": 80 }))
        .await["data"]
        .clone();
    assert_match(
        &imported["asset"],
        &json!({ "name": "Strip", "type": "character", "tags": ["imported"] }),
    );
    assert_match(
        &imported["revision"],
        &json!({ "actor": "import", "document": { "width": 2, "height": 2, "pivot": { "x": 1, "y": 2 }, "frames": [{ "id": "frame-1", "durationMs": 80 }, { "id": "frame-2", "durationMs": 80 }] } }),
    );
    assert_match(
        &app.ok(
            "read_pixels",
            json!({ "assetId": imported["asset"]["id"], "frameId": "frame-2" }),
        )
        .await["data"],
        &json!({ "rows": ["..", ".2"] }),
    );
    let inline = app.ok("import_png", json!({ "projectId": project.id, "name": "Inline", "type": "item", "pngBase64": base64(&png) })).await["data"].clone();
    assert_match(
        &inline["revision"]["document"],
        &json!({ "width": 4, "height": 2, "pivot": { "x": 2, "y": 1 } }),
    );
    let base = json!({ "projectId": project.id, "name": "Bad", "type": "item" });
    // Base64 as it gets pasted: a data URL with wrapped lines and without padding.
    let encoded = base64(&png);
    let lines = encoded.trim_end_matches('=').as_bytes().chunks(20);
    let lines: Vec<_> = lines.map(String::from_utf8_lossy).collect();
    let data_url = format!("data:image/png;base64,{}", lines.join("\r\n"));
    let pasted = app
        .ok(
            "import_png",
            merged(base.clone(), json!({ "pngBase64": data_url })),
        )
        .await["data"]
        .clone();
    assert_match(
        &pasted["revision"]["document"],
        &json!({ "width": 4, "height": 2 }),
    );
    for text in ["not base64!", "bm90IGEgcG5n"] {
        assert_eq!(
            app.error(
                "import_png",
                merged(base.clone(), json!({ "pngBase64": text }))
            )
            .await["code"],
            "PNG_REQUIRED"
        );
    }
    assert_eq!(
        app.error("import_png", base.clone()).await["code"],
        "INVALID_INPUT"
    );
    assert_eq!(
        app.error(
            "import_png",
            merged(base.clone(), json!({ "path": file, "pngBase64": "abc" }))
        )
        .await["code"],
        "INVALID_INPUT"
    );
    assert_eq!(
        app.error(
            "import_png",
            merged(base.clone(), json!({ "path": "strip.png" }))
        )
        .await["code"],
        "INVALID_PATH"
    );
    assert_eq!(
        app.error(
            "import_png",
            merged(
                base.clone(),
                json!({ "path": dir.join("strip.txt").to_string_lossy() })
            )
        )
        .await["code"],
        "INVALID_PATH"
    );
    assert_eq!(
        app.error(
            "import_png",
            merged(
                base.clone(),
                json!({ "path": dir.join("missing.png").to_string_lossy() })
            )
        )
        .await["code"],
        "NOT_FOUND"
    );
    assert_eq!(
        app.error(
            "import_png",
            merged(base, json!({ "path": file, "frameWidth": 2 }))
        )
        .await["code"],
        "SHEET_SIZE"
    );
}

#[tokio::test]
async fn failed_sheet_replacement_preserves_both_files_and_old_links_use_the_same_revision() {
    use std::fs;
    let app = TestApp::open();
    let (_, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let dir = TempDir::new("pixelator-export-");
    let input = json!({"assetId": id, "format":"sheet","outputDir":dir.path(),"fileName":"hero"});
    let first = app.ok("export_asset", input.clone()).await;
    let files = &first["data"]["files"];
    let image = dir.join("hero.sheet.png");
    let manifest = dir.join("hero.sheet.json");
    let old_image = fs::read(&image).unwrap();
    let old_json = fs::read(&manifest).unwrap();
    let urls = [0, 1].map(|i| path_of(text(&files[i]["downloadUrl"])));
    let first_json = app.get(&urls[1]).await.json();
    let resize = app
        .post(
            &format!("/api/assets/{id}/operations"),
            json!({
                "expectedRevision": detail.revision.id, "requestId": "resize",
                "editScope": { "layerIds": ["body","sword"], "allowLayerChanges": true },
                "operations": [{ "op": "resize_canvas", "width": 12, "height": 10 }]
            }),
        )
        .await;
    assert_eq!(resize.status, 200, "{}", resize.text());
    let original = fs::metadata(&manifest).unwrap().permissions();
    let mut locked = original.clone();
    locked.set_readonly(true);
    fs::set_permissions(&manifest, locked).unwrap();
    let failed = app.call("export_asset", input.clone()).await;
    fs::set_permissions(&manifest, original).unwrap();
    assert_eq!(failed["isError"], true);
    assert_eq!(fs::read(&image).unwrap(), old_image);
    assert_eq!(fs::read(&manifest).unwrap(), old_json);
    assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 2);
    app.ok("export_asset", input).await;
    assert_ne!(fs::read(&image).unwrap(), old_image);
    assert_ne!(fs::read(&manifest).unwrap(), old_json);
    assert_eq!(app.get(&urls[0]).await.body, old_image);
    assert_eq!(app.get(&urls[1]).await.json(), first_json);
    app.patch(&format!("/api/assets/{id}"), json!({"name":"Renamed"}))
        .await;
    assert_eq!(app.get(&urls[1]).await.status, 409);
}

#[tokio::test]
async fn exports_stable_file_names_into_a_chosen_folder_ships_the_unity_texture_and_honors_pixels_per_unit()
 {
    let app = TestApp::open();
    let (_, detail) = setup(&app).await;
    let id = &detail.asset.id;
    let dir = TempDir::new("pixelator-export-");
    let target = dir.path().join("game").join("sprites");
    let folder = target.to_string_lossy().into_owned();
    let first = app
        .ok(
            "export_asset",
            json!({ "assetId": id, "format": "png", "outputDir": folder }),
        )
        .await["data"]
        .clone();
    assert_eq!(
        text(&first["path"]),
        target.join("Knight.png").to_string_lossy()
    );
    app.post(&operations_url(id), paint(&detail.revision.id, "paint"))
        .await;
    let again = app
        .ok(
            "export_asset",
            json!({ "assetId": id, "format": "png", "outputDir": folder }),
        )
        .await["data"]
        .clone();
    assert_eq!(again["path"], first["path"]);
    assert_eq!(
        at(
            &read_png(&std::fs::read(text(&again["path"])).unwrap()),
            1,
            1
        ),
        [15, 56, 15, 255]
    );
    let unity = app
        .ok("export_asset", json!({ "assetId": id, "format": "unity", "outputDir": folder, "fileName": "knight_v2", "pixelsPerUnit": 16, "scale": 4 }))
        .await["data"]
        .clone();
    let files = unity["files"].as_array().unwrap();
    assert_eq!(
        files
            .iter()
            .map(|file| file_name(text(&file["path"])))
            .collect::<Vec<_>>(),
        ["knight_v2.png", "knight_v2.unity.json"]
    );
    assert_eq!(
        read_png(&std::fs::read(text(&files[0]["path"])).unwrap()).width,
        8
    );
    assert!(
        !text(&files[0]["downloadUrl"]).contains("scale="),
        "{}",
        files[0]["downloadUrl"]
    );
    let manifest: Value =
        serde_json::from_str(&std::fs::read_to_string(text(&files[1]["path"])).unwrap()).unwrap();
    assert_match(&manifest, &json!({ "pixelsPerUnit": 16 }));
    assert_match(
        &app.get(&path_of(text(&files[1]["downloadUrl"])))
            .await
            .json(),
        &json!({ "pixelsPerUnit": 16 }),
    );
    assert_eq!(
        app.error(
            "export_asset",
            json!({ "assetId": id, "outputDir": "relative/folder" })
        )
        .await["code"],
        "INVALID_PATH"
    );
    assert!(
        invalid_input(
            &app,
            "export_asset",
            json!({ "assetId": id, "outputDir": folder, "fileName": "../escape" })
        )
        .await
        .contains("fileName")
    );
}

#[tokio::test]
async fn exports_an_aseprite_file_and_imports_it_from_its_path_or_an_upload() {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    let id = &detail.asset.id;
    app.post(&operations_url(id), paint(&detail.revision.id, "paint"))
        .await;
    let dir = TempDir::new("pixelator-aseprite-");
    let exported = app
        .ok(
            "export_asset",
            json!({ "assetId": id, "format": "aseprite", "scale": 4, "outputDir": dir.path(), "fileName": "knight" }),
        )
        .await["data"]
        .clone();
    let path = text(&exported["path"]).to_string();
    assert_eq!(file_name(&path), "knight.aseprite");
    let served = app
        .get(&format!("/api/assets/{id}/export?format=aseprite"))
        .await;
    assert_eq!(
        (served.status, served.header("content-disposition")),
        (200, Some("attachment; filename=\"Knight.aseprite\"".into()))
    );
    let bytes = std::fs::read(&path).unwrap();
    assert_eq!(served.body, bytes);

    let request = |extra: Value| {
        merged(
            json!({ "projectId": project.id, "name": "Back", "type": "character" }),
            extra,
        )
    };
    let imported = app.ok("import_png", request(json!({ "path": path }))).await["data"].clone();
    assert_match(
        &imported["revision"],
        &json!({ "label": "Aseprite file imported", "actor": "import", "document": { "layers": [{ "id": "body", "name": "Body", "opaquePixels": 2 }, { "id": "sword", "name": "Sword" }] } }),
    );
    assert!(imported.get("notes").is_none());
    let uploaded = app
        .post(
            "/api/import",
            request(json!({ "asepriteBase64": base64(&bytes) })),
        )
        .await;
    assert_eq!(uploaded.status, 200, "{}", uploaded.text());
    let document = &uploaded.json()["revision"]["document"];
    let original =
        app.get(&format!("/api/assets/{id}")).await.json()["revision"]["document"].clone();
    assert_json_eq(
        &document["frames"][0]["cels"],
        &original["frames"][0]["cels"],
    );

    let refused = [
        (
            json!({ "path": path, "frameWidth": 2, "frameHeight": 2 }),
            "INVALID_INPUT",
        ),
        (
            json!({ "path": dir.join("missing.ase").to_string_lossy() }),
            "NOT_FOUND",
        ),
        (json!({ "path": "knight.aseprite" }), "INVALID_PATH"),
    ];
    for (extra, code) in refused {
        assert_eq!(app.error("import_png", request(extra)).await["code"], code);
    }
    let png = dir.join("picture.aseprite");
    std::fs::write(&png, write_png(1, 1, &[0; 4])).unwrap();
    assert_eq!(
        app.error(
            "import_png",
            request(json!({ "path": png.to_string_lossy() }))
        )
        .await["code"],
        "ASEPRITE_REQUIRED"
    );
    let empty = app.post("/api/import", request(json!({}))).await;
    assert_eq!(empty.status, 400);
}
