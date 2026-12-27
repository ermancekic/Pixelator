//! Which files an export writes, what each one is called and what it contains. export_asset writes the files, the
//! download route serves one of them and the export window lists and previews them, so all three read this plan.
//! export_encode.rs turns image and GIF contents into bytes.
use pixelator_engine::document::{composite, composite_indices, get_frame};
use pixelator_engine::errors::AppResult;
use pixelator_engine::json::number_value;
use pixelator_engine::types::{
    AnimationTag, Asset, AssetDetail, PixelDocument, Revision, TagDirection,
};
use pixelator_engine::validate::assert_document;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use crate::aseprite::write_aseprite;
use crate::export_layout::{
    SheetLayout, SheetOptions, frames_for, gif_frame_ids, sheet_layout, sheet_raster, tag_frames,
};
use crate::palette_formats::{PaletteFormat, write_palette};
use crate::sprite_frames::godot_sprite_frames;
use crate::tileset_formats::{
    TilesetExportOptions, TilesetLayout, godot_tileset, tiled_tileset, tiled_tileset_xml,
    tileset_layout, tileset_rgba, unity_tileset_manifest,
};

/// The download route's format value. Each key names one kind of file with a fixed extension and MIME type.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum ExportKey {
    Png,
    Json,
    Unity,
    Sheet,
    SheetJson,
    Gif,
    Gpl,
    Hex,
    Pal,
    Tileset,
    Tsj,
    Tsx,
    Tres,
    Aseprite,
}

const JSON_TYPE: &str = "application/json";
const TEXT_TYPE: &str = "text/plain; charset=utf-8";

impl ExportKey {
    pub const ALL: [ExportKey; 14] = [
        ExportKey::Png,
        ExportKey::Json,
        ExportKey::Unity,
        ExportKey::Sheet,
        ExportKey::SheetJson,
        ExportKey::Gif,
        ExportKey::Gpl,
        ExportKey::Hex,
        ExportKey::Pal,
        ExportKey::Tileset,
        ExportKey::Tsj,
        ExportKey::Tsx,
        ExportKey::Tres,
        ExportKey::Aseprite,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            ExportKey::Png => "png",
            ExportKey::Json => "json",
            ExportKey::Unity => "unity",
            ExportKey::Sheet => "sheet",
            ExportKey::SheetJson => "sheet-json",
            ExportKey::Gif => "gif",
            ExportKey::Gpl => "gpl",
            ExportKey::Hex => "hex",
            ExportKey::Pal => "pal",
            ExportKey::Tileset => "tileset",
            ExportKey::Tsj => "tsj",
            ExportKey::Tsx => "tsx",
            ExportKey::Tres => "tres",
            ExportKey::Aseprite => "aseprite",
        }
    }

    /// The file name ending after the stem.
    pub fn extension(self) -> &'static str {
        match self {
            ExportKey::Png => "png",
            ExportKey::Json => "pixelator.json",
            ExportKey::Unity => "unity.json",
            ExportKey::Sheet => "sheet.png",
            ExportKey::SheetJson => "sheet.json",
            ExportKey::Gif => "gif",
            ExportKey::Gpl => "gpl",
            ExportKey::Hex => "hex",
            ExportKey::Pal => "pal",
            ExportKey::Tileset => "tileset.png",
            ExportKey::Tsj => "tsj",
            ExportKey::Tsx => "tsx",
            ExportKey::Tres => "tres",
            ExportKey::Aseprite => "aseprite",
        }
    }

    pub fn mime(self) -> &'static str {
        match self {
            ExportKey::Png | ExportKey::Sheet | ExportKey::Tileset => "image/png",
            ExportKey::Json | ExportKey::Unity | ExportKey::SheetJson | ExportKey::Tsj => JSON_TYPE,
            ExportKey::Gif => "image/gif",
            ExportKey::Gpl | ExportKey::Hex | ExportKey::Pal | ExportKey::Tres => TEXT_TYPE,
            ExportKey::Tsx => "application/xml; charset=utf-8",
            ExportKey::Aseprite => "application/octet-stream",
        }
    }
}

/// What an export produces; one format can write several files.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportFormat {
    Png,
    Sheet,
    Gif,
    Unity,
    Godot,
    Tileset,
    Palette,
    Aseprite,
    Project,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum TilesetTarget {
    Tsx,
    Tsj,
    Tres,
    Unity,
}

