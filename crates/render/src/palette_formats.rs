//! The palette files an export writes; index 0 (transparency) is left out.
use pixelator_engine::color::rgb;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum PaletteFormat {
    Gpl,
    Hex,
    Pal,
}

/// The opaque colors of a document palette as a file: GIMP (.gpl), one hex value per line (.hex, as Lospec lists them)
/// or JASC (.pal). `name` is the palette name GIMP shows.
pub fn write_palette(palette: &[String], format: PaletteFormat, name: &str) -> String {
    let colors = &palette[1..];
    match format {
        PaletteFormat::Hex => colors
            .iter()
            .map(|color| format!("{}\n", color[1..].to_uppercase()))
            .collect(),
        PaletteFormat::Pal => {
            let mut text = format!("JASC-PAL\r\n0100\r\n{}\r\n", colors.len());
            for color in colors {
                let [red, green, blue] = rgb(color);
                text += &format!("{red} {green} {blue}\r\n");
            }
            text
        }
        PaletteFormat::Gpl => {
            let mut text = format!("GIMP Palette\nName: {}\nColumns: 8\n#\n", single_line(name));
            for color in colors {
                let [red, green, blue] = rgb(color);
                let hex = color.to_uppercase();
                text += &format!("{red:>3} {green:>3} {blue:>3}\t{hex}\n");
            }
            text
        }
    }
}

/// The name with every run of line breaks as one space.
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
