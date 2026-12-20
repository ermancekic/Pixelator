//! Port of tests/palette-formats.test.ts.
use pixelator_render::palette_formats::{PaletteFormat, read_palette, write_palette};

fn palette() -> Vec<String> {
    ["#00000000", "#0F380F", "#8bac0f", "#FFFFFF"]
        .map(String::from)
        .to_vec()
}

#[test]
fn round_trips_without_the_transparent_index() {
    for format in [PaletteFormat::Gpl, PaletteFormat::Hex, PaletteFormat::Pal] {
        assert_eq!(
            read_palette(&write_palette(&palette(), format, "Test")).unwrap(),
            ["#0F380F", "#8BAC0F", "#FFFFFF"],
            "{format:?}"
        );
    }
}

#[test]
fn reads_gimp_palettes_with_names_comments_and_tab_separated_labels() {
    assert_eq!(read_palette("GIMP Palette\nName: Demo\nColumns: 4\n# comment\n  0   0   0\tBlack\n255 128   0 Orange\n").unwrap(), ["#000000", "#FF8000"]);
}

#[test]
fn reads_lospec_hex_lists_css_colors_paint_net_aarrggbb_and_drops_duplicates_and_transparent_entries()
 {
    assert_eq!(
        read_palette("\u{feff}; paint.net palette\nFFFF0000\n00FFFFFF\n#ff0000, #0f0 0x0000FF\n// note\nabcdef\n").unwrap(),
        ["#FF0000", "#00FF00", "#0000FF", "#ABCDEF"]
    );
}

#[test]
fn rejects_channels_above_255() {
    let error = read_palette("JASC-PAL\n0100\n1\n300 0 0\n").unwrap_err();
    assert_eq!(
        (error.code.as_str(), error.message.as_str()),
        ("INVALID_PALETTE", "Color channels must be in 0..255.")
    );
}