/// Options of the download route, in the order its links list them.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportOptions {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub frame_id: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub columns: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scale: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub extrude: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spacing: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pixels_per_unit: Option<i64>,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportRequest {
    pub format: ExportFormat,
    #[serde(flatten)]
    pub options: ExportOptions,
    /// sheet: add the Aseprite JSON (default true).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sheet_json: Option<bool>,
    /// tileset: description files next to the image, in this order.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub targets: Option<Vec<TilesetTarget>>,
    /// palette: the file format (default gpl).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub palette: Option<PaletteFormat>,
}

impl ExportRequest {
    pub fn new(format: ExportFormat, options: ExportOptions) -> Self {
        Self {
            format,
            options,
            sheet_json: None,
            targets: None,
            palette: None,
        }
    }
}

/// download (default): the asset name, as the browser saves it. exports: plus asset and revision IDs and the tag, so
/// revisions sit side by side. folder: plus the tag, stable so the next export replaces the files.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ExportPlace {
    #[default]
    Download,
    Exports,
    Folder,
}

/// fileName replaces the whole stem.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExportNaming {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub place: Option<ExportPlace>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file_name: Option<String>,
}

/// The asset and revision an export describes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ExportSubject<'a> {
    pub asset_id: &'a str,
    pub asset_name: &'a str,
    pub revision_id: &'a str,
    pub document: &'a PixelDocument,
}

impl<'a> ExportSubject<'a> {
    pub fn new(
        asset_id: &'a str,
        asset_name: &'a str,
        revision_id: &'a str,
        document: &'a PixelDocument,
    ) -> Self {
        Self {
            asset_id,
            asset_name,
            revision_id,
            document,
        }
    }

    pub fn of(asset: &'a Asset, revision: &'a Revision) -> Self {
        Self::new(&asset.id, &asset.name, &revision.id, &revision.document)
    }
}

impl<'a> From<&'a AssetDetail> for ExportSubject<'a> {
    fn from(detail: &'a AssetDetail) -> Self {
        Self::of(&detail.asset, &detail.revision)
    }
}

/// RGBA at 1× and the scale to write it at; tiles counts the tiles of a tileset image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageContent {
    pub width: i64,
    pub height: i64,
    pub rgba: Vec<u8>,
    pub scale: i64,
    pub tiles: Option<i64>,
}

/// One GIF frame in playback order.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GifTimelineFrame {
    pub frame_id: String,
    pub duration_ms: i64,
}

/// Frames in playback order; `indices` reads a frame's 1× raster only when the GIF is encoded. looping follows the tag.
#[derive(Clone, Debug, PartialEq)]
pub struct GifContent<'a> {
    pub width: i64,
    pub height: i64,
    pub palette: &'a [String],
    pub scale: i64,
    pub looping: bool,
    pub frames: Vec<GifTimelineFrame>,
    document: &'a PixelDocument,
}

impl GifContent<'_> {
    /// The visible palette indices of one timeline frame at 1×.
    pub fn indices(&self, frame: &GifTimelineFrame) -> AppResult<Vec<u8>> {
        Ok(composite_indices(
            self.document,
            get_frame(self.document, Some(&frame.frame_id))?,
        ))
    }
}

/// Callers serialize data as JSON and write text and bytes as they are; project stands for the asset's project file, which the store
/// supplies.
#[derive(Clone, Debug, PartialEq)]
pub enum ExportContent<'a> {
    Image(ImageContent),
    Gif(GifContent<'a>),
    Data(Value),
    Text(String),
    Bytes(Vec<u8>),
    Project,
}

/// How a file's content is rendered; everything the plan decided is kept here, the pixels are made in `content`.
#[derive(Clone, Debug, PartialEq)]
enum Render {
    FrameImage {
        frame_id: Option<String>,
        scale: i64,
    },
    SheetImage {
        scale: i64,
    },
    Gif {
        scale: i64,
    },
    SheetJson {
        image: String,
        scale: i64,
    },
    UnitySheet {
        image: String,
    },
    UnitySprite,
    SpriteFrames {
        image: String,
    },
    TilesetImage {
        layout: TilesetLayout,
    },
    Tsj {
        image: String,
        layout: TilesetLayout,
    },
    Tsx {
        image: String,
        layout: TilesetLayout,
    },
    Tres {
        image: String,
        layout: TilesetLayout,
    },
    UnityTileset {
        image: String,
        layout: TilesetLayout,
    },
    Palette(PaletteFormat),
    Aseprite,
    Project,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ExportFile<'a> {
    pub key: ExportKey,
    pub name: String,
    pub mime: &'static str,
    /// Written at 1× whatever scale was asked (Unity and Godot textures, Aseprite files), so its link
    /// drops scale.
    pub unscaled: bool,
    subject: ExportSubject<'a>,
    options: ExportOptions,
    render: Render,
}

