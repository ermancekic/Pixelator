//! Aseprite files (.aseprite, .ase): writing a document with its layers, frames, tags and palette, and reading one drawn
//! elsewhere. Follows https://github.com/aseprite/aseprite/blob/main/docs/ase-file-specs.md
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::rc::Rc;

use flate2::Compression;
use flate2::read::ZlibDecoder;
use flate2::write::ZlibEncoder;
use indexmap::IndexSet;
use pixelator_engine::color::rgb;
use pixelator_engine::document::{create_document, opaque_area};
use pixelator_engine::errors::{AppError, AppResult};
use pixelator_engine::rules::{
    MAX_CANVAS_PIXELS, MAX_COLOR_NAME, MAX_FRAME_MS, MAX_FRAMES, MAX_LAYERS, MAX_NAME,
    MIN_FRAME_MS, check_canvas_size,
};
use pixelator_engine::types::{
    AnimationTag, AnimationTagInput, AssetType, CreateDocumentInput, FrameInput, LayerInput, Pivot,
    PixelDocument, ProjectStyle, Rect, TagDirection,
};
use pixelator_engine::validate::assert_document;

const FILE_MAGIC: u16 = 0xA5E0;
const FRAME_MAGIC: u16 = 0xF1FA;
const OLD_PALETTE: u16 = 0x0004;
const OLDER_PALETTE: u16 = 0x0011;
const LAYER: u16 = 0x2004;
const CEL: u16 = 0x2005;
const COLOR_PROFILE: u16 = 0x2007;
const TAGS: u16 = 0x2018;
const PALETTE: u16 = 0x2019;
const SLICE: u16 = 0x2022;
const TILESET: u16 = 0x2023;

/// Pixels one file may unpack to over all its images, so that a small file cannot take all the memory.
const MAX_UNPACKED: usize = 8 * MAX_CANVAS_PIXELS as usize;

const LAYER_VISIBLE: u16 = 1;
const LAYER_EDITABLE: u16 = 2;
const LAYER_BACKGROUND: u16 = 8;
const LAYER_REFERENCE: u16 = 64;

// Writing

#[derive(Default)]
struct Writer(Vec<u8>);

impl Writer {
    fn u8(&mut self, value: u8) {
        self.0.push(value);
    }
    fn u16(&mut self, value: u16) {
        self.0.extend(value.to_le_bytes());
    }
    fn u32(&mut self, value: u32) {
        self.0.extend(value.to_le_bytes());
    }
    fn zeros(&mut self, count: usize) {
        self.0.resize(self.0.len() + count, 0);
    }
    fn text(&mut self, text: &str) {
        self.u16(text.len() as u16);
        self.0.extend(text.as_bytes());
    }
    /// A chunk of a frame: its size, its type and what fill writes.
    fn chunk(&mut self, kind: u16, fill: impl FnOnce(&mut Writer)) {
        let mut chunk = Writer::default();
        fill(&mut chunk);
        self.u32(chunk.0.len() as u32 + 6);
        self.u16(kind);
        self.0.extend(chunk.0);
    }
}

fn direction_code(direction: TagDirection) -> u8 {
    match direction {
        TagDirection::Forward => 0,
        TagDirection::Reverse => 1,
        TagDirection::Pingpong => 2,
    }
}

/// How often a tag plays: 0 for a loop. Each direction of a ping-pong counts, so there and back is 2.
fn repeat_count(tag: &AnimationTag) -> u16 {
    match (tag.looping, tag.direction) {
        (true, _) => 0,
        (false, TagDirection::Pingpong) => 2,
        (false, _) => 1,
    }
}

