//! JavaScript semantics the TypeScript original relied on: number formatting, Math.round, String.prototype.trim,
//! parseInt for color channels and JSON numbers without a needless fraction. Ported code calls these where the exact
//! text or rounding is visible to users or files.
use pixelator_engine::json::MAX_SAFE_INTEGER;
use serde_json::Value;

/// `Number.prototype.toString()`: shortest round-trip digits, exponent notation below 1e-6 and from 1e21.
pub fn number_string(value: f64) -> String {
    if value.is_nan() {
        return "NaN".into();
    }
    if value.is_infinite() {
        return if value > 0.0 { "Infinity" } else { "-Infinity" }.into();
    }
    if value == 0.0 {
        return "0".into();
    }
    // Rust's {:e} writes the same shortest digits that JavaScript picks, as "d.ddde±x".
    let formatted = format!("{:e}", value.abs());
    let (mantissa, exponent) = formatted
        .split_once('e')
        .expect("{:e} always writes an exponent");
    let exponent: i32 = exponent.parse().expect("{:e} writes a decimal exponent");
    let digits: String = mantissa.chars().filter(|c| *c != '.').collect();
    let k = digits.len() as i32;
    let n = exponent + 1;
    let mut out = String::with_capacity(digits.len() + 8);
    if value < 0.0 {
        out.push('-');
    }
    if k <= n && n <= 21 {
        out.push_str(&digits);
        out.extend(std::iter::repeat_n('0', (n - k) as usize));
    } else if 0 < n && n <= 21 {
        out.push_str(&digits[..n as usize]);
        out.push('.');
        out.push_str(&digits[n as usize..]);
    } else if -6 < n && n <= 0 {
        out.push_str("0.");
        out.extend(std::iter::repeat_n('0', (-n) as usize));
        out.push_str(&digits);
    } else {
        let e = n - 1;
        out.push_str(&digits[..1]);
        if k > 1 {
            out.push('.');
            out.push_str(&digits[1..]);
        }
        out.push('e');
        out.push(if e >= 0 { '+' } else { '-' });
        out.push_str(&e.abs().to_string());
    }
    out
}

/// A number as `JSON.stringify` would write it: whole numbers without a fraction, NaN and infinities as null.
pub fn number_value(value: f64) -> Value {
    if value.is_finite() && value.fract() == 0.0 && value.abs() <= MAX_SAFE_INTEGER {
        Value::from(value as i64)
    } else {
        Value::from(value)
    }
}

/// `Math.round`: the nearest integer, halves toward +∞.
pub fn round(value: f64) -> f64 {
    let floor = value.floor();
    if value - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

/// JavaScript's WhiteSpace and LineTerminator characters, which `trim` removes and the regex class `\s` matches.
pub fn is_space(c: char) -> bool {
    matches!(
        c,
        '\u{9}'..='\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// `String.prototype.trim`.
pub fn trim(text: &str) -> &str {
    text.trim_matches(is_space)
}

/// `parseInt(text, 16)`: the leading hexadecimal digits after optional space, sign and 0x; None where JavaScript gives NaN.
pub fn parse_hex(text: &str) -> Option<i64> {
    let text = text.trim_start_matches(is_space);
    let (negative, text) = match text.as_bytes().first() {
        Some(b'-') => (true, &text[1..]),
        Some(b'+') => (false, &text[1..]),
        _ => (false, text),
    };
    let text = text
        .strip_prefix("0x")
        .or_else(|| text.strip_prefix("0X"))
        .unwrap_or(text);
    let end = text
        .find(|c: char| !c.is_ascii_hexdigit())
        .unwrap_or(text.len());
    if end == 0 {
        return None;
    }
    // Two characters at most in practice; longer runs saturate instead of overflowing.
    let value = text[..end].chars().fold(0i64, |value, c| {
        value
            .saturating_mul(16)
            .saturating_add(c.to_digit(16).unwrap_or(0) as i64)
    });
    Some(if negative { -value } else { value })
}

/// `text.slice(start, end)` by characters (UTF-16 units in JavaScript; the same for the ASCII colors it is used on).
pub fn slice(text: &str, start: usize, end: usize) -> &str {
    let mut indices = text
        .char_indices()
        .map(|(at, _)| at)
        .chain(std::iter::once(text.len()));
    let from = indices.by_ref().nth(start).unwrap_or(text.len());
    let to = if end > start {
        indices.nth(end - start - 1).unwrap_or(text.len())
    } else {
        from
    };
    &text[from..to.max(from)]
}

/// The channel of a #RRGGBB color that starts at character `at`: `parseInt(hex.slice(at, at + 2), 16)`.
pub fn channel(hex: &str, at: usize) -> Option<i64> {
    parse_hex(slice(hex, at, at + 2))
}

/// A number stored into a Uint8Array or Buffer: NaN becomes 0, other values wrap modulo 256.
pub fn to_byte(value: Option<i64>) -> u8 {
    value.map_or(0, |value| value.rem_euclid(256) as u8)
}

/// #RRGGBB as opaque RGBA bytes, as the renderers paint palette colors.
pub fn rgba_of(hex: &str) -> [u8; 4] {
    [
        to_byte(channel(hex, 1)),
        to_byte(channel(hex, 3)),
        to_byte(channel(hex, 5)),
        255,
    ]
}

/// serde_json output with JavaScript's number text, so JSON reads exactly like `JSON.stringify`: serde_json writes
/// 0.000001 as 1e-6 and 1e16 as 1e16, JavaScript as 0.000001 and 10000000000000000. Wraps a compact or pretty formatter.
#[derive(Clone, Debug, Default)]
pub struct JsFormatter<F = serde_json::ser::CompactFormatter>(pub F);

impl<F: serde_json::ser::Formatter> serde_json::ser::Formatter for JsFormatter<F> {
    fn write_f64<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        value: f64,
    ) -> std::io::Result<()> {
        writer.write_all(number_string(value).as_bytes())
    }
    fn begin_array<W: ?Sized + std::io::Write>(&mut self, writer: &mut W) -> std::io::Result<()> {
        self.0.begin_array(writer)
    }
    fn end_array<W: ?Sized + std::io::Write>(&mut self, writer: &mut W) -> std::io::Result<()> {
        self.0.end_array(writer)
    }
    fn begin_array_value<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        self.0.begin_array_value(writer, first)
    }
    fn end_array_value<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
    ) -> std::io::Result<()> {
        self.0.end_array_value(writer)
    }
    fn begin_object<W: ?Sized + std::io::Write>(&mut self, writer: &mut W) -> std::io::Result<()> {
        self.0.begin_object(writer)
    }
    fn end_object<W: ?Sized + std::io::Write>(&mut self, writer: &mut W) -> std::io::Result<()> {
        self.0.end_object(writer)
    }
    fn begin_object_key<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
        first: bool,
    ) -> std::io::Result<()> {
        self.0.begin_object_key(writer, first)
    }
    fn end_object_key<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
    ) -> std::io::Result<()> {
        self.0.end_object_key(writer)
    }
    fn begin_object_value<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
    ) -> std::io::Result<()> {
        self.0.begin_object_value(writer)
    }
    fn end_object_value<W: ?Sized + std::io::Write>(
        &mut self,
        writer: &mut W,
    ) -> std::io::Result<()> {
        self.0.end_object_value(writer)
    }
}

