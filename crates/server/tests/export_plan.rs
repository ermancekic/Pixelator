//! The case of tests/export-plan.test.ts that needs the app: download links serve what the export window previews.
mod common;

use common::*;
use pixelator_engine::types::{Asset, AssetDetail, PixelDiff, Project, Revision};
use pixelator_render::export_plan::{
    ExportContent, ExportNaming, ExportRequest, ExportSubject, ImageContent, plan_export,
};
use serde::Deserialize;
use serde_json::{Value, json};

#[derive(Debug, Deserialize)]
struct Applied {
    asset: Asset,
    revision: Revision,
    #[allow(dead_code)]
    diff: PixelDiff,
}

/// The preview enlarged by nearest neighbor, as the downloaded file shows it.
fn enlarged(image: &ImageContent) -> Vec<u8> {
    let (width, height, scale) = (
        image.width as usize,
        image.height as usize,
        image.scale as usize,
    );
    let mut out = vec![0u8; width * scale * height * scale * 4];
    for y in 0..height * scale {
        for x in 0..width * scale {
            let source = ((y / scale) * width + x / scale) * 4;
            let target = (y * width * scale + x) * 4;
            out[target..target + 4].copy_from_slice(&image.rgba[source..source + 4]);
        }
    }
    out
}

async fn post(app: &TestApp, url: &str, payload: Value) -> Res {
    let response = app.post(url, payload).await;
    assert_eq!(response.status, 200, "{}", response.text());
    response
}

mod download_links {
    use super::*;

    #[tokio::test]
    async fn serve_exactly_what_the_export_window_previews_for_png_sheet_unity_and_tileset() {
        let app = TestApp::open();
        let project: Project = post(
            &app,
            "/api/projects",
            json!({ "name": "Previews", "preset": "game-boy" }),
        )
        .await
        .parse();
        let slime: AssetDetail = post(
            &app,
            "/api/assets",
            json!({ "projectId": project.id, "name": "Slime #2", "type": "character", "width": 4, "height": 3, "frames": [{ "id": "up", "durationMs": 150 }, { "id": "down" }, { "id": "land" }], "animationTags": [{ "name": "hop", "from": 1, "to": 2 }] }),
        )
        .await
        .parse();
        let hopping: Applied = post(
            &app,
            &format!("/api/assets/{}/operations", slime.asset.id),
            json!({ "expectedRevision": slime.revision.id, "requestId": "slime", "editScope": { "layerIds": ["body"] }, "operations": [
                { "op": "rows", "layerId": "body", "frameId": "up", "x": 0, "y": 0, "rows": [".11.", "1221", "1111"] },
                { "op": "rows", "layerId": "body", "frameId": "down", "x": 0, "y": 0, "rows": ["....", "1331", "1111"] },
                { "op": "rows", "layerId": "body", "frameId": "land", "x": 0, "y": 0, "rows": ["....", "....", "4444"] },
            ] }),
        )
        .await
        .parse();
        let meadow: AssetDetail = post(&app, "/api/assets", json!({ "projectId": project.id, "name": "Meadow", "type": "tileset", "width": 4, "height": 2, "tileWidth": 2, "tileHeight": 2 })).await.parse();
        let grown: Applied = post(
            &app,
            &format!("/api/assets/{}/operations", meadow.asset.id),
            json!({ "expectedRevision": meadow.revision.id, "requestId": "meadow", "editScope": { "layerIds": ["body"] }, "operations": [{ "op": "rows", "layerId": "body", "x": 0, "y": 0, "rows": ["1234", "4321"] }] }),
        )
        .await
        .parse();
        // The requests the export window builds for each format.
        let cases = [
            (
                &hopping,
                json!({ "format": "png", "frameId": "down", "scale": 1 }),
            ),
            (
                &hopping,
                json!({ "format": "png", "frameId": "land", "scale": 3 }),
            ),
            (
                &hopping,
                json!({ "format": "sheet", "tag": "hop", "columns": 1, "scale": 2, "sheetJson": true }),
            ),
            (&hopping, json!({ "format": "unity", "tag": "hop" })),
            (
                &grown,
                json!({ "format": "tileset", "extrude": 1, "spacing": 2, "targets": ["tsx"] }),
            ),
        ];
        for (detail, request) in cases {
            let request: ExportRequest = serde_json::from_value(request).unwrap();
            let files = plan_export(
                ExportSubject::of(&detail.asset, &detail.revision),
                &request,
                &ExportNaming::default(),
            )
            .unwrap();
            let file = &files[0];
            let ExportContent::Image(preview) = file.content().unwrap() else {
                panic!("{} is no image", file.name)
            };
            let response = app.get(&file.url(&request.options)).await;
            assert_eq!(
                (
                    response.status,
                    response.header("content-type"),
                    response.header("content-disposition")
                ),
                (
                    200,
                    Some(file.mime.to_string()),
                    Some(format!("attachment; filename=\"{}\"", file.name))
                )
            );
            let download = read_png(&response.body);
            assert_eq!(
                (download.width as i64, download.height as i64),
                (
                    preview.width * preview.scale,
                    preview.height * preview.scale
                )
            );
            assert!(
                download.data == enlarged(&preview),
                "{} differs from its preview",
                file.name
            );
        }
    }
}
