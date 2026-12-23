//! Helpers the render tests share: documents, operations, PNG reading and JSON matching.
#![allow(dead_code)]

use pixelator_engine::document::create_document;
use pixelator_engine::edit::apply_operations;
use pixelator_engine::errors::{AppError, AppResult};
use pixelator_engine::operations::Operation;
use pixelator_engine::types::{
    AnimationTagInput, CreateDocumentInput, EditScope, FrameInput, LayerInput, PixelDocument,
};
use serde_json::Value;

pub fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

/// Document options with only the size set.
pub fn input(width: i64, height: i64) -> CreateDocumentInput {
    CreateDocumentInput {
        width,
        height,
        ..CreateDocumentInput::default()
    }
}

pub fn create(input: CreateDocumentInput) -> PixelDocument {
    create_document(&input).expect("valid document options")
}

pub fn layers(items: &[(&str, &str)]) -> Vec<LayerInput> {
    items
        .iter()
        .map(|(id, name)| LayerInput {
            id: id.to_string(),
            name: name.to_string(),
        })
        .collect()
}

pub fn frames(items: &[(&str, Option<i64>)]) -> Vec<FrameInput> {
    items
        .iter()
        .map(|(id, duration_ms)| FrameInput {
            id: id.to_string(),
            duration_ms: *duration_ms,
        })
        .collect()
}

pub fn tags(value: Value) -> Vec<AnimationTagInput> {
    serde_json::from_value(value).expect("tag inputs")
}

pub fn operations(value: Value) -> Vec<Operation> {
    serde_json::from_value(value).expect("operations")
}

/// An edit scope over some layers.
pub fn scope(layer_ids: &[&str]) -> EditScope {
    EditScope {
        layer_ids: strings(layer_ids),
        ..EditScope::default()
    }
}

/// Every layer, with layer and frame changes allowed.
pub fn full_scope(doc: &PixelDocument) -> EditScope {
    EditScope {
        layer_ids: doc.layers.iter().map(|layer| layer.id.clone()).collect(),
        allow_layer_changes: Some(true),
        allow_frame_changes: Some(true),
        ..EditScope::default()
    }
}

/// The document after a batch that must succeed.
pub fn apply(doc: &PixelDocument, ops: Value, scope: &EditScope) -> PixelDocument {
    apply_operations(doc, &operations(ops), scope, None)
        .expect("operations apply")
        .document
}

/// Raster of a layer in a frame, addressed by position in the document's lists.
pub fn cel(doc: &PixelDocument, layer: usize, frame: usize) -> Vec<u8> {
    doc.frames[frame].cels[&doc.layers[layer].id].clone()
}

pub fn set_cel(doc: &mut PixelDocument, layer: usize, pixels: Vec<u8>, frame: usize) {
    let id = doc.layers[layer].id.clone();
    doc.frames[frame].cels.insert(id, pixels);
}

/// A decoded 8-bit RGBA PNG.
#[derive(Debug)]
pub struct Png {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

impl Png {
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        let at = ((y * self.width + x) * 4) as usize;
        [
            self.data[at],
            self.data[at + 1],
            self.data[at + 2],
            self.data[at + 3],
        ]
    }
}

/// Reads the 8-bit RGBA files the renderers write.
pub fn read_png(bytes: &[u8]) -> Png {
    let decoder = png::Decoder::new(std::io::Cursor::new(bytes));
    let mut reader = decoder.read_info().expect("PNG header");
    let mut data = vec![0; reader.output_buffer_size().expect("PNG size")];
    let info = reader.next_frame(&mut data).expect("PNG pixels");
    assert_eq!(
        (info.color_type, info.bit_depth),
        (png::ColorType::Rgba, png::BitDepth::Eight)
    );
    data.truncate(info.buffer_size());
    Png {
        width: info.width,
        height: info.height,
        data,
    }
}

/// An RGBA PNG of the given pixels.
pub fn png_bytes(width: u32, height: u32, pixels: &[[u8; 4]]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().expect("PNG header");
    writer
        .write_image_data(&pixels.concat())
        .expect("PNG pixels");
    writer.finish().expect("PNG end");
    out
}

/// The error of a result that must fail.
pub fn error<T: std::fmt::Debug>(result: AppResult<T>) -> AppError {
    result.expect_err("the call must fail")
}

/// The call must fail with this code.
pub fn assert_code<T: std::fmt::Debug>(result: AppResult<T>, code: &str) {
    assert_eq!(error(result).code, code);
}

/// The call must fail with a message that contains the text.
pub fn assert_message<T: std::fmt::Debug>(result: AppResult<T>, text: &str) {
    let error = error(result);
    assert!(
        error.message.contains(text),
        "{:?} does not contain {text:?}",
        error.message
    );
}

fn json_matches(actual: &Value, expected: &Value, subset: bool, path: &str) -> Result<(), String> {
    match (actual, expected) {
        (Value::Object(actual), Value::Object(expected)) => {
            if !subset && let Some(extra) = actual.keys().find(|key| !expected.contains_key(*key)) {
                return Err(format!("{path}.{extra} is not expected"));
            }
            for (key, value) in expected {
                let found = actual
                    .get(key)
                    .ok_or_else(|| format!("{path}.{key} is missing"))?;
                json_matches(found, value, subset, &format!("{path}.{key}"))?;
            }
            Ok(())
        }
        (Value::Array(actual), Value::Array(expected)) => {
            if actual.len() != expected.len() {
                return Err(format!(
                    "{path} has {} entries instead of {}",
                    actual.len(),
                    expected.len()
                ));
            }
            actual
                .iter()
                .zip(expected)
                .enumerate()
                .try_for_each(|(i, (actual, expected))| {
                    json_matches(actual, expected, subset, &format!("{path}[{i}]"))
                })
        }
        // 2 and 2.0 are the same JSON number.
        (Value::Number(actual), Value::Number(expected))
            if actual.as_f64() == expected.as_f64() =>
        {
            Ok(())
        }
        _ if actual == expected => Ok(()),
        _ => Err(format!("{path}: {actual} instead of {expected}")),
    }
}

/// Every expected property matches; objects may hold more.
pub fn assert_match(actual: &Value, expected: &Value) {
    if let Err(problem) = json_matches(actual, expected, true, "$") {
        panic!("{problem}\nactual: {actual}");
    }
}

/// Both values are equal.
pub fn assert_json(actual: &Value, expected: &Value) {
    if let Err(problem) = json_matches(actual, expected, false, "$") {
        panic!("{problem}\nactual: {actual}");
    }
}
