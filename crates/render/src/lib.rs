//! Images and files made from Pixelator documents: PNG import and rendering, inspection images, animated GIFs,
//! sprite sheets, export plans and the tileset and palette file formats.
pub mod aseprite;
pub mod export_encode;
pub mod export_layout;
pub mod export_plan;
pub mod gif;
pub mod images;
pub mod inspect;
pub mod palette_formats;
pub mod png_codec;
pub mod sprite_frames;
pub mod tileset_formats;

use pixelator_engine::errors::AppError;

/// A failure that only a bug or an impossible size causes; the server reports it like any unexpected error.
pub(crate) fn internal_error() -> AppError {
    AppError::with_status(
        "INTERNAL_ERROR",
        "An internal error occurred. Details are in the server log.",
        500,
    )
}
