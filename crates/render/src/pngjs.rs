//! The two things Pixelator used from pngjs: writing 8-bit RGBA PNG files and reading any PNG as 8-bit RGBA
//! (`PNG.sync.read` with CRC checks). Encoded bytes may differ from pngjs; decoded pixels and the files that are
//! rejected follow pngjs 7: palette, gray, low bit depth and 16-bit input is normalized exactly like its
//! format normaliser (16-bit samples are rounded, not truncated, to 8 bits).
use std::io::Cursor;

use pixelator_engine::errors::{AppError, AppResult};

pub const SIGNATURE: [u8; 8] = [137, 80, 78, 71, 13, 10, 26, 10];

/// Decoded pixels, four bytes per pixel, row by row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// An encoder failure is a bug or an impossible size, never a user mistake: the server reports it as internal.
fn internal(_error: impl std::fmt::Display) -> AppError {
    crate::internal_error()
}

/// `PNG.sync.write` of an RGBA raster (`width * height * 4` bytes): 8-bit RGBA, no ancillary chunks.
pub fn write(width: i64, height: i64, rgba: &[u8]) -> AppResult<Vec<u8>> {
    let width = u32::try_from(width).map_err(internal)?;
    let height = u32::try_from(height).map_err(internal)?;
    let mut out = Vec::new();
    let mut encoder = png::Encoder::new(&mut out, width, height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.set_compression(png::Compression::Balanced);
    let mut writer = encoder.write_header().map_err(internal)?;
    writer.write_image_data(rgba).map_err(internal)?;
    writer.finish().map_err(internal)?;
    Ok(out)
}

const fn crc_table() -> [u32; 256] {
    let mut table = [0u32; 256];
    let mut n = 0;
    while n < 256 {
        let mut c = n as u32;
        let mut k = 0;
        while k < 8 {
            c = if c & 1 != 0 {
                0xedb8_8320 ^ (c >> 1)
            } else {
                c >> 1
            };
            k += 1;
        }
        table[n] = c;
        n += 1;
    }
    table
}

static CRC_TABLE: [u32; 256] = crc_table();

fn crc32(parts: &[&[u8]]) -> u32 {
    let mut crc = 0xffff_ffffu32;
    for part in parts {
        for &byte in *part {
            crc = CRC_TABLE[((crc ^ byte as u32) & 0xff) as usize] ^ (crc >> 8);
        }
    }
    crc ^ 0xffff_ffff
}

fn u32_at(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn u16_at(bytes: &[u8], at: usize) -> u32 {
    u16::from_be_bytes([bytes[at], bytes[at + 1]]) as u32
}

/// What pngjs's chunk parser keeps: the header, the palette with tRNS alpha, the transparent gray or RGB value and the
/// compressed image data.
struct Chunks {
    width: u32,
    height: u32,
    depth: u8,
    color_type: u8,
    interlaced: bool,
    palette: Vec<[u8; 4]>,
    trans_color: Option<Vec<u32>>,
    idat: Vec<u8>,
}

/// Walks the chunks like pngjs's parser over its sync reader: IHDR first, CRC checks for the chunks pngjs knows
/// (IHDR, PLTE, tRNS, gAMA, IDAT, IEND), unknown ancillary chunks skipped unchecked, unknown critical chunks rejected,
/// nothing allowed after IEND and nothing missing before it.
fn parse_chunks(bytes: &[u8]) -> Result<Chunks, String> {
    if bytes.len() < 8 || bytes[..8] != SIGNATURE {
        return Err("Invalid file signature".into());
    }
    let mut pos = 8;
    let mut chunks: Option<Chunks> = None;
    loop {
        if bytes.len() - pos < 8 {
            return Err("There are some read requests waitng on finished stream".into());
        }
        let length = u32_at(bytes, pos) as usize;
        let name: [u8; 4] = [
            bytes[pos + 4],
            bytes[pos + 5],
            bytes[pos + 6],
            bytes[pos + 7],
        ];
        pos += 8;
        if chunks.is_none() && &name != b"IHDR" {
            return Err("Expected IHDR on beggining".into());
        }
        let known = matches!(
            &name,
            b"IHDR" | b"IEND" | b"IDAT" | b"PLTE" | b"tRNS" | b"gAMA"
        );
        if !known {
            if name[0] & 0x20 == 0 {
                return Err(format!(
                    "Unsupported critical chunk type {}",
                    String::from_utf8_lossy(&name)
                ));
            }
            if bytes.len() - pos < length.saturating_add(4) {
                return Err("There are some read requests waitng on finished stream".into());
            }
            pos += length + 4;
            continue;
        }
        if bytes.len() - pos < length {
            return Err("There are some read requests waitng on finished stream".into());
        }
        let data = &bytes[pos..pos + length];
        pos += length;
        match &name {
            b"IHDR" => {
                if data.len() < 13 {
                    return Err("Unsupported bit depth".into());
                }
                let (depth, color_type) = (data[8], data[9]);
                if ![1, 2, 4, 8, 16].contains(&depth) {
                    return Err(format!("Unsupported bit depth {depth}"));
                }
                if ![0, 2, 3, 4, 6].contains(&color_type) {
                    return Err("Unsupported color type".into());
                }
                if data[10] != 0 {
                    return Err("Unsupported compression method".into());
                }
                if data[11] != 0 {
                    return Err("Unsupported filter method".into());
                }
                if data[12] > 1 {
                    return Err("Unsupported interlace method".into());
                }
                let (palette, idat) = chunks
                    .take()
                    .map(|old| (old.palette, old.idat))
                    .unwrap_or_default();
                let (width, height) = (u32_at(data, 0), u32_at(data, 4));
                chunks = Some(Chunks {
                    width,
                    height,
                    depth,
                    color_type,
                    interlaced: data[12] == 1,
                    palette,
                    trans_color: None,
                    idat,
                });
            }
            b"PLTE" => {
                let state = chunks.as_mut().expect("IHDR came first");
                state.palette.extend(
                    data.as_chunks::<3>()
                        .0
                        .iter()
                        .map(|rgb| [rgb[0], rgb[1], rgb[2], 0xff]),
                );
            }
            b"tRNS" => {
                let state = chunks.as_mut().expect("IHDR came first");
                match state.color_type {
                    3 => {
                        if state.palette.is_empty() {
                            return Err("Transparency chunk must be after palette".into());
                        }
                        if data.len() > state.palette.len() {
                            return Err("More transparent colors than palette size".into());
                        }
                        for (entry, alpha) in state.palette.iter_mut().zip(data) {
                            entry[3] = *alpha;
                        }
                    }
                    0 => {
                        if data.len() < 2 {
                            return Err("The value of \"offset\" is out of range.".into());
                        }
                        state.trans_color = Some(vec![u16_at(data, 0)]);
                    }
                    2 => {
                        if data.len() < 6 {
                            return Err("The value of \"offset\" is out of range.".into());
                        }
                        state.trans_color =
                            Some(vec![u16_at(data, 0), u16_at(data, 2), u16_at(data, 4)]);
                    }
                    _ => {}
                }
            }
            b"gAMA" => {
                if data.len() < 4 {
                    return Err("The value of \"offset\" is out of range.".into());
                }
            }
            b"IDAT" => {
                let state = chunks.as_mut().expect("IHDR came first");
                if state.color_type == 3 && state.palette.is_empty() {
                    return Err("Expected palette not found".into());
                }
                state.idat.extend_from_slice(data);
            }
            _ => {}
        }
        if bytes.len() - pos < 4 {
            return Err("There are some read requests waitng on finished stream".into());
        }
        if u32_at(bytes, pos) != crc32(&[&name, data]) {
            return Err("Crc error".into());
        }
        pos += 4;
        if &name == b"IEND" {
            break;
        }
    }
    if pos != bytes.len() {
        return Err("unrecognised content at end of stream".into());
    }
    Ok(chunks.expect("IHDR came first"))
}

fn channels(color_type: u8) -> usize {
    match color_type {
        0 | 3 => 1,
        4 => 2,
        2 => 3,
        _ => 4,
    }
}

/// The length of the unfiltered image data: one filter byte per row, rows of every Adam7 pass when interlaced.
fn raw_length(chunks: &Chunks) -> u64 {
    const PASSES: [(u64, u64, u64, u64); 7] = [
        (0, 0, 8, 8),
        (4, 0, 8, 8),
        (0, 4, 4, 8),
        (2, 0, 4, 4),
        (0, 2, 2, 4),
        (1, 0, 2, 2),
        (0, 1, 1, 2),
    ];
    let (width, height) = (chunks.width as u64, chunks.height as u64);
    let bits_per_pixel = channels(chunks.color_type) as u64 * chunks.depth as u64;
    let rows = |columns: u64, rows: u64| {
        if columns == 0 || rows == 0 {
            0
        } else {
            rows.saturating_mul(1 + columns.saturating_mul(bits_per_pixel).div_ceil(8))
        }
    };
    if !chunks.interlaced {
        return rows(width, height);
    }
    PASSES
        .iter()
        .map(|&(x0, y0, dx, dy)| {
            rows(
                width.saturating_sub(x0).div_ceil(dx),
                height.saturating_sub(y0).div_ceil(dy),
            )
        })
        .fold(0, u64::saturating_add)
}

/// A zeroed buffer, or an error instead of an abort when the declared size does not fit into memory.
fn zeroed(size: usize) -> Result<Vec<u8>, String> {
    let mut buffer = Vec::new();
    buffer
        .try_reserve_exact(size)
        .map_err(|_| "The image does not fit into memory.".to_string())?;
    buffer.resize(size, 0);
    Ok(buffer)
}

/// `PNG.sync.read(bytes, { checkCRC: true })`: any PNG as 8-bit RGBA, or the reason pngjs would throw.
///
/// Malformed image data is always rejected. pngjs inflates interlaced images with zlib.inflateSync, which rejects
/// broken streams, and its filter reader rejects data shorter or longer than the passes need; for non-interlaced
/// images, pngjs 7 on current Node does not notice truncated or corrupt streams and returns whatever memory its inflate
/// buffer held.
pub fn read(bytes: &[u8]) -> Result<RgbaImage, String> {
    let chunks = parse_chunks(bytes)?;
    let expected = raw_length(&chunks);
    // Deflate shrinks data at most about 1032:1, so a header that promises more than the data can hold is broken; this
    // also keeps a tiny file from reserving gigabytes.
    if expected
        > (chunks.idat.len() as u64)
            .saturating_mul(1100)
            .saturating_add(1024)
    {
        return Err("invalid image data".into());
    }
    if chunks.interlaced {
        let inflated = miniz_oxide::inflate::decompress_to_vec_zlib_with_limit(
            &chunks.idat,
            expected as usize + 1,
        )
        .map_err(|_| "invalid image data".to_string())?;
        if inflated.len() as u64 != expected {
            return Err(if (inflated.len() as u64) < expected {
                "There are some read requests waitng on finished stream"
            } else {
                "unrecognised content at end of stream"
            }
            .into());
        }
    }
    // The structure is checked above; the png crate inflates, unfilters and de-interlaces the raw samples.
    let mut decoder =
        png::Decoder::new_with_limits(Cursor::new(bytes), png::Limits { bytes: usize::MAX });
    decoder.ignore_checksums(true);
    decoder.set_ignore_text_chunk(true);
    decoder.set_ignore_iccp_chunk(true);
    decoder.set_transformations(png::Transformations::IDENTITY);
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    let size = reader
        .output_buffer_size()
        .ok_or("The image is too large.")?;
    let mut raw = zeroed(size)?;
    let output = reader
        .next_frame(&mut raw)
        .map_err(|error| error.to_string())?;
    let (width, height) = (output.width, output.height);
    if output.bit_depth as u8 != chunks.depth || output.color_type as u8 != chunks.color_type {
        return Err("The image header changed while reading.".into());
    }
    normalize(&raw, width, height, output.line_size, &chunks).map(|data| RgbaImage {
        width,
        height,
        data,
    })
}

/// pngjs's bitmapper and format normaliser: samples to RGBA at the source depth, palette lookup, the transparent
/// color cleared to 0,0,0,0 and other depths scaled with rounding to 8 bits.
fn normalize(
    raw: &[u8],
    width: u32,
    height: u32,
    line_size: usize,
    chunks: &Chunks,
) -> Result<Vec<u8>, String> {
    let depth = chunks.depth as u32;
    let channels = channels(chunks.color_type);
    let max_bit = (1u32 << depth) - 1;
    let sample = |row: &[u8], index: usize| -> u32 {
        match depth {
            8 => row[index] as u32,
            16 => u16_at(row, index * 2),
            _ => {
                let bit = index * depth as usize;
                let shift = 8 - depth as usize - bit % 8;
                (row[bit / 8] as u32 >> shift) & max_bit
            }
        }
    };
    let mut out = zeroed(width as usize * height as usize * 4)?;
    let mut at = 0;
    for y in 0..height as usize {
        let row = &raw[y * line_size..(y + 1) * line_size];
        for x in 0..width as usize {
            let first = x * channels;
            let mut px = match chunks.color_type {
                0 | 3 => {
                    let v = sample(row, first);
                    [v, v, v, max_bit]
                }
                4 => {
                    let v = sample(row, first);
                    [v, v, v, sample(row, first + 1)]
                }
                2 => [
                    sample(row, first),
                    sample(row, first + 1),
                    sample(row, first + 2),
                    max_bit,
                ],
                _ => [
                    sample(row, first),
                    sample(row, first + 1),
                    sample(row, first + 2),
                    sample(row, first + 3),
                ],
            };
            if chunks.color_type == 3 {
                let color = chunks
                    .palette
                    .get(px[0] as usize)
                    .ok_or_else(|| format!("index {} not in palette", px[0]))?;
                out[at..at + 4].copy_from_slice(color);
                at += 4;
                continue;
            }
            if let Some(trans) = &chunks.trans_color {
                let transparent = if trans.len() == 1 {
                    trans[0] == px[0]
                } else {
                    trans[0] == px[0] && trans[1] == px[1] && trans[2] == px[2]
                };
                if transparent {
                    px = [0; 4];
                }
            }
            for (slot, value) in out[at..at + 4].iter_mut().zip(px) {
                *slot = if depth == 8 {
                    value as u8
                } else {
                    ((value as f64 * 255.0) / max_bit as f64 + 0.5).floor() as u8
                };
            }
            at += 4;
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
        out.extend_from_slice(&(data.len() as u32).to_be_bytes());
        out.extend_from_slice(name);
        out.extend_from_slice(data);
        out.extend_from_slice(&crc32(&[name, data]).to_be_bytes());
    }

    /// A zlib stream of stored blocks, so tests can build any PNG without an encoder.
    fn zlib_stored(data: &[u8]) -> Vec<u8> {
        let mut out = vec![0x78, 0x01];
        let blocks: Vec<&[u8]> = if data.is_empty() {
            vec![&[][..]]
        } else {
            data.chunks(65535).collect()
        };
        for (i, block) in blocks.iter().enumerate() {
            out.push(u8::from(i + 1 == blocks.len()));
            let len = block.len() as u16;
            out.extend_from_slice(&len.to_le_bytes());
            out.extend_from_slice(&(!len).to_le_bytes());
            out.extend_from_slice(block);
        }
        let (mut a, mut b) = (1u32, 0u32);
        for &byte in data {
            a = (a + byte as u32) % 65521;
            b = (b + a) % 65521;
        }
        out.extend_from_slice(&((b << 16) | a).to_be_bytes());
        out
    }

    /// Packs samples (one per channel) into filter-0 rows at the given depth.
    fn pack_rows(samples: &[Vec<u32>], depth: u32) -> Vec<u8> {
        let mut out = Vec::new();
        for row in samples {
            out.push(0);
            if depth == 16 {
                for value in row {
                    out.extend_from_slice(&(*value as u16).to_be_bytes());
                }
            } else {
                let mut bits = 0u32;
                let mut current = 0u32;
                for value in row {
                    current = (current << depth) | value;
                    bits += depth;
                    if bits == 8 {
                        out.push(current as u8);
                        bits = 0;
                        current = 0;
                    }
                }
                if bits > 0 {
                    out.push((current << (8 - bits)) as u8);
                }
            }
        }
        out
    }

    const PASSES: [(usize, usize, usize, usize); 7] = [
        (0, 0, 8, 8),
        (4, 0, 8, 8),
        (0, 4, 4, 8),
        (2, 0, 4, 4),
        (0, 2, 2, 4),
        (1, 0, 2, 2),
        (0, 1, 1, 2),
    ];

    /// A PNG of the given samples (row-major, channels per pixel), optionally Adam7 interlaced.
    fn build(
        width: usize,
        height: usize,
        depth: u8,
        color_type: u8,
        samples: &[u32],
        extra: &[(&[u8; 4], Vec<u8>)],
        interlace: bool,
    ) -> Vec<u8> {
        let channels = match color_type {
            0 | 3 => 1,
            4 => 2,
            2 => 3,
            _ => 4,
        };
        let pixel = |x: usize, y: usize| {
            samples[(y * width + x) * channels..(y * width + x + 1) * channels].to_vec()
        };
        let raw = if interlace {
            let mut raw = Vec::new();
            for (x0, y0, dx, dy) in PASSES {
                let rows: Vec<Vec<u32>> = (y0..height)
                    .step_by(dy)
                    .map(|y| (x0..width).step_by(dx).flat_map(|x| pixel(x, y)).collect())
                    .collect();
                if rows.first().is_some_and(|row| !row.is_empty()) {
                    raw.extend(pack_rows(&rows, depth as u32));
                }
            }
            raw
        } else {
            let rows: Vec<Vec<u32>> = (0..height)
                .map(|y| (0..width).flat_map(|x| pixel(x, y)).collect())
                .collect();
            pack_rows(&rows, depth as u32)
        };
        let mut out = SIGNATURE.to_vec();
        let mut header = Vec::new();
        header.extend_from_slice(&(width as u32).to_be_bytes());
        header.extend_from_slice(&(height as u32).to_be_bytes());
        header.extend_from_slice(&[depth, color_type, 0, 0, u8::from(interlace)]);
        chunk(&mut out, b"IHDR", &header);
        for (name, data) in extra {
            chunk(&mut out, name, data);
        }
        chunk(&mut out, b"IDAT", &zlib_stored(&raw));
        chunk(&mut out, b"IEND", &[]);
        out
    }

    #[test]
    fn writes_rgba_that_reads_back() {
        let rgba = [255, 0, 0, 255, 0, 0, 0, 0, 1, 2, 3, 4, 9, 8, 7, 255];
        let png = write(2, 2, &rgba).unwrap();
        assert_eq!(
            read(&png).unwrap(),
            RgbaImage {
                width: 2,
                height: 2,
                data: rgba.to_vec()
            }
        );
    }

    #[test]
    fn normalizes_gray_low_depths_and_16_bit_like_pngjs() {
        let gray1 = build(3, 1, 1, 0, &[0, 1, 1], &[], false);
        assert_eq!(
            read(&gray1).unwrap().data,
            [0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255]
        );
        let gray2 = build(4, 1, 2, 0, &[0, 1, 2, 3], &[], false);
        assert_eq!(
            read(&gray2)
                .unwrap()
                .data
                .chunks(4)
                .map(|px| px[0])
                .collect::<Vec<_>>(),
            [0, 85, 170, 255]
        );
        let gray4 = build(2, 1, 4, 0, &[5, 15], &[], false);
        assert_eq!(
            read(&gray4).unwrap().data,
            [85, 85, 85, 255, 255, 255, 255, 255]
        );
        // 16-bit samples round: 0x0182 is 2 (truncation would give 1), 0x00ff is 1.
        let gray16 = build(
            3,
            1,
            16,
            4,
            &[0x0182, 0xffff, 0x00ff, 0x8080, 0xfffe, 0],
            &[],
            false,
        );
        assert_eq!(
            read(&gray16).unwrap().data,
            [2, 2, 2, 255, 1, 1, 1, 128, 255, 255, 255, 0]
        );
    }

    #[test]
    fn clears_the_transparent_color_and_applies_palette_alpha() {
        let rgb = build(
            2,
            1,
            8,
            2,
            &[10, 20, 30, 40, 50, 60],
            &[(b"tRNS", vec![0, 10, 0, 20, 0, 30])],
            false,
        );
        assert_eq!(read(&rgb).unwrap().data, [0, 0, 0, 0, 40, 50, 60, 255]);
        let gray = build(2, 1, 4, 0, &[3, 4], &[(b"tRNS", vec![0, 3])], false);
        assert_eq!(read(&gray).unwrap().data, [0, 0, 0, 0, 68, 68, 68, 255]);
        let rgb16 = build(
            1,
            1,
            16,
            2,
            &[0x0102, 0x0304, 0x0506],
            &[(b"tRNS", vec![1, 2, 3, 4, 5, 6])],
            false,
        );
        assert_eq!(read(&rgb16).unwrap().data, [0, 0, 0, 0]);
        let indexed = build(
            4,
            1,
            2,
            3,
            &[0, 1, 2, 1],
            &[
                (b"PLTE", vec![1, 2, 3, 4, 5, 6, 7, 8, 9]),
                (b"tRNS", vec![0, 128]),
            ],
            false,
        );
        assert_eq!(
            read(&indexed).unwrap().data,
            [1, 2, 3, 0, 4, 5, 6, 128, 7, 8, 9, 255, 4, 5, 6, 128]
        );
        let outside = build(2, 1, 8, 3, &[0, 3], &[(b"PLTE", vec![1, 2, 3])], false);
        assert_eq!(read(&outside).unwrap_err(), "index 3 not in palette");
    }

    #[test]
    fn de_interlaces_every_depth() {
        let (width, height) = (11, 9);
        for (depth, color_type, channels) in [
            (1u8, 0u8, 1usize),
            (4, 3, 1),
            (8, 6, 4),
            (16, 2, 3),
            (8, 4, 2),
        ] {
            let max = (1u32 << depth) - 1;
            let samples: Vec<u32> = (0..width * height * channels)
                .map(|i| (i as u32 * 7919 + 13) % (max.min(15) + 1))
                .collect();
            let palette: Vec<u8> = (0..48).collect();
            let extra = if color_type == 3 {
                vec![(b"PLTE", palette)]
            } else {
                vec![]
            };
            let plain = read(&build(
                width, height, depth, color_type, &samples, &extra, false,
            ))
            .unwrap();
            let interlaced = read(&build(
                width, height, depth, color_type, &samples, &extra, true,
            ))
            .unwrap();
            assert_eq!(plain, interlaced, "depth {depth}, color type {color_type}");
        }
    }

    #[test]
    fn refuses_sizes_the_image_data_cannot_hold() {
        let mut png = SIGNATURE.to_vec();
        let mut header = Vec::new();
        header.extend_from_slice(&60000u32.to_be_bytes());
        header.extend_from_slice(&60000u32.to_be_bytes());
        header.extend_from_slice(&[8, 6, 0, 0, 0]);
        chunk(&mut png, b"IHDR", &header);
        chunk(&mut png, b"IDAT", &zlib_stored(&[0; 64]));
        chunk(&mut png, b"IEND", &[]);
        assert_eq!(read(&png).unwrap_err(), "invalid image data");
    }

    #[test]
    fn rejects_what_pngjs_rejects() {
        let good = build(1, 1, 8, 6, &[1, 2, 3, 255], &[], false);
        assert!(read(&good).is_ok());
        let mut trailing = good.clone();
        trailing.push(0);
        assert_eq!(
            read(&trailing).unwrap_err(),
            "unrecognised content at end of stream"
        );
        assert!(read(&good[..good.len() - 1]).is_err());
        let mut crc = good.clone();
        crc[29] ^= 1;
        assert_eq!(read(&crc).unwrap_err(), "Crc error");
        // An unknown ancillary chunk is skipped without a CRC check, an unknown critical chunk fails.
        let mut ancillary = build(1, 1, 8, 6, &[1, 2, 3, 255], &[(b"teXt", vec![1, 2])], false);
        let at = ancillary
            .windows(4)
            .position(|window| window == b"teXt")
            .unwrap()
            + 6;
        ancillary[at] ^= 0xff;
        assert!(read(&ancillary).is_ok());
        let critical = build(1, 1, 8, 6, &[1, 2, 3, 255], &[(b"ABCD", vec![])], false);
        assert_eq!(
            read(&critical).unwrap_err(),
            "Unsupported critical chunk type ABCD"
        );
        let no_palette = build(1, 1, 8, 3, &[0], &[], false);
        assert_eq!(read(&no_palette).unwrap_err(), "Expected palette not found");
    }
}
