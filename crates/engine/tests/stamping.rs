//! Stamping from another asset.
mod common;

use common::*;
use pixelator_engine::document::create_document;
use pixelator_engine::edit::{AppliedOperations, apply_operations};
use pixelator_engine::errors::{AppError, AppResult};
use pixelator_engine::types::{CreateDocumentInput, PixelDocument};
use serde_json::{Value, json};

fn source() -> PixelDocument {
    let doc = create_document(&CreateDocumentInput {
        palette: Some(strings(&["#00000000", "#0000ff", "#00FF00", "#FF0000"])),
        layers: layers(&[("body", "Body"), ("hat", "Hat")]),
        frames: frames(&[("one", None), ("two", None)]),
        ..options(3, 2)
    })
    .unwrap();
    apply_operations(
        &doc,
        &[
            op(json!({ "op": "rows", "layerId": "body", "frameId": "one", "x": 0, "y": 0, "rows": ["12.", ".3."] })),
            op(json!({ "op": "rows", "layerId": "hat", "frameId": "one", "x": 0, "y": 0, "rows": ["..3", "..."] })),
            op(json!({ "op": "rows", "layerId": "body", "frameId": "two", "x": 0, "y": 0, "rows": ["333", "..."] })),
        ],
        &scope(json!({ "layerIds": ["body", "hat"] })),
        None,
    )
    .unwrap()
    .document
}
fn resolve(id: &str) -> AppResult<PixelDocument> {
    if id != "other" {
        return Err(AppError::new("NOT_FOUND", "unknown asset"));
    }
    Ok(source())
}
fn stamp(doc: &PixelDocument, extra: Value) -> AppResult<AppliedOperations> {
    let operation = op(merge(
        json!({ "op": "stamp", "layerId": "base", "sourceAssetId": "other" }),
        extra,
    ));
    apply_operations(
        doc,
        &[operation],
        &scope(json!({ "layerIds": ["base"] })),
        Some(&resolve),
    )
}

#[test]
fn copies_the_visible_composite_by_color_value_with_offset_region_layer_and_frame_choice() {
    // palette here: 1 red, 2 blue, 3 white — the source indices differ, so colors must be matched by hex.
    let target = create_document(&CreateDocumentInput {
        palette: Some(strings(&[
            "#00000000",
            "#FF0000",
            "#0000FF",
            "#FFFFFF",
            "#00FF00",
        ])),
        ..options(6, 4)
    })
    .unwrap();
    let whole = stamp(&target, json!({ "dx": 2, "dy": 1 }))
        .unwrap()
        .document;
    assert_eq!(
        [&cel(&whole, 0, 0)[6..12], &cel(&whole, 0, 0)[12..18]],
        [[0, 0, 2, 4, 1, 0], [0, 0, 0, 1, 0, 0]]
    );
    let layer = stamp(&target, json!({ "sourceLayerId": "hat" }))
        .unwrap()
        .document;
    assert_eq!(cel(&layer, 0, 0)[0..3], [0, 0, 1]);
    let region = stamp(&target, json!({ "sourceFrameId": "two", "rect": { "x": 1, "y": 0, "width": 2, "height": 1 }, "dx": -1, "dy": 3 })).unwrap().document;
    assert_eq!(cel(&region, 0, 0)[18..24], [1, 1, 0, 0, 0, 0]);
    let replaced = apply_operations(
        &whole,
        &[op(json!({ "op": "stamp", "layerId": "base", "sourceAssetId": "other", "sourceLayerId": "hat", "dx": 2, "dy": 1, "mode": "replace" }))],
        &scope(json!({ "layerIds": ["base"] })),
        Some(&resolve),
    )
    .unwrap()
    .document;
    assert_eq!(cel(&replaced, 0, 0)[6..12], [0, 0, 0, 0, 1, 0]);
}

#[test]
fn reports_missing_colors_approximates_on_request_and_explains_bad_sources() {
    let narrow = create_document(&CreateDocumentInput {
        palette: Some(strings(&["#00000000", "#FF0000", "#000080"])),
        ..options(6, 4)
    })
    .unwrap();
    throws(
        stamp(&narrow, json!({})),
        "PALETTE_MISMATCH: operations[0] (stamp): The source uses #0000FF, #00FF00, which this palette lacks.",
    );
    assert_eq!(
        cel(
            &stamp(&narrow, json!({ "colorMatch": "nearest" }))
                .unwrap()
                .document,
            0,
            0
        )[0..3],
        [2, 2, 1]
    );
    throws(
        stamp(
            &narrow,
            json!({ "sourceLayerId": "cape", "colorMatch": "nearest" }),
        ),
        "UNKNOWN_LAYER: operations[0] (stamp): The source asset has no layer cape; its layers are body, hat.",
    );
    throws(
        stamp(
            &narrow,
            json!({ "sourceFrameId": "nine", "colorMatch": "nearest" }),
        ),
        "its frames are one, two",
    );
    throws(
        stamp(
            &narrow,
            json!({ "rect": { "x": 2, "y": 0, "width": 2, "height": 1 }, "colorMatch": "nearest" }),
        ),
        "INVALID_RECT: operations[0] (stamp): The source rect must lie inside the 3×2 source canvas.",
    );
    throws(
        stamp(
            &narrow,
            json!({ "sourceLayerId": "hat", "dx": -7, "clip": true }),
        ),
        "OUT_OF_BOUNDS: operations[0] (stamp): With clip, points may lie at most one canvas size beyond the 6×4 canvas.",
    );
    let small = create_document(&CreateDocumentInput {
        palette: Some(strings(&["#00000000", "#0000FF", "#00FF00", "#FF0000"])),
        ..options(2, 2)
    })
    .unwrap();
    throws(stamp(&small, json!({})), "OUT_OF_BOUNDS");
    throws(
        stamp(&narrow, json!({ "sourceAssetId": "gone" })),
        "NOT_FOUND: operations[0] (stamp): unknown asset",
    );
    throws(
        run_in(
            &narrow,
            vec![op(
                json!({ "op": "stamp", "layerId": "base", "sourceAssetId": "other" }),
            )],
            &scope(json!({ "layerIds": ["base"] })),
        ),
        "INVALID_OPERATION",
    );
}
