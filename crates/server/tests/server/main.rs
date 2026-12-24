//! The service over HTTP and MCP, answered in process or, where connections matter, over a real socket.
#[path = "../common/mod.rs"]
mod common;

mod downloads;
mod files;
mod inspect;
mod operations;
mod requests;
mod rest;
mod runs;
mod sessions;
mod tilesets;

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

/// A failed tool call's text, for errors the input schema reports.
async fn invalid_input(app: &TestApp, name: &str, arguments: Value) -> String {
    let result = app.call(name, arguments).await;
    assert_eq!(result["isError"], true, "{}", result["content"]);
    text(&result["content"][0]["text"]).to_string()
}
