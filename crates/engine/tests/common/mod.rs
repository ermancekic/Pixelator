//! Helpers the engine tests share: documents, operations, edit scopes and rasters.
#![allow(dead_code)]

use pixelator_engine::document::create_document;
use pixelator_engine::edit::{AppliedOperations, apply_operations};
use pixelator_engine::errors::AppResult;
use pixelator_engine::operations::Operation;
use pixelator_engine::types::{
    CreateDocumentInput, EditScope, FrameInput, LayerInput, PixelDocument,
};
use serde_json::{Value, json};

pub const MAX_SAFE_INTEGER: i64 = 9_007_199_254_740_991;

pub fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}
pub fn palette() -> Vec<String> {
    strings(&["#00000000", "#FF0000", "#0000FF", "#FFFFFF"])
}
/// Document options with the test palette.
pub fn options(width: i64, height: i64) -> CreateDocumentInput {
    CreateDocumentInput {
        width,
        height,
        palette: Some(palette()),
        ..CreateDocumentInput::default()
    }
}
pub fn layers(items: &[(&str, &str)]) -> Option<Vec<LayerInput>> {
    Some(
        items
            .iter()
            .map(|(id, name)| LayerInput {
                id: id.to_string(),
                name: name.to_string(),
            })
            .collect(),
    )
}
pub fn frames(items: &[(&str, Option<i64>)]) -> Option<Vec<FrameInput>> {
    Some(
        items
            .iter()
            .map(|(id, duration_ms)| FrameInput {
                id: id.to_string(),
                duration_ms: *duration_ms,
            })
            .collect(),
    )
}
pub fn make(width: i64, height: i64) -> PixelDocument {
    create_document(&options(width, height)).unwrap()
}
/// Transparency plus count distinct opaque colors.
pub fn big(count: usize) -> Vec<String> {
    std::iter::once("#00000000".to_string())
        .chain((1..=count).map(|i| format!("#{i:06x}")))
        .collect()
}
pub fn op(value: Value) -> Operation {
    serde_json::from_value(value).expect("a valid operation")
}
pub fn scope(value: Value) -> EditScope {
    serde_json::from_value(value).expect("a valid edit scope")
}
/// Adds the fields of extra to value.
pub fn merge(mut value: Value, extra: Value) -> Value {
    if let (Value::Object(fields), Value::Object(extra)) = (&mut value, extra) {
        fields.extend(extra);
    }
    value
}
pub fn layer_ids(doc: &PixelDocument) -> Vec<String> {
    doc.layers.iter().map(|layer| layer.id.clone()).collect()
}
pub fn frame_ids(doc: &PixelDocument) -> Vec<String> {
    doc.frames.iter().map(|frame| frame.id.clone()).collect()
}
pub fn run(doc: &PixelDocument, operations: Vec<Operation>) -> AppResult<AppliedOperations> {
    apply_operations(
        doc,
        &operations,
        &EditScope {
            layer_ids: layer_ids(doc),
            ..EditScope::default()
        },
        None,
    )
}
pub fn run_in(
    doc: &PixelDocument,
    operations: Vec<Operation>,
    scope: &EditScope,
) -> AppResult<AppliedOperations> {
    apply_operations(doc, &operations, scope, None)
}
pub fn points(data: &[[i64; 3]], layer_id: &str, frame_id: Option<&str>) -> Operation {
    let mut value = json!({ "op": "pixels", "layerId": layer_id, "points": data });
    if let Some(frame_id) = frame_id {
        value = merge(value, json!({ "frameId": frame_id }));
    }
    op(value)
}
pub fn base_points(data: &[[i64; 3]]) -> Operation {
    points(data, "base", None)
}
/// Raster of a layer in a frame, addressed by position in the document's lists.
pub fn cel(doc: &PixelDocument, layer: usize, frame: usize) -> &Vec<u8> {
    &doc.frames[frame].cels[doc.layers[layer].id.as_str()]
}
pub fn cel_mut(doc: &mut PixelDocument, layer: usize, frame: usize) -> &mut Vec<u8> {
    let id = doc.layers[layer].id.clone();
    doc.frames[frame].cels.get_mut(&id).unwrap()
}
pub fn set_cel(doc: &mut PixelDocument, layer: usize, pixels: Vec<u8>, frame: usize) {
    *cel_mut(doc, layer, frame) = pixels;
}
pub fn get(doc: &PixelDocument, x: i64, y: i64) -> u8 {
    cel(doc, 0, 0)[(y * doc.width + x) as usize]
}
pub fn count(pixels: &[u8], value: u8) -> usize {
    pixels.iter().filter(|&&pixel| pixel == value).count()
}
pub fn opaque(pixels: &[u8]) -> usize {
    pixels.iter().filter(|&&pixel| pixel != 0).count()
}
/// The call must fail with an error whose "CODE: message" contains text.
#[track_caller]
pub fn throws<T: std::fmt::Debug>(result: AppResult<T>, text: &str) {
    match result {
        Ok(value) => panic!("expected an error containing {text:?}, got {value:?}"),
        Err(error) => assert!(
            error.to_string().contains(text),
            "{error} does not contain {text:?}"
        ),
    }
}