/// An indexed Aseprite file with every layer, frame, tag and palette name. The pivot has no place in the format.
pub fn write_aseprite(doc: &PixelDocument) -> AppResult<Vec<u8>> {
    assert_document(doc)?;
    let side = |length: i64| {
        // The place of an image on the canvas has a sign.
        i16::try_from(length)
            .map(|length| length as u16)
            .map_err(|_| {
                AppError::new(
                    "RENDER_SIZE",
                    "An Aseprite export holds at most 32767 pixels per side.",
                )
            })
    };
    let (width, height) = (side(doc.width)?, side(doc.height)?);
    let mut out = Writer::default();
    for (position, frame) in doc.frames.iter().enumerate() {
        let mut chunks = Writer::default();
        let mut count = 0;
        if position == 0 {
            count += 2 + doc.layers.len();
            chunks.chunk(COLOR_PROFILE, |chunk| {
                // sRGB, without a gamma of its own.
                chunk.u16(1);
                chunk.zeros(14);
            });
            chunks.chunk(PALETTE, |chunk| {
                let last = doc.palette.len() as u32 - 1;
                chunk.u32(last + 1);
                chunk.u32(0);
                chunk.u32(last);
                chunk.zeros(8);
                for (index, color) in doc.palette.iter().enumerate() {
                    let names = doc.palette_names.as_ref();
                    let name = names.map_or("", |names| names[index].as_str());
                    chunk.u16(u16::from(!name.is_empty()));
                    chunk.0.extend(rgb(color));
                    chunk.u8(if index == 0 { 0 } else { 255 });
                    if !name.is_empty() {
                        chunk.text(name);
                    }
                }
            });
            for layer in &doc.layers {
                chunks.chunk(LAYER, |chunk| {
                    let visible = if layer.visible { LAYER_VISIBLE } else { 0 };
                    let editable = if layer.locked { 0 } else { LAYER_EDITABLE };
                    chunk.u16(visible | editable);
                    // A normal layer at the top level with the normal blend mode.
                    chunk.zeros(10);
                    chunk.u8(255);
                    chunk.zeros(3);
                    chunk.text(&layer.name);
                });
            }
            if !doc.tags.is_empty() {
                count += 1;
                chunks.chunk(TAGS, |chunk| {
                    chunk.u16(doc.tags.len() as u16);
                    chunk.zeros(8);
                    for tag in &doc.tags {
                        chunk.u16(tag.from as u16);
                        chunk.u16(tag.to as u16);
                        chunk.u8(direction_code(tag.direction));
                        chunk.u16(repeat_count(tag));
                        chunk.zeros(10);
                        chunk.text(&tag.name);
                    }
                });
            }
        }
        for (index, layer) in doc.layers.iter().enumerate() {
            let raster = frame.raster(&layer.id);
            let Some(area) = opaque_area(raster, doc.width, doc.canvas()) else {
                continue;
            };
            let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
            for y in area.y..area.y + area.height {
                let start = (y * doc.width + area.x) as usize;
                encoder
                    .write_all(&raster[start..start + area.width as usize])
                    .map_err(|_| crate::internal_error())?;
            }
            let pixels = encoder.finish().map_err(|_| crate::internal_error())?;
            count += 1;
            chunks.chunk(CEL, |chunk| {
                chunk.u16(index as u16);
                chunk.0.extend((area.x as i16).to_le_bytes());
                chunk.0.extend((area.y as i16).to_le_bytes());
                chunk.u8(255);
                // A compressed image at the place of its layer.
                chunk.u16(2);
                chunk.zeros(7);
                chunk.u16(area.width as u16);
                chunk.u16(area.height as u16);
                chunk.0.extend(pixels);
            });
        }
        out.u32(chunks.0.len() as u32 + 16);
        out.u16(FRAME_MAGIC);
        out.u16(count as u16);
        out.u16(frame.duration_ms as u16);
        out.zeros(2);
        out.u32(count as u32);
        out.0.extend(chunks.0);
    }

    let mut file = Writer::default();
    file.u32(out.0.len() as u32 + 128);
    file.u16(FILE_MAGIC);
    file.u16(doc.frames.len() as u16);
    file.u16(width);
    file.u16(height);
    // Indexed, with valid layer opacities, and index 0 as the transparent color.
    file.u16(8);
    file.u32(1);
    file.u16(doc.frames[0].duration_ms as u16);
    file.zeros(8);
    file.zeros(4);
    file.u16(doc.palette.len() as u16);
    // Square pixels and the tile grid, if there is one.
    file.u8(1);
    file.u8(1);
    file.zeros(4);
    let grid = doc.tileset.as_ref();
    file.u16(grid.map_or(0, |tileset| tileset.tile_width as u16));
    file.u16(grid.map_or(0, |tileset| tileset.tile_height as u16));
    file.zeros(84);
    file.0.extend(out.0);
    Ok(file.0)
}

// Reading

fn damaged() -> AppError {
    AppError::new("ASEPRITE_INVALID", "The Aseprite file could not be read.")
}

struct Reader<'a>(&'a [u8]);

