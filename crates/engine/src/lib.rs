//! Pixelator's document model. Everything here is pure: no files, no network, no clock.
pub mod engine;
pub mod errors;
pub mod json;
pub mod paint;
pub mod raster_text;
pub mod tiles;
pub mod types;

pub use errors::AppError;
