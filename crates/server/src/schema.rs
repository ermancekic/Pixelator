//! Request schemas. One definition checks and normalizes a request (trimmed texts, defaults, whole numbers), names the
//! path of everything wrong in it, and produces the JSON Schema that MCP clients see.
use std::ops::{Bound, RangeBounds};

use pixelator_engine::json::{MAX_SAFE_INTEGER, number_value};
use regex::Regex;
use serde_json::{Map, Value, json};

mod check;
mod json_schema;

use check::Check;
pub use check::{Issue, PathSegment};

/// Inclusive bounds of a number, a text length or a list length.
#[derive(Clone, Copy, Debug)]
struct Limits<T> {
    min: Option<T>,
    max: Option<T>,
}

impl<T: Copy + PartialOrd> Limits<T> {
    fn new(range: impl RangeBounds<T>) -> Self {
        let inclusive = |bound: Bound<&T>| match bound {
            Bound::Included(limit) => Some(*limit),
            Bound::Unbounded => None,
            Bound::Excluded(_) => panic!("limits are inclusive"),
        };
        Limits {
            min: inclusive(range.start_bound()),
            max: inclusive(range.end_bound()),
        }
    }

    fn allow(&self, value: T) -> bool {
        self.min.is_none_or(|min| value >= min) && self.max.is_none_or(|max| value <= max)
    }
}

/// "a list" or "a list of 1 to 64 items".
fn counted(what: &str, limits: &Limits<usize>, unit: &str) -> String {
    match (limits.min, limits.max) {
        (None, None) => what.into(),
        (Some(min), None) => format!("{what} of at least {min} {unit}"),
        (None, Some(max)) => format!("{what} of at most {max} {unit}"),
        (Some(min), Some(max)) if min == max => format!("{what} of {min} {unit}"),
        (Some(min), Some(max)) => format!("{what} of {min} to {max} {unit}"),
    }
}

