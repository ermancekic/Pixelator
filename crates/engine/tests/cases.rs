//! Runs the batches of tests/engine-cases.json, which the editor's tests run with the TypeScript engine. Both engines must
//! leave the same rasters or fail with the same error.
use std::collections::HashSet;
use std::path::Path;

use pixelator_engine::document::create_document;
use pixelator_engine::edit::apply_operations;
use pixelator_engine::errors::AppResult;
use pixelator_engine::operations::{DrawOp, Operation};
use pixelator_engine::types::{
    ColorRamp, CreateDocumentInput, EditScope, FrameInput, LayerInput, PixelDocument,
};
use serde::Deserialize;

#[derive(Deserialize)]
struct Cases {
    create: Create,
    setup: Vec<Operation>,
    cases: Vec<Case>,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Create {
    width: i64,
    height: i64,
    palette: Vec<String>,
    ramps: Vec<ColorRamp>,
    layers: Vec<LayerInput>,
    frames: Vec<FrameInput>,
    tile_size: TileSize,
}

#[derive(Deserialize)]
struct TileSize {
    width: i64,
    height: i64,
}

#[derive(Deserialize)]
struct Case {
    name: String,
    scope: Option<EditScope>,
    ops: Vec<Operation>,
    /// The fingerprint of every raster, or the error.
    result: String,
}

fn apply(doc: &PixelDocument, ops: &[Operation], scope: &EditScope) -> AppResult<PixelDocument> {
    apply_operations(doc, ops, scope, None).map(|applied| applied.document)
}

fn fingerprint(doc: &PixelDocument) -> String {
    let rasters = doc
        .frames
        .iter()
        .flat_map(|frame| doc.layers.iter().map(|layer| &frame.cels[&layer.id]));
    let hash = rasters.flatten().fold(0x811c_9dc5_u32, |hash, &index| {
        (hash ^ u32::from(index)).wrapping_mul(0x0100_0193)
    });
    format!("{hash:08x}")
}

#[test]
fn every_shared_case_ends_like_in_the_editor() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../tests/engine-cases.json");
    let text = std::fs::read_to_string(path).expect("the shared cases");
    let Cases {
        create,
        setup,
        cases,
    } = serde_json::from_str(&text).expect("readable cases");
    let whole = EditScope {
        layer_ids: create.layers.iter().map(|layer| layer.id.clone()).collect(),
        allow_layer_changes: Some(true),
        allow_frame_changes: Some(true),
        ..EditScope::default()
    };
    let blank = create_document(&CreateDocumentInput {
        width: create.width,
        height: create.height,
        palette: Some(create.palette),
        ramps: Some(create.ramps),
        layers: Some(create.layers),
        frames: Some(create.frames),
        tile_size: Some((create.tile_size.width, create.tile_size.height)),
        ..CreateDocumentInput::default()
    });
    let start = apply(&blank.expect("a canvas"), &setup, &whole).expect("a drawing");

    let mut different = Vec::new();
    let mut covered = HashSet::new();
    for case in &cases {
        let result = match apply(&start, &case.ops, case.scope.as_ref().unwrap_or(&whole)) {
            Ok(doc) => {
                covered.extend(case.ops.iter().map(Operation::name));
                fingerprint(&doc)
            }
            Err(error) => error.to_string(),
        };
        if result != case.result {
            different.push(format!(
                "{}: {result} instead of {}",
                case.name, case.result
            ));
        }
    }
    assert!(different.is_empty(), "{}", different.join("\n"));
    for name in DrawOp::NAMES {
        assert!(covered.contains(name), "no case draws with {name}");
    }
}
