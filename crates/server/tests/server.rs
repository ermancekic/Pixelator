//! Port of tests/server.test.ts: the REST API, the MCP transport with its sessions and statistics, the loopback guards,
//! editor exports, tilesets, the project overview and the agent tools, sent through the app in process like Fastify's
//! inject, and over a real socket where the TypeScript test listened.
mod common;

use std::collections::HashMap;
use std::time::Duration;

use common::*;
use pixelator_engine::types::{Asset, AssetDetail, PixelDiff, PixelDocument, Project, Revision};
use regex::Regex;
use serde::Deserialize;
use serde_json::{Value, json};

/// An apply result as the REST route answers it.
#[derive(Debug, Deserialize)]
struct Applied {
    asset: Asset,
    revision: Revision,
    diff: PixelDiff,
}

const LATEST: &str = "2025-11-25";

async fn setup(app: &TestApp) -> (Project, AssetDetail) {
    let project_response = app
        .post(
            "/api/projects",
            json!({ "name": "Game assets", "preset": "game-boy" }),
        )
        .await;
    assert_eq!(project_response.status, 200);
    let project: Project = project_response.parse();
    let asset_response = app
        .post(
            "/api/assets",
            json!({ "projectId": project.id, "name": "Knight", "type": "character", "width": 8, "height": 8, "layers": [{ "id": "body", "name": "Body" }, { "id": "sword", "name": "Sword" }] }),
        )
        .await;
    assert_eq!(asset_response.status, 200);
    (project, asset_response.parse())
}

fn paint(revision_id: &str, request_id: &str) -> Value {
    json!({
        "expectedRevision": revision_id, "requestId": request_id,
        "editScope": { "layerIds": ["body"], "rect": { "x": 1, "y": 1, "width": 2, "height": 1 } },
        "operations": [{ "op": "pixels", "layerId": "body", "points": [[1, 1, 1], [2, 1, 2]] }],
    })
}

fn operations_url(asset_id: &str) -> String {
    format!("/api/assets/{asset_id}/operations")
}

fn count(value: &Value) -> usize {
    value.as_array().map_or(0, Vec::len)
}

fn summary(revision: &Value) -> Value {
    json!({ "id": revision["id"], "assetId": revision["assetId"], "parentId": revision["parentId"], "label": revision["label"], "actor": revision["actor"], "createdAt": revision["createdAt"] })
}

fn ids(items: &Value) -> Vec<Value> {
    items
        .as_array()
        .expect("a list")
        .iter()
        .map(|item| item["id"].clone())
        .collect()
}

fn text(value: &Value) -> &str {
    value.as_str().expect("a string")
}

async fn status(app: &TestApp) -> Value {
    app.get("/api/mcp/status").await.json()
}

async fn stop(app: &TestApp) -> Res {
    app.inject("POST", "/api/mcp/stop", &[], Vec::new()).await
}

async fn start(app: &TestApp) -> Res {
    app.inject("POST", "/api/mcp/start", &[], Vec::new()).await
}

mod local_rest_editing {
    use super::*;