impl<'a> ExportFile<'a> {
    /// The download route for this file with the given link options (export_url with the subject's asset ID).
    pub fn url(&self, options: &ExportOptions) -> String {
        export_url(self.subject, self.key, self.unscaled, options)
    }

    /// Renders the file. Frame and tag options are checked here; the tile grid is checked while planning.
    pub fn content(&self) -> AppResult<ExportContent<'a>> {
        let document = self.subject.document;
        let ExportSubject {
            asset_id,
            asset_name,
            revision_id,
            ..
        } = self.subject;
        let options = &self.options;
        let frames = || frames_for(document, options.tag.as_deref());
        let sheet_options = || -> AppResult<SheetOptions> {
            Ok(SheetOptions {
                frame_ids: Some(frames()?),
                columns: options.columns,
                ..SheetOptions::default()
            })
        };
        let sheet = || -> AppResult<SheetLayout> { sheet_layout(document, &sheet_options()?) };
        let sheet_image = |at: i64| -> AppResult<ExportContent<'a>> {
            let raster = sheet_raster(document, &sheet_options()?, None)?;
            Ok(ExportContent::Image(ImageContent {
                width: raster.width,
                height: raster.height,
                rgba: raster.rgba,
                scale: at,
                tiles: None,
            }))
        };
        let frame_image = |frame_id: Option<&str>, at: i64| -> AppResult<ExportContent<'a>> {
            Ok(ExportContent::Image(ImageContent {
                width: document.width,
                height: document.height,
                rgba: composite(document, frame_id)?,
                scale: at,
                tiles: None,
            }))
        };
        let tileset_options = TilesetExportOptions {
            extrude: options.extrude,
            spacing: options.spacing,
        };
        Ok(match &self.render {
            Render::FrameImage { frame_id, scale } => frame_image(frame_id.as_deref(), *scale)?,
            Render::SheetImage { scale } => sheet_image(*scale)?,
            Render::Gif { scale } => {
                ExportContent::Gif(gif_content(document, options.tag.as_deref(), *scale)?)
            }
            Render::SheetJson { image, scale } => ExportContent::Data(sheet_manifest(
                asset_name,
                image,
                document,
                &sheet()?,
                *scale,
            )),
            Render::UnitySheet { image } => ExportContent::Data(unity_sheet_manifest(
                asset_id,
                revision_id,
                asset_name,
                document,
                image,
                &sheet()?,
                options.pixels_per_unit,
            )),
            Render::UnitySprite => ExportContent::Data(unity_manifest(
                asset_id,
                revision_id,
                asset_name,
                document,
                options.pixels_per_unit,
            )),
            Render::SpriteFrames { image } => {
                ExportContent::Text(godot_sprite_frames(document, image, &sheet()?))
            }
            Render::TilesetImage { layout } => ExportContent::Image(ImageContent {
                width: layout.image_width,
                height: layout.image_height,
                rgba: tileset_rgba(document, &tileset_options, Some(layout.clone()))?.rgba,
                scale: 1,
                tiles: Some(layout.tile_count),
            }),
            Render::Tsj { image, layout } => {
                ExportContent::Data(tiled_tileset(document, asset_name, image, layout)?)
            }
            Render::Tsx { image, layout } => {
                ExportContent::Text(tiled_tileset_xml(document, asset_name, image, layout)?)
            }
            Render::Tres { image, layout } => {
                ExportContent::Text(godot_tileset(document, image, layout)?)
            }
            Render::UnityTileset { image, layout } => ExportContent::Data(unity_tileset_manifest(
                asset_id,
                revision_id,
                asset_name,
                document,
                image,
                layout,
                options.pixels_per_unit,
            )?),
            Render::Palette(format) => {
                ExportContent::Text(write_palette(&document.palette, *format, asset_name))
            }
            Render::Aseprite => ExportContent::Bytes(write_aseprite(document)?),
            Render::Project => ExportContent::Project,
        })
    }
}

