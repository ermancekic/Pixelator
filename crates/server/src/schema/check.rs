//! Checking a value against a schema.
use std::fmt::{self, Display};

use pixelator_engine::json::number_value;
use serde_json::{Map, Value, json};

use super::{Kind, Schema, one_of};

#[derive(Clone, Debug, PartialEq)]
pub enum PathSegment {
    Key(String),
    Index(usize),
}

impl Display for PathSegment {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PathSegment::Key(key) => f.write_str(key),
            PathSegment::Index(index) => write!(f, "{index}"),
        }
    }
}

/// One thing wrong with a request: where, what was expected and what came.
#[derive(Clone, Debug, PartialEq)]
pub struct Issue {
    pub path: Vec<PathSegment>,
    pub message: String,
}

impl Display for Issue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, segment) in self.path.iter().enumerate() {
            write!(f, "{}{segment}", if index == 0 { "" } else { "." })?;
        }
        let separator = if self.path.is_empty() { "" } else { ": " };
        write!(f, "{separator}{}", self.message)
    }
}

/// What an error says came instead: small values as they are, large ones by their size.
fn received(value: &Value) -> String {
    match value {
        Value::String(text) if text.chars().count() > 40 => {
            let start: String = text.chars().take(40).collect();
            format!("{}…", json!(start))
        }
        Value::Array(items) => format!("a list of {} items", items.len()),
        Value::Object(_) => "an object".into(),
        small => small.to_string(),
    }
}

/// Numbers compare by value, so 1.0 is the literal 1.
fn same(value: &Value, literal: &Value) -> bool {
    value == literal
        || value
            .as_f64()
            .is_some_and(|number| Some(number) == literal.as_f64())
}

/// A walk through a value. Each step returns the normalized value, or None after noting what is wrong.
#[derive(Default)]
pub(super) struct Check {
    path: Vec<PathSegment>,
    pub(super) issues: Vec<Issue>,
}

impl Check {
    fn issue(&mut self, message: String) {
        self.issues.push(Issue {
            path: self.path.clone(),
            message,
        });
    }

    fn refuse(&mut self, schema: &Schema, received: String) -> Option<Value> {
        self.issue(format!(
            "expected {}, received {received}",
            schema.expected()
        ));
        None
    }

    fn at<T>(&mut self, segment: PathSegment, step: impl FnOnce(&mut Self) -> T) -> T {
        self.path.push(segment);
        let result = step(self);
        self.path.pop();
        result
    }

    pub(super) fn value(&mut self, schema: &Schema, value: &Value) -> Option<Value> {
        match (&schema.kind, value) {
            (Kind::Any, _) => Some(value.clone()),
            (Kind::Nullable(_), Value::Null) => Some(Value::Null),
            (Kind::Nullable(inner), _) => self.value(inner, value),
            (
                Kind::Text {
                    trim,
                    length,
                    pattern,
                },
                Value::String(given),
            ) => {
                let text = if *trim { given.trim() } else { given };
                let count = text.encode_utf16().count();
                if !length.allow(count) {
                    self.refuse(schema, format!("{count} characters"))
                } else if pattern
                    .as_ref()
                    .is_some_and(|(pattern, _)| !pattern.is_match(text))
                {
                    self.refuse(schema, received(value))
                } else {
                    Some(Value::from(text))
                }
            }
            (Kind::Number { whole, range }, Value::Number(number)) => {
                let number = number.as_f64().unwrap_or(f64::NAN);
                if range.allow(number) && !(*whole && number.fract() != 0.0) {
                    Some(number_value(number))
                } else {
                    self.refuse(schema, received(value))
                }
            }
            (Kind::Boolean, Value::Bool(_)) => Some(value.clone()),
            (Kind::Literal(literal), _) if same(value, literal) => Some(literal.clone()),
            (Kind::Choice(options), Value::String(text)) if options.contains(&text.as_str()) => {
                Some(value.clone())
            }
            (Kind::List { item, length }, Value::Array(items)) => {
                // Items beyond the limit are not worth reading.
                if length.max.is_some_and(|max| items.len() > max) {
                    return self.refuse(schema, received(value));
                }
                let parsed = self.items(items, std::iter::repeat(item.as_ref()))?;
                if length.allow(items.len()) {
                    Some(parsed)
                } else {
                    self.refuse(schema, received(value))
                }
            }
            (Kind::Tuple(schemas), Value::Array(items)) if items.len() == schemas.len() => {
                self.items(items, schemas.iter())
            }
            (Kind::Object(fields), Value::Object(entries)) => self.object(fields, entries),
            (Kind::Record(item), Value::Object(entries)) => entries
                .iter()
                .map(|(key, value)| {
                    let segment = PathSegment::Key(key.clone());
                    let parsed = self.at(segment, |check| check.value(item, value))?;
                    Some((key.clone(), parsed))
                })
                .collect::<Option<Map<_, _>>>()
                .map(Value::Object),
            (Kind::Tagged { tag, options }, Value::Object(entries)) => {
                self.tagged(tag, options, entries)
            }
            (Kind::Union(options), _) => self.union(schema, options, value),
            _ => self.refuse(schema, received(value)),
        }
    }