impl<'a> Reader<'a> {
    fn take(&mut self, count: usize) -> AppResult<&'a [u8]> {
        let (taken, rest) = self.0.split_at_checked(count).ok_or_else(damaged)?;
        self.0 = rest;
        Ok(taken)
    }
    fn array<const N: usize>(&mut self) -> AppResult<[u8; N]> {
        self.take(N)?.try_into().map_err(|_| damaged())
    }
    fn u8(&mut self) -> AppResult<u8> {
        Ok(self.array::<1>()?[0])
    }
    fn u16(&mut self) -> AppResult<u16> {
        self.array().map(u16::from_le_bytes)
    }
    fn i16(&mut self) -> AppResult<i16> {
        self.array().map(i16::from_le_bytes)
    }
    fn u32(&mut self) -> AppResult<u32> {
        self.array().map(u32::from_le_bytes)
    }
    fn text(&mut self) -> AppResult<String> {
        let length = self.u16()?;
        Ok(String::from_utf8_lossy(self.take(length.into())?).into_owned())
    }
    /// The next part of the file that starts with its own size.
    fn part(&mut self) -> AppResult<Reader<'a>> {
        let size = self.u32()? as usize;
        self.take(size.checked_sub(4).ok_or_else(damaged)?)
            .map(Reader)
    }
    /// The rest, decompressed to exactly this many bytes. A small file cannot unpack to more.
    fn unpacked(&mut self, bytes: usize) -> AppResult<Vec<u8>> {
        let mut out = Vec::new();
        ZlibDecoder::new(self.0)
            .take(bytes as u64 + 1)
            .read_to_end(&mut out)
            .map_err(|_| damaged())?;
        if out.len() == bytes {
            Ok(out)
        } else {
            Err(damaged())
        }
    }
}

/// A pixel as 0xFFRRGGBB, or CLEAR where nothing shows.
type Color = u32;
const CLEAR: Color = 0;

fn opaque([red, green, blue]: [u8; 3]) -> Color {
    u32::from_be_bytes([255, red, green, blue])
}

struct PaletteEntry {
    rgba: [u8; 4],
    name: String,
}

#[derive(PartialEq)]
enum LayerKind {
    Image,
    Group,
    /// Tiles of the tileset with this ID.
    Tilemap(u32),
}

struct SourceLayer {
    kind: LayerKind,
    /// With the names of its groups, "Group/Layer".
    name: String,
    visible: bool,
    locked: bool,
    background: bool,
    reference: bool,
    level: u16,
}

/// Pixels at their place on the canvas; they can reach beyond it.
struct Cel {
    area: Rect,
    pixels: Vec<Color>,
}

impl Cel {
    /// The colored pixels on the canvas with their positions.
    fn visible(&self, canvas: Rect) -> impl Iterator<Item = ((i64, i64), Color)> {
        self.area
            .points()
            .zip(self.pixels.iter().copied())
            .filter(move |((x, y), color)| *color != CLEAR && canvas.contains(*x, *y))
    }
}

struct SourceTileset {
    width: i64,
    height: i64,
    /// Tiles below each other.
    pixels: Vec<Color>,
}

/// How the pixels of a file are stored.
#[derive(Clone, Copy)]
enum Depth {
    Rgba,
    Gray,
    Indexed { transparent: u8 },
}

impl Depth {
    fn bytes(self) -> usize {
        match self {
            Depth::Rgba => 4,
            Depth::Gray => 2,
            Depth::Indexed { .. } => 1,
        }
    }
}

/// Everything of a file that a document takes over, and notes about what it does not.
struct Source {
    depth: Depth,
    palette: Vec<PaletteEntry>,
    layers: Vec<SourceLayer>,
    durations: Vec<i64>,
    /// By frame and layer.
    cels: HashMap<(usize, usize), Rc<Cel>>,
    unpacked: usize,
    tilesets: HashMap<u32, SourceTileset>,
    tags: Vec<AnimationTagInput>,
    /// Layers whose opacity or blend mode has no counterpart.
    blended: IndexSet<String>,
    notes: IndexSet<String>,
}

