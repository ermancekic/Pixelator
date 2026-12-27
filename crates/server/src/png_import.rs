//! Importing a PNG or Aseprite file as an asset, from the editor's upload or from a tool call.
use std::path::Path;
use std::sync::Mutex;

use base64::Engine as _;
use base64::alphabet;
use base64::engine::{DecodePaddingMode, GeneralPurpose, GeneralPurposeConfig};
use pixelator_engine::AppError;
use pixelator_engine::rules::MAX_FRAMES;
use pixelator_engine::types::{AssetDetail, AssetType};
use pixelator_render::aseprite::document_from_aseprite;
use pixelator_render::images::{PngImportOptions, document_from_png};
use serde::{Deserialize, Serialize};

use crate::contracts::{
    CreateAssetInput, asset_tags, asset_type, duration_ms, id, input, name, size,
};
use crate::lock;
use crate::schema::{Schema, int, object, text};
use crate::store::Store;

const MAX_FILE_BYTES: u64 = 16 * 1024 * 1024;

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct PngImport {
    project_id: String,
    name: String,
    #[serde(rename = "type")]
    kind: AssetType,
    tags: Option<Vec<String>>,
    path: Option<String>,
    png_base64: Option<String>,
    aseprite_base64: Option<String>,
    frame_width: Option<i64>,
    frame_height: Option<i64>,
    frame_count: Option<i64>,
    duration_ms: Option<i64>,
    run_id: Option<String>,
}

/// How to cut a sprite sheet into frames.
fn sheet_fields() -> Vec<(&'static str, Schema)> {
    vec![
        ("frameWidth", size().optional()),
        ("frameHeight", size().optional()),
        ("frameCount", int(1..=MAX_FRAMES as i64).optional()),
        ("durationMs", duration_ms().optional()),
    ]
}

input!(
    PngImport,
    object(vec![
        ("projectId", id()),
        ("name", name()),
        ("type", asset_type()),
        ("tags", asset_tags().optional()),
        ("path", text(1..=1000).optional()),
        ("pngBase64", text(1..).optional()),
    ])
    .extend(sheet_fields())
    .extend(vec![("runId", id().optional())])
);

/// An import from the editor, which has the file itself instead of a path.
#[derive(Clone, Debug, Deserialize)]
#[serde(transparent)]
pub struct PngUpload(pub PngImport);

input!(
    PngUpload,
    object(vec![
        ("projectId", id()),
        ("name", name()),
        ("type", asset_type()),
        ("pngBase64", text(1..).optional()),
        ("asepriteBase64", text(1..).optional()),
    ])
    .extend(sheet_fields())
);

/// An imported asset, and what its file held that an asset cannot.
#[derive(Debug, Serialize)]
pub struct Imported {
    #[serde(flatten)]
    pub detail: AssetDetail,
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<String>,
}

enum File {
    Png(Vec<u8>),
    Aseprite(Vec<u8>),
}

/// The file behind base64 text, which may carry a data URL prefix, line breaks and no padding. Unreadable text gives an
/// empty file, which the import refuses with PNG_REQUIRED or ASEPRITE_REQUIRED.
fn decode(text: &str) -> Vec<u8> {
    const BASE64: GeneralPurpose = GeneralPurpose::new(
        &alphabet::STANDARD,
        GeneralPurposeConfig::new().with_decode_padding_mode(DecodePaddingMode::Indifferent),
    );
    let text = text.strip_prefix("data:image/png;base64,").unwrap_or(text);
    let text: String = text.split_whitespace().collect();
    BASE64.decode(text).unwrap_or_default()
}

fn read_file(path: &Path) -> Result<File, AppError> {
    let is = |extension: &str| {
        path.extension()
            .is_some_and(|own| own.eq_ignore_ascii_case(extension))
    };
    let aseprite = is("aseprite") || is("ase");
    if !path.is_absolute() || !(aseprite || is("png")) {
        return Err(AppError::new(
            "INVALID_PATH",
            "path must be an absolute path to a .png, .aseprite or .ase file.",
        ));
    }
    let metadata = std::fs::metadata(path)
        .ok()
        .filter(|metadata| metadata.is_file())
        .ok_or_else(|| AppError::with_status("NOT_FOUND", "No file exists at this path.", 404))?;
    if metadata.len() > MAX_FILE_BYTES {
        return Err(AppError::new("FILE_SIZE", "The file is larger than 16 MB."));
    }
    let bytes = std::fs::read(path)
        .map_err(|_| AppError::new("FILE_UNREADABLE", "The file could not be read."))?;
    Ok(if aseprite {
        File::Aseprite(bytes)
    } else {
        File::Png(bytes)
    })
}

impl PngImport {
    /// Reads the file and stores it as a new asset. The store stays free while the image is decoded.
    pub fn run(self, store: &Mutex<Store>) -> Result<Imported, AppError> {
        let file = match (&self.path, &self.png_base64, &self.aseprite_base64) {
            (Some(path), None, None) => read_file(Path::new(path))?,
            (None, Some(text), None) => File::Png(decode(text)),
            (None, None, Some(text)) => File::Aseprite(decode(text)),
            _ => {
                return Err(AppError::new(
                    "INVALID_INPUT",
                    "Give exactly one file, by its path or as base64.",
                ));
            }
        };
        let style = lock(store).get_project(&self.project_id)?.style;
        let options = PngImportOptions {
            kind: self.kind,
            frame_width: self.frame_width,
            frame_height: self.frame_height,
            frame_count: self.frame_count,
            duration_ms: self.duration_ms,
        };
        let (label, document, notes) = match file {
            File::Png(png) => {
                let document =
                    document_from_png(&png, style.max_colors, style.palette_locked, &options)?;
                ("PNG imported", document, Vec::new())
            }
            File::Aseprite(_) if options != PngImportOptions::new(self.kind) => {
                return Err(AppError::new(
                    "INVALID_INPUT",
                    "An Aseprite file brings its own frames; frameWidth, frameHeight, frameCount and durationMs are for PNG sheets.",
                ));
            }
            File::Aseprite(bytes) => {
                let (document, notes) = document_from_aseprite(&bytes, &style, self.kind)?;
                ("Aseprite file imported", document, notes)
            }
        };
        let input = CreateAssetInput {
            tags: self.tags,
            run_id: self.run_id,
            ..CreateAssetInput::new(self.project_id, self.name, self.kind)
        };
        let detail = lock(store).import_document(input, document, label)?;
        Ok(Imported { detail, notes })
    }
}
