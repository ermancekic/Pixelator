//! Colors as #RRGGBB text: their channels and the closest color of a palette.

/// #RRGGBB in either case.
pub(crate) fn hex_color(value: &str) -> bool {
    value.len() == 7
        && value.starts_with('#')
        && value[1..].bytes().all(|byte| byte.is_ascii_hexdigit())
}

/// The channels of a #RRGGBB color. Palettes, terrains and backgrounds are checked before any color is read.
pub fn rgb(hex: &str) -> [u8; 3] {
    let value = u32::from_str_radix(&hex[1..7], 16).expect("colors are checked to be #RRGGBB");
    let [_, red, green, blue] = value.to_be_bytes();
    [red, green, blue]
}

/// Index of the opaque palette color closest to hex, weighted for perceived brightness; never the transparent index 0.
pub fn nearest_color<S: AsRef<str>>(hex: &str, palette: &[S]) -> usize {
    let wanted = rgb(hex);
    let distance = |color: &str| {
        let [red, green, blue] = rgb(color);
        let square = |a: u8, b: u8| (i32::from(a) - i32::from(b)).pow(2);
        2 * square(red, wanted[0]) + 4 * square(green, wanted[1]) + 3 * square(blue, wanted[2])
    };
    (1..palette.len())
        .min_by_key(|&index| distance(palette[index].as_ref()))
        .unwrap_or(1)
}
