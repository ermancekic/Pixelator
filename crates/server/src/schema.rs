//! Input schemas in the style of zod, which the TypeScript service used: one definition validates and normalizes a
//! request (trimmed strings, defaults, unknown keys) with zod's issue messages, and produces the JSON Schema that MCP
//! clients see. Messages match zod 4 word for word, because agents and the editor read them.
use std::sync::OnceLock;

use regex::Regex;
use serde_json::{Map, Value, json};

pub const MAX_SAFE_INTEGER: f64 = 9_007_199_254_740_991.0;

#[derive(Clone, Debug, PartialEq)]
pub enum PathSegment {
    Key(String),
    Index(usize),
}

impl std::fmt::Display for PathSegment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PathSegment::Key(key) => f.write_str(key),
            PathSegment::Index(index) => write!(f, "{index}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub code: &'static str,
    pub path: Vec<PathSegment>,
    pub message: String,
    /// Checks such as a minimum length let parsing continue; type errors abort the value.
    pub continues: bool,
}

impl Issue {
    pub fn path_text(&self) -> String {
        self.path
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join(".")
    }
}

/// How the service reports a rejected request: every issue as "path: message", joined by "; ".
pub fn public_message(issues: &[Issue]) -> String {
    issues
        .iter()
        .map(|issue| format!("{}: {}", issue.path_text(), issue.message))
        .collect::<Vec<_>>()
        .join("; ")
}

/// How the MCP SDK reported invalid tool arguments: a path only when there is one, joined by ", ".
pub fn tool_message(issues: &[Issue]) -> String {
    issues
        .iter()
        .map(|issue| {
            if issue.path.is_empty() {
                issue.message.clone()
            } else {
                format!("{}: {}", issue.path_text(), issue.message)
            }
        })
        .collect::<Vec<_>>()
        .join(", ")
}

/// A number as JavaScript prints it.
pub fn js_number_text(value: f64) -> String {
    if value.is_nan() {
        "NaN".into()
    } else if value.is_infinite() {
        if value > 0.0 {
            "Infinity".into()
        } else {
            "-Infinity".into()
        }
    } else if value.fract() == 0.0 && value.abs() < 1e21 {
        format!("{}", value as i128)
    } else {
        let text = format!("{value}");
        text
    }
}

fn received(value: Option<&Value>) -> String {
    match value {
        None => "undefined".into(),
        Some(Value::Null) => "null".into(),
        Some(Value::Bool(_)) => "boolean".into(),
        Some(Value::Number(_)) => "number".into(),
        Some(Value::String(_)) => "string".into(),
        Some(Value::Array(_)) => "array".into(),
        Some(Value::Object(_)) => "object".into(),
    }
}

#[derive(Clone, Debug)]
enum StringCheck {
    Min(usize),
    Max(usize),
    Pattern {
        source: &'static str,
        message: Option<&'static str>,
    },
    DateTime,
}

