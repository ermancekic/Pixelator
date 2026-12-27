//! export_asset: the files of an asset, written to a folder so that a failed export leaves the previous files alone.
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use pixelator_engine::AppError;
use pixelator_engine::rules::MAX_FRAMES;
use pixelator_render::export_encode::encode_export;
use pixelator_render::export_plan::{
    ExportContent, ExportFormat, ExportNaming, ExportOptions, ExportPlace, ExportRequest,
    ExportSubject, TilesetTarget, plan_export,
};
use pixelator_render::gif::MAX_EXPORT_SCALE;
use pixelator_render::tileset_formats::{MAX_EXTRUDE, MAX_SPACING};
use serde::Deserialize;
use serde_json::{Value, json};

use super::ToolContext;
use crate::contracts::{id, input, tag_name};
use crate::errors::internal;
use crate::lock;
use crate::schema::{Schema, choice, int, object, pattern, text};
use crate::store::ProjectBundle;

/// The formats of the tool. One can stand for several files of the export plan.
#[derive(Clone, Copy, Debug, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Format {
    Png,
    Json,
    Unity,
    Sheet,
    Gif,
    Tiled,
    Godot,
    Aseprite,
}

impl Format {
    fn request(self, options: ExportOptions) -> ExportRequest {
        let (format, targets) = match self {
            Format::Png => (ExportFormat::Png, None),
            Format::Json => (ExportFormat::Project, None),
            Format::Unity => (ExportFormat::Unity, None),
            Format::Sheet => (ExportFormat::Sheet, None),
            Format::Gif => (ExportFormat::Gif, None),
            Format::Tiled => (
                ExportFormat::Tileset,
                Some(vec![TilesetTarget::Tsj, TilesetTarget::Tsx]),
            ),
            Format::Godot => (ExportFormat::Godot, None),
            Format::Aseprite => (ExportFormat::Aseprite, None),
        };
        ExportRequest {
            targets,
            ..ExportRequest::new(format, options)
        }
    }
}

#[derive(Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportInput {
    asset_id: String,
    format: Format,
    #[serde(flatten)]
    options: ExportOptions,
    output_dir: Option<PathBuf>,
    file_name: Option<String>,
}