    #[tokio::test]
    async fn deletes_assets_and_projects_through_rest_and_returns_safe_errors_for_removed_content()
    {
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
    async fn shares_duplicate_layers_and_composite_global_fill_through_rest_mcp_and_project_import()
    {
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
    async fn rejects_repeated_search_parameters_and_unknown_asset_types_as_invalid_input() {
        let app = TestApp::open();
        let (project, detail) = setup(&app).await;
        for query in [
            "q=a&q=b".to_string(),
            "type=other".into(),
            format!("projectId={}", project.id),
        ] {
            let response = app
                .get(&format!("/api/assets?projectId={}&{query}", project.id))
                .await;
            assert_eq!(response.status, 400, "{query}");
            assert_eq!(response.json()["error"]["code"], "INVALID_INPUT");
        }
        let valid = app
            .get(&format!(
                "/api/assets?projectId={}&q=Knight&type=",
                project.id
            ))
            .await;
        assert_eq!(valid.status, 200);
        assert_eq!(ids(&valid.json()), [json!(detail.asset.id)]);
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn shuts_down_with_an_open_editor_event_stream_instead_of_waiting_for_the_browser_to_disconnect()
     {
        let app = TestApp::open();
        let server = app.listen().await;
        let mut events = EventStream::open(server.port, "/api/events").await;
        events.read().await.expect("the first event");
        let closed = tokio::time::timeout(Duration::from_millis(1500), server.close()).await;
        assert!(
            closed.is_ok(),
            "the server waited for the open event stream"
        );
        drop(events);
    }

    #[tokio::test]
    async fn restores_an_exported_project_larger_than_16_mib_while_keeping_the_ordinary_request_limit()
     {
        let app = TestApp::open();
        let (project, mut detail) = {
            let store = app.state.store();
            let project = store
                .create_project(json!({ "name": "Layered project history" }))
                .unwrap();
            let layers = (0..16).map(|index| json!({ "id": format!("part_{index}"), "name": format!("Part {index}") })).collect::<Vec<_>>();
            let detail = store
                .create_asset(json!({ "projectId": project.id, "name": "Layered character", "type": "character", "width": 64, "height": 64, "layers": layers }))
                .unwrap();
            (project, detail)
        };
        for index in 0..132 {
            let result = app
                .state
                .store()
                .apply(
                    &detail.asset.id,
                    json!({
                        "expectedRevision": detail.revision.id, "requestId": format!("history_{index}"),
                        "editScope": { "layerIds": ["part_0"] },
                        "operations": [{ "op": "pixels", "layerId": "part_0", "points": [[0, 0, index % 2 + 1]] }],
                    }),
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
    async fn returns_a_client_error_for_malformed_json_without_changing_stored_projects() {
        let app = TestApp::open();
        let response = app
            .inject(
                "POST",
                "/api/projects",
                &[("content-type", "application/json")],
                "{bad-json",
            )
            .await;
        assert_eq!(response.status, 400);
        assert_eq!(response.json()["error"]["code"], "INVALID_REQUEST");
        assert_json_eq(&app.get("/api/projects").await.json(), &json!([]));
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
}

mod mcp_transport {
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

    /// The headers of an initialized MCP session.
    struct Session(Vec<(String, String)>);

    impl Session {
        fn headers(&self) -> Vec<(&str, &str)> {
            self.0
                .iter()
                .map(|(name, value)| (name.as_str(), value.as_str()))
                .collect()
        }

        /// The headers of a DELETE, which sends no body.
        fn without_content_type(&self) -> Vec<(&str, &str)> {
            self.headers()
                .into_iter()
                .filter(|(name, _)| *name != "content-type")
                .collect()
        }
    }

    /// The store is only busy on this thread, and the request waits for it on another.
    #[allow(clippy::await_holding_lock)]
    #[tokio::test]
    async fn a_client_that_goes_away_during_a_request_no_longer_counts_as_active() {
        let app = TestApp::open();
        let session = connect(&app, "claude-code", "2025-11-25").await;
        let body = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }).to_string();
        {
            let _busy = app.state.store();
            let headers = session.headers();
            let request = app.inject("POST", "/mcp", &headers, body.clone());
            let answered = tokio::time::timeout(std::time::Duration::from_millis(100), request);
            assert!(answered.await.is_err());
        }
        let status = app.get("/api/mcp/status").await.json();
        assert_match(&status, &json!({ "activeRequests": 0 }));
        // Idle again, so the session expires after its five minutes.
        app.state.set_clock(Some(4_102_444_800_000));
        let late = app.inject("POST", "/mcp", &session.headers(), body).await;
        assert_eq!(late.status, 404);
    }

    async fn connect(app: &TestApp, name: &str, protocol_version: &str) -> Session {
        let response = app
            .mcp(&MCP_HEADERS, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": protocol_version, "capabilities": {}, "clientInfo": { "name": name, "version": "1.0.0" } } }))
            .await;
        assert_eq!(response.status, 200, "{}", response.text());
        assert!(
            response.json().get("error").is_none(),
            "{}",
            response.text()
        );
        let session_id = response
            .header("mcp-session-id")
            .expect("an MCP session ID");
        assert_eq!(
            response.json()["result"]["protocolVersion"],
            protocol_version
        );
        Session(vec![
            ("accept".into(), MCP_HEADERS[0].1.into()),
            ("content-type".into(), MCP_HEADERS[1].1.into()),
            ("mcp-protocol-version".into(), protocol_version.into()),
            ("mcp-session-id".into(), session_id),
        ])
    }

    #[tokio::test]
    async fn tracks_claude_codex_and_antigravity_independently_including_multiple_sessions_and_explicit_disconnects()
     {
        let app = TestApp::open();
        let claude = connect(&app, "claude-code", LATEST).await;
        let codex = connect(&app, "codex-mcp-client", LATEST).await;
        let second_codex = connect(&app, "Codex Desktop", LATEST).await;
        let antigravity = connect(&app, "Antigravity IDE", LATEST).await;
        assert_json_eq(
            &status(&app).await["agents"],
            &json!({
                "claude": { "connected": true, "sessions": 1, "lastSeenAt": ANY_STRING },
                "codex": { "connected": true, "sessions": 2, "lastSeenAt": ANY_STRING },
                "antigravity": { "connected": true, "sessions": 1, "lastSeenAt": ANY_STRING },
            }),
        );
        let initialized = app
            .mcp(
                &codex.headers(),
                json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            )
            .await;
        assert_eq!(initialized.status, 202);
        let tools = app
            .mcp(
                &codex.headers(),
                json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
            )
            .await;
        assert_eq!(tools.status, 200, "{}", tools.text());
        assert!(count(&tools.json()["result"]["tools"]) > 0);
        assert_eq!(
            app.inject("DELETE", "/mcp", &codex.without_content_type(), Vec::new())
                .await
                .status,
            200
        );
        assert_match(
            &status(&app).await["agents"]["codex"],
            &json!({ "connected": true, "sessions": 1 }),
        );
        assert_eq!(
            app.inject(
                "DELETE",
                "/mcp",
                &second_codex.without_content_type(),
                Vec::new()
            )
            .await
            .status,
            200
        );
        let disconnected = status(&app).await["agents"].clone();
        assert_match(
            &disconnected["codex"],
            &json!({ "connected": false, "sessions": 0, "lastSeenAt": ANY_STRING }),
        );
        assert_eq!(disconnected["claude"]["connected"], true);
        assert_eq!(disconnected["antigravity"]["connected"], true);
        assert_eq!(
            app.inject(
                "DELETE",
                "/mcp",
                &antigravity.without_content_type(),
                Vec::new()
            )
            .await
            .status,
            200
        );
        assert_match(
            &status(&app).await["agents"]["antigravity"],
            &json!({ "connected": false, "sessions": 0, "lastSeenAt": ANY_STRING }),
        );
        assert_eq!(
            stop(&app).await.json()["agents"]["claude"]["connected"],
            false
        );
        start(&app).await;
        assert_eq!(status(&app).await["agents"]["claude"]["connected"], false);
        assert_eq!(
            app.mcp(
                &claude.headers(),
                json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" })
            )
            .await
            .status,
            404
        );
    }

    async fn serves_workflow_resources_and_png_images_to_antigravity_over_mcp(
        protocol_version: &str,
    ) {
        let app = TestApp::open();
        let (_, detail) = setup(&app).await;
        let session = connect(&app, "antigravity", protocol_version).await;
        let headers = session.headers();
        let initialized = app
            .mcp(
                &headers,
                json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
            )
            .await;
        assert_eq!(initialized.status, 202);
        let tools = app
            .mcp(
                &headers,
                json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
            )
            .await
            .json();
        let names = tools["result"]["tools"]
            .as_array()
            .unwrap()
            .iter()
            .map(|tool| text(&tool["name"]).to_string())
            .collect::<Vec<_>>();
        assert!(
            names.iter().any(|name| name == "get_workflow")
                && names.iter().any(|name| name == "inspect_asset"),
            "{names:?}"
        );
        let workflow = app.mcp(&headers, json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "get_workflow", "arguments": {} } })).await.json();
        assert_ne!(workflow["result"]["isError"], json!(true));
        let content =
            serde_json::from_str::<Value>(text(&workflow["result"]["content"][0]["text"])).unwrap();
        assert_eq!(content["artistGuide"]["uri"], "pixelator://artist-guide");
        let resource = app.mcp(&headers, json!({ "jsonrpc": "2.0", "id": 4, "method": "resources/read", "params": { "uri": "pixelator://workflow" } })).await.json();
        let contents = &resource["result"]["contents"][0];
        assert_eq!(contents["uri"], "pixelator://workflow");
        assert!(text(&contents["text"]).contains("Pixel Artist"));
        let inspected = app
            .mcp(&headers, json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "inspect_asset", "arguments": { "assetId": detail.asset.id, "scale": 1 } } }))
            .await
            .json();
        assert_ne!(inspected["result"]["isError"], json!(true));
        let image = inspected["result"]["content"]
            .as_array()
            .unwrap()
            .iter()
            .find(|content| content["type"] == "image")
            .expect("image content");
        assert_eq!(image["mimeType"], "image/png");
        let png = read_png(&from_base64(text(&image["data"])));
        assert_eq!((png.width, png.height), (8, 8));
        assert_match(
            &status(&app).await["agents"]["antigravity"],
            &json!({ "connected": true, "sessions": 1 }),
        );
        stop(&app).await;
        assert_match(
            &status(&app).await["agents"]["antigravity"],
            &json!({ "connected": false, "sessions": 0 }),
        );
    }