impl Source {
    /// Raw pixels as colors. A background layer has no transparent index.
    fn colors(&self, bytes: &[u8], background: bool) -> AppResult<Vec<Color>> {
        let color = |[red, green, blue, alpha]: [u8; 4]| match alpha {
            0 => Ok(CLEAR),
            255 => Ok(opaque([red, green, blue])),
            _ => Err(AppError::new(
                "PARTIAL_ALPHA",
                "Semi-transparent pixels are not changed automatically. Convert them explicitly first.",
            )),
        };
        match self.depth {
            Depth::Rgba => bytes
                .as_chunks::<4>()
                .0
                .iter()
                .copied()
                .map(color)
                .collect(),
            Depth::Gray => {
                let pairs = bytes.as_chunks::<2>().0.iter();
                pairs
                    .map(|&[value, alpha]| color([value, value, value, alpha]))
                    .collect()
            }
            Depth::Indexed { transparent } => bytes
                .iter()
                .map(|&index| match self.palette.get(usize::from(index)) {
                    Some(_) if index == transparent && !background => Ok(CLEAR),
                    // The transparent index often has alpha 0 in the palette, but covers a background.
                    Some(entry) if index == transparent => {
                        let [red, green, blue, _] = entry.rgba;
                        Ok(opaque([red, green, blue]))
                    }
                    Some(entry) => color(entry.rgba),
                    None => Ok(CLEAR),
                })
                .collect(),
        }
    }

    fn read_palette(&mut self, chunk: &mut Reader) -> AppResult<()> {
        let size = chunk.u32()? as usize;
        let (first, last) = (chunk.u32()? as usize, chunk.u32()? as usize);
        chunk.take(8)?;
        if size > 65_536 || first > last || last >= size {
            return Err(damaged());
        }
        self.resize_palette(size);
        for entry in &mut self.palette[first..=last] {
            let named = chunk.u16()? & 1 != 0;
            entry.rgba = chunk.array()?;
            entry.name = if named { chunk.text()? } else { String::new() };
        }
        Ok(())
    }

    /// The palette of files from before 2016. The older kind has 6 bits per channel.
    fn read_old_palette(&mut self, chunk: &mut Reader, six_bits: bool) -> AppResult<()> {
        let mut index = 0;
        for _ in 0..chunk.u16()? {
            index += usize::from(chunk.u8()?);
            let count = match chunk.u8()? {
                0 => 256,
                count => usize::from(count),
            };
            self.resize_palette(self.palette.len().max(index + count));
            for entry in &mut self.palette[index..index + count] {
                let channels = chunk.array::<3>()?;
                let [red, green, blue] = if six_bits {
                    channels.map(|value| (value & 63) << 2 | (value & 63) >> 4)
                } else {
                    channels
                };
                entry.rgba = [red, green, blue, 255];
            }
            index += count;
        }
        Ok(())
    }

    fn resize_palette(&mut self, size: usize) {
        self.palette.resize_with(size, || PaletteEntry {
            rgba: [0, 0, 0, 255],
            name: String::new(),
        });
    }

    /// The flags of the file say whether layers and groups have a valid opacity.
    fn read_layer(&mut self, chunk: &mut Reader, file_flags: u32) -> AppResult<()> {
        let flags = chunk.u16()?;
        let kind = chunk.u16()?;
        let level = chunk.u16()?;
        chunk.take(4)?;
        let blend_mode = chunk.u16()?;
        let opacity = chunk.u8()?;
        chunk.take(3)?;
        let own_name = chunk.text()?;
        let kind = match kind {
            0 => LayerKind::Image,
            1 => LayerKind::Group,
            2 => LayerKind::Tilemap(chunk.u32()?),
            _ => return Err(damaged()),
        };
        // The group of a layer is the nearest one before it that is one level up.
        let parent = self
            .layers
            .iter()
            .rev()
            .find(|layer| layer.level < level && layer.kind == LayerKind::Group);
        let name = match parent {
            Some(group) => format!("{}/{own_name}", group.name),
            None => own_name,
        };
        let layer = SourceLayer {
            visible: flags & LAYER_VISIBLE != 0 && parent.is_none_or(|group| group.visible),
            locked: flags & LAYER_EDITABLE == 0 || parent.is_some_and(|group| group.locked),
            background: flags & LAYER_BACKGROUND != 0,
            reference: flags & LAYER_REFERENCE != 0,
            level,
            kind,
            name,
        };
        match layer.kind {
            LayerKind::Group => {
                self.note("Groups are not kept; their layers are named Group/Layer.");
            }
            _ if layer.reference => {
                self.note(format!("Reference layer {} is left out.", layer.name));
            }
            LayerKind::Tilemap(_) => {
                self.note(format!("Tilemap layer {} became plain pixels.", layer.name));
            }
            LayerKind::Image => {}
        }
        let (own_blend, own_opacity) = match layer.kind {
            LayerKind::Group => (file_flags & 2 != 0, file_flags & 2 != 0),
            _ => (true, file_flags & 1 != 0),
        };
        let blended = (own_blend && blend_mode != 0) || (own_opacity && opacity != 255);
        if blended && !layer.reference {
            self.blended.insert(layer.name.clone());
        }
        self.layers.push(layer);
        Ok(())
    }

