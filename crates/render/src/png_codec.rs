//! PNG files from and to 8-bit RGBA, on top of the png crate.
use std::error::Error;
use std::io::{Cursor, Write};

use pixelator_engine::document::blank_raster;
use pixelator_engine::errors::AppResult;
use png::{BitDepth, ColorType, DecodeOptions, Decoder, Encoder, Limits, Transformations};

use crate::images::enlarge_row;
use crate::internal_error;

/// Decoded pixels, four bytes per pixel, row by row.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
}

/// An RGBA raster (`width * height * 4` bytes) as an 8-bit RGBA PNG. A failure is a bug or an impossible size, never a
/// user mistake.
pub fn write(width: i64, height: i64, rgba: &[u8]) -> AppResult<Vec<u8>> {
    write_enlarged(width, height, rgba, 1)
}

/// Like write, enlarged by nearest neighbor. Only one enlarged row is in memory at a time, because a sheet at 16× can
/// take gigabytes.
pub fn write_enlarged(width: i64, height: i64, rgba: &[u8], scale: i64) -> AppResult<Vec<u8>> {
    write_noted(width, height, rgba, scale, None)
}

/// Like write_enlarged, with a copyright note in the metadata of the file.
pub fn write_noted(
    width: i64,
    height: i64,
    rgba: &[u8],
    scale: i64,
    copyright: Option<&str>,
) -> AppResult<Vec<u8>> {
    let encode = || -> Result<Vec<u8>, Box<dyn Error>> {
        let mut out = Vec::new();
        let size = |length: i64| u32::try_from(length * scale);
        let mut encoder = Encoder::new(&mut out, size(width)?, size(height)?);
        encoder.set_color(ColorType::Rgba);
        encoder.set_depth(BitDepth::Eight);
        if let Some(text) = copyright {
            encoder.add_text_chunk("Copyright".to_string(), text.to_string())?;
        }
        let mut writer = encoder.write_header()?;
        let mut image = writer.stream_writer()?;
        let mut enlarged = Vec::new();
        for row in rgba.chunks(width as usize * 4) {
            enlarged.clear();
            enlarge_row(row, scale, &mut enlarged);
            for _ in 0..scale {
                image.write_all(&enlarged)?;
            }
        }
        image.finish()?;
        writer.finish()?;
        Ok(out)
    };
    encode().map_err(|_| internal_error())
}

/// Any PNG as 8-bit RGBA: palettes and transparent colors resolved, 16-bit samples rounded. Damaged files fail,
/// whether the structure, a checksum or the image data is wrong.
pub fn read(bytes: &[u8]) -> Result<RgbaImage, Box<dyn Error>> {
    let mut options = DecodeOptions::default();
    options.set_ignore_checksums(false);
    // Skipping a damaged tRNS chunk would turn transparent pixels opaque.
    options.set_skip_ancillary_crc_failures(false);
    options.set_ignore_text_chunk(true);
    options.set_ignore_iccp_chunk(true);
    let mut decoder = Decoder::new_with_options(Cursor::new(bytes), options);
    // The size check below bounds the memory by the size of the file, so large images need no fixed limit.
    decoder.set_limits(Limits { bytes: usize::MAX });
    let header = decoder.read_header_info()?;
    let (width, height) = header.size();
    let indexed = header.color_type == ColorType::Indexed;
    let promised = u128::from(width) * u128::from(height) * header.bits_per_pixel() as u128 / 8;
    // Deflate shrinks data at most about 1032:1. A header that promises more than the file can hold is broken, and
    // failing here keeps a tiny file from reserving gigabytes.
    if promised > bytes.len() as u128 * 1100 {
        return Err("The file is too short for its image size.".into());
    }
    decoder.set_transformations(if indexed {
        Transformations::IDENTITY
    } else {
        Transformations::ALPHA
    });
    let mut reader = decoder.read_info()?;
    let mut raw = blank_raster(
        reader
            .output_buffer_size()
            .ok_or("The image is too large.")?,
    )?;
    let output = reader.next_frame(&mut raw)?;
    reader.finish()?;
    if output.bit_depth == BitDepth::Sixteen {
        round_to_bytes(&mut raw);
    }
    if output.color_type == ColorType::Rgba {
        return Ok(RgbaImage {
            width,
            height,
            data: raw,
        });
    }
    let mut data = blank_raster(width as usize * height as usize * 4)?;
    let pixels = data.as_chunks_mut::<4>().0;
    if indexed {
        let info = reader.info();
        let colors = info
            .palette
            .as_deref()
            .unwrap_or_default()
            .as_chunks::<3>()
            .0;
        let alphas = info.trns.as_deref().unwrap_or_default();
        let depth = output.bit_depth as usize;
        let rows = pixels.chunks_mut(width as usize);
        for (row, samples) in rows.zip(raw.chunks(output.line_size)) {
            for (x, pixel) in row.iter_mut().enumerate() {
                let shift = 8 - depth - x * depth % 8;
                let mask = u8::MAX >> (8 - depth);
                let index = usize::from((samples[x * depth / 8] >> shift) & mask);
                // The png crate would paint an index outside the palette black.
                let &[red, green, blue] = colors
                    .get(index)
                    .ok_or("A pixel's index lies outside the palette.")?;
                *pixel = [red, green, blue, alphas.get(index).copied().unwrap_or(255)];
            }
        }
    } else {
        for (pixel, &[gray, alpha]) in pixels.iter_mut().zip(raw.as_chunks::<2>().0) {
            *pixel = [gray, gray, gray, alpha];
        }
    }
    Ok(RgbaImage {
        width,
        height,
        data,
    })
}

/// Rounds big-endian 16-bit samples to 8 bits, in place.
fn round_to_bytes(samples: &mut Vec<u8>) {
    let count = samples.len() / 2;
    for i in 0..count {
        let sample = u16::from_be_bytes([samples[i * 2], samples[i * 2 + 1]]);
        samples[i] = ((u32::from(sample) + 128) / 257) as u8;
    }
    samples.truncate(count);
}