    #[tokio::test]
    async fn serves_workflow_resources_and_png_images_to_antigravity_over_mcp_2024_11_05() {
        serves_workflow_resources_and_png_images_to_antigravity_over_mcp("2024-11-05").await;
    }

    #[tokio::test]
    async fn serves_workflow_resources_and_png_images_to_antigravity_over_mcp_2025_03_26() {
        serves_workflow_resources_and_png_images_to_antigravity_over_mcp("2025-03-26").await;
    }

    #[tokio::test]
    async fn serves_workflow_resources_and_png_images_to_antigravity_over_mcp_2025_06_18() {
        serves_workflow_resources_and_png_images_to_antigravity_over_mcp("2025-06-18").await;
    }

    /// vitest faked Date here; the app's session clock stands in for it.
    #[tokio::test]
    async fn expires_idle_client_sessions_and_refreshes_the_timeout_on_subsequent_requests() {
        let app = TestApp::open();
        let start = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap()
            .as_millis() as i64;
        app.state.set_clock(Some(start));
        let headers = connect(&app, "codex_cli_rs", LATEST).await;
        app.state.set_clock(Some(start + 299_000));
        assert_eq!(status(&app).await["agents"]["codex"]["connected"], true);
        app.mcp(
            &headers.headers(),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }),
        )
        .await;
        app.state.set_clock(Some(start + 598_000));
        assert_eq!(status(&app).await["agents"]["codex"]["connected"], true);
        app.state.set_clock(Some(start + 599_000));
        assert_match(
            &status(&app).await["agents"]["codex"],
            &json!({ "connected": false, "sessions": 0 }),
        );
        assert_eq!(
            app.mcp(
                &headers.headers(),
                json!({ "jsonrpc": "2.0", "id": 3, "method": "ping" })
            )
            .await
            .status,
            404
        );
        app.state.set_clock(None);
    }

    #[tokio::test]
    async fn does_not_mark_an_unknown_client_or_a_rejected_initialization_as_a_supported_agent() {
        let app = TestApp::open();
        connect(&app, "another-client", LATEST).await;
        app.mcp(&MCP_HEADERS, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "clientInfo": { "name": "claude-code" } } })).await;
        assert_json_eq(
            &status(&app).await["agents"],
            &json!({
                "claude": { "connected": false, "sessions": 0, "lastSeenAt": null }, "codex": { "connected": false, "sessions": 0, "lastSeenAt": null },
                "antigravity": { "connected": false, "sessions": 0, "lastSeenAt": null },
            }),
        );
    }

    /// The next MCP status the editor's event stream delivers.
    async fn next_status(events: &mut EventStream) -> Value {
        loop {
            let frame = events
                .next_frame()
                .await
                .expect("Event stream closed before status arrived");
            if let Some(data) = frame.strip_prefix("data: ") {
                let event: Value = serde_json::from_str(data).unwrap();
                assert_eq!(event["type"], "mcp");
                return event["status"].clone();
            }
        }
    }

    #[tokio::test(flavor = "multi_thread", worker_threads = 2)]
    async fn streams_the_initial_status_in_flight_requests_and_start_stop_changes_to_the_editor() {
        let app = TestApp::open();
        let server = app.listen().await;
        let mut events = EventStream::open(server.port, "/api/events").await;
        assert_match(
            &next_status(&mut events).await,
            &json!({ "running": true, "requests": 0, "activeRequests": 0 }),
        );
        app.rpc("tools/list", json!({}), 1).await;
        assert_match(
            &next_status(&mut events).await,
            &json!({ "requests": 1, "activeRequests": 1 }),
        );
        assert_match(
            &next_status(&mut events).await,
            &json!({ "requests": 1, "activeRequests": 0 }),
        );
        stop(&app).await;
        assert_match(
            &next_status(&mut events).await,
            &json!({ "running": false }),
        );
        start(&app).await;
        assert_match(
            &next_status(&mut events).await,
            &json!({ "running": true, "requests": 1 }),
        );
        drop(events);
        server.close().await;
    }

    #[tokio::test]
    async fn reports_real_request_statistics_and_stops_mcp_without_stopping_the_editor_or_losing_data()
     {
        let app = TestApp::open();
        let (project, _) = setup(&app).await;
        let initial_response = app.get("/api/mcp/status").await;
        assert_eq!(
            initial_response.header("cache-control").as_deref(),
            Some("no-store")
        );
        assert_json_eq(
            &initial_response.json(),
            &json!({
                "running": true, "endpoint": "http://127.0.0.1:4317/mcp", "startedAt": ANY_STRING, "requests": 0, "toolCalls": 0, "activeRequests": 0, "lastRequestAt": null,
                "agents": { "claude": { "connected": false, "sessions": 0, "lastSeenAt": null }, "codex": { "connected": false, "sessions": 0, "lastSeenAt": null }, "antigravity": { "connected": false, "sessions": 0, "lastSeenAt": null } },
            }),
        );
        app.rpc("tools/list", json!({}), 1).await;
        app.rpc(
            "tools/call",
            json!({ "name": "list_projects", "arguments": {} }),
            1,
        )
        .await;
        let before_stop = status(&app).await;
        assert_match(
            &before_stop,
            &json!({ "running": true, "requests": 2, "toolCalls": 1, "activeRequests": 0, "lastRequestAt": ANY_STRING }),
        );

        let stopped = stop(&app).await;
        assert_eq!(stopped.status, 200);
        assert_json_eq(
            &stopped.json(),
            &merged(before_stop, json!({ "running": false, "startedAt": null })),
        );
        let blocked = app.mcp(&MCP_HEADERS, json!({ "jsonrpc": "2.0", "id": 42, "method": "tools/call", "params": { "name": "create_project", "arguments": { "name": "Blocked" } } })).await;
        assert_eq!(blocked.status, 503);
        assert_match(
            &blocked.json(),
            &json!({ "jsonrpc": "2.0", "id": 42, "error": { "code": -32000 } }),
        );
        assert_json_eq(
            &app.get("/api/projects").await.json(),
            &json!([json_of(&project)]),
        );
        assert_eq!(app.get("/api/health").await.status, 200);
        assert_json_eq(&stop(&app).await.json(), &stopped.json());

        let restarted = start(&app).await;
        assert_eq!(restarted.status, 200);
        assert_match(
            &restarted.json(),
            &json!({ "running": true, "startedAt": ANY_STRING, "requests": 2, "toolCalls": 1 }),
        );
        assert_json_eq(&start(&app).await.json(), &restarted.json());
        app.rpc(
            "tools/call",
            json!({ "name": "list_projects", "arguments": {} }),
            1,
        )
        .await;
        assert_match(
            &status(&app).await,
            &json!({ "running": true, "requests": 3, "toolCalls": 2, "activeRequests": 0 }),
        );
        assert_eq!(
            app.inject("POST", "/api/mcp/restart", &[], Vec::new())
                .await
                .status,
            400
        );
        assert_match(
            &status(&app).await,
            &json!({ "running": true, "requests": 3 }),
        );
    }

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
            &composite["structuredContent"],
            &json!({ "source": "composite", "x": 0, "y": 2, "width": 4, "height": 2, "rows": [".121", "..4."], "legend": { ".": "transparent", "1": "#0F380F darkest" } }),
        );
        let layer = app
            .call("read_pixels", json!({ "assetId": id, "layerId": "body" }))
            .await;
        assert_json_eq(
            &layer["structuredContent"]["rows"],
            &json!([
                "........", "........", ".121....", "..3.....", "........", "........", "........",
                "........"
            ]),
        );
        let copy = app.call("create_asset", json!({ "projectId": project.id, "name": "Copy", "type": "item", "width": 8, "height": 8 })).await["structuredContent"].clone();
        app.call(
            "apply_operations",
            json!({
                "assetId": copy["asset"]["id"], "expectedRevision": copy["revision"]["id"], "requestId": "replay-rows", "editScope": { "layerIds": ["body"] },
                "operations": [{ "op": "rows", "layerId": "body", "x": 0, "y": 0, "rows": layer["structuredContent"]["rows"] }],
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
        let wide = app.call("create_asset", json!({ "projectId": project.id, "name": "Wide", "type": "prop", "width": 200, "height": 100 })).await["structuredContent"].clone();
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
        let many = created["structuredContent"].clone();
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
            &read["structuredContent"],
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
            &compact["structuredContent"],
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
        assert!(!compact["structuredContent"].to_string().contains("palette"));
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
            &full["structuredContent"],
            &json!({ "asset": { "id": id }, "revision": { "parentId": current.revision.id, "document": { "palette": current.revision.document.palette } }, "diff": { "changedPixels": 1 } }),
        );
    }

    #[tokio::test]
    async fn returns_native_and_enlarged_inspection_images_in_one_call_and_rejects_oversized_renders()
     {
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

        let partial = app.ok("inspect_asset", json!({ "assetId": asset_id, "runId": run["id"], "frameId": "down", "scales": [1] })).await;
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
        assert!(text(&mcp_gif["structuredContent"]["path"]).ends_with(".gif"));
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
    async fn requires_a_frame_for_drawing_in_animations_and_rejects_a_frame_layout_for_several_frames()
     {
        let app = TestApp::open();
        let (project, _) = setup(&app).await;
        let created = app
            .call("create_asset", json!({ "projectId": project.id, "name": "Coin", "type": "item", "width": 2, "height": 2, "frames": [{ "id": "a" }, { "id": "b" }] }))
            .await["structuredContent"]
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
            !Regex::new(r"node_modules|\bat [A-Za-z_$]+\s*\(")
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
            !Regex::new(r"node_modules|engine\.ts|store\.ts")
                .unwrap()
                .is_match(&message),
            "{message}"
        );
        let current = app.get(&format!("/api/assets/{id}")).await;
        assert_json_eq(&current.json(), &json_of(&detail));
        let history = app.get(&format!("/api/assets/{id}/revisions")).await;
        assert_eq!(count(&history.json()), 1);
    }
}