    /// Counts pixels before they are unpacked.
    fn unpack(&mut self, cells: usize) -> AppResult<()> {
        self.unpacked += cells;
        if self.unpacked > MAX_UNPACKED {
            return Err(AppError::new(
                "ASEPRITE_SIZE",
                "The Aseprite file is too large.",
            ));
        }
        Ok(())
    }

    fn note(&mut self, note: impl Into<String>) {
        self.notes.insert(note.into());
    }

    fn read_tileset(&mut self, chunk: &mut Reader) -> AppResult<()> {
        let id = chunk.u32()?;
        let flags = chunk.u32()?;
        let count = i64::from(chunk.u32()?);
        let (width, height) = (i64::from(chunk.u16()?), i64::from(chunk.u16()?));
        chunk.take(16)?;
        chunk.text()?;
        if flags & 1 != 0 {
            chunk.take(8)?;
        }
        // Tiles that lie in another file stay empty.
        let mut pixels = Vec::new();
        if flags & 2 != 0 {
            chunk.take(4)?;
            let cells = pixel_count(width, height.checked_mul(count).ok_or_else(damaged)?)?;
            self.unpack(cells)?;
            let bytes = chunk.unpacked(cells * self.depth.bytes())?;
            pixels = self.colors(&bytes, false)?;
        }
        let tileset = SourceTileset {
            width,
            height,
            pixels,
        };
        self.tilesets.insert(id, tileset);
        Ok(())
    }

    fn read_cel(&mut self, chunk: &mut Reader, frame: usize) -> AppResult<()> {
        let layer = usize::from(chunk.u16()?);
        let (x, y) = (i64::from(chunk.i16()?), i64::from(chunk.i16()?));
        let opacity = chunk.u8()?;
        let kind = chunk.u16()?;
        let z_index = chunk.i16()?;
        chunk.take(5)?;
        let SourceLayer {
            name,
            background,
            reference,
            kind: layer_kind,
            ..
        } = self.layers.get(layer).ok_or_else(damaged)?;
        if *reference {
            return Ok(());
        }
        let (name, background) = (name.clone(), *background);
        let tileset = match layer_kind {
            LayerKind::Tilemap(id) => Some(*id),
            _ => None,
        };
        if opacity != 255 {
            self.blended.insert(name);
        }
        if z_index != 0 {
            self.note("Cels with a z-index of their own keep the order of their layers.");
        }
        let cel = match (kind, tileset) {
            (1, _) => {
                let linked = usize::from(chunk.u16()?);
                // Aseprite leaves a link out when the cel it points to is gone.
                let Some(cel) = self.cels.get(&(linked, layer)) else {
                    return Ok(());
                };
                Rc::clone(cel)
            }
            (0 | 2, _) => {
                let (width, height) = (i64::from(chunk.u16()?), i64::from(chunk.u16()?));
                let cells = pixel_count(width, height)?;
                self.unpack(cells)?;
                let size = cells * self.depth.bytes();
                let bytes = if kind == 0 {
                    chunk.take(size)?.to_vec()
                } else {
                    chunk.unpacked(size)?
                };
                Rc::new(Cel {
                    area: Rect::new(x, y, width, height),
                    pixels: self.colors(&bytes, background)?,
                })
            }
            (3, Some(id)) => {
                let tileset = self.tilesets.get(&id).ok_or_else(damaged)?;
                let cel = read_tilemap(chunk, tileset, x, y)?;
                self.unpack(cel.pixels.len())?;
                Rc::new(cel)
            }
            _ => return Err(damaged()),
        };
        self.cels.insert((frame, layer), cel);
        Ok(())
    }