/// A text as part of a file name: every run of characters other than ASCII letters, digits, "_" and "-" becomes one "_".
fn safe(text: &str, length: usize) -> String {
    let mut out = String::with_capacity(text.len());
    let mut in_run = false;
    for c in text.chars() {
        if c.is_ascii_alphanumeric() || c == '_' || c == '-' {
            out.push(c);
            in_run = false;
        } else if !in_run {
            out.push('_');
            in_run = true;
        }
    }
    out.truncate(length);
    out
}

/// The last eight characters.
fn tail8(text: &str) -> &str {
    let start = text.char_indices().rev().nth(7).map_or(0, |(at, _)| at);
    &text[start..]
}

fn stem(subject: &ExportSubject<'_>, tag: Option<&str>, naming: &ExportNaming) -> String {
    if let Some(file_name) = &naming.file_name {
        return file_name.clone();
    }
    let mut name = safe(subject.asset_name, 80);
    if name.is_empty() {
        name = "asset".into();
    }
    let place = naming.place.unwrap_or_default();
    if place == ExportPlace::Download {
        return name;
    }
    if place == ExportPlace::Exports {
        name = format!(
            "{name}-{}-{}",
            tail8(subject.asset_id),
            tail8(subject.revision_id)
        );
    }
    if let Some(tag) = tag.filter(|tag| !tag.is_empty()) {
        name = format!("{name}-{}", safe(tag, 40));
    }
    name
}

/// The files one export writes, in writing order; descriptions name the image they describe as it is named here.
pub fn plan_export<'a>(
    subject: ExportSubject<'a>,
    request: &ExportRequest,
    naming: &ExportNaming,
) -> AppResult<Vec<ExportFile<'a>>> {
    let document = subject.document;
    let base = stem(&subject, request.options.tag.as_deref(), naming);
    let scale = request.options.scale.unwrap_or(1);
    let file = |key: ExportKey, render: Render, unscaled: bool| ExportFile {
        key,
        name: format!("{base}.{}", key.extension()),
        mime: key.mime(),
        unscaled,
        subject,
        options: request.options.clone(),
        render,
    };
    let tileset_files = |targets: &[TilesetTarget]| -> AppResult<Vec<ExportFile<'a>>> {
        let options = TilesetExportOptions {
            extrude: request.options.extrude,
            spacing: request.options.spacing,
        };
        // Reading the tile grid here makes an asset without one fail before any file is named.
        let layout = tileset_layout(document, &options)?;
        let image = file(
            ExportKey::Tileset,
            Render::TilesetImage {
                layout: layout.clone(),
            },
            false,
        );
        let image_name = image.name.clone();
        let mut files = vec![image];
        for target in targets {
            let (image, layout) = (image_name.clone(), layout.clone());
            files.push(match target {
                TilesetTarget::Tsj => file(ExportKey::Tsj, Render::Tsj { image, layout }, false),
                TilesetTarget::Tsx => file(ExportKey::Tsx, Render::Tsx { image, layout }, false),
                TilesetTarget::Tres => file(ExportKey::Tres, Render::Tres { image, layout }, false),
                TilesetTarget::Unity => file(
                    ExportKey::Unity,
                    Render::UnityTileset { image, layout },
                    false,
                ),
            });
        }
        Ok(files)
    };
    Ok(match request.format {
        ExportFormat::Png => vec![file(
            ExportKey::Png,
            Render::FrameImage {
                frame_id: request.options.frame_id.clone(),
                scale,
            },
            false,
        )],
        ExportFormat::Gif => vec![file(ExportKey::Gif, Render::Gif { scale }, false)],
        ExportFormat::Sheet => {
            let image = file(ExportKey::Sheet, Render::SheetImage { scale }, false);
            if request.sheet_json == Some(false) {
                vec![image]
            } else {
                let json = file(
                    ExportKey::SheetJson,
                    Render::SheetJson {
                        image: image.name.clone(),
                        scale,
                    },
                    false,
                );
                vec![image, json]
            }
        }
        ExportFormat::Unity => {
            if document.tileset.is_some() {
                tileset_files(&[TilesetTarget::Unity])?
            } else if document.frames.len() > 1 {
                // The texture comes along at 1×, so the manifest and its image always match.
                let texture = file(ExportKey::Sheet, Render::SheetImage { scale: 1 }, true);
                let manifest = file(
                    ExportKey::Unity,
                    Render::UnitySheet {
                        image: texture.name.clone(),
                    },
                    false,
                );
                vec![texture, manifest]
            } else {
                vec![
                    file(
                        ExportKey::Png,
                        Render::FrameImage {
                            frame_id: None,
                            scale: 1,
                        },
                        true,
                    ),
                    file(ExportKey::Unity, Render::UnitySprite, false),
                ]
            }
        }
        ExportFormat::Godot => {
            if document.tileset.is_some() {
                tileset_files(&[TilesetTarget::Tres])?
            } else {
                // At 1× like the Unity texture, so the regions always match the image.
                let texture = file(ExportKey::Sheet, Render::SheetImage { scale: 1 }, true);
                let image = texture.name.clone();
                let frames = file(ExportKey::Tres, Render::SpriteFrames { image }, false);
                vec![texture, frames]
            }
        }
        ExportFormat::Tileset => tileset_files(request.targets.as_deref().unwrap_or_default())?,
        ExportFormat::Palette => {
            let format = request.palette.unwrap_or(PaletteFormat::Gpl);
            let key = match format {
                PaletteFormat::Gpl => ExportKey::Gpl,
                PaletteFormat::Hex => ExportKey::Hex,
                PaletteFormat::Pal => ExportKey::Pal,
            };
            vec![file(key, Render::Palette(format), false)]
        }
        ExportFormat::Aseprite => vec![file(ExportKey::Aseprite, Render::Aseprite, true)],
        ExportFormat::Project => vec![file(ExportKey::Json, Render::Project, false)],
    })
}