mod loopback_request_guards {
    use super::*;

    async fn rejects_before_a_rest_or_mcp_write(headers: &[(&str, &str)], code: &str) {
        let app = TestApp::open();
        let mut rest_headers = vec![("content-type", "application/json")];
        rest_headers.extend_from_slice(headers);
        let rest = app
            .inject(
                "POST",
                "/api/projects",
                &rest_headers,
                json!({ "name": "Rejected" }).to_string(),
            )
            .await;
        assert_eq!(rest.status, 403);
        assert_match(&rest.json(), &json!({ "error": { "code": code } }));
        let mut mcp_headers = MCP_HEADERS.to_vec();
        mcp_headers.extend_from_slice(headers);
        let mcp = app.mcp(&mcp_headers, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "create_project", "arguments": { "name": "Rejected" } } })).await;
        assert_eq!(mcp.status, 403);
        assert_match(&mcp.json(), &json!({ "error": { "code": code } }));
        let stop = app
            .inject("POST", "/api/mcp/stop", headers, Vec::new())
            .await;
        assert_eq!(stop.status, 403);
        assert_match(&stop.json(), &json!({ "error": { "code": code } }));
        assert_match(
            &status(&app).await,
            &json!({ "running": true, "requests": 0 }),
        );
        let projects = app.get("/api/projects").await;
        assert_json_eq(&projects.json(), &json!([]));
    }

    #[tokio::test]
    async fn rejects_host_denied_before_a_rest_or_mcp_write() {
        rejects_before_a_rest_or_mcp_write(&[("host", "attacker.example")], "HOST_DENIED").await;
    }

    #[tokio::test]
    async fn rejects_origin_denied_before_a_rest_or_mcp_write() {
        rejects_before_a_rest_or_mcp_write(
            &[("origin", "https://attacker.example")],
            "ORIGIN_DENIED",
        )
        .await;
    }

    #[tokio::test]
    async fn rejects_origin_denied_for_a_null_origin_before_a_rest_or_mcp_write() {
        rejects_before_a_rest_or_mcp_write(&[("origin", "null")], "ORIGIN_DENIED").await;
    }
}