    fn read_tags(&mut self, chunk: &mut Reader) -> AppResult<()> {
        let count = chunk.u16()?;
        chunk.take(8)?;
        for number in 1..=count {
            let (from, to) = (i64::from(chunk.u16()?), i64::from(chunk.u16()?));
            let direction = chunk.u8()?;
            let repeat = chunk.u16()?;
            chunk.take(10)?;
            let name = chunk.text()?;
            let taken = self.tags.iter().map(|tag| tag.name.as_str()).collect();
            let name = unique(
                &clipped(&name, MAX_NAME, &format!("Tag {number}")),
                &taken,
                " ",
            );
            let backwards = direction == 3;
            // A ping-pong that plays once goes one way only.
            let (direction, kept) = match (direction, repeat) {
                (2, 1) => (TagDirection::Forward, 1),
                (1, _) | (3, 1) => (TagDirection::Reverse, 1),
                (2 | 3, _) => (TagDirection::Pingpong, 2),
                _ => (TagDirection::Forward, 1),
            };
            if backwards && direction == TagDirection::Pingpong {
                self.note(format!(
                    "Tag {name} starts at its first frame instead of its last one."
                ));
            }
            if repeat > kept {
                self.note(format!(
                    "Tag {name} plays once; its repeat count is not kept."
                ));
            }
            self.tags.push(AnimationTagInput {
                name,
                from,
                to,
                direction: Some(direction),
                looping: Some(repeat == 0),
            });
        }
        Ok(())
    }
}

/// How many pixels an area of the file has, as long as a canvas could hold them.
fn pixel_count(width: i64, height: i64) -> AppResult<usize> {
    match width.checked_mul(height) {
        Some(cells) if (0..=MAX_CANVAS_PIXELS).contains(&cells) => Ok(cells as usize),
        _ => Err(damaged()),
    }
}

/// The tiles of a tilemap cel as pixels.
fn read_tilemap(chunk: &mut Reader, tileset: &SourceTileset, x: i64, y: i64) -> AppResult<Cel> {
    let (columns, rows) = (i64::from(chunk.u16()?), i64::from(chunk.u16()?));
    if chunk.u16()? != 32 {
        return Err(damaged());
    }
    let [id_bits, flip_x, flip_y, swap] = [chunk.u32()?, chunk.u32()?, chunk.u32()?, chunk.u32()?];
    chunk.take(10)?;
    let bytes = chunk.unpacked(pixel_count(columns, rows)? * 4)?;
    let (tile_width, tile_height) = (tileset.width, tileset.height);
    let area = Rect::new(x, y, columns * tile_width, rows * tile_height);
    let mut pixels = vec![CLEAR; pixel_count(area.width, area.height)?];
    let tiles = Rect::new(0, 0, columns, rows).points();
    for ((column, row), tile) in tiles.zip(bytes.as_chunks::<4>().0) {
        let tile = u32::from_le_bytes(*tile);
        let id = i64::from(tile & id_bits);
        // The empty tile.
        if id == 0 {
            continue;
        }
        for (px, py) in Rect::new(0, 0, tile_width, tile_height).points() {
            let mut from = (px, py);
            if tile & flip_x != 0 {
                from.0 = tile_width - 1 - from.0;
            }
            if tile & flip_y != 0 {
                from.1 = tile_height - 1 - from.1;
            }
            if tile & swap != 0 {
                from = (from.1, from.0);
            }
            if from.0 >= tile_width || from.1 >= tile_height {
                continue;
            }
            let at = (id * tile_height + from.1) * tile_width + from.0;
            let to = (row * tile_height + py) * area.width + column * tile_width + px;
            pixels[to as usize] = tileset.pixels.get(at as usize).copied().unwrap_or(CLEAR);
        }
    }
    Ok(Cel { area, pixels })
}

/// A name without surrounding blanks and at most this long, or the fallback for an empty one.
fn clipped(name: &str, length: usize, fallback: &str) -> String {
    let name = name.trim();
    let mut units = 0;
    let short: String = name
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= length
        })
        .collect();
    match short.trim_end() {
        "" => fallback.to_string(),
        short => short.to_string(),
    }
}

/// The name, with a number behind it when it is taken.
fn unique(name: &str, taken: &HashSet<&str>, separator: &str) -> String {
    let numbered = (2..).map(|number| format!("{name}{separator}{number}"));
    std::iter::once(name.to_string())
        .chain(numbered)
        .find(|name| !taken.contains(name.as_str()))
        .expect("numbers do not run out")
}