    /// The list, up to the first item that is wrong: thousands of pixels can share one mistake.
    fn items<'a>(
        &mut self,
        items: &[Value],
        schemas: impl Iterator<Item = &'a Schema>,
    ) -> Option<Value> {
        let mut parsed = Vec::with_capacity(items.len());
        for (index, (item, schema)) in items.iter().zip(schemas).enumerate() {
            let segment = PathSegment::Index(index);
            parsed.push(self.at(segment, |check| check.value(schema, item))?);
        }
        Some(Value::Array(parsed))
    }

    fn object(
        &mut self,
        fields: &[(&'static str, Schema)],
        entries: &Map<String, Value>,
    ) -> Option<Value> {
        let before = self.issues.len();
        let mut parsed = Map::with_capacity(fields.len());
        for (name, field) in fields {
            let value = match (entries.get(*name), &field.default) {
                (None, Some(default)) => Some(default.clone()),
                (None, None) if field.optional => None,
                (given, _) => {
                    let segment = PathSegment::Key(name.to_string());
                    self.at(segment, |check| match given {
                        Some(value) => check.value(field, value),
                        None => check.refuse(field, "nothing".into()),
                    })
                }
            };
            if let Some(value) = value {
                parsed.insert(name.to_string(), value);
            }
        }
        let unknown = entries
            .keys()
            .filter(|key| !fields.iter().any(|(name, _)| name == key))
            .map(|key| json!(key).to_string())
            .collect::<Vec<_>>();
        if !unknown.is_empty() {
            let plural = if unknown.len() == 1 { "" } else { "s" };
            self.issue(format!("unknown field{plural} {}", unknown.join(", ")));
        }
        (self.issues.len() == before).then_some(Value::Object(parsed))
    }

    fn tagged(
        &mut self,
        tag: &'static str,
        options: &[Schema],
        entries: &Map<String, Value>,
    ) -> Option<Value> {
        let given = entries.get(tag);
        let chosen = options.iter().find(|option| {
            option
                .tag_value(tag)
                .zip(given)
                .is_some_and(|(literal, given)| same(given, literal))
        });
        if let Some(option) = chosen {
            return self.object(option.fields(), entries);
        }
        let known = one_of(
            options
                .iter()
                .filter_map(|option| option.tag_value(tag).cloned()),
        );
        let received = given.map_or("nothing".into(), received);
        self.at(PathSegment::Key(tag.into()), |check| {
            check.issue(format!("expected {known}, received {received}"));
        });
        None
    }

    fn union(&mut self, schema: &Schema, options: &[Schema], value: &Value) -> Option<Value> {
        let depth = self.path.len();
        let mut inside = None;
        for option in options {
            let mut attempt = Check {
                path: self.path.clone(),
                issues: Vec::new(),
            };
            let parsed = attempt.value(option, value);
            if parsed.is_some() {
                return parsed;
            }
            if attempt.issues.iter().all(|issue| issue.path.len() > depth) {
                inside = Some(attempt.issues);
            }
        }
        // The option whose kind fits says what is wrong inside; otherwise all of them are named.
        match inside {
            Some(issues) => {
                self.issues.extend(issues);
                None
            }
            None => self.refuse(schema, received(value)),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::schema::*;

    fn messages(schema: &Schema, value: Value) -> Vec<String> {
        schema.parse(&value).map_or_else(
            |issues| issues.iter().map(ToString::to_string).collect(),
            |_| Vec::new(),
        )
    }

    #[test]
    fn errors_name_the_path_what_was_expected_and_what_came() {
        let strict = object(vec![
            ("a", text(1..)),
            ("b", int(1..=9)),
            ("c", boolean()),
            ("missing", number(0.0..)),
        ]);
        assert_eq!(
            messages(
                &strict,
                json!({ "a": "", "b": 0.5, "c": "x", "d": 1, "e": 2 })
            ),
            [
                "a: expected text of at least 1 characters, received 0 characters",
                "b: expected a whole number from 1 to 9, received 0.5",
                r#"c: expected true or false, received "x""#,
                "missing: expected a number of at least 0, received nothing",
                r#"unknown fields "d", "e""#,
            ]
        );
        assert_eq!(
            messages(&strict, json!([])),
            ["expected an object, received a list of 0 items"]
        );
        assert_eq!(
            messages(&int(..), json!(1e17)),
            ["expected a whole number from -9007199254740991 to 9007199254740991, received 1e+17"]
        );
        assert_eq!(
            messages(&choice(["a", "b"]), json!(1)),
            [r#"expected one of "a", "b", received 1"#]
        );
        assert_eq!(
            messages(&literal("all"), json!("x")),
            [r#"expected "all", received "x""#]
        );
        assert_eq!(
            messages(&text(..=3).nullable(), json!("long")),
            ["expected text of at most 3 characters, received 4 characters"]
        );
        assert!(messages(&text(..=3).nullable(), json!(null)).is_empty());
        assert_eq!(
            messages(&pattern("^#[0-9a-f]{6}$", "#RRGGBB"), json!("x".repeat(50))),
            [format!(
                r#"expected #RRGGBB, received "{}"…"#,
                "x".repeat(40)
            )]
        );
    }

    #[test]
    fn a_list_reports_its_length_and_its_first_wrong_item() {
        assert_eq!(
            messages(&list(number(..), ..=1), json!(["x", "y"])),
            ["expected a list of at most 1 items, received a list of 2 items"]
        );
        assert_eq!(
            messages(&list(number(..), 3..=3), json!([1, "x", "y"])),
            [r#"1: expected a number, received "x""#]
        );
        assert_eq!(
            messages(&list(number(..), 3..=4), json!([1])),
            ["expected a list of 3 to 4 items, received a list of 1 items"]
        );
        assert_eq!(
            messages(&tuple(vec![int(..), int(..)]), json!([1, 2, 3])),
            ["expected a list of 2 items, received a list of 3 items"]
        );
        assert_eq!(
            messages(
                &record(list(boolean(), ..)),
                json!({ "a": [true], "b": [0] })
            ),
            ["b.0: expected true or false, received 0"]
        );
    }

    #[test]
    fn unions_say_what_is_wrong_in_the_option_that_fits() {
        let frames = union(vec![list(text(1..), 1..), literal("all")]);
        assert!(messages(&frames, json!("all")).is_empty());
        assert_eq!(
            messages(&frames, json!("some")),
            [r#"expected a list of at least 1 items or "all", received "some""#]
        );
        assert_eq!(
            messages(&frames, json!(["a", 5])),
            ["1: expected text of at least 1 characters, received 5"]
        );
        let operation = tagged(
            "op",
            vec![
                object(vec![("op", literal("a")), ("x", number(..))]),
                object(vec![("op", literal("b"))]),
            ],
        );
        assert_eq!(
            messages(&operation, json!({ "op": "c" })),
            [r#"op: expected one of "a", "b", received "c""#]
        );
        assert_eq!(
            messages(&operation, json!({})),
            [r#"op: expected one of "a", "b", received nothing"#]
        );
        assert_eq!(
            messages(&operation, json!({ "op": "a", "x": "q", "y": 2 })),
            [
                r#"x: expected a number, received "q""#,
                r#"unknown field "y""#
            ]
        );
    }

    #[test]
    fn values_come_out_trimmed_whole_and_with_defaults() {
        let schema = object(vec![
            ("name", trimmed(1..)),
            ("size", int(1..)),
            ("version", literal(2)),
            ("format", choice(["png", "gif"]).default("png")),
            ("tag", text(..).optional()),
        ]);
        assert_eq!(
            schema.parse(&json!({ "version": 2.0, "size": 3.0, "name": "  ab " })),
            Ok(json!({ "name": "ab", "size": 3, "version": 2, "format": "png" }))
        );
    }

    #[test]
    fn a_query_is_read_like_an_object_whose_values_are_text() {
        let schema = object(vec![
            ("scale", int(1..=16).optional()),
            ("q", text(..).optional()),
        ]);
        assert_eq!(
            schema.parse_query("q=12+a%26b&scale=3"),
            Ok(json!({ "q": "12 a&b", "scale": 3 }))
        );
        assert_eq!(schema.parse_query("q=12"), Ok(json!({ "q": "12" })));
        for (query, message) in [
            (
                "scale=x",
                r#"scale: expected a whole number from 1 to 16, received "x""#,
            ),
            (
                "scale=17",
                "scale: expected a whole number from 1 to 16, received 17",
            ),
            ("q=a&q=b", "q: expected one value, received several"),
            ("z=1", r#"unknown field "z""#),
        ] {
            let issues = schema.parse_query(query).unwrap_err();
            assert_eq!(issues[0].to_string(), message);
        }
    }
}