#[derive(Clone, Debug)]
enum Kind {
    Text {
        trim: bool,
        length: Limits<usize>,
        /// A pattern and how an error names what it accepts.
        pattern: Option<(Regex, &'static str)>,
    },
    Number {
        whole: bool,
        range: Limits<f64>,
    },
    Boolean,
    Literal(Value),
    Choice(Vec<&'static str>),
    List {
        item: Box<Schema>,
        length: Limits<usize>,
    },
    Tuple(Vec<Schema>),
    /// Fields other than these are refused.
    Object(Vec<(&'static str, Schema)>),
    Record(Box<Schema>),
    /// Object schemas that a literal field tells apart.
    Tagged {
        tag: &'static str,
        options: Vec<Schema>,
    },
    Union(Vec<Schema>),
    Nullable(Box<Schema>),
    Any,
}

#[derive(Clone, Debug)]
pub struct Schema {
    kind: Kind,
    description: Option<&'static str>,
    /// Whether an object may leave this field out.
    optional: bool,
    /// What an object holds when this field is left out.
    default: Option<Value>,
    /// Whether the JSON Schema leaves the length of a text out; it is checked all the same.
    unlisted_length: bool,
}

fn schema(kind: Kind) -> Schema {
    Schema {
        kind,
        description: None,
        optional: false,
        default: None,
        unlisted_length: false,
    }
}

/// A text with a length in UTF-16 units, which is how the editor counts.
pub fn text(length: impl RangeBounds<usize>) -> Schema {
    schema(Kind::Text {
        trim: false,
        length: Limits::new(length),
        pattern: None,
    })
}
/// A text without the whitespace around it.
pub fn trimmed(length: impl RangeBounds<usize>) -> Schema {
    schema(Kind::Text {
        trim: true,
        length: Limits::new(length),
        pattern: None,
    })
}
/// A text that matches a pattern; expected names in an error what the pattern accepts.
pub fn pattern(source: &str, expected: &'static str) -> Schema {
    schema(Kind::Text {
        trim: false,
        length: Limits::new(..),
        pattern: Some((Regex::new(source).expect("valid pattern"), expected)),
    })
}
pub fn number(range: impl RangeBounds<f64>) -> Schema {
    schema(Kind::Number {
        whole: false,
        range: Limits::new(range),
    })
}
/// A whole number that a 64-bit float holds exactly.
pub fn int(range: impl RangeBounds<i64>) -> Schema {
    let range = Limits::new(range);
    schema(Kind::Number {
        whole: true,
        range: Limits {
            min: Some(range.min.map_or(-MAX_SAFE_INTEGER, |min| min as f64)),
            max: Some(range.max.map_or(MAX_SAFE_INTEGER, |max| max as f64)),
        },
    })
}
pub fn boolean() -> Schema {
    schema(Kind::Boolean)
}
pub fn literal(value: impl Into<Value>) -> Schema {
    schema(Kind::Literal(value.into()))
}
pub fn choice(options: impl IntoIterator<Item = &'static str>) -> Schema {
    schema(Kind::Choice(options.into_iter().collect()))
}
pub fn list(item: Schema, length: impl RangeBounds<usize>) -> Schema {
    schema(Kind::List {
        item: Box::new(item),
        length: Limits::new(length),
    })
}
pub fn tuple(items: Vec<Schema>) -> Schema {
    schema(Kind::Tuple(items))
}
pub fn object(fields: Vec<(&'static str, Schema)>) -> Schema {
    schema(Kind::Object(fields))
}
pub fn record(value: Schema) -> Schema {
    schema(Kind::Record(Box::new(value)))
}
pub fn tagged(tag: &'static str, options: Vec<Schema>) -> Schema {
    schema(Kind::Tagged { tag, options })
}
pub fn union(options: Vec<Schema>) -> Schema {
    schema(Kind::Union(options))
}
pub fn any() -> Schema {
    schema(Kind::Any)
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
    pub fn default(mut self, value: impl Into<Value>) -> Self {
        self.default = Some(value.into());
        self
    }
    /// Leaves the length of a text out of the JSON Schema, for limits that nobody meets in practice.
    pub fn unlisted_length(mut self) -> Self {
        self.unlisted_length = true;
        self
    }
    pub fn nullable(self) -> Self {
        schema(Kind::Nullable(Box::new(self)))
    }
    /// An object schema with more fields.
    pub fn extend(mut self, more: Vec<(&'static str, Schema)>) -> Self {
        if let Kind::Object(fields) = &mut self.kind {
            fields.extend(more);
        }
        self
    }
    /// An object schema without a field.
    pub fn omit(mut self, name: &str) -> Self {
        if let Kind::Object(fields) = &mut self.kind {
            fields.retain(|(field, _)| *field != name);
        }
        self
    }

    fn fields(&self) -> &[(&'static str, Schema)] {
        match &self.kind {
            Kind::Object(fields) => fields,
            _ => &[],
        }
    }

    /// The literal that marks an object as this option of a tagged union.
    fn tag_value(&self, tag: &str) -> Option<&Value> {
        self.fields()
            .iter()
            .find_map(|(name, field)| match &field.kind {
                Kind::Literal(value) if *name == tag => Some(value),
                _ => None,
            })
    }

    /// The normalized value, or what is wrong with it in the order of the schema.
    pub fn parse(&self, value: &Value) -> Result<Value, Vec<Issue>> {
        let mut check = Check::default();
        check.value(self, value).ok_or(check.issues)
    }

    /// Like parse, for an object whose fields come from a query. A query holds only text, so numbers are read where
    /// a field expects one, and no field may come twice.
    pub fn parse_query(&self, query: &str) -> Result<Value, Vec<Issue>> {
        let mut values = Map::new();
        for (key, text) in form_urlencoded::parse(query.as_bytes()) {
            if values.contains_key(&*key) {
                return Err(vec![Issue {
                    path: vec![PathSegment::Key(key.into_owned())],
                    message: "expected one value, received several".into(),
                }]);
            }
            let numeric = self
                .fields()
                .iter()
                .any(|(name, field)| *name == key && matches!(field.kind, Kind::Number { .. }));
            let number = text.parse::<f64>().ok();
            let value = match number.filter(|number| numeric && number.is_finite()) {
                Some(number) => number_value(number),
                None => Value::from(text),
            };
            values.insert(key.into_owned(), value);
        }
        self.parse(&Value::Object(values))
    }

    /// What an error says a value has to be.
    fn expected(&self) -> String {
        match &self.kind {
            Kind::Text {
                pattern: Some((_, expected)),
                ..
            } => expected.to_string(),
            Kind::Text { length, .. } => counted("text", length, "characters"),
            Kind::Number { whole, range } => {
                let what = if *whole { "a whole number" } else { "a number" };
                match (range.min, range.max) {
                    (None, None) => what.into(),
                    (Some(min), None) => format!("{what} of at least {min}"),
                    (None, Some(max)) => format!("{what} of at most {max}"),
                    (Some(min), Some(max)) => format!("{what} from {min} to {max}"),
                }
            }
            Kind::Boolean => "true or false".into(),
            Kind::Literal(value) => value.to_string(),
            Kind::Choice(options) => one_of(options.iter().map(|option| json!(option))),
            Kind::List { length, .. } => counted("a list", length, "items"),
            Kind::Tuple(items) => format!("a list of {} items", items.len()),
            Kind::Object(_) | Kind::Record(_) | Kind::Tagged { .. } => "an object".into(),
            Kind::Union(options) => {
                let options: Vec<_> = options.iter().map(Schema::expected).collect();
                options.join(" or ")
            }
            Kind::Nullable(inner) => format!("{} or null", inner.expected()),
            Kind::Any => "a value".into(),
        }
    }
}

fn one_of(options: impl Iterator<Item = Value>) -> String {
    let options: Vec<_> = options.map(|option| option.to_string()).collect();
    format!("one of {}", options.join(", "))
}