/// The smallest export that contains each file, so the download route can plan one file on its own.
fn file_source(key: ExportKey, options: &ExportOptions) -> ExportRequest {
    let request = |format: ExportFormat| ExportRequest::new(format, options.clone());
    match key {
        ExportKey::Png => request(ExportFormat::Png),
        ExportKey::Json => request(ExportFormat::Project),
        ExportKey::Unity => request(ExportFormat::Unity),
        ExportKey::Sheet | ExportKey::SheetJson => request(ExportFormat::Sheet),
        ExportKey::Gif => request(ExportFormat::Gif),
        ExportKey::Gpl => ExportRequest {
            palette: Some(PaletteFormat::Gpl),
            ..request(ExportFormat::Palette)
        },
        ExportKey::Hex => ExportRequest {
            palette: Some(PaletteFormat::Hex),
            ..request(ExportFormat::Palette)
        },
        ExportKey::Pal => ExportRequest {
            palette: Some(PaletteFormat::Pal),
            ..request(ExportFormat::Palette)
        },
        ExportKey::Tileset => request(ExportFormat::Tileset),
        ExportKey::Tsj => ExportRequest {
            targets: Some(vec![TilesetTarget::Tsj]),
            ..request(ExportFormat::Tileset)
        },
        ExportKey::Tsx => ExportRequest {
            targets: Some(vec![TilesetTarget::Tsx]),
            ..request(ExportFormat::Tileset)
        },
        ExportKey::Tres => request(ExportFormat::Godot),
        ExportKey::Aseprite => request(ExportFormat::Aseprite),
    }
}

/// The one file the download route serves under a key, named as the browser saves it.
pub fn export_file<'a>(
    subject: ExportSubject<'a>,
    key: ExportKey,
    options: &ExportOptions,
) -> AppResult<ExportFile<'a>> {
    let files = plan_export(
        subject,
        &file_source(key, options),
        &ExportNaming::default(),
    )?;
    Ok(files
        .into_iter()
        .find(|file| file.key == key)
        .expect("the source export of a key writes that key"))
}

/// A query value, encoded as browsers encode forms: space as +, only *-._ and alphanumerics kept.
fn form_encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b' ' => out.push('+'),
            b'*' | b'-' | b'.' | b'_' | b'0'..=b'9' | b'a'..=b'z' | b'A'..=b'Z' => {
                out.push(byte as char)
            }
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