mod editor_exports_and_canvas_size {
    use super::*;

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
        assert!(text(&mcp_png["structuredContent"]["downloadUrl"]).contains("scale=2"));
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
}

mod tilesets_over_rest_and_mcp {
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
}

mod project_overview {
    use super::*;

    #[tokio::test]
    async fn lists_every_project_with_asset_count_latest_change_and_the_most_recently_changed_assets()
     {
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
}

/// A failed tool call's text, for errors the input schema reports.
async fn invalid_input(app: &TestApp, name: &str, arguments: Value) -> String {
    let result = app.call(name, arguments).await;
    assert_eq!(result["isError"], true, "{}", result["content"]);
    text(&result["content"][0]["text"]).to_string()
}

mod agent_asset_pipeline_over_mcp {
    use super::*;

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
        let current =
            app.ok("get_asset", json!({ "assetId": id })).await["structuredContent"].clone();
        assert_match(
            &current["revision"]["document"],
            &json!({ "maxColors": 8, "palette": colors }),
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
            .await["structuredContent"]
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
            .await["structuredContent"],
            &json!({ "rows": ["..", ".2"] }),
        );
        let inline = app.ok("import_png", json!({ "projectId": project.id, "name": "Inline", "type": "item", "pngBase64": base64(&png) })).await["structuredContent"].clone();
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
            .await["structuredContent"]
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
    async fn revision_listing_reads_cached_validation_and_falls_back_for_older_rows() {
        let app = TestApp::open();
        let (_, detail) = setup(&app).await;
        let id = &detail.asset.id;
        let edited = app
            .state
            .store()
            .apply(id, paint(&detail.revision.id, "paint"))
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
        let revisions = &history["structuredContent"]["revisions"];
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
        let doc = &result["structuredContent"]["revision"]["document"];
        assert_eq!(ids(&doc["frames"]), [json!("b"), json!("c")]);
        assert_eq!(
            doc["tags"],
            json!([{"name":"end","from":0,"to":1,"direction":"forward","loop":true}])
        );
    }

