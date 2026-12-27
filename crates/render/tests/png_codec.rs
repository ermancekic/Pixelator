//! Reading every kind of PNG as RGBA, and refusing damaged files.
use pixelator_render::png_codec::{RgbaImage, read, write, write_enlarged, write_noted};

const SIGNATURE: &[u8] = b"\x89PNG\r\n\x1a\n";

fn crc32(bytes: &[u8]) -> u32 {
    !bytes.iter().fold(u32::MAX, |crc, &byte| {
        (0..8).fold(crc ^ u32::from(byte), |crc, _| {
            (crc >> 1) ^ (0xedb8_8320 * (crc & 1))
        })
    })
}

fn chunk(out: &mut Vec<u8>, name: &[u8; 4], data: &[u8]) {
    let body = [&name[..], data].concat();
    out.extend_from_slice(&(data.len() as u32).to_be_bytes());
    out.extend_from_slice(&body);
    out.extend_from_slice(&crc32(&body).to_be_bytes());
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

/// The start of a chunk's data in a file.
fn data_at(png: &[u8], name: &[u8; 4]) -> usize {
    let at = png.windows(4).position(|window| window == name);
    at.expect("the chunk") + 4
}

fn pixels(png: &[u8]) -> Vec<u8> {
    read(png).unwrap().data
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
fn widens_gray_low_depths_and_rounds_16_bit_samples() {
    let gray1 = build(3, 1, 1, 0, &[0, 1, 1], &[], false);
    assert_eq!(
        pixels(&gray1),
        [0, 0, 0, 255, 255, 255, 255, 255, 255, 255, 255, 255]
    );
    let gray2 = pixels(&build(4, 1, 2, 0, &[0, 1, 2, 3], &[], false));
    let shades: Vec<u8> = gray2.chunks(4).map(|px| px[0]).collect();
    assert_eq!(shades, [0, 85, 170, 255]);
    let gray4 = build(2, 1, 4, 0, &[5, 15], &[], false);
    assert_eq!(pixels(&gray4), [85, 85, 85, 255, 255, 255, 255, 255]);
    // Rounded, not cut: 0x0182 is 2 and 0x00ff is 1.
    let samples = [0x0182, 0xffff, 0x00ff, 0x8080, 0xfffe, 0];
    let gray16 = build(3, 1, 16, 4, &samples, &[], false);
    assert_eq!(
        pixels(&gray16),
        [2, 2, 2, 255, 1, 1, 1, 128, 255, 255, 255, 0]
    );
}

#[test]
fn turns_the_transparent_color_and_palette_alpha_into_alpha() {
    let rgb = build(
        2,
        1,
        8,
        2,
        &[10, 20, 30, 40, 50, 60],
        &[(b"tRNS", vec![0, 10, 0, 20, 0, 30])],
        false,
    );
    assert_eq!(pixels(&rgb), [10, 20, 30, 0, 40, 50, 60, 255]);
    let gray = build(2, 1, 4, 0, &[3, 4], &[(b"tRNS", vec![0, 3])], false);
    assert_eq!(pixels(&gray), [51, 51, 51, 0, 68, 68, 68, 255]);
    // Two 16-bit colors that only differ in their low bytes: just the exact one is transparent.
    let rgb16 = build(
        2,
        1,
        16,
        2,
        &[0x0102, 0x0304, 0x0506, 0x0103, 0x0304, 0x0506],
        &[(b"tRNS", vec![1, 2, 3, 4, 5, 6])],
        false,
    );
    assert_eq!(pixels(&rgb16), [1, 3, 5, 0, 1, 3, 5, 255]);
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
        pixels(&indexed),
        [1, 2, 3, 0, 4, 5, 6, 128, 7, 8, 9, 255, 4, 5, 6, 128]
    );
}

#[test]
fn refuses_an_index_outside_the_palette_and_a_missing_palette() {
    let outside = build(2, 1, 8, 3, &[0, 3], &[(b"PLTE", vec![1, 2, 3])], false);
    let error = read(&outside).unwrap_err().to_string();
    assert_eq!(error, "A pixel's index lies outside the palette.");
    assert!(read(&build(1, 1, 8, 3, &[0], &[], false)).is_err());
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
fn refuses_a_tiny_file_that_promises_gigabytes() {
    let mut header = [60_000u32.to_be_bytes(), 60_000u32.to_be_bytes()].concat();
    header.extend_from_slice(&[8, 6, 0, 0, 0]);
    let mut png = SIGNATURE.to_vec();
    chunk(&mut png, b"IHDR", &header);
    chunk(&mut png, b"IDAT", &zlib_stored(&[0; 64]));
    chunk(&mut png, b"IEND", &[]);
    let error = read(&png).unwrap_err().to_string();
    assert_eq!(error, "The file is too short for its image size.");
}

#[test]
fn refuses_truncated_files_and_damage_anywhere() {
    let transparent = [(b"tRNS", vec![0, 1, 0, 2, 0, 3])];
    let good = build(1, 1, 8, 2, &[1, 2, 3], &transparent, false);
    assert!(read(&good).is_ok());
    for length in 0..good.len() {
        assert!(read(&good[..length]).is_err(), "cut to {length} bytes");
    }
    for at in 0..good.len() {
        let mut damaged = good.clone();
        damaged[at] ^= 1;
        assert!(read(&damaged).is_err(), "byte {at} changed");
    }
    // Fewer rows than the header promises, with every checksum right.
    let mut short = SIGNATURE.to_vec();
    let start = data_at(&good, b"IHDR");
    let mut header = good[start..start + 13].to_vec();
    header[7] = 2;
    chunk(&mut short, b"IHDR", &header);
    chunk(&mut short, b"IDAT", &zlib_stored(&[0, 1, 2, 3]));
    chunk(&mut short, b"IEND", &[]);
    assert!(read(&short).is_err());
}

#[test]
fn accepts_text_chunks_and_bytes_after_the_end_but_no_unknown_critical_chunk() {
    let mut png = build(
        1,
        1,
        8,
        6,
        &[1, 2, 3, 255],
        &[(b"tEXt", b"a\0b".to_vec())],
        false,
    );
    png.extend_from_slice(b"more");
    assert_eq!(pixels(&png), [1, 2, 3, 255]);
    let critical = build(1, 1, 8, 6, &[1, 2, 3, 255], &[(b"ABCD", vec![])], false);
    assert!(read(&critical).is_err());
}

#[test]
fn writes_an_enlarged_file_that_repeats_every_pixel() {
    let (width, height, scale) = (5, 3, 4);
    let rgba: Vec<u8> = (0..width * height * 4).map(|i| (i * 37) as u8).collect();
    let image = read(&write_enlarged(width, height, &rgba, scale).unwrap()).unwrap();
    assert_eq!([image.width, image.height], [20, 12]);
    for (i, pixel) in image.data.chunks(4).enumerate() {
        let (x, y) = (i as i64 % 20 / scale, i as i64 / 20 / scale);
        let from = ((y * width + x) * 4) as usize;
        assert_eq!(pixel, &rgba[from..from + 4], "{i}");
    }
    assert!(write_enlarged(width, height, &rgba[4..], scale).is_err());
    assert!(write_enlarged(0, height, &rgba, scale).is_err());
}

#[test]
fn writes_a_copyright_note_beside_the_unchanged_pixels() {
    let rgba = [1, 2, 3, 255, 4, 5, 6, 0];
    let noted = write_noted(2, 1, &rgba, 3, Some("Credit (https://example.com)")).unwrap();
    let plain = write_enlarged(2, 1, &rgba, 3).unwrap();
    let mut note = Vec::new();
    chunk(
        &mut note,
        b"tEXt",
        b"Copyright\0Credit (https://example.com)",
    );
    let at = data_at(&noted, b"tEXt") - 8;
    assert_eq!(noted[at..at + note.len()], note);
    assert!(at < data_at(&noted, b"IDAT"));
    assert_eq!(read(&noted).unwrap(), read(&plain).unwrap());
    assert!(!plain.windows(4).any(|window| window == b"tEXt"));
}
