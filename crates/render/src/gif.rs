//! Animated GIF encoding for the export.
use std::iter::repeat_n;

use pixelator_engine::color::rgb;
use pixelator_engine::errors::{AppError, AppResult};

use crate::credit::CREDIT;

/// One image of an animated GIF before enlarging: palette indices (0 is transparent) and its display time in hundredths
/// of a second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GifFrame<'a> {
    pub indices: &'a [u8],
    pub delay_cs: i64,
}

struct BitWriter {
    bytes: Vec<u8>,
    current: u32,
    bits: u32,
}

impl BitWriter {
    fn new() -> Self {
        Self {
            bytes: Vec::new(),
            current: 0,
            bits: 0,
        }
    }

    fn write(&mut self, code: u32, size: u32) {
        self.current |= code << self.bits;
        self.bits += size;
        while self.bits >= 8 {
            self.bytes.push((self.current & 0xff) as u8);
            self.current >>= 8;
            self.bits -= 8;
        }
    }

    fn flush(&mut self) {
        if self.bits > 0 {
            self.bytes.push((self.current & 0xff) as u8);
        }
        self.current = 0;
        self.bits = 0;
    }
}

/// The LZW string table: the code of (prefix code, next symbol), 0 when unknown. Codes are below 4096 and symbols below
/// 256, so a flat table replaces the map; `used` lists the entries to clear on a reset.
struct CodeTable {
    codes: Vec<u16>,
    used: Vec<usize>,
}

impl CodeTable {
    fn new() -> Self {
        Self {
            codes: vec![0; 4096 * 256],
            used: Vec::with_capacity(4096),
        }
    }

    fn get(&self, key: usize) -> Option<u32> {
        match self.codes[key] {
            0 => None,
            code => Some(code as u32),
        }
    }

    fn set(&mut self, key: usize, code: u32) {
        self.codes[key] = code as u16;
        self.used.push(key);
    }

    fn clear(&mut self) {
        for key in self.used.drain(..) {
            self.codes[key] = 0;
        }
    }
}

/// Every pixel of a frame enlarged by nearest neighbor, one after the other, so no enlarged frame has to fit in memory.
fn enlarged(indices: &[u8], width: i64, scale: i64) -> impl Iterator<Item = u8> {
    let (width, scale) = (width as usize, scale as usize);
    indices.chunks(width).flat_map(move |row| {
        (0..scale).flat_map(move |_| row.iter().flat_map(move |&index| repeat_n(index, scale)))
    })
}

/// Variable-length LZW as GIF requires: codes grow up to 12 bits, then the table is cleared.
fn lzw(
    mut indices: impl Iterator<Item = u8>,
    min_code_size: u32,
    table: &mut CodeTable,
) -> Vec<u8> {
    let clear = 1u32 << min_code_size;
    let end = clear + 1;
    let mut writer = BitWriter::new();
    table.clear();
    let mut size = min_code_size + 1;
    let mut next = end + 1;
    writer.write(clear, size);
    // An empty raster still writes one code, the one of index 0.
    let mut prefix = u32::from(indices.next().unwrap_or(0));
    indices.for_each(|symbol| {
        let symbol = u32::from(symbol);
        let key = ((prefix << 8) | symbol) as usize;
        if let Some(known) = table.get(key) {
            prefix = known;
            return;
        }
        writer.write(prefix, size);
        if next < 4096 {
            table.set(key, next);
            next += 1;
            if next > 1 << size && size < 12 {
                size += 1;
            }
        } else {
            writer.write(clear, size);
            table.clear();
            size = min_code_size + 1;
            next = end + 1;
        }
        prefix = symbol;
    });
    writer.write(prefix, size);
    writer.write(end, size);
    writer.flush();
    writer.bytes
}

fn word(value: i64) -> [u8; 2] {
    [(value & 0xff) as u8, ((value >> 8) & 0xff) as u8]
}

/// The largest zoom of an exported image, sheet or GIF.
pub const MAX_EXPORT_SCALE: i64 = 16;

pub(crate) fn dimensions(width: i64, height: i64, scale: i64) -> AppResult<(i64, i64)> {
    if !(1..=MAX_EXPORT_SCALE).contains(&scale) {
        return Err(AppError::new(
            "RENDER_SIZE",
            "GIF zoom must be a whole number from 1 to 16.",
        ));
    }
    let valid = 1..=i64::from(u16::MAX) / scale;
    if !valid.contains(&width) || !valid.contains(&height) {
        return Err(AppError::new(
            "RENDER_SIZE",
            "Scaled GIF dimensions must be between 1 and 65535 pixels.",
        ));
    }
    Ok((width * scale, height * scale))
}

/// GIF89a with one global palette, binary transparency at index 0 and full-frame redraws (disposal 2), enlarged by
/// nearest neighbor. The credit line is its comment.
pub fn encode_gif(
    width: i64,
    height: i64,
    scale: i64,
    palette: &[String],
    frames: &[GifFrame<'_>],
    looping: bool,
) -> AppResult<Vec<u8>> {
    if frames.is_empty() || palette.len() > 256 {
        return Err(AppError::new(
            "GIF_INPUT",
            "At least one frame and at most 256 colors are required.",
        ));
    }
    let (full_width, full_height) = dimensions(width, height, scale)?;
    // The color table has a power of two entries: the smallest one, from two entries, that holds the palette.
    let mut bits = 1u32;
    while (1usize << bits) < palette.len() {
        bits += 1;
    }
    let min_code_size = bits.max(2);
    let mut out: Vec<u8> = Vec::new();
    out.extend_from_slice(b"GIF89a");
    out.extend_from_slice(&word(full_width));
    out.extend_from_slice(&word(full_height));
    out.extend_from_slice(&[(0x80 | ((bits - 1) << 4) | (bits - 1)) as u8, 0, 0]);
    for i in 0..1usize << bits {
        out.extend(palette.get(i).map_or([0; 3], |hex| rgb(hex)));
    }
    if looping {
        out.extend_from_slice(&[0x21, 0xff, 0x0b]);
        out.extend_from_slice(b"NETSCAPE2.0");
        out.extend_from_slice(&[0x03, 0x01, 0, 0, 0]);
    }
    out.extend_from_slice(&[0x21, 0xfe]);
    for block in CREDIT.as_bytes().chunks(255) {
        out.push(block.len() as u8);
        out.extend_from_slice(block);
    }
    out.push(0);
    let mut table = CodeTable::new();
    for frame in frames {
        out.extend_from_slice(&[0x21, 0xf9, 0x04, (2 << 2) | 1]);
        out.extend_from_slice(&word(frame.delay_cs));
        out.extend_from_slice(&[0, 0]);
        out.extend_from_slice(&[0x2c, 0, 0, 0, 0]);
        out.extend_from_slice(&word(full_width));
        out.extend_from_slice(&word(full_height));
        out.extend_from_slice(&[0, min_code_size as u8]);
        let pixels = enlarged(frame.indices, width, scale);
        let data = lzw(pixels, min_code_size, &mut table);
        for block in data.chunks(255) {
            out.push(block.len() as u8);
            out.extend_from_slice(block);
        }
        out.push(0);
    }
    out.push(0x3b);
    Ok(out)
}
