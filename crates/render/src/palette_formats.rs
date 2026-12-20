//! Palette files shared by the editor and the export plan; index 0 (transparency) is never written.
use pixelator_engine::errors::{AppError, AppResult};
use serde::{Deserialize, Serialize};

use crate::js;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaletteFormat {
    Gpl,
    Hex,
    Pal,
}

impl PaletteFormat {
    pub const ALL: [PaletteFormat; 3] =
        [PaletteFormat::Gpl, PaletteFormat::Hex, PaletteFormat::Pal];

    pub fn as_str(self) -> &'static str {
        match self {
            PaletteFormat::Gpl => "gpl",
            PaletteFormat::Hex => "hex",
            PaletteFormat::Pal => "pal",
        }
    }

    pub fn parse(text: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|format| format.as_str() == text)
    }

    /// The name the export window shows (`PALETTE_FORMATS`).
    pub fn label(self) -> &'static str {
        match self {
            PaletteFormat::Gpl => "GIMP (.gpl)",
            PaletteFormat::Hex => "Lospec/Hex (.hex)",
            PaletteFormat::Pal => "JASC (.pal)",
        }
    }
}

/// `parseInt` of the three channels of #RRGGBB; None stands for NaN.
fn channels(hex: &str) -> [Option<i64>; 3] {
    [
        js::channel(hex, 1),
        js::channel(hex, 3),
        js::channel(hex, 5),
    ]
}

/// A channel as `String(value)` writes it.
fn channel_text(value: Option<i64>) -> String {
    value.map_or_else(|| "NaN".to_string(), |value| value.to_string())
}

fn to_hex(values: [i64; 3]) -> AppResult<String> {
    if values.iter().any(|value| *value > 255) {
        return Err(AppError::new(
            "INVALID_PALETTE",
            "Color channels must be in 0..255.",
        ));
    }
    Ok(format!(
        "#{:02X}{:02X}{:02X}",
        values[0], values[1], values[2]
    ))
}

/// Serializes the opaque colors of a document palette. `name` is the GIMP palette name (TypeScript default "Pixelator").
pub fn write_palette(palette: &[String], format: PaletteFormat, name: &str) -> String {
    let colors = palette.get(1..).unwrap_or_default();
    match format {
        PaletteFormat::Hex => {
            let lines: Vec<String> = colors
                .iter()
                .map(|color| js::slice(color, 1, 7).to_uppercase())
                .collect();
            lines.join("\n") + "\n"
        }
        PaletteFormat::Pal => {
            let mut lines = vec![
                "JASC-PAL".to_string(),
                "0100".to_string(),
                colors.len().to_string(),
            ];
            lines.extend(
                colors
                    .iter()
                    .map(|color| channels(color).map(channel_text).join(" ")),
            );
            lines.join("\r\n") + "\r\n"
        }
        PaletteFormat::Gpl => {
            let mut lines = vec![
                "GIMP Palette".to_string(),
                format!("Name: {}", single_line(name)),
                "Columns: 8".to_string(),
                "#".to_string(),
            ];
            lines.extend(colors.iter().map(|color| {
                let values = channels(color).map(|value| format!("{:>3}", channel_text(value)));
                format!("{}\t{}", values.join(" "), color.to_uppercase())
            }));
            lines.join("\n") + "\n"
        }
    }
}

/// `name.replace(/[\r\n]+/g, ' ')`.
fn single_line(name: &str) -> String {
    let mut out = String::with_capacity(name.len());
    let mut in_break = false;
    for c in name.chars() {
        if c == '\r' || c == '\n' {
            if !in_break {
                out.push(' ');
            }
            in_break = true;
        } else {
            out.push(c);
            in_break = false;
        }
    }
    out
}

/// Three decimal channels at the start of a line: `^(\d{1,3})\s+(\d{1,3})\s+(\d{1,3})` followed by `(\s|$)` when
/// `tail` allows text after them (GIMP) or by the end of the line (JASC).
fn three_numbers(line: &str, tail: bool) -> Option<[i64; 3]> {
    let mut rest = line;
    let mut values = [0i64; 3];
    for (slot, value) in values.iter_mut().enumerate() {
        let digits = rest
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(rest.len());
        if digits == 0 || digits > 3 {
            return None;
        }
        *value = rest[..digits].parse().ok()?;
        rest = &rest[digits..];
        if slot < 2 {
            let spaces = rest.find(|c: char| !js::is_space(c)).unwrap_or(rest.len());
            if spaces == 0 {
                return None;
            }
            rest = &rest[spaces..];
        } else if !rest.is_empty() && !(tail && rest.starts_with(js::is_space)) {
            return None;
        }
    }
    Some(values)
}

fn is_hex(value: &str, length: usize) -> bool {
    value.len() == length && value.bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// Reads GIMP (.gpl), JASC/Paint Shop Pro (.pal), Paint.NET (.txt, AARRGGBB) and plain hex lists (Lospec .hex, CSS-like
/// #RRGGBB). Returns unique #RRGGBB colors in file order; fully transparent Paint.NET entries are skipped.
pub fn read_palette(text: &str) -> AppResult<Vec<String>> {
    let text = text.strip_prefix('\u{feff}').unwrap_or(text);
    // split(/\r?\n/) and trim: a carriage return before the break is trimmed with the other space.
    let lines: Vec<&str> = text.split('\n').map(js::trim).collect();
    let mut colors: Vec<String> = Vec::new();
    if lines[0] == "GIMP Palette" {
        for line in &lines[1..] {
            if let Some(values) = three_numbers(line, true) {
                colors.push(to_hex(values)?);
            }
        }
    } else if lines[0] == "JASC-PAL" {
        for line in lines.iter().skip(3) {
            if let Some(values) = three_numbers(line, false) {
                colors.push(to_hex(values)?);
            }
        }
    } else {
        for line in &lines {
            if line.is_empty() || line.starts_with(';') || line.starts_with("//") {
                continue;
            }
            for token in line.split(|c: char| js::is_space(c) || c == ',' || c == ';') {
                let value = token
                    .strip_prefix('#')
                    .or_else(|| token.strip_prefix("0x"))
                    .or_else(|| token.strip_prefix("0X"))
                    .unwrap_or(token);
                if is_hex(value, 8) {
                    if !value[..2].eq_ignore_ascii_case("00") {
                        colors.push(format!("#{}", value[2..].to_ascii_uppercase()));
                    }
                } else if is_hex(value, 6) {
                    colors.push(format!("#{}", value.to_ascii_uppercase()));
                } else if is_hex(value, 3) {
                    let doubled: String = value.chars().flat_map(|c| [c, c]).collect();
                    colors.push(format!("#{}", doubled.to_ascii_uppercase()));
                }
            }
        }
    }
    let mut seen = std::collections::HashSet::new();
    colors.retain(|color| seen.insert(color.clone()));
    Ok(colors)
}
