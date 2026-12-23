//! The style presets a project starts from: palettes with color names and ramps, canvas size and drawing conventions.
use crate::types::{ColorRamp, CreateDocumentInput, Perspective, PixelStyle, ProjectStyle};

pub const DEFAULT_PALETTE: [&str; 17] = [
    "#00000000",
    "#140C1C",
    "#442434",
    "#30346D",
    "#4E4A4E",
    "#854C30",
    "#346524",
    "#D04648",
    "#757161",
    "#597DCE",
    "#D27D2C",
    "#8595A1",
    "#6DAA2C",
    "#D2AA99",
    "#6DC2CA",
    "#DAD45E",
    "#DEEED6",
];

/// DawnBringer 32, the larger sibling of the 16-color default.
const PALETTE_32: [&str; 33] = [
    "#00000000",
    "#000000",
    "#222034",
    "#45283C",
    "#663931",
    "#8F563B",
    "#DF7126",
    "#D9A066",
    "#EEC39A",
    "#FBF236",
    "#99E550",
    "#6ABE30",
    "#37946E",
    "#4B692F",
    "#524B24",
    "#323C39",
    "#3F3F74",
    "#306082",
    "#5B6EE1",
    "#639BFF",
    "#5FCDE4",
    "#CBDBFC",
    "#FFFFFF",
    "#9BADB7",
    "#847E87",
    "#696A6A",
    "#595652",
    "#76428A",
    "#AC3232",
    "#D95763",
    "#D77BBA",
    "#8F974A",
    "#8A6F30",
];

// Names and ramps are starting points for shading; projects can rename colors and define their own ramps.
const NAMES_16: [&str; 16] = [
    "black",
    "maroon",
    "navy",
    "dark gray",
    "brown",
    "dark green",
    "red",
    "gray",
    "blue",
    "orange",
    "light gray",
    "green",
    "peach",
    "cyan",
    "yellow",
    "white",
];
const RAMPS_16: [(&str, &[i64]); 5] = [
    ("warm", &[2, 5, 10, 13, 16]),
    ("foliage", &[1, 6, 12, 15]),
    ("water", &[3, 9, 14, 16]),
    ("stone", &[1, 4, 8, 11, 16]),
    ("fire", &[7, 10, 15]),
];
const NAMES_32: [&str; 32] = [
    "black",
    "night",
    "dark plum",
    "dark brown",
    "brown",
    "orange",
    "tan",
    "peach",
    "yellow",
    "lime",
    "green",
    "teal",
    "dark green",
    "dark olive",
    "dark slate",
    "indigo",
    "steel blue",
    "blue",
    "sky blue",
    "cyan",
    "pale blue",
    "white",
    "light gray",
    "gray",
    "dark gray",
    "charcoal",
    "purple",
    "red",
    "rose",
    "pink",
    "olive",
    "ochre",
];
const RAMPS_32: [(&str, &[i64]); 7] = [
    ("skin and wood", &[3, 4, 5, 7, 8]),
    ("foliage", &[15, 13, 11, 10]),
    ("water", &[2, 16, 18, 19, 20, 21]),
    ("stone", &[1, 26, 25, 24, 23, 22]),
    ("fire", &[28, 6, 9]),
    ("gold", &[14, 32, 7, 9]),
    ("magic", &[3, 27, 30]),
];

fn preset(
    preset: PixelStyle,
    palette: &[&str],
    names: &[&str],
    ramps: &[(&str, &[i64])],
) -> ProjectStyle {
    ProjectStyle {
        preset,
        palette: palette.iter().map(|color| color.to_string()).collect(),
        max_colors: palette.len() as i64 - 1,
        palette_locked: false,
        width: 32,
        height: 32,
        perspective: Perspective::Side,
        lighting: "upper-left".to_string(),
        outline: "single-pixel".to_string(),
        theme: "neutral".to_string(),
        palette_names: Some(
            std::iter::once("")
                .chain(names.iter().copied())
                .map(String::from)
                .collect(),
        ),
        ramps: Some(
            ramps
                .iter()
                .map(|(name, indices)| ColorRamp {
                    name: name.to_string(),
                    indices: indices.to_vec(),
                })
                .collect(),
        ),
    }
}

/// The project settings of one style preset.
pub fn style_preset(style: PixelStyle) -> ProjectStyle {
    match style {
        PixelStyle::OneBit => preset(
            style,
            &["#00000000", "#171820", "#F4F4DC"],
            &["dark", "light"],
            &[],
        ),
        PixelStyle::GameBoy => preset(
            style,
            &["#00000000", "#0F380F", "#306230", "#8BAC0F", "#9BBC0F"],
            &["darkest", "dark", "light", "lightest"],
            &[("green", &[1, 2, 3, 4][..])],
        ),
        PixelStyle::EightBit => preset(style, &DEFAULT_PALETTE, &NAMES_16, &RAMPS_16),
        PixelStyle::SixteenBit => preset(style, &PALETTE_32, &NAMES_32, &RAMPS_32),
    }
}

/// Every style preset, from the fewest colors to the most.
pub fn style_presets() -> Vec<(PixelStyle, ProjectStyle)> {
    PixelStyle::ALL
        .iter()
        .map(|&style| (style, style_preset(style)))
        .collect()
}

/// The document options a project style gives: size, palette, color budget, lock, color names and ramps.
pub fn style_input(style: &ProjectStyle) -> CreateDocumentInput {
    CreateDocumentInput {
        width: style.width,
        height: style.height,
        palette: Some(style.palette.clone()),
        max_colors: Some(style.max_colors),
        palette_locked: Some(style.palette_locked),
        palette_names: style.palette_names.clone(),
        ramps: style.ramps.clone(),
        ..CreateDocumentInput::default()
    }
}
