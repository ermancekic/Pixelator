//! Pixelator's document model. Everything here is pure: no files, no network, no clock.
pub mod color;
pub mod document;
pub mod edit;
pub mod errors;
pub mod json;
pub mod motion;
pub mod operations;
pub mod paint;
pub mod presets;
pub mod raster_text;
pub mod rotation;
pub mod rules;
pub mod tiles;
pub mod types;
pub mod upgrade;
pub mod validate;

pub use errors::AppError;