    #[tokio::test]
    async fn failed_sheet_replacement_preserves_both_files_and_old_links_use_the_same_revision() {
        use std::fs;
        let app = TestApp::open();
        let (_, detail) = setup(&app).await;
        let id = &detail.asset.id;
        let dir = TempDir::new("pixelator-export-");
        let input =
            json!({"assetId": id, "format":"sheet","outputDir":dir.path(),"fileName":"hero"});
        let first = app.ok("export_asset", input.clone()).await;
        let files = &first["structuredContent"]["files"];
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
            .await["structuredContent"]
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
            .await["structuredContent"]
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
            .await["structuredContent"]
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
            serde_json::from_str(&std::fs::read_to_string(text(&files[1]["path"])).unwrap())
                .unwrap();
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
}

mod agent_aids_over_mcp {
    use super::*;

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
        let warning =
            "operations[0] (ellipse): 17 opaque pixels beyond the 8×8 canvas were clipped.";
        assert_match(
            &first["structuredContent"],
            &json!({ "warnings": [warning] }),
        );
        let replayed = app.ok("apply_operations", request).await;
        assert_eq!(
            replayed["structuredContent"]["revisionId"],
            first["structuredContent"]["revisionId"]
        );
        assert_match(
            &replayed["structuredContent"],
            &json!({ "warnings": [warning] }),
        );
        let refused = app
            .error(
                "apply_operations",
                json!({ "assetId": id, "expectedRevision": first["structuredContent"]["revisionId"], "requestId": "unclipped", "editScope": { "layerIds": ["body"] },
                    "operations": [{ "op": "ellipse", "layerId": "body", "x": -2, "y": 4, "width": 6, "height": 6, "color": 1 }] }),
            )
            .await;
        assert_eq!(refused["code"], "INVALID_RECT");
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
    async fn zooms_into_a_region_with_rulers_shows_shape_and_brightness_and_records_only_full_views()
     {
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
        let sheet = app.ok("inspect_assets", json!({ "assetIds": [id, tall["asset"]["id"]], "scale": 2, "background": "#204060" })).await;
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
            .await["structuredContent"]
            .clone();
        let read = app
            .ok(
                "read_pixels",
                json!({ "assetId": id, "rect": { "x": 1, "y": 1, "width": 2, "height": 2 } }),
            )
            .await["structuredContent"]
            .clone();
        assert_match(
            &read,
            &json!({ "rows": ["12", "21"], "legend": { "1": "#0F380F outline", "2": "#306230 dark" } }),
        );
        assert_match(
            &app.ok("get_asset", json!({ "assetId": id })).await["structuredContent"],
            &json!({ "revision": { "document": { "ramps": [{ "name": "leaf", "indices": [1, 2, 3] }] } } }),
        );

        let scene = app.ok("create_asset", json!({ "projectId": project.id, "name": "Scene", "type": "prop", "width": 8, "height": 8 })).await["structuredContent"].clone();
        let reused = app
            .ok(
                "apply_operations",
                json!({ "assetId": scene["asset"]["id"], "expectedRevision": scene["revision"]["id"], "requestId": "reuse", "editScope": { "layerIds": ["body"] }, "operations": [{ "op": "stamp", "layerId": "body", "sourceAssetId": id, "rect": { "x": 1, "y": 1, "width": 2, "height": 2 }, "dx": 4, "dy": 5 }] }),
            )
            .await["structuredContent"]
            .clone();
        assert_match(
            &reused,
            &json!({ "diff": { "changedPixels": 4, "boundingBox": { "x": 5, "y": 6, "width": 2, "height": 2 } } }),
        );

        let restored = app
            .ok("restore_revision", json!({ "assetId": id, "revisionId": detail.revision.id, "expectedRevision": painted["revisionId"], "requestId": "undo" }))
            .await["structuredContent"]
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
            count(
                &app.get(&format!("/api/assets/{id}/revisions?summary=true"))
                    .await
                    .json()
            ),
            3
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
}
