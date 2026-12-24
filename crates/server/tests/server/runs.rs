//! Artist runs over MCP: the guide, reviews and what is listed.
use super::*;

#[tokio::test]
async fn delivers_the_same_current_artist_guide_through_workflow_resource_and_new_or_resumed_artist_runs()
 {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    let workflow = app.call("get_workflow", json!({})).await;
    assert_ne!(workflow["isError"], json!(true));
    let guide = workflow["structuredContent"]["artistGuide"].clone();
    assert_match(
        &guide,
        &json!({ "version": ANY_STRING, "uri": "pixelator://artist-guide", "text": ANY_STRING }),
    );
    assert!(text(&guide["text"]).encode_utf16().count() > 100);
    let resources = app.rpc("resources/list", json!({}), 1).await;
    assert!(
        resources["resources"]
            .as_array()
            .unwrap()
            .iter()
            .any(|resource| resource["uri"] == guide["uri"])
    );
    let resource = app
        .rpc("resources/read", json!({ "uri": guide["uri"] }), 1)
        .await;
    assert_json_eq(
        &resource["contents"],
        &json!([{ "uri": guide["uri"], "text": guide["text"] }]),
    );
    let run = app.call("start_run", json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Improve the silhouette" })).await;
    assert_ne!(run["isError"], json!(true));
    assert_match(
        &run["structuredContent"],
        &json!({ "status": "active", "artistGuide": guide }),
    );
    let stored_run = app
        .call(
            "get_run",
            json!({ "runId": run["structuredContent"]["id"] }),
        )
        .await;
    assert!(stored_run["structuredContent"].get("artistGuide").is_none());
    let bundle = app
        .get(&format!("/api/projects/{}/export", project.id))
        .await
        .json();
    let imported = app
        .post("/api/projects/import", json!({ "project": bundle }))
        .await;
    assert_eq!(imported.status, 200);
    let imported_id = imported.json()["id"].clone();
    let runs = app.get("/api/runs").await.json();
    let interrupted = runs
        .as_array()
        .unwrap()
        .iter()
        .find(|run| run["projectId"] == imported_id)
        .expect("the imported run")
        .clone();
    assert_eq!(interrupted["status"], "interrupted");
    let resumed = app
        .call("resume_run", json!({ "runId": interrupted["id"] }))
        .await;
    assert_ne!(resumed["isError"], json!(true));
    assert_match(
        &resumed["structuredContent"],
        &json!({ "id": interrupted["id"], "status": "active", "artistGuide": guide }),
    );
}

#[tokio::test]
async fn creates_inspects_as_one_sheet_reviews_finishes_and_exports_an_animation_through_mcp() {
    let app = TestApp::open();
    let (project, _) = setup(&app).await;
    let run = app
        .ok(
            "start_run",
            json!({ "projectId": project.id, "prompt": "Two-frame bounce" }),
        )
        .await["structuredContent"]
        .clone();
    let created = app
        .ok(
            "create_asset",
            json!({
                "projectId": project.id, "runId": run["id"], "name": "Slime", "type": "character", "width": 4, "height": 3,
                "frames": [{ "id": "up", "durationMs": 150 }, { "id": "down" }], "animationTags": [{ "name": "bounce", "from": 0, "to": 1, "direction": "pingpong" }],
            }),
        )
        .await["structuredContent"]
        .clone();
    assert_match(
        &created["revision"]["document"],
        &json!({ "frames": [{ "id": "up", "durationMs": 150 }, { "id": "down", "durationMs": 100 }], "tags": [{ "name": "bounce", "from": 0, "to": 1, "direction": "pingpong", "loop": true }] }),
    );
    assert!(!created["revision"]["document"].to_string().contains("cels"));
    let asset_id = text(&created["asset"]["id"]).to_string();
    let drawn = app
        .ok(
            "apply_operations",
            json!({
                "assetId": asset_id, "expectedRevision": created["revision"]["id"], "requestId": "slime-up", "runId": run["id"],
                "editScope": { "layerIds": ["body"], "frameIds": ["up"] }, "operations": [{ "op": "rows", "layerId": "body", "x": 0, "y": 0, "rows": [".11.", "1221", "1111"] }],
            }),
        )
        .await["structuredContent"]
        .clone();
    assert_match(
        &drawn,
        &json!({ "diff": { "changedFrames": ["up"] }, "validation": { "issues": [{ "code": "EMPTY_FRAME" }] }, "frames": [{ "id": "up" }, { "id": "down" }] }),
    );
    let squashed = app
        .ok(
            "apply_operations",
            json!({
                "assetId": asset_id, "expectedRevision": drawn["revisionId"], "requestId": "slime-down", "runId": run["id"],
                "editScope": { "layerIds": ["body"], "frameIds": ["down"] }, "operations": [
                    { "op": "stamp", "layerId": "body", "sourceFrameId": "up", "rect": { "x": 0, "y": 1, "width": 4, "height": 2 } },
                    { "op": "rows", "layerId": "body", "x": 0, "y": 0, "rows": ["...."] },
                ],
            }),
        )
        .await["structuredContent"]
        .clone();
    let frame_read = app
        .ok(
            "read_pixels",
            json!({ "assetId": asset_id, "frameId": "down" }),
        )
        .await["structuredContent"]
        .clone();
    assert_match(
        &frame_read,
        &json!({ "frameId": "down", "rows": ["....", "1221", "1111"] }),
    );

    let partial = app
        .ok(
            "inspect_asset",
            json!({ "assetId": asset_id, "runId": run["id"], "frameId": "down", "scales": [1] }),
        )
        .await;
    assert_match(
        &partial["structuredContent"],
        &json!({ "imageWidth": 4, "imageHeight": 3, "view": { "layout": "frame", "frameIds": ["down"] } }),
    );
    app.ok("record_review", json!({ "runId": run["id"], "revisionId": squashed["revisionId"], "observations": "Only the squashed frame was checked.", "issues": [] })).await;
    let blocked = app
        .call(
            "finish_run",
            json!({ "runId": run["id"], "status": "completed" }),
        )
        .await;
    assert_match(
        &error_of(&blocked),
        &json!({ "error": { "code": "REVIEW_REQUIRED" } }),
    );

    let sheet = app.ok("inspect_asset", json!({ "assetId": asset_id, "runId": run["id"], "scales": [1, 4], "onion": { "before": 1 } })).await;
    let images = images_of(&sheet);
    assert_eq!(
        images
            .iter()
            .map(|png| (png.width, png.height))
            .collect::<Vec<_>>(),
        [(9, 3), (36, 12)]
    );
    assert_match(
        &sheet["structuredContent"],
        &json!({ "view": {
            "layout": "sheet", "frameIds": ["up", "down"], "columns": 2, "rows": 1, "gutter": 1, "gutterColor": "#FF00FF",
            "cells": [{ "frameId": "up", "x": 0, "durationMs": 150 }, { "frameId": "down", "x": 5, "durationMs": 100 }], "onion": { "before": 1, "after": 0 },
        } }),
    );
    assert_eq!(images[0].data[4 * 4..4 * 4 + 4], [255, 0, 255, 255]);
    assert_eq!(images[0].data[6 * 4..6 * 4 + 4], [48, 96, 255, 255]);
    app.ok(
        "record_review",
        json!({ "runId": run["id"], "revisionId": squashed["revisionId"], "observations": "Both frames read as the same slime; the squash keeps the base on the pivot line.", "issues": [] }),
    )
    .await;
    assert_match(
        &app.ok(
            "finish_run",
            json!({ "runId": run["id"], "status": "completed" }),
        )
        .await["structuredContent"],
        &json!({ "status": "completed", "inspectedFrameIds": ["up", "down"] }),
    );

    let filtered = app
        .ok(
            "get_asset",
            json!({ "assetId": asset_id, "includePixels": true, "frameIds": ["down"] }),
        )
        .await["structuredContent"]
        .clone();
    assert_eq!(
        ids(&filtered["revision"]["document"]["frames"]),
        [json!("down")]
    );
    assert_json_eq(
        &filtered["revision"]["document"]["frames"][0]["cels"]["body"],
        &json!([0, 0, 0, 0, 1, 2, 2, 1, 1, 1, 1, 1]),
    );
    assert_eq!(filtered["revision"]["document"]["tags"], json!([]));
    let unknown = app
        .call(
            "get_asset",
            json!({ "assetId": asset_id, "frameIds": ["side"] }),
        )
        .await;
    assert_match(
        &error_of(&unknown),
        &json!({ "error": { "code": "UNKNOWN_FRAME" } }),
    );

    let exported = app
        .ok(
            "export_asset",
            json!({ "assetId": asset_id, "format": "sheet" }),
        )
        .await["structuredContent"]
        .clone();
    let files = exported["files"].as_array().unwrap();
    let names = files
        .iter()
        .map(|file| file_name(text(&file["path"])))
        .collect::<Vec<_>>();
    assert_eq!(names.len(), 2, "{names:?}");
    assert!(
        Regex::new(r"^Slime-.*\.sheet\.png$")
            .unwrap()
            .is_match(&names[0]),
        "{names:?}"
    );
    assert!(
        Regex::new(r"^Slime-.*\.sheet\.json$")
            .unwrap()
            .is_match(&names[1]),
        "{names:?}"
    );
    let download = text(&files[1]["downloadUrl"]);
    assert!(download.contains("format=sheet-json"), "{download}");
    assert_match(
        &app.get(&path_of(download)).await.json(),
        &json!({ "meta": { "image": "Slime.sheet.png", "frameTags": [{ "name": "bounce" }] } }),
    );
    assert_eq!(
        app.get(&format!("/api/assets/{asset_id}/export?format=gifv"))
            .await
            .status,
        400
    );
    assert_match(
        &app.get(&format!(
            "/api/assets/{asset_id}/export?format=sheet&tag=missing"
        ))
        .await
        .json(),
        &json!({ "error": { "code": "UNKNOWN_TAG" } }),
    );
}

#[tokio::test]
async fn lists_runs_newest_first_with_filters_so_a_new_session_finds_unfinished_work() {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    let first = app.ok("start_run", json!({ "projectId": project.id, "assetId": detail.asset.id, "prompt": "Polish the knight" })).await["structuredContent"].clone();
    let second = app
        .ok(
            "start_run",
            json!({ "projectId": project.id, "prompt": "x".repeat(300) }),
        )
        .await["structuredContent"]
        .clone();
    app.ok("cancel_run", json!({ "runId": second["id"] })).await;
    let listed = app.ok("list_runs", json!({})).await["structuredContent"].clone();
    assert_eq!(listed["total"], 2);
    assert_eq!(
        ids(&listed["runs"]),
        [second["id"].clone(), first["id"].clone()]
    );
    assert_match(
        &listed["runs"][0],
        &json!({ "status": "cancelled", "batchCount": 0, "reviews": 0, "openIssues": 0 }),
    );
    assert_eq!(listed["runs"][0]["prompt"], format!("{}…", "x".repeat(200)));
    assert!(listed["runs"][0].get("artistGuide").is_none());
    let active = app
        .ok(
            "list_runs",
            json!({ "status": "active", "assetId": detail.asset.id }),
        )
        .await["structuredContent"]
        .clone();
    assert_eq!(ids(&active["runs"]), [first["id"].clone()]);
    assert_json_eq(
        &app.ok("list_runs", json!({ "projectId": "project_missing" }))
            .await["structuredContent"],
        &json!({ "total": 0, "runs": [] }),
    );
    assert_match(
        &app.ok("list_runs", json!({ "limit": 1 })).await["structuredContent"],
        &json!({ "total": 2, "runs": [{ "id": second["id"] }] }),
    );
}

#[tokio::test]
async fn describes_operations_in_the_tool_schema_and_publishes_the_quality_budgets() {
    let app = TestApp::open();
    let listing = app.rpc("tools/list", json!({}), 1).await;
    let tools = listing["tools"].as_array().unwrap();
    for name in ["inspect_asset", "inspect_assets", "apply_operations"] {
        assert!(tools.iter().any(|tool| tool["name"] == name), "{name}");
    }
    let apply = tools
        .iter()
        .find(|tool| tool["name"] == "apply_operations")
        .unwrap();
    let operations = apply["inputSchema"]["properties"]["operations"]["items"]["oneOf"]
        .as_array()
        .expect("one schema per operation");
    let described = operations
        .iter()
        .map(|operation| {
            (
                text(&operation["properties"]["op"]["const"]).to_string(),
                operation["description"].as_str().unwrap_or("").to_string(),
            )
        })
        .collect::<HashMap<_, _>>();
    assert!(described["ellipse"].contains("not center and radius"));
    assert!(described["stamp"].contains("sourceAssetId"));
    for op in [
        "pixels",
        "rows",
        "fill",
        "move",
        "copy",
        "outline",
        "palette",
        "palette_names",
        "autotile",
    ] {
        assert!(described[op].encode_utf16().count() > 20, "{op}");
    }
    let workflow = app.call("get_workflow", json!({})).await;
    assert_match(
        &workflow["structuredContent"],
        &json!({ "limits": { "runQuality": { "draft": { "reviews": 2 }, "standard": { "reviews": 4, "batches": 120 }, "polished": { "reviews": 8, "batches": 400, "targetMinutes": null } }, "inspectImageEdge": 1568 } }),
    );
    let presets = &workflow["structuredContent"]["presets"];
    assert_eq!(count(&presets["16-bit"]["palette"]), 33);
    assert_eq!(count(&presets["16-bit"]["paletteNames"]), 33);
    assert!(count(&presets["8-bit"]["ramps"]) > 0);
}
