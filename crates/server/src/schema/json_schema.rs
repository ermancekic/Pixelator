//! The JSON Schema that MCP clients see of a tool's input. Every agent pays for it before its first pixel, so it leaves out
//! limits that say nothing: those of a whole number without a range and the length of IDs.
use pixelator_engine::json::{MAX_SAFE_INTEGER, number_value};
use serde_json::{Map, Value, json};

use super::{Kind, Schema};

impl Schema {
    /// The JSON Schema (draft 2020-12) of an object.
    pub fn json_schema(&self) -> Value {
        let mut out = self.json_fields();
        out.shift_insert(
            1,
            "$schema".into(),
            json!("https://json-schema.org/draft/2020-12/schema"),
        );
        Value::Object(out)
    }

    fn json(&self) -> Value {
        Value::Object(self.json_fields())
    }

    fn json_fields(&self) -> Map<String, Value> {
        let mut out = Map::new();
        let mut set = |key: &str, value: Value| {
            out.insert(key.into(), value);
        };
        let all = |options: &[Schema]| options.iter().map(Schema::json).collect::<Value>();
        if let Some(description) = self.description {
            set("description", json!(description));
        }
        match &self.kind {
            Kind::Any => {}
            Kind::Nullable(inner) => set("anyOf", json!([inner.json(), { "type": "null" }])),
            Kind::Text {
                length, pattern, ..
            } => {
                set("type", json!("string"));
                if let Some(min) = length.min.filter(|_| !self.unlisted_length) {
                    set("minLength", json!(min));
                }
                if let Some(max) = length.max.filter(|_| !self.unlisted_length) {
                    set("maxLength", json!(max));
                }
                if let Some((pattern, _)) = pattern {
                    set("pattern", json!(pattern.as_str()));
                }
            }
            Kind::Number { whole, range } => {
                set("type", json!(if *whole { "integer" } else { "number" }));
                if let Some(min) = range.min.filter(|min| *min > -MAX_SAFE_INTEGER) {
                    set("minimum", number_value(min));
                }
                if let Some(max) = range.max.filter(|max| *max < MAX_SAFE_INTEGER) {
                    set("maximum", number_value(max));
                }
            }
            Kind::Boolean => set("type", json!("boolean")),
            Kind::Literal(value) => {
                let text = value.is_string();
                set("type", json!(if text { "string" } else { "number" }));
                set("const", value.clone());
            }
            Kind::Choice(options) => {
                set("type", json!("string"));
                set("enum", json!(options));
            }
            Kind::List { item, length } => {
                if let Some(min) = length.min {
                    set("minItems", json!(min));
                }
                if let Some(max) = length.max {
                    set("maxItems", json!(max));
                }
                set("type", json!("array"));
                set("items", item.json());
            }
            Kind::Tuple(items) => {
                set("type", json!("array"));
                set("prefixItems", all(items));
                set("items", json!(false));
                set("minItems", json!(items.len()));
                set("maxItems", json!(items.len()));
            }
            Kind::Object(fields) => {
                let properties = fields
                    .iter()
                    .map(|(name, field)| (name.to_string(), field.json()))
                    .collect::<Map<_, _>>();
                let required = fields
                    .iter()
                    .filter(|(_, field)| !field.optional && field.default.is_none())
                    .map(|(name, _)| *name)
                    .collect::<Vec<_>>();
                set("type", json!("object"));
                set("properties", Value::Object(properties));
                if !required.is_empty() {
                    set("required", json!(required));
                }
                set("additionalProperties", json!(false));
            }
            Kind::Record(value) => {
                set("type", json!("object"));
                set("propertyNames", json!({ "type": "string" }));
                set("additionalProperties", value.json());
            }
            Kind::Tagged { options, .. } => set("oneOf", all(options)),
            Kind::Union(options) => set("anyOf", all(options)),
        }
        if let Some(default) = &self.default {
            set("default", default.clone());
        }
        out
    }
}