/// An ID that says what the layer is, such as "left-arm" for "Left arm".
fn layer_id(name: &str, taken: &HashSet<&str>) -> String {
    let words: Vec<String> = name
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(|word| !word.is_empty())
        .map(str::to_ascii_lowercase)
        .collect();
    let id = clipped(&words.join("-"), 60, "layer");
    unique(&id, taken, "-")
}

/// Reads the whole file. Everything is checked against the limits of a document before it is unpacked.
fn read_source(bytes: &[u8]) -> AppResult<(i64, i64, (i64, i64), Source)> {
    let required = || AppError::new("ASEPRITE_REQUIRED", "A valid Aseprite file is required.");
    let mut header = Reader(bytes.get(..128).ok_or_else(required)?);
    header.u32()?;
    if header.u16()? != FILE_MAGIC {
        return Err(required());
    }
    let frame_count = usize::from(header.u16()?);
    let (width, height) = (i64::from(header.u16()?), i64::from(header.u16()?));
    check_canvas_size(width, height)?;
    if frame_count == 0 {
        return Err(damaged());
    }
    if frame_count > MAX_FRAMES {
        return Err(AppError::new(
            "INVALID_FRAMES",
            format!(
                "The file has {frame_count} frames; an asset holds {MAX_FRAMES}. Split it by tag in Aseprite first."
            ),
        ));
    }
    let depth = header.u16()?;
    let flags = header.u32()?;
    header.take(10)?;
    let transparent = header.u8()?;
    let depth = match depth {
        32 => Depth::Rgba,
        16 => Depth::Gray,
        8 => Depth::Indexed { transparent },
        _ => return Err(damaged()),
    };
    header.take(11)?;
    let grid = (i64::from(header.u16()?), i64::from(header.u16()?));

    let mut source = Source {
        depth,
        palette: Vec::new(),
        layers: Vec::new(),
        durations: Vec::new(),
        cels: HashMap::new(),
        unpacked: 0,
        tilesets: HashMap::new(),
        tags: Vec::new(),
        blended: IndexSet::new(),
        notes: IndexSet::new(),
    };
    let mut rest = Reader(&bytes[128..]);
    for position in 0..frame_count {
        let mut frame = rest.part()?;
        if frame.u16()? != FRAME_MAGIC {
            return Err(damaged());
        }
        let old_count = u32::from(frame.u16()?);
        let duration = i64::from(frame.u16()?);
        source
            .durations
            .push(duration.clamp(MIN_FRAME_MS, MAX_FRAME_MS));
        frame.take(2)?;
        let count = match frame.u32()? {
            0 => old_count,
            count => count,
        };
        let mut new_palette = false;
        for _ in 0..count {
            let mut chunk = frame.part()?;
            let kind = chunk.u16()?;
            match kind {
                PALETTE | OLD_PALETTE | OLDER_PALETTE if position > 0 => {
                    source.note("Only the palette of the first frame is used.");
                }
                PALETTE => {
                    new_palette = true;
                    source.read_palette(&mut chunk)?;
                }
                // Written beside the new kind for old programs.
                OLD_PALETTE | OLDER_PALETTE if new_palette => {}
                OLD_PALETTE | OLDER_PALETTE => {
                    source.read_old_palette(&mut chunk, kind == OLDER_PALETTE)?;
                }
                LAYER => source.read_layer(&mut chunk, flags)?,
                TILESET => source.read_tileset(&mut chunk)?,
                CEL => source.read_cel(&mut chunk, position)?,
                TAGS => source.read_tags(&mut chunk)?,
                SLICE => source.note("Slices are left out."),
                _ => {}
            }
        }
    }
    if !source.blended.is_empty() {
        let names: Vec<&str> = source.blended.iter().map(String::as_str).collect();
        let note = format!(
            "Opacity and blend modes are not kept; these layers show at full strength: {}.",
            names.join(", ")
        );
        source.note(note);
    }
    Ok((width, height, grid, source))
}

