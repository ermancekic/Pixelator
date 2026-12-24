//! Pixel rows as text: one symbol per palette index, as the rows operation writes them and read_pixels returns them.
use indexmap::IndexMap;

use crate::errors::AppError;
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

/// The encoding that spells every index of a palette with this many entries (transparency included).
pub fn row_encoding_for(palette_len: usize) -> RowEncoding {
    if palette_len > ROW_ALPHABET.len() {
        RowEncoding::Hex
    } else {
        RowEncoding::Char
    }
}

/// Palette index of one pixel symbol, given as UTF-16 units; None when the encoding does not know it.
pub(crate) fn row_index(symbol: &[u16], encoding: RowEncoding) -> Option<u8> {
    const DOT: u16 = b'.' as u16;
    let digit = |unit: u16| char::from_u32(unit.into())?.to_digit(16);
    match (encoding, symbol) {
        (RowEncoding::Char, &[unit]) => ROW_ALPHABET
            .bytes()
            .position(|known| u16::from(known) == unit)
            .map(|index| index as u8),
        (RowEncoding::Hex, &[DOT, DOT]) => Some(0),
        (RowEncoding::Hex, &[high, low]) => Some((digit(high)? * 16 + digit(low)?) as u8),
        _ => None,
    }
}

/// The error for a symbol that the encoding of its row does not know.
pub(crate) fn unknown_symbol(
    symbol: &[u16],
    row: usize,
    column: usize,
    encoding: RowEncoding,
) -> AppError {
    let hint = match encoding {
        RowEncoding::Hex => "Use .. or 00 for transparent and 01-ff for palette indices 1-255.",
        RowEncoding::Char => {
            "Use . for transparent and 1-9, a-w for palette indices 1-32; higher indices need encoding hex."
        }
    };
    let symbol = String::from_utf16_lossy(symbol);
    AppError::new(
        "INVALID_ROWS",
        format!("Unknown row symbol \"{symbol}\" in row {row}, column {column}. {hint}"),
    )
}

/// The first unknown symbol of a row as an error, for a request that is refused before it reaches the engine.
pub fn find_unknown_symbol(text: &str, row: usize, encoding: RowEncoding) -> Option<AppError> {
    let units: Vec<u16> = text.encode_utf16().collect();
    units
        .chunks(encoding.symbol_length())
        .enumerate()
        .find(|(_, symbol)| row_index(symbol, encoding).is_none())
        .map(|(column, symbol)| unknown_symbol(symbol, row, column, encoding))
}

/// The symbol of one palette index in an encoding that spells it.
fn row_symbol(index: usize, encoding: RowEncoding) -> String {
    match encoding {
        RowEncoding::Hex if index == 0 => "..".to_string(),
        RowEncoding::Hex => format!("{index:02x}"),
        RowEncoding::Char => ROW_ALPHABET[index..=index].to_string(),
    }
}

/// The rows of a rectangle inside a raster that is width pixels wide.
pub fn encode_rows(indices: &[u8], width: i64, rect: &Rect, encoding: RowEncoding) -> Vec<String> {
    (rect.y..rect.y + rect.height)
        .map(|y| {
            let start = (y * width + rect.x) as usize;
            indices[start..start + rect.width as usize]
                .iter()
                .map(|&index| row_symbol(index.into(), encoding))
                .collect()
        })
        .collect()
}

/// Row symbol to color; a role name follows the hex value when the palette has one. Symbols that read as a number come
/// first, in ascending order: clients have always received the legend that way.
pub fn row_legend(
    palette: &[String],
    names: Option<&[String]>,
    encoding: RowEncoding,
) -> IndexMap<String, String> {
    let mut entries: Vec<(String, String)> = palette
        .iter()
        .enumerate()
        .map(|(index, color)| {
            let name = names.map_or("", |names| names[index].as_str());
            let label = match (index, name) {
                (0, _) => "transparent".to_string(),
                (_, "") => color.clone(),
                _ => format!("{color} {name}"),
            };
            (row_symbol(index, encoding), label)
        })
        .collect();
    entries.sort_by_key(|(symbol, _)| match symbol.parse::<u32>() {
        Ok(number) if !symbol.starts_with('0') => number,
        _ => u32::MAX,
    });
    entries.into_iter().collect()
}
