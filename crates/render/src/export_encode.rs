//! The bytes of an image or GIF export file: PNG enlarged by nearest neighbor, or a GIF with index 0 transparent. Both
//! carry the credit line.
use pixelator_engine::errors::AppResult;

use crate::credit::CREDIT;
use crate::export_plan::{ExportContent, GifContent, ImageContent};
use crate::gif::{GifFrame, encode_gif};
use crate::images::valid_scale;
use crate::png_codec;

/// Image and GIF contents as file bytes. Data, text and project contents are written by the caller (JSON or text);
/// passing one here is a caller bug and fails as an internal error.
pub fn encode_export(content: &ExportContent<'_>) -> AppResult<Vec<u8>> {
    match content {
        ExportContent::Image(image) => encode_image(image),
        ExportContent::Gif(gif) => encode_gif_content(gif),
        _ => Err(crate::internal_error()),
    }
}

/// A PNG of the image enlarged by nearest neighbor.
fn encode_image(content: &ImageContent) -> AppResult<Vec<u8>> {
    let scale = valid_scale(content.scale as f64)?;
    png_codec::write_noted(
        content.width,
        content.height,
        &content.rgba,
        scale,
        Some(CREDIT),
    )
}

/// The animated GIF: every timeline frame enlarged by nearest neighbor, index 0 transparent.
fn encode_gif_content(content: &GifContent<'_>) -> AppResult<Vec<u8>> {
    let rasters = content
        .frames
        .iter()
        .map(|frame| content.indices(frame))
        .collect::<AppResult<Vec<_>>>()?;
    let frames: Vec<GifFrame<'_>> = content
        .frames
        .iter()
        .zip(&rasters)
        .map(|(frame, indices)| GifFrame {
            indices,
            // GIF measures time in hundredths. Browsers stretch delays below 20 ms.
            delay_cs: ((frame.duration_ms + 5) / 10).max(2),
        })
        .collect();
    encode_gif(
        content.width,
        content.height,
        content.scale,
        content.palette,
        &frames,
        content.looping,
    )
}
