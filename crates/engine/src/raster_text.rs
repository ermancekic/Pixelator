//! Pixel rows as text: one symbol per palette index, as the rows operation writes them and read_pixels returns them.
use indexmap::IndexMap;

use crate::types::{Rect, RowEncoding};

/// Opaque colors an asset may hold. Index 0 is transparency, so a palette has at most 256 entries: one byte per pixel
/// and a full GIF color table.
pub const MAX_COLORS: i64 = 255;
/// One character per palette index: "." is transparent, then 1-9 and a-w for indices 1..32.
pub const ROW_ALPHABET: &str = ".123456789abcdefghijklmnopqrstuvw";
/// Characters of both encodings, as a regular expression source; the engine checks every row against its declared
/// encoding. char spells one pixel with one ROW_ALPHABET symbol (indices 0..32); hex spells it with two characters,
/// ".." (or "00") transparent and 01..ff for indices 1..255.
pub const ROW_PATTERN: &str = "^[.0-9a-wA-F]+$";
pub const MAX_READ_CELLS: i64 = 16384;

/// Whether a row uses only characters of ROW_PATTERN (and is not empty).
pub fn matches_row_pattern(row: &str) -> bool {
    !row.is_empty()
        && row.bytes().all(|b| {
            b == b'.'
                || b.is_ascii_digit()
                || (b'a'..=b'w').contains(&b)
                || (b'A'..=b'F').contains(&b)
        })
}

/// The encoding that spells every index of a palette with this many entries (transparency included).
pub fn row_encoding_for(palette_len: usize) -> RowEncoding {
    if palette_len > ROW_ALPHABET.len() {
        RowEncoding::Hex
    } else {
        RowEncoding::Char
    }
}

/// Palette index of one pixel symbol, or -1 when the encoding does not know it.
pub fn row_index(symbol: &str, encoding: RowEncoding) -> i64 {
    match encoding {
        RowEncoding::Hex if symbol == ".." => 0,
        RowEncoding::Hex if symbol.len() == 2 && symbol.bytes().all(|b| b.is_ascii_hexdigit()) => {
            i64::from_str_radix(symbol, 16).unwrap_or(-1)
        }
        RowEncoding::Hex => -1,
        // A one-byte string is one ASCII character; anything longer is never in the alphabet.
        RowEncoding::Char if symbol.len() == 1 => {
            ROW_ALPHABET.find(symbol).map_or(-1, |index| index as i64)
        }
        RowEncoding::Char => -1,
    }
}

/// The symbol of one palette index. Like the TypeScript, a char index past the alphabet spells "undefined"; that cannot
/// happen when the encoding comes from row_encoding_for.
pub fn row_symbol(index: usize, encoding: RowEncoding) -> String {
    match encoding {
        RowEncoding::Hex if index == 0 => "..".to_string(),
        RowEncoding::Hex => format!("{index:02x}"),
        RowEncoding::Char => ROW_ALPHABET
            .get(index..index + 1)
            .unwrap_or("undefined")
            .to_string(),
    }
}

/// The rows of a rectangle of a raster that is width pixels wide.
pub fn encode_rows(indices: &[u8], width: i64, rect: &Rect, encoding: RowEncoding) -> Vec<String> {
    let mut rows = Vec::new();
    for y in rect.y..rect.y + rect.height {
        let mut row = String::new();
        for x in rect.x..rect.x + rect.width {
            let position = y.checked_mul(width).and_then(|start| start.checked_add(x));
            match position
                .and_then(|position| usize::try_from(position).ok())
                .and_then(|position| indices.get(position))
            {
                Some(&index) => row.push_str(&row_symbol(index as usize, encoding)),
                // Reading past the raster gives undefined in JavaScript: ".." in hex, "undefined" in char.
                None => row.push_str(if encoding == RowEncoding::Hex {
                    ".."
                } else {
                    "undefined"
                }),
            }
        }
        rows.push(row);
    }
    rows
}

/// Row symbol to color; a role name follows the hex value when the palette has one. The keys come in JavaScript's
/// property order (integer-like keys such as "1" or "10" first, ascending), so the JSON matches what the TypeScript
/// server wrote.
pub fn row_legend(
    palette: &[String],
    names: Option<&[String]>,
    encoding: RowEncoding,
) -> IndexMap<String, String> {
    let entries: Vec<(String, String)> = palette
        .iter()
        .enumerate()
        .map(|(index, color)| {
            let label = if index == 0 {
                "transparent".to_string()
            } else {
                match names
                    .and_then(|names| names.get(index))
                    .filter(|name| !name.is_empty())
                {
                    Some(name) => format!("{color} {name}"),
                    None => color.clone(),
                }
            };
            (row_symbol(index, encoding), label)
        })
        .collect();
    let mut legend = IndexMap::with_capacity(entries.len());
    let mut numeric: Vec<(u32, String, String)> = Vec::new();
    for (key, label) in entries {
        match array_index(&key) {
            Some(number) => numeric.push((number, key, label)),
            None => {
                legend.insert(key, label);
            }
        }
    }
    numeric.sort_by_key(|(number, _, _)| *number);
    let mut ordered: IndexMap<String, String> = numeric
        .into_iter()
        .map(|(_, key, label)| (key, label))
        .collect();
    ordered.extend(legend);
    ordered
}

/// The value of a property key that JavaScript treats as an array index ("0", "17"; not "01" or "1a").
fn array_index(key: &str) -> Option<u32> {
    if key.is_empty()
        || !key.bytes().all(|b| b.is_ascii_digit())
        || (key.len() > 1 && key.starts_with('0'))
    {
        return None;
    }
    key.parse::<u32>().ok().filter(|&number| number != u32::MAX)
}