/// The download route for one file: its key, then the given options in route order without empty ones; unscaled
/// files drop scale, so the link serves what was written.
pub fn export_url(
    subject: ExportSubject<'_>,
    key: ExportKey,
    unscaled: bool,
    options: &ExportOptions,
) -> String {
    let asset_id = subject.asset_id;
    let mut query = vec![
        ("format", key.as_str().to_string()),
        ("revisionId", subject.revision_id.to_string()),
        ("assetName", subject.asset_name.to_string()),
    ];
    let numbers = [
        ("columns", options.columns),
        ("scale", options.scale),
        ("extrude", options.extrude),
        ("spacing", options.spacing),
        ("pixelsPerUnit", options.pixels_per_unit),
    ];
    for (name, value) in [
        ("frameId", options.frame_id.clone()),
        ("tag", options.tag.clone()),
    ]
    .into_iter()
    .chain(
        numbers
            .into_iter()
            .map(|(name, value)| (name, value.map(|value| value.to_string()))),
    ) {
        let dropped = name == "scale" && unscaled;
        if let Some(value) = value.filter(|value| !value.is_empty() && !dropped) {
            query.push((name, value));
        }
    }
    let query: Vec<String> = query
        .iter()
        .map(|(name, value)| format!("{}={}", form_encode(name), form_encode(value)))
        .collect();
    format!("/api/assets/{asset_id}/export?{}", query.join("&"))
}

/// All frames or one tag in its playback direction; a tag's loop flag decides whether the GIF loops.
fn gif_content<'a>(
    document: &'a PixelDocument,
    tag_name: Option<&str>,
    scale: i64,
) -> AppResult<GifContent<'a>> {
    crate::gif::dimensions(document.width, document.height, scale)?;
    assert_document(document)?;
    let tag = tag_name.and_then(|name| document.tags.iter().find(|tag| tag.name == name));
    let frames = gif_frame_ids(document, tag_name)?
        .into_iter()
        .map(|id| {
            let duration_ms = document.frame(&id).map_or(0, |frame| frame.duration_ms);
            GifTimelineFrame {
                frame_id: id,
                duration_ms,
            }
        })
        .collect();
    Ok(GifContent {
        width: document.width,
        height: document.height,
        palette: &document.palette,
        scale,
        looping: tag.is_none_or(|tag| tag.looping),
        frames,
        document,
    })
}

/// Tags fully contained in the exported frames, re-indexed to the sheet order.
pub fn exported_tags(document: &PixelDocument, frame_ids: &[&str]) -> Vec<AnimationTag> {
    document
        .tags
        .iter()
        .filter_map(|tag| {
            let ids: Vec<&str> = tag_frames(document, tag.from, tag.to)
                .iter()
                .map(|frame| frame.id.as_str())
                .collect();
            let from = frame_ids.iter().position(|id| Some(id) == ids.first())?;
            ids.iter()
                .enumerate()
                .all(|(offset, id)| frame_ids.get(from + offset) == Some(id))
                .then(|| AnimationTag {
                    from: from as i64,
                    to: (from + ids.len()) as i64 - 1,
                    ..tag.clone()
                })
        })
        .collect()
}

/// The animations an engine plays: the exported tags, or without any tag one loop of every frame under the given name.
pub(crate) fn exported_animations(
    document: &PixelDocument,
    layout: &SheetLayout,
    untagged: &str,
) -> Vec<AnimationTag> {
    if document.tags.is_empty() {
        return vec![AnimationTag {
            name: untagged.to_string(),
            from: 0,
            to: layout.cells.len() as i64 - 1,
            direction: TagDirection::Forward,
            looping: true,
        }];
    }
    let cells = layout.cells.iter();
    let frame_ids: Vec<&str> = cells.map(|cell| cell.frame_id.as_str()).collect();
    exported_tags(document, &frame_ids)
}

/// Sheet metadata in Aseprite's JSON array format, which common engine importers read; rectangles address the image
/// rendered at scale.
fn sheet_manifest(
    name: &str,
    image: &str,
    document: &PixelDocument,
    layout: &SheetLayout,
    scale: i64,
) -> Value {
    let frame_ids: Vec<&str> = layout
        .cells
        .iter()
        .map(|cell| cell.frame_id.as_str())
        .collect();
    json!({
        "frames": layout.cells.iter().map(|cell| json!({
            "filename": format!("{name} {}", cell.frame_id),
            "frame": { "x": cell.x * scale, "y": cell.y * scale, "w": cell.width * scale, "h": cell.height * scale },
            "rotated": false,
            "trimmed": false,
            "spriteSourceSize": { "x": 0, "y": 0, "w": cell.width * scale, "h": cell.height * scale },
            "sourceSize": { "w": cell.width * scale, "h": cell.height * scale },
            "duration": cell.duration_ms,
        })).collect::<Vec<_>>(),
        "meta": {
            "app": "https://github.com/ermancekic/Pixelator",
            "version": env!("CARGO_PKG_VERSION"),
            "image": image,
            "format": "RGBA8888",
            "size": { "w": layout.width * scale, "h": layout.height * scale },
            "scale": scale.to_string(),
            "frameTags": exported_tags(document, &frame_ids).iter().map(|tag| json!({ "name": tag.name, "from": tag.from, "to": tag.to, "direction": tag.direction })).collect::<Vec<_>>(),
            "layers": document.layers.iter().map(|layer| json!({ "name": layer.name, "opacity": 255, "blendMode": "normal" })).collect::<Vec<_>>(),
            "slices": [],
            "pivot": { "x": number_value(document.pivot.x * scale as f64), "y": number_value(document.pivot.y * scale as f64) },
        },
    })
}

