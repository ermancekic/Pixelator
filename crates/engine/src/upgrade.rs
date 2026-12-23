//! Reading documents that older versions stored.
use serde_json::{Map, Value, json};

use crate::rules::{DEFAULT_FRAME_MS, FIRST_FRAME_ID};

/// Lifts a document stored before animation support (schemaVersion 1, one raster per layer) into the frame model
/// without changing a pixel. Anything else comes back untouched.
pub fn upgrade_document(mut doc: Value) -> Value {
    if doc.get("schemaVersion").and_then(Value::as_i64) != Some(1) {
        return doc;
    }
    let Some(layers) = doc.get_mut("layers").and_then(Value::as_array_mut) else {
        return doc;
    };
    let mut cels = Map::new();
    for layer in layers.iter_mut().filter_map(Value::as_object_mut) {
        let pixels = layer.shift_remove("pixels");
        if let (Some(id), Some(pixels)) = (layer.get("id").and_then(Value::as_str), pixels) {
            cels.insert(id.to_string(), pixels);
        }
    }
    doc["schemaVersion"] = json!(2);
    doc["frames"] = json!([{ "id": FIRST_FRAME_ID, "durationMs": DEFAULT_FRAME_MS }]);
    doc["frames"][0]["cels"] = Value::Object(cels);
    doc["tags"] = json!([]);
    doc
}