/// An Aseprite file as a document under the project's color rules, with notes about what it could not take over. Colors
/// and transparency stay exact, like those of a PNG import. The palette of the file comes along when the project has room
/// for it, otherwise only the colors in use.
pub fn document_from_aseprite(
    bytes: &[u8],
    style: &ProjectStyle,
    kind: AssetType,
) -> AppResult<(PixelDocument, Vec<String>)> {
    let (width, height, grid, source) = read_source(bytes)?;
    let layers: Vec<(usize, &SourceLayer)> = source
        .layers
        .iter()
        .enumerate()
        .filter(|(_, layer)| layer.kind != LayerKind::Group && !layer.reference)
        .collect();
    if layers.is_empty() {
        return Err(damaged());
    }
    if layers.len() > MAX_LAYERS {
        return Err(AppError::new(
            "INVALID_LAYERS",
            format!(
                "The file has {} layers; an asset holds {MAX_LAYERS}. Merge some in Aseprite first.",
                layers.len()
            ),
        ));
    }

    let canvas = Rect::new(0, 0, width, height);
    let mut used: IndexSet<Color> = IndexSet::new();
    for frame in 0..source.durations.len() {
        for (layer, _) in &layers {
            if let Some(cel) = source.cels.get(&(frame, *layer)) {
                used.extend(cel.visible(canvas).map(|(_, color)| color));
            }
        }
    }
    let mut names: HashMap<Color, &str> = HashMap::new();
    let mut colors: IndexSet<Color> = IndexSet::new();
    for entry in source.palette.iter().filter(|entry| entry.rgba[3] == 255) {
        let [red, green, blue, _] = entry.rgba;
        let color = opaque([red, green, blue]);
        if colors.insert(color) {
            names.insert(color, &entry.name);
        }
    }
    colors.extend(used.iter().copied());
    let limit = style.max_colors;
    if style.palette_locked || colors.len() as i64 > limit {
        colors.retain(|color| used.contains(color));
    }
    if colors.len() as i64 > limit {
        return Err(AppError::new(
            "PALETTE_LIMIT",
            format!(
                "The image has more than {limit} colors. Pixelator does not quantize automatically."
            ),
        ));
    }
    if colors.is_empty() {
        colors.insert(opaque([0, 0, 0]));
    }
    let palette = std::iter::once("#00000000".to_string())
        .chain(
            colors
                .iter()
                .map(|color| format!("#{:06X}", color & 0xFF_FFFF)),
        )
        .collect();
    let palette_names: Vec<String> = std::iter::once(String::new())
        .chain(colors.iter().map(|color| {
            let name = names.get(color).copied().unwrap_or_default();
            clipped(name, MAX_COLOR_NAME, "")
        }))
        .collect();

    let mut inputs: Vec<LayerInput> = Vec::new();
    for (_, layer) in &layers {
        let taken = inputs.iter().map(|input| input.id.as_str()).collect();
        inputs.push(LayerInput {
            id: layer_id(&layer.name, &taken),
            name: clipped(&layer.name, MAX_NAME, "Layer"),
        });
    }
    let on_grid = kind == AssetType::Tileset
        && grid.0 > 0
        && grid.1 > 0
        && width % grid.0 == 0
        && height % grid.1 == 0;
    let frames = source.durations.iter().enumerate().map(|(i, &duration)| {
        let id = format!("frame-{}", i + 1);
        let duration_ms = Some(duration);
        FrameInput { id, duration_ms }
    });
    let mut doc = create_document(&CreateDocumentInput {
        width,
        height,
        palette: Some(palette),
        max_colors: Some(limit),
        palette_locked: Some(style.palette_locked),
        palette_names: palette_names
            .iter()
            .any(|name| !name.is_empty())
            .then_some(palette_names),
        layers: Some(inputs),
        pivot: (kind == AssetType::Character).then_some(Pivot {
            x: width as f64 / 2.0,
            y: height as f64,
        }),
        frames: Some(frames.collect()),
        tags: Some(source.tags.clone()),
        tile_size: on_grid.then_some(grid),
        ..CreateDocumentInput::default()
    })?;
    for (position, (index, layer)) in layers.iter().enumerate() {
        doc.layers[position].visible = layer.visible;
        doc.layers[position].locked = layer.locked;
        let id = doc.layers[position].id.clone();
        for (frame, pixels) in doc.frames.iter_mut().enumerate() {
            let Some(cel) = source.cels.get(&(frame, *index)) else {
                continue;
            };
            let raster = pixels.raster_mut(&id);
            for ((x, y), color) in cel.visible(canvas) {
                let entry = colors.get_index_of(&color).expect("a collected color");
                raster[(y * width + x) as usize] = entry as u8 + 1;
            }
        }
    }
    Ok((doc, source.notes.into_iter().collect()))
}