fn importer(sprite_mode: &str) -> Value {
    json!({
        "textureType": "Sprite",
        "filterMode": "Point",
        "textureCompression": "Uncompressed",
        "mipmapEnabled": false,
        "alphaIsTransparency": true,
        "wrapMode": "Clamp",
        "spriteMeshType": "FullRect",
        "spriteMode": sprite_mode,
    })
}

// A game should use one pixelsPerUnit for sprites and tilesets, usually its tile size; 32 is only the fallback.
fn unity_base(
    asset_id: &str,
    revision_id: &str,
    name: &str,
    doc: &PixelDocument,
    pixels_per_unit: Option<i64>,
) -> serde_json::Map<String, Value> {
    let Value::Object(base) = json!({
        "schemaVersion": 1,
        "assetId": asset_id,
        "revisionId": revision_id,
        "name": name,
        "width": doc.width,
        "height": doc.height,
        "pixelsPerUnit": pixels_per_unit.unwrap_or(32),
        "pivot": unity_pivot(doc),
        "pivotCoordinateSystem": "normalized, bottom-left origin",
    }) else {
        unreachable!("json! of an object literal is an object")
    };
    base
}

fn unity_pivot(doc: &PixelDocument) -> Value {
    json!({ "x": number_value(doc.pivot.x / doc.width as f64), "y": number_value(1.0 - doc.pivot.y / doc.height as f64) })
}

/// Manual Unity import settings for a single sprite.
fn unity_manifest(
    asset_id: &str,
    revision_id: &str,
    name: &str,
    doc: &PixelDocument,
    pixels_per_unit: Option<i64>,
) -> Value {
    let mut manifest = unity_base(asset_id, revision_id, name, doc, pixels_per_unit);
    manifest.insert("textureImporter".into(), importer("Single"));
    Value::Object(manifest)
}

/// Manual Unity import settings for a sprite sheet: one sprite per frame and one clip per tag.
fn unity_sheet_manifest(
    asset_id: &str,
    revision_id: &str,
    name: &str,
    doc: &PixelDocument,
    image: &str,
    layout: &SheetLayout,
    pixels_per_unit: Option<i64>,
) -> Value {
    let mut manifest = unity_base(asset_id, revision_id, name, doc, pixels_per_unit);
    let pivot = unity_pivot(doc);
    let sprite_name = |frame_id: &str| format!("{name}_{frame_id}");
    let clips = exported_animations(doc, layout, name);
    let len = layout.cells.len() as i64;
    let entries = [
        ("texture", json!(image)),
        ("textureWidth", json!(layout.width)),
        ("textureHeight", json!(layout.height)),
        ("textureImporter", importer("Multiple")),
        ("rectCoordinateSystem", json!("pixels, bottom-left origin")),
        (
            "sprites",
            layout
                .cells
                .iter()
                .map(|cell| json!({ "name": sprite_name(&cell.frame_id), "rect": { "x": cell.x, "y": layout.height - cell.y - cell.height, "width": cell.width, "height": cell.height }, "pivot": pivot }))
                .collect(),
        ),
        (
            "clips",
            clips
                .iter()
                .map(|tag| {
                    let (start, end) = (tag.from.clamp(0, len) as usize, (tag.to + 1).clamp(0, len) as usize);
                    let frames: Vec<Value> = layout.cells[start..end.max(start)].iter().map(|cell| json!({ "sprite": sprite_name(&cell.frame_id), "durationMs": cell.duration_ms })).collect();
                    json!({ "name": tag.name, "loop": tag.looping, "direction": tag.direction, "frames": frames })
                })
                .collect(),
        ),
    ];
    for (key, value) in entries {
        manifest.insert(key.into(), value);
    }
    Value::Object(manifest)
}