/// The fields of ExportOptions, for the tool and the download route.
pub fn option_fields() -> [(&'static str, Schema); 7] {
    [
        ("frameId", id().optional()),
        ("tag", tag_name().optional()),
        ("columns", int(1..=MAX_FRAMES as i64).optional()),
        ("scale", int(1..=MAX_EXPORT_SCALE).optional()),
        ("extrude", int(0..=MAX_EXTRUDE).optional()),
        ("spacing", int(0..=MAX_SPACING).optional()),
        ("pixelsPerUnit", int(1..=4096).optional()),
    ]
}

input!(ExportInput, {
    let [
        frame_id,
        tag,
        columns,
        scale,
        extrude,
        spacing,
        pixels_per_unit,
    ] = option_fields();
    object(vec![
        ("assetId", id()),
        (
            "format",
            choice([
                "png", "json", "unity", "sheet", "gif", "tiled", "godot", "aseprite",
            ])
            .default("png"),
        ),
        frame_id,
        tag,
        columns,
        scale,
        extrude,
        spacing,
        ("outputDir", text(1..=1000).optional()),
        (
            "fileName",
            pattern(
                "^[A-Za-z0-9_-]{1,80}$",
                "1-80 letters, digits, _ or -, without extension",
            )
            .optional(),
        ),
        pixels_per_unit,
    ])
});

/// The bytes of one export file: images and GIFs encoded, data as indented JSON, the project compact because it lists
/// every pixel of every revision.
pub fn file_bytes(
    content: &ExportContent,
    project: Option<&ProjectBundle>,
) -> Result<Vec<u8>, AppError> {
    match content {
        ExportContent::Image(_) | ExportContent::Gif(_) => encode_export(content),
        ExportContent::Text(text) => Ok(text.clone().into_bytes()),
        ExportContent::Bytes(bytes) => Ok(bytes.clone()),
        ExportContent::Data(value) => Ok(format!("{value:#}").into_bytes()),
        ExportContent::Project => {
            let project = project.ok_or_else(|| internal("The project file was not loaded."))?;
            serde_json::to_vec(project).map_err(internal)
        }
    }
}

// All files are staged on the destination volume. Keep originals until the last rename succeeds.
struct PendingFile {
    target: PathBuf,
    staged: PathBuf,
    backup: PathBuf,
}

/// Puts the staged files in place, all of them or none.
fn publish(files: &[PendingFile]) -> io::Result<()> {
    // Two exports of the same name must not mix their files.
    static PUBLISHING: Mutex<()> = Mutex::new(());
    let _publishing = lock(&PUBLISHING);
    let mut undo = Vec::new();
    let result = (|| {
        for file in files {
            let backup = match fs::symlink_metadata(&file.target) {
                Ok(metadata) => {
                    if !metadata.is_file() || metadata.permissions().readonly() {
                        return Err(io::Error::new(
                            io::ErrorKind::PermissionDenied,
                            "Export target is not a writable file.",
                        ));
                    }
                    fs::rename(&file.target, &file.backup)?;
                    Some(&file.backup)
                }
                Err(error) if error.kind() == io::ErrorKind::NotFound => None,
                Err(error) => return Err(error),
            };
            let installed = fs::rename(&file.staged, &file.target);
            if backup.is_some() || installed.is_ok() {
                undo.push((&file.target, backup));
            }
            installed?;
        }
        Ok(())
    })();
    if result.is_err() {
        for (target, backup) in undo.into_iter().rev() {
            let rollback = match backup {
                Some(path) => fs::rename(path, target),
                None => fs::remove_file(target),
            };
            if let Err(error) = rollback
                && error.kind() != io::ErrorKind::NotFound
            {
                eprintln!(
                    "Cannot restore {}: {error}. Backup: {backup:?}",
                    target.display()
                );
            }
        }
    }
    result
}

/// Writes files into a folder: name and bytes, made one after the other. Returns their paths.
fn write_files<'a>(
    dir: &Path,
    files: impl Iterator<Item = (&'a str, Result<Vec<u8>, AppError>)>,
) -> Result<Vec<PathBuf>, AppError> {
    fs::create_dir_all(dir).map_err(internal)?;
    let staging = dir.join(format!(".pixelator-{}", uuid::Uuid::new_v4()));
    fs::create_dir(&staging).map_err(internal)?;
    let mut pending = Vec::new();
    let stage = || {
        for (index, (name, bytes)) in files.enumerate() {
            let file = PendingFile {
                target: dir.join(name),
                staged: staging.join(format!("new-{index}")),
                backup: staging.join(name),
            };
            let written = fs::write(&file.staged, bytes?);
            pending.push(file);
            written.map_err(internal)?;
        }
        publish(&pending).map_err(internal)
    };
    let result = stage();
    // Never delete an original if the OS prevented rollback.
    for file in &pending {
        let _ = fs::remove_file(if result.is_ok() {
            &file.backup
        } else {
            &file.staged
        });
    }
    if let Err(error) = fs::remove_dir(&staging) {
        eprintln!("Retained export files at {}: {error}", staging.display());
    }
    result?;
    Ok(pending.into_iter().map(|file| file.target).collect())
}

pub fn export_asset(context: &ToolContext, input: ExportInput) -> Result<Value, AppError> {
    let (detail, project) = {
        let store = context.store();
        let project = match input.format {
            Format::Json => Some(store.export_asset(&input.asset_id)?),
            _ => None,
        };
        (store.get_asset(&input.asset_id)?, project)
    };
    let dir = match &input.output_dir {
        Some(dir) if !dir.is_absolute() => {
            return Err(AppError::new(
                "INVALID_PATH",
                "outputDir must be an absolute path.",
            ));
        }
        Some(dir) => std::path::absolute(dir).map_err(internal)?,
        None => context.export_dir.clone(),
    };
    let naming = ExportNaming {
        place: Some(match input.output_dir {
            Some(_) => ExportPlace::Folder,
            None => ExportPlace::Exports,
        }),
        file_name: input.file_name,
    };
    let request = input.format.request(input.options.clone());
    let files = plan_export(ExportSubject::from(&detail), &request, &naming)?;
    let paths = write_files(
        &dir,
        files.iter().map(|file| {
            let bytes = file
                .content()
                .and_then(|content| file_bytes(&content, project.as_ref()));
            (file.name.as_str(), bytes)
        }),
    )?;
    // Links repeat the request; an extrude or spacing of 0 stays out of them.
    let link = ExportOptions {
        extrude: input.options.extrude.filter(|value| *value != 0),
        spacing: input.options.spacing.filter(|value| *value != 0),
        ..input.options
    };
    let written = files
        .iter()
        .zip(&paths)
        .map(|(file, path)| {
            let mut entry = json!({ "path": path.to_string_lossy() });
            if let Some(base_url) = context.base_url {
                entry["downloadUrl"] = json!(format!("{base_url}{}", file.url(&link)));
            }
            entry
        })
        .collect::<Vec<_>>();
    let mut out = json!({ "assetId": detail.asset.id, "revisionId": detail.revision.id });
    if let (Value::Object(out), Value::Object(first)) = (&mut out, &written[0]) {
        out.extend(first.clone());
    }
    out["files"] = json!(written);
    Ok(out)
}
