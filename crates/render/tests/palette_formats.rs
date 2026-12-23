//! The palette files an export writes.
use pixelator_render::palette_formats::{PaletteFormat, write_palette};

#[test]
fn writes_every_format_without_the_transparent_index() {
    let palette = ["#00000000", "#0F380F", "#8bac0f", "#FFFFFF"].map(String::from);
    let write = |format| write_palette(&palette, format, "Two\r\nlines");
    assert_eq!(write(PaletteFormat::Hex), "0F380F\n8BAC0F\nFFFFFF\n");
    assert_eq!(
        write(PaletteFormat::Pal),
        "JASC-PAL\r\n0100\r\n3\r\n15 56 15\r\n139 172 15\r\n255 255 255\r\n"
    );
    assert_eq!(
        write(PaletteFormat::Gpl),
        "GIMP Palette\nName: Two lines\nColumns: 8\n#\n 15  56  15\t#0F380F\n139 172  15\t#8BAC0F\n255 255 255\t#FFFFFF\n"
    );
}