#[derive(Clone, Debug)]
enum Kind {
    String {
        trim: bool,
        checks: Vec<StringCheck>,
    },
    Number {
        int: bool,
        min: Option<f64>,
        max: Option<f64>,
        coerce: bool,
    },
    Boolean,
    Literal(Value),
    Enum(Vec<&'static str>),
    Array {
        item: Box<Schema>,
        min: Option<usize>,
        max: Option<usize>,
        exact: Option<usize>,
    },
    Tuple(Vec<Schema>),
    Object(ObjectSchema),
    Record(Box<Schema>),
    Union(Vec<Schema>),
    /// Every option is an object schema (with its own description) holding the key as a literal.
    Discriminated {
        key: &'static str,
        options: Vec<Schema>,
    },
    Nullable(Box<Schema>),
    Unknown,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum UnknownKeys {
    Strict,
    Strip,
}

#[derive(Clone, Debug)]
pub struct Field {
    pub name: &'static str,
    pub schema: Schema,
    pub optional: bool,
    pub default: Option<Value>,
}

type Refinement = fn(&Map<String, Value>) -> Option<&'static str>;

#[derive(Clone, Debug)]
pub struct ObjectSchema {
    pub fields: Vec<Field>,
    pub unknown: UnknownKeys,
    refine: Option<Refinement>,
}

impl ObjectSchema {
    fn field_mut(&mut self, name: &str) -> Option<&mut Field> {
        self.fields.iter_mut().find(|field| field.name == name)
    }
}

#[derive(Clone, Debug)]
pub struct Schema {
    kind: Kind,
    description: Option<&'static str>,
    /// Set by .optional() on a field schema; object() reads it.
    optional: bool,
    default: Option<Value>,
}

fn schema(kind: Kind) -> Schema {
    Schema {
        kind,
        description: None,
        optional: false,
        default: None,
    }
}

pub fn string() -> Schema {
    schema(Kind::String {
        trim: false,
        checks: Vec::new(),
    })
}
pub fn number() -> Schema {
    schema(Kind::Number {
        int: false,
        min: None,
        max: None,
        coerce: false,
    })
}
pub fn int() -> Schema {
    schema(Kind::Number {
        int: true,
        min: None,
        max: None,
        coerce: false,
    })
}
pub fn boolean() -> Schema {
    schema(Kind::Boolean)
}
pub fn literal(value: impl Into<Value>) -> Schema {
    schema(Kind::Literal(value.into()))
}
pub fn enumeration(values: &[&'static str]) -> Schema {
    schema(Kind::Enum(values.to_vec()))
}
pub fn array(item: Schema) -> Schema {
    schema(Kind::Array {
        item: Box::new(item),
        min: None,
        max: None,
        exact: None,
    })
}
pub fn tuple(items: Vec<Schema>) -> Schema {
    schema(Kind::Tuple(items))
}
pub fn record(value: Schema) -> Schema {
    schema(Kind::Record(Box::new(value)))
}
pub fn union(options: Vec<Schema>) -> Schema {
    schema(Kind::Union(options))
}
pub fn unknown() -> Schema {
    schema(Kind::Unknown)
}
/// A strict object (zod's .strict()): unknown keys are rejected.
pub fn object(fields: Vec<(&'static str, Schema)>) -> Schema {
    schema(Kind::Object(ObjectSchema {
        fields: fields
            .into_iter()
            .map(|(name, mut schema)| {
                let optional = schema.optional;
                let default = schema.default.take();
                schema.optional = false;
                Field {
                    name,
                    schema,
                    optional,
                    default,
                }
            })
            .collect(),
        unknown: UnknownKeys::Strict,
        refine: None,
    }))
}
pub fn discriminated(key: &'static str, options: Vec<Schema>) -> Schema {
    assert!(
        options
            .iter()
            .all(|option| matches!(option.kind, Kind::Object(_))),
        "discriminated union options must be objects"
    );
    schema(Kind::Discriminated { key, options })
}

impl Schema {
    pub fn describe(mut self, text: &'static str) -> Self {
        self.description = Some(text);
        self
    }
    pub fn optional(mut self) -> Self {
        self.optional = true;
        self
    }
    pub fn default_value(mut self, value: impl Into<Value>) -> Self {
        self.default = Some(value.into());
        self
    }
    pub fn nullable(self) -> Self {
        let description = self.description;
        let optional = self.optional;
        let mut inner = self;
        inner.optional = false;
        Schema {
            kind: Kind::Nullable(Box::new(inner)),
            description,
            optional,
            default: None,
        }
    }
    pub fn trim(mut self) -> Self {
        if let Kind::String { trim, .. } = &mut self.kind {
            *trim = true;
        }
        self
    }
    fn string_check(mut self, check: StringCheck) -> Self {
        if let Kind::String { checks, .. } = &mut self.kind {
            checks.push(check);
        }
        self
    }
    pub fn regex(self, source: &'static str) -> Self {
        self.string_check(StringCheck::Pattern {
            source,
            message: None,
        })
    }
    pub fn regex_message(self, source: &'static str, message: &'static str) -> Self {
        self.string_check(StringCheck::Pattern {
            source,
            message: Some(message),
        })
    }
    pub fn datetime(self) -> Self {
        self.string_check(StringCheck::DateTime)
    }
    /// Minimum string length, array length or number.
    pub fn min(mut self, value: impl Into<f64>) -> Self {
        let value = value.into();
        match &mut self.kind {
            Kind::String { checks, .. } => checks.push(StringCheck::Min(value as usize)),
            Kind::Number { min, .. } => *min = Some(value),
            Kind::Array { min, .. } => *min = Some(value as usize),
            _ => {}
        }
        self
    }
    pub fn max(mut self, value: impl Into<f64>) -> Self {
        let value = value.into();
        match &mut self.kind {
            Kind::String { checks, .. } => checks.push(StringCheck::Max(value as usize)),
            Kind::Number { max, .. } => *max = Some(value),
            Kind::Array { max, .. } => *max = Some(value as usize),
            _ => {}
        }
        self
    }
    pub fn length(mut self, value: usize) -> Self {
        if let Kind::Array { exact, .. } = &mut self.kind {
            *exact = Some(value);
        }
        self
    }
    /// Like zod's z.coerce.number(): strings from a query are read as JavaScript's Number() reads them.
    pub fn coerce(mut self) -> Self {
        if let Kind::Number { coerce, .. } = &mut self.kind {
            *coerce = true;
        }
        self
    }
    pub fn strip_unknown(mut self) -> Self {
        if let Kind::Object(object) = &mut self.kind {
            object.unknown = UnknownKeys::Strip;
        }
        self
    }
    pub fn refine(mut self, check: Refinement) -> Self {
        if let Kind::Object(object) = &mut self.kind {
            object.refine = Some(check);
        }
        self
    }
    /// zod's .extend(): more fields, replacing fields of the same name.
    pub fn extend(mut self, fields: Vec<(&'static str, Schema)>) -> Self {
        let Kind::Object(object) = &mut self.kind else {
            panic!("extend needs an object")
        };
        let Kind::Object(added) = self::object(fields).kind else {
            unreachable!()
        };
        for field in added.fields {
            match object.field_mut(field.name) {
                Some(existing) => *existing = field,
                None => object.fields.push(field),
            }
        }
        self
    }
    /// zod's .omit().
    pub fn omit(mut self, names: &[&str]) -> Self {
        if let Kind::Object(object) = &mut self.kind {
            object.fields.retain(|field| !names.contains(&field.name));
        }
        self
    }

    /// Validates and normalizes a value; Err holds every issue in zod's order.
    pub fn parse(&self, value: Value) -> Result<Value, Vec<Issue>> {
        self.parse_detailed(value).map_err(|(issues, _)| issues)
    }

    /// Keep successfully parsed fields (such as the operation name) for error reporting without copying the input.
    pub(crate) fn parse_detailed(&self, value: Value) -> Result<Value, (Vec<Issue>, Value)> {
        let mut issues = Vec::new();
        let mut path = Vec::new();
        let result = self
            .run(Some(value), &mut path, &mut issues)
            .unwrap_or(Value::Null);
        if issues.is_empty() {
            Ok(result)
        } else {
            Err((issues, result))
        }
    }

    fn expected_name(&self) -> &'static str {
        match &self.kind {
            Kind::String { .. } => "string",
            Kind::Number { .. } => "number",
            Kind::Boolean => "boolean",
            Kind::Array { .. } => "array",
            Kind::Tuple(_) => "tuple",
            Kind::Object(_) | Kind::Discriminated { .. } => "object",
            Kind::Record(_) => "record",
            _ => "value",
        }
    }

    fn type_issue(&self, value: Option<&Value>, path: &[PathSegment], issues: &mut Vec<Issue>) {
        issues.push(Issue {
            code: "invalid_type",
            path: path.to_vec(),
            message: format!(
                "Invalid input: expected {}, received {}",
                self.expected_name(),
                received(value)
            ),
            continues: false,
        });
    }

    fn run(
        &self,
        value: Option<Value>,
        path: &mut Vec<PathSegment>,
        issues: &mut Vec<Issue>,
    ) -> Option<Value> {
        match &self.kind {
            Kind::Unknown => value,
            Kind::Nullable(inner) => match value {
                Some(Value::Null) => Some(Value::Null),
                other => inner.run(other, path, issues),
            },
            Kind::String { trim, checks } => {
                let Some(Value::String(mut text)) = value else {
                    self.type_issue(value.as_ref(), path, issues);
                    return None;
                };
                if *trim {
                    text = text.trim().to_string();
                }
                let length = text.encode_utf16().count();
                for check in checks {
                    let failed = match check {
                        StringCheck::Min(min) if length < *min => Some((
                            "too_small",
                            format!("Too small: expected string to have >={min} characters"),
                        )),
                        StringCheck::Max(max) if length > *max => Some((
                            "too_big",
                            format!("Too big: expected string to have <={max} characters"),
                        )),
                        StringCheck::Pattern { source, message }
                            if !pattern(source).is_match(&text) =>
                        {
                            Some((
                                "invalid_format",
                                message.map(str::to_string).unwrap_or_else(|| {
                                    format!("Invalid string: must match pattern /{source}/")
                                }),
                            ))
                        }
                        StringCheck::DateTime if !datetime_pattern().is_match(&text) => {
                            Some(("invalid_format", "Invalid ISO datetime".to_string()))
                        }
                        _ => None,
                    };
                    if let Some((code, message)) = failed {
                        issues.push(Issue {
                            code,
                            path: path.clone(),
                            message,
                            continues: true,
                        });
                    }
                }
                Some(Value::String(text))
            }
            Kind::Number {
                int,
                min,
                max,
                coerce,
            } => {
                let number = match &value {
                    Some(Value::Number(number)) => number.as_f64(),
                    Some(Value::String(text)) if *coerce => Some(js_number_from_str(text)),
                    _ => None,
                };
                let Some(number) = number else {
                    self.type_issue(value.as_ref(), path, issues);
                    return None;
                };
                if !number.is_finite() {
                    issues.push(Issue {
                        code: "invalid_type",
                        path: path.clone(),
                        message: format!(
                            "Invalid input: expected number, received {}",
                            js_number_text(number)
                        ),
                        continues: false,
                    });
                    return None;
                }
                if *int {
                    if number.fract() != 0.0 {
                        issues.push(Issue {
                            code: "invalid_type",
                            path: path.clone(),
                            message: "Invalid input: expected int, received number".into(),
                            continues: false,
                        });
                        return None;
                    }
                    if number > MAX_SAFE_INTEGER {
                        issues.push(Issue {
                            code: "too_big",
                            path: path.clone(),
                            message: "Too big: expected int to be <=9007199254740991".into(),
                            continues: false,
                        });
                        return None;
                    }
                    if number < -MAX_SAFE_INTEGER {
                        issues.push(Issue {
                            code: "too_small",
                            path: path.clone(),
                            message: "Too small: expected int to be >=-9007199254740991".into(),
                            continues: false,
                        });
                        return None;
                    }
                }
                if let Some(min) = min
                    && number < *min
                {
                    issues.push(Issue {
                        code: "too_small",
                        path: path.clone(),
                        message: format!(
                            "Too small: expected number to be >={}",
                            js_number_text(*min)
                        ),
                        continues: true,
                    });
                }
                if let Some(max) = max
                    && number > *max
                {
                    issues.push(Issue {
                        code: "too_big",
                        path: path.clone(),
                        message: format!(
                            "Too big: expected number to be <={}",
                            js_number_text(*max)
                        ),
                        continues: true,
                    });
                }
                // Whole numbers become integers (3.0 reads as 3, like JavaScript), so typed fields can take them.
                Some(match value {
                    Some(Value::Number(original))
                        if !*int && original.as_f64().is_some_and(|value| value.fract() != 0.0) =>
                    {
                        Value::Number(original)
                    }
                    _ => number_value(number),
                })
            }
            Kind::Boolean => match value {
                Some(Value::Bool(flag)) => Some(Value::Bool(flag)),
                other => {
                    self.type_issue(other.as_ref(), path, issues);
                    None
                }
            },
            Kind::Literal(expected) => {
                if value
                    .as_ref()
                    .is_some_and(|value| same_literal(value, expected))
                {
                    value
                } else {
                    issues.push(Issue {
                        code: "invalid_value",
                        path: path.clone(),
                        message: format!("Invalid input: expected {}", literal_text(expected)),
                        continues: false,
                    });
                    None
                }
            }
            Kind::Enum(options) => match &value {
                Some(Value::String(text)) if options.contains(&text.as_str()) => value,
                _ => {
                    let list = options
                        .iter()
                        .map(|option| format!("\"{option}\""))
                        .collect::<Vec<_>>()
                        .join("|");
                    issues.push(Issue {
                        code: "invalid_value",
                        path: path.clone(),
                        message: format!("Invalid option: expected one of {list}"),
                        continues: false,
                    });
                    None
                }
            },
            Kind::Array {
                item,
                min,
                max,
                exact,
            } => {
                let Some(Value::Array(items)) = value else {
                    self.type_issue(value.as_ref(), path, issues);
                    return None;
                };
                let length = items.len();
                if let Some(max) = max
                    && length > *max
                {
                    issues.push(Issue {
                        code: "too_big",
                        path: path.clone(),
                        message: format!("Too big: expected array to have <={max} items"),
                        continues: true,
                    });
                    return None;
                }
                if let Some(exact) = exact
                    && length > *exact
                {
                    issues.push(Issue {
                        code: "too_big",
                        path: path.clone(),
                        message: format!("Too big: expected array to have exactly {exact} items"),
                        continues: true,
                    });
                    return None;
                }
                let mut output = Vec::with_capacity(length);
                for (index, element) in items.into_iter().enumerate() {
                    path.push(PathSegment::Index(index));
                    let parsed = item.run(Some(element), path, issues);
                    path.pop();
                    output.push(parsed.unwrap_or(Value::Null));
                }
                if let Some(min) = min
                    && length < *min
                {
                    issues.push(Issue {
                        code: "too_small",
                        path: path.clone(),
                        message: format!("Too small: expected array to have >={min} items"),
                        continues: true,
                    });
                }
                if let Some(exact) = exact
                    && length < *exact
                {
                    issues.push(Issue {
                        code: "too_small",
                        path: path.clone(),
                        message: format!("Too small: expected array to have exactly {exact} items"),
                        continues: true,
                    });
                }
                Some(Value::Array(output))
            }
            Kind::Tuple(schemas) => {
                let Some(Value::Array(items)) = value else {
                    self.type_issue(value.as_ref(), path, issues);
                    return None;
                };
                if items.len() < schemas.len() {
                    issues.push(Issue {
                        code: "too_small",
                        path: path.clone(),
                        message: format!(
                            "Too small: expected array to have >={} items",
                            schemas.len()
                        ),
                        continues: true,
                    });
                    return None;
                }
                if items.len() > schemas.len() {
                    issues.push(Issue {
                        code: "too_big",
                        path: path.clone(),
                        message: format!(
                            "Too big: expected array to have <={} items",
                            schemas.len()
                        ),
                        continues: true,
                    });
                }
                let mut output = Vec::with_capacity(schemas.len());
                for (index, (element, schema)) in items.into_iter().zip(schemas).enumerate() {
                    path.push(PathSegment::Index(index));
                    output.push(
                        schema
                            .run(Some(element), path, issues)
                            .unwrap_or(Value::Null),
                    );
                    path.pop();
                }
                Some(Value::Array(output))
            }
            Kind::Record(inner) => {
                let Some(Value::Object(entries)) = value else {
                    self.type_issue(value.as_ref(), path, issues);
                    return None;
                };
                let mut output = Map::with_capacity(entries.len());
                for (key, element) in entries {
                    path.push(PathSegment::Key(key.clone()));
                    let parsed = inner.run(Some(element), path, issues);
                    path.pop();
                    output.insert(key, parsed.unwrap_or(Value::Null));
                }
                Some(Value::Object(output))
            }
            Kind::Object(object) => match value {
                Some(Value::Object(entries)) => Some(run_object(object, entries, path, issues)),
                other => {
                    self.type_issue(other.as_ref(), path, issues);
                    None
                }
            },
            Kind::Discriminated { key, options } => {
                let Some(Value::Object(entries)) = value else {
                    self.type_issue(value.as_ref(), path, issues);
                    return None;
                };
                let tag = entries.get(*key);
                let objects = options.iter().filter_map(|option| match &option.kind {
                    Kind::Object(object) => Some(object),
                    _ => None,
                });
                let chosen = objects.clone().find(|option| {
                    option.fields.iter().any(|field| field.name == *key && matches!(&field.schema.kind, Kind::Literal(expected) if tag.is_some_and(|tag| same_literal(tag, expected))))
                });
                match chosen {
                    Some(option) => Some(run_object(option, entries, path, issues)),
                    None => {
                        let expected = objects
                            .filter_map(|option| {
                                option.fields.iter().find(|field| field.name == *key)
                            })
                            .filter_map(|field| match &field.schema.kind {
                                Kind::Literal(Value::String(text)) => Some(format!("'{text}'")),
                                Kind::Literal(other) => Some(format!("'{other}'")),
                                _ => None,
                            })
                            .collect::<Vec<_>>()
                            .join(" | ");
                        let mut at = path.clone();
                        at.push(PathSegment::Key(key.to_string()));
                        issues.push(Issue {
                            code: "invalid_union",
                            path: at,
                            message: format!("Invalid discriminator value. Expected {expected}"),
                            continues: false,
                        });
                        None
                    }
                }
            }
            Kind::Union(options) => {
                let mut results = Vec::with_capacity(options.len());
                for option in options {
                    let mut own = Vec::new();
                    let parsed = option.run(value.clone(), path, &mut own);
                    if own.is_empty() {
                        return parsed;
                    }
                    results.push(own);
                }
                let mut continuing = results
                    .into_iter()
                    .filter(|own| own.iter().all(|issue| issue.continues))
                    .collect::<Vec<_>>();
                if continuing.len() == 1 {
                    issues.append(&mut continuing[0]);
                } else {
                    issues.push(Issue {
                        code: "invalid_union",
                        path: path.clone(),
                        message: "Invalid input".into(),
                        continues: false,
                    });
                }
                None
            }
        }
    }

    /// The JSON Schema (draft 2020-12) of this schema, as MCP clients see a tool's input.
    pub fn json_schema(&self) -> Value {
        let mut schema = self.json_schema_inner();
        if let Value::Object(map) = &mut schema {
            let mut ordered = Map::new();
            if let Some(kind) = map.remove("type") {
                ordered.insert("type".into(), kind);
            }
            ordered.insert(
                "$schema".into(),
                json!("https://json-schema.org/draft/2020-12/schema"),
            );
            ordered.extend(std::mem::take(map));
            return Value::Object(ordered);
        }
        schema
    }

    fn json_schema_inner(&self) -> Value {
        let mut out = Map::new();
        if let Some(description) = self.description {
            out.insert("description".into(), json!(description));
        }
        match &self.kind {
            Kind::Unknown => {}
            Kind::Nullable(inner) => {
                out.insert(
                    "anyOf".into(),
                    json!([inner.json_schema_inner(), { "type": "null" }]),
                );
            }
            Kind::String { checks, .. } => {
                out.insert("type".into(), json!("string"));
                for check in checks {
                    match check {
                        StringCheck::Min(min) => {
                            out.insert("minLength".into(), json!(min));
                        }
                        StringCheck::Max(max) => {
                            out.insert("maxLength".into(), json!(max));
                        }
                        StringCheck::Pattern { source, .. } => {
                            out.insert("pattern".into(), json!(source));
                        }
                        StringCheck::DateTime => {
                            out.insert("format".into(), json!("date-time"));
                            out.insert("pattern".into(), json!(DATETIME_SOURCE));
                        }
                    }
                }
            }
            Kind::Number { int, min, max, .. } => {
                out.insert(
                    "type".into(),
                    json!(if *int { "integer" } else { "number" }),
                );
                let low = min.or(if *int { Some(-MAX_SAFE_INTEGER) } else { None });
                let high = max.or(if *int { Some(MAX_SAFE_INTEGER) } else { None });
                if let Some(low) = low {
                    out.insert("minimum".into(), number_value(low));
                }
                if let Some(high) = high {
                    out.insert("maximum".into(), number_value(high));
                }
            }
            Kind::Boolean => {
                out.insert("type".into(), json!("boolean"));
            }
            Kind::Literal(value) => {
                out.insert(
                    "type".into(),
                    json!(if value.is_string() {
                        "string"
                    } else {
                        "number"
                    }),
                );
                out.insert("const".into(), value.clone());
            }
            Kind::Enum(options) => {
                out.insert("type".into(), json!("string"));
                out.insert("enum".into(), json!(options));
            }
            Kind::Array {
                item,
                min,
                max,
                exact,
            } => {
                if let Some(min) = exact.or(*min) {
                    out.insert("minItems".into(), json!(min));
                }
                if let Some(max) = exact.or(*max) {
                    out.insert("maxItems".into(), json!(max));
                }
                out.insert("type".into(), json!("array"));
                out.insert("items".into(), item.json_schema_inner());
            }
            Kind::Tuple(items) => {
                out.insert("type".into(), json!("array"));
                out.insert(
                    "prefixItems".into(),
                    Value::Array(items.iter().map(Schema::json_schema_inner).collect()),
                );
                out.insert("items".into(), json!(false));
                out.insert("minItems".into(), json!(items.len()));
                out.insert("maxItems".into(), json!(items.len()));
            }
            Kind::Record(inner) => {
                out.insert("type".into(), json!("object"));
                out.insert("propertyNames".into(), json!({ "type": "string" }));
                out.insert("additionalProperties".into(), inner.json_schema_inner());
            }
            Kind::Object(object) => object_json_schema(object, &mut out),
            Kind::Discriminated { options, .. } => {
                out.insert(
                    "oneOf".into(),
                    Value::Array(options.iter().map(Schema::json_schema_inner).collect()),
                );
            }
            Kind::Union(options) => {
                out.insert(
                    "anyOf".into(),
                    Value::Array(options.iter().map(Schema::json_schema_inner).collect()),
                );
            }
        }
        if let Some(default) = &self.default {
            out.insert("default".into(), default.clone());
        }
        Value::Object(out)
    }
}

fn object_json_schema(object: &ObjectSchema, out: &mut Map<String, Value>) {
    out.insert("type".into(), json!("object"));
    let mut properties = Map::new();
    let mut required = Vec::new();
    for field in &object.fields {
        let mut schema = field.schema.json_schema_inner();
        if let (Some(default), Value::Object(map)) = (&field.default, &mut schema) {
            map.insert("default".into(), default.clone());
        }
        properties.insert(field.name.into(), schema);
        if !field.optional && field.default.is_none() {
            required.push(json!(field.name));
        }
    }
    out.insert("properties".into(), Value::Object(properties));
    if !required.is_empty() {
        out.insert("required".into(), Value::Array(required));
    }
    if object.unknown == UnknownKeys::Strict {
        out.insert("additionalProperties".into(), json!(false));
    }
}

fn run_object(
    object: &ObjectSchema,
    mut entries: Map<String, Value>,
    path: &mut Vec<PathSegment>,
    issues: &mut Vec<Issue>,
) -> Value {
    let before = issues.len();
    let mut output = Map::with_capacity(object.fields.len());
    for field in &object.fields {
        match entries.shift_remove(field.name) {
            None if field.optional => {}
            None if field.default.is_some() => {
                output.insert(
                    field.name.into(),
                    field.default.clone().unwrap_or(Value::Null),
                );
            }
            given => {
                path.push(PathSegment::Key(field.name.into()));
                let parsed = field.schema.run(given, path, issues);
                path.pop();
                if let Some(parsed) = parsed {
                    output.insert(field.name.into(), parsed);
                }
            }
        }
    }
    if !entries.is_empty() {
        match object.unknown {
            UnknownKeys::Strict => {
                let keys = entries
                    .keys()
                    .map(|key| format!("\"{key}\""))
                    .collect::<Vec<_>>();
                let message = if keys.len() == 1 {
                    format!("Unrecognized key: {}", keys[0])
                } else {
                    format!("Unrecognized keys: {}", keys.join(", "))
                };
                issues.push(Issue {
                    code: "unrecognized_keys",
                    path: path.clone(),
                    message,
                    continues: false,
                });
            }
            UnknownKeys::Strip => {}
        }
    }
    if let Some(refine) = object.refine
        && issues[before..].iter().all(|issue| issue.continues)
        && let Some(message) = refine(&output)
    {
        issues.push(Issue {
            code: "custom",
            path: path.clone(),
            message: message.into(),
            continues: true,
        });
    }
    Value::Object(output)
}

fn same_literal(value: &Value, expected: &Value) -> bool {
    match (value, expected) {
        (Value::Number(a), Value::Number(b)) => a.as_f64() == b.as_f64(),
        _ => value == expected,
    }
}

fn literal_text(value: &Value) -> String {
    match value {
        Value::String(text) => format!("\"{text}\""),
        Value::Number(number) => js_number_text(number.as_f64().unwrap_or(f64::NAN)),
        other => other.to_string(),
    }
}

/// A JSON number that prints like JavaScript: whole numbers without a fraction.
pub fn number_value(number: f64) -> Value {
    if number.fract() == 0.0 && number.abs() <= MAX_SAFE_INTEGER {
        Value::from(number as i64)
    } else {
        serde_json::Number::from_f64(number)
            .map(Value::Number)
            .unwrap_or(Value::Null)
    }
}

/// JavaScript's Number(text): surrounding whitespace is ignored, "" is 0, anything unreadable is NaN.
pub fn js_number_from_str(text: &str) -> f64 {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0.0;
    }
    let (sign, body) = match trimmed.as_bytes()[0] {
        b'-' => (-1.0, &trimmed[1..]),
        b'+' => (1.0, &trimmed[1..]),
        _ => (1.0, trimmed),
    };
    if body == "Infinity" {
        return sign * f64::INFINITY;
    }
    let radix = match body.get(..2) {
        Some("0x") | Some("0X") => Some(16),
        Some("0o") | Some("0O") => Some(8),
        Some("0b") | Some("0B") => Some(2),
        _ => None,
    };
    if let Some(radix) = radix {
        // JavaScript reads no sign before a radix prefix.
        if sign < 0.0 || trimmed.starts_with('+') {
            return f64::NAN;
        }
        return u64::from_str_radix(&body[2..], radix)
            .map(|value| value as f64)
            .unwrap_or(f64::NAN);
    }
    let valid = body
        .bytes()
        .all(|byte| byte.is_ascii_digit() || matches!(byte, b'.' | b'e' | b'E' | b'+' | b'-'));
    if !valid || body.is_empty() {
        return f64::NAN;
    }
    body.parse::<f64>()
        .map(|value| sign * value)
        .unwrap_or(f64::NAN)
}

fn pattern(source: &'static str) -> &'static Regex {
    static CACHE: OnceLock<std::sync::Mutex<Vec<(&'static str, &'static Regex)>>> = OnceLock::new();
    let cache = CACHE.get_or_init(Default::default);
    let mut entries = cache
        .lock()
        .unwrap_or_else(|poisoned| poisoned.into_inner());
    if let Some((_, regex)) = entries.iter().find(|(known, _)| *known == source) {
        return regex;
    }
    let regex: &'static Regex = Box::leak(Box::new(Regex::new(source).expect("valid pattern")));
    entries.push((source, regex));
    regex
}

const DATETIME_SOURCE: &str = r"^(?:(?:\d\d[2468][048]|\d\d[13579][26]|\d\d0[48]|[02468][048]00|[13579][26]00)-02-29|\d{4}-(?:(?:0[13578]|1[02])-(?:0[1-9]|[12]\d|3[01])|(?:0[469]|11)-(?:0[1-9]|[12]\d|30)|(?:02)-(?:0[1-9]|1\d|2[0-8])))T(?:(?:[01]\d|2[0-3]):[0-5]\d:[0-5]\d(?:\.\d+)?(?:Z))$";

fn datetime_pattern() -> &'static Regex {
    static REGEX: OnceLock<Regex> = OnceLock::new();
    REGEX.get_or_init(|| Regex::new(DATETIME_SOURCE).expect("valid pattern"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn messages(schema: &Schema, value: Value) -> Vec<String> {
        match schema.parse(value) {
            Ok(_) => Vec::new(),
            Err(issues) => issues
                .iter()
                .map(|issue| format!("{}|{}", issue.path_text(), issue.message))
                .collect(),
        }
    }

    #[test]
    fn messages_follow_zod() {
        let strict = object(vec![
            ("a", string().min(1)),
            ("b", int().min(1)),
            ("c", boolean()),
        ]);
        assert_eq!(
            messages(
                &strict,
                json!({ "a": "", "b": 0.5, "c": "x", "d": 1, "e": 2 })
            ),
            vec![
                "a|Too small: expected string to have >=1 characters",
                "b|Invalid input: expected int, received number",
                "c|Invalid input: expected boolean, received string",
                r#"|Unrecognized keys: "d", "e""#,
            ]
        );
        assert_eq!(
            messages(&array(number()).max(1), json!(["x", "y"])),
            vec!["|Too big: expected array to have <=1 items"]
        );
        assert_eq!(
            messages(&array(number()).min(3), json!(["x"])),
            vec![
                "0|Invalid input: expected number, received string",
                "|Too small: expected array to have >=3 items"
            ]
        );
        assert_eq!(
            messages(&tuple(vec![number(), number()]), json!([1, "a", 3])),
            vec![
                "|Too big: expected array to have <=2 items",
                "1|Invalid input: expected number, received string"
            ]
        );
        assert_eq!(
            messages(&int(), json!(1e17)),
            vec!["|Too big: expected int to be <=9007199254740991"]
        );
        assert_eq!(
            messages(&enumeration(&["a", "b"]), json!(1)),
            vec![r#"|Invalid option: expected one of "a"|"b""#]
        );
        assert_eq!(
            messages(&literal("all"), json!("x")),
            vec![r#"|Invalid input: expected "all""#]
        );
        let union_schema = union(vec![
            literal("checker"),
            string().regex("^#[0-9a-fA-F]{6}$"),
        ]);
        assert_eq!(
            messages(&union_schema, json!("red")),
            vec!["|Invalid string: must match pattern /^#[0-9a-fA-F]{6}$/"]
        );
        assert_eq!(
            messages(&union(vec![string(), number()]), json!(true)),
            vec!["|Invalid input"]
        );
        let tagged = discriminated(
            "op",
            vec![
                object(vec![("op", literal("a")), ("x", number())]),
                object(vec![("op", literal("b"))]),
            ],
        );
        assert_eq!(
            messages(&tagged, json!({ "op": "c" })),
            vec!["op|Invalid discriminator value. Expected 'a' | 'b'"]
        );
        assert_eq!(
            messages(&tagged, json!({ "op": "a", "x": "q", "y": 2 })),
            vec![
                "x|Invalid input: expected number, received string",
                r#"|Unrecognized key: "y""#
            ]
        );
        assert_eq!(
            messages(&string().datetime(), json!("2026-12-20T12:00:00+01:00")),
            vec!["|Invalid ISO datetime"]
        );
        assert!(messages(&string().datetime(), json!("2026-12-20T12:00:00Z")).is_empty());
        assert_eq!(
            messages(&int().min(1).coerce(), json!("abc")),
            vec!["|Invalid input: expected number, received NaN"]
        );
        assert_eq!(
            object(vec![(
                "f",
                enumeration(&["png", "gif"]).default_value("png")
            )])
            .parse(json!({}))
            .unwrap(),
            json!({ "f": "png" })
        );
        assert_eq!(
            object(vec![("n", string().trim().min(1))])
                .parse(json!({ "n": "  ab " }))
                .unwrap(),
            json!({ "n": "ab" })
        );
    }
}