fn write_json<T: serde::Serialize + ?Sized, F: serde_json::ser::Formatter>(
    value: &T,
    formatter: F,
) -> String {
    let mut out = Vec::new();
    let mut serializer = serde_json::Serializer::with_formatter(&mut out, JsFormatter(formatter));
    value
        .serialize(&mut serializer)
        .expect("JSON values and derived types serialize");
    String::from_utf8(out).expect("serde_json writes UTF-8")
}

/// `JSON.stringify(value)`.
pub fn to_json_string<T: serde::Serialize + ?Sized>(value: &T) -> String {
    write_json(value, serde_json::ser::CompactFormatter)
}

/// `JSON.stringify(value, null, 2)`, as export_asset writes JSON files.
pub fn to_json_pretty<T: serde::Serialize + ?Sized>(value: &T) -> String {
    write_json(value, serde_json::ser::PrettyFormatter::with_indent(b"  "))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats_numbers_like_javascript() {
        let cases: [(f64, &str); 14] = [
            (0.0, "0"),
            (-0.0, "0"),
            (1.0, "1"),
            (0.12, "0.12"),
            (0.5, "0.5"),
            (-1.5, "-1.5"),
            (1e-7, "1e-7"),
            (1.5e-7, "1.5e-7"),
            (0.000001, "0.000001"),
            (1e21, "1e+21"),
            (123456789012345680000.0, "123456789012345680000"),
            (0.1 + 0.2, "0.30000000000000004"),
            (60.0, "60"),
            (f64::NAN, "NaN"),
        ];
        for (value, text) in cases {
            assert_eq!(number_string(value), text, "{value}");
        }
    }

    #[test]
    fn writes_json_like_json_stringify() {
        let value = serde_json::json!({ "a": 0.000001, "b": [1, 2.5, -0.0], "c": {}, "d": [], "e": "x\u{2028}\"" });
        assert_eq!(
            to_json_string(&value),
            "{\"a\":0.000001,\"b\":[1,2.5,0],\"c\":{},\"d\":[],\"e\":\"x\u{2028}\\\"\"}"
        );
        assert_eq!(
            to_json_pretty(&serde_json::json!({ "a": [1, { "b": null }], "c": [] })),
            "{\n  \"a\": [\n    1,\n    {\n      \"b\": null\n    }\n  ],\n  \"c\": []\n}"
        );
    }

    #[test]
    fn rounds_halves_up() {
        assert_eq!(
            [
                round(2.5),
                round(-2.5),
                round(1.4999),
                round(0.49999999999999994)
            ],
            [3.0, -2.0, 1.0, 0.0]
        );
    }

    #[test]
    fn parses_hex_like_parse_int() {
        assert_eq!(
            [
                parse_hex("ff"),
                parse_hex("f"),
                parse_hex("0g"),
                parse_hex(""),
                parse_hex("zz")
            ],
            [Some(255), Some(15), Some(0), None, None]
        );
        assert_eq!(slice("#AABBCC", 1, 3), "AA");
        assert_eq!(slice("#A", 3, 5), "");
        assert_eq!(rgba_of("#102030"), [16, 32, 48, 255]);
    }
}
