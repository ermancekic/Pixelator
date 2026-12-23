//! The bytes of an image or GIF export file: PNG enlarged by nearest neighbor, or a GIF with index 0 transparent.
use pixelator_engine::errors::AppResult;

use crate::export_plan::{ExportContent, GifContent, ImageContent};
use crate::gif::{GifFrame, encode_gif};
use crate::images::encode_png;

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
    encode_png(
        content.width,
        content.height,
        content.rgba.clone(),
        content.scale,
    )
}

/// The animated GIF: every timeline frame enlarged by nearest neighbor, index 0 transparent.
fn encode_gif_content(content: &GifContent<'_>) -> AppResult<Vec<u8>> {
    let scale = content.scale;
    let (width, height) = crate::gif::dimensions(content.width, content.height, scale)?;
    let mut rasters = Vec::with_capacity(content.frames.len());
    for frame in &content.frames {
        let source = content.indices(frame)?;
        let indices = if scale > 1 {
            let mut enlarged = vec![0u8; (width * height) as usize];
            for y in 0..height {
                let from = ((y / scale) * content.width) as usize;
                let row = &mut enlarged[(y * width) as usize..((y + 1) * width) as usize];
                for (x, target) in row.iter_mut().enumerate() {
                    *target = source[from + x / scale as usize];
                }
            }
            enlarged
        } else {
            source
        };
        // GIF measures time in hundredths. Browsers stretch delays below 20 ms.
        let delay_cs = ((frame.duration_ms + 5) / 10).max(2);
        rasters.push((indices, delay_cs));
    }
    let frames: Vec<GifFrame<'_>> = rasters
        .iter()
        .map(|(indices, delay_cs)| GifFrame {
            indices,
            delay_cs: *delay_cs,
        })
        .collect();
    encode_gif(width, height, content.palette, &frames, content.looping)
}
