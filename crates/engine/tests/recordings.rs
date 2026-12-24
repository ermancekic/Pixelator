//! Replays the recordings behind the art of the demo's game (demo/art) and town (demo/pack) and compares the checksum
//! stored in each. The demo and its tests replay the same files with the editor's TypeScript engine, so both engines must
//! draw the same pixels.
use std::fs;
use std::path::{Path, PathBuf};

use pixelator_engine::document::{composite_indices, create_document};
use pixelator_engine::edit::apply_operations;
use pixelator_engine::operations::Operation;
use pixelator_engine::types::{
    AnimationTagInput, ColorRamp, CreateDocumentInput, EditScope, FrameInput, LayerInput,
    PixelDocument,
};
use serde::Deserialize;
use serde_json::{Map, Value, json};

/// Everything an agent sent to draw one asset, in order.
#[derive(Deserialize)]
struct Recording {
    key: String,
    create: Create,
    batches: Vec<Batch>,
    checksum: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct Create {
    width: i64,
    height: i64,
    layers: Option<Vec<LayerInput>>,
    frames: Option<Vec<FrameInput>>,
    animation_tags: Option<Vec<AnimationTagInput>>,
    tile_width: Option<i64>,
    tile_height: Option<i64>,
}

#[derive(Deserialize)]
struct Batch {
    label: String,
    #[serde(default)]
    scope: Map<String, Value>,
    ops: Vec<Operation>,
}

/// The palette every recording of a folder draws with.
struct Palette {
    colors: Vec<String>,
    names: Vec<String>,
    ramps: Vec<ColorRamp>,
}

fn demo(path: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../demo")
        .join(path)
}

/// The texts in single quotes.
fn quoted(source: &str) -> Vec<String> {
    source
        .split('\'')
        .skip(1)
        .step_by(2)
        .map(String::from)
        .collect()
}

/// Reads the lists out of the demo's palette.ts, so the colors are written down only once.
fn read_palette() -> Palette {
    let source = fs::read_to_string(demo("src/art/palette.ts")).expect("palette.ts");
    let list = |name: &str| {
        let start = source.find(&format!("export const {name}")).expect(name);
        let end = source[start..].find("\n];").expect("the end of the list");
        &source[start..start + end]
    };
    let ramps = list("RAMPS").lines().filter_map(|line| {
        let (name, indices) = line.split_once("indices: ")?;
        let indices = indices.split_once(" }")?.0;
        Some(ColorRamp {
            name: quoted(name).remove(0),
            indices: serde_json::from_str(indices).expect("a list of palette indices"),
        })
    });
    Palette {
        colors: quoted(list("PALETTE =")),
        names: quoted(list("PALETTE_NAMES")),
        ramps: ramps.collect(),
    }
}

/// The palette of the town: one color per line with its name first, and ramps that list names.
fn read_town_palette() -> Palette {
    let source = fs::read_to_string(demo("src/world/palette.ts")).expect("palette.ts");
    let start = source.find("const COLORS = [").expect("COLORS");
    let end = start + source[start..].find("\n]").expect("the end of COLORS");
    let (names, colors): (Vec<String>, Vec<String>) = source[start..end]
        .lines()
        .skip(1)
        .map(|line| {
            let mut texts = quoted(line).into_iter();
            (
                texts.next().expect("a name"),
                texts.next().expect("a color"),
            )
        })
        .unzip();
    let index_of = |name: &String| names.iter().position(|other| other == name).expect(name);
    let ramps = source
        .lines()
        .filter(|line| line.trim_start().starts_with("ramp('"))
        .map(|line| {
            let texts = quoted(line);
            ColorRamp {
                name: texts[0].clone(),
                indices: texts[1..]
                    .iter()
                    .map(|name| index_of(name).try_into().expect("a palette index"))
                    .collect(),
            }
        })
        .collect();
    Palette {
        ramps,
        names,
        colors,
    }
}

/// The empty canvas the recording starts from.
fn blank(create: Create, palette: &Palette) -> PixelDocument {
    create_document(&CreateDocumentInput {
        width: create.width,
        height: create.height,
        palette: Some(palette.colors.clone()),
        max_colors: Some(32),
        palette_locked: Some(true),
        palette_names: Some(palette.names.clone()),
        ramps: Some(palette.ramps.clone()),
        layers: create.layers,
        frames: create.frames,
        tags: create.animation_tags,
        tile_size: create.tile_width.zip(create.tile_height),
        ..CreateDocumentInput::default()
    })
    .expect("a valid canvas")
}

/// Every layer, unless the batch names some; layer and frame changes only in a batch without limits.
fn scope_of(doc: &PixelDocument, batch: &Batch) -> EditScope {
    let layer_ids: Vec<&str> = doc.layers.iter().map(|layer| layer.id.as_str()).collect();
    let mut scope = Map::from_iter([("layerIds".to_string(), json!(layer_ids))]);
    let limits = ["rect", "mask", "frameIds", "layerIds"];
    if !limits.iter().any(|key| batch.scope.contains_key(*key)) {
        scope.insert("allowLayerChanges".to_string(), json!(true));
        scope.insert("allowFrameChanges".to_string(), json!(true));
    }
    scope.extend(batch.scope.clone());
    serde_json::from_value(Value::Object(scope)).expect("a valid edit scope")
}

fn replay(recording: Recording, palette: &Palette) -> PixelDocument {
    let mut doc = blank(recording.create, palette);
    for batch in &recording.batches {
        doc = apply_operations(&doc, &batch.ops, &scope_of(&doc, batch), None)
            .unwrap_or_else(|error| panic!("{}, \"{}\": {error}", recording.key, batch.label))
            .document;
    }
    doc
}

/// Fingerprint of every frame's visible pixels.
fn checksum(doc: &PixelDocument) -> String {
    let pixels = doc
        .frames
        .iter()
        .flat_map(|frame| composite_indices(doc, frame));
    let hash = pixels.fold(0x811c_9dc5_u32, |hash, index| {
        (hash ^ u32::from(index)).wrapping_mul(0x0100_0193)
    });
    format!("{hash:08x}")
}

/// Replays a folder of recordings; returns how many there were.
fn replay_folder(folder: &str, palette: &Palette) -> usize {
    let mut replayed = 0;
    for entry in fs::read_dir(demo(folder)).expect(folder) {
        let path = entry.expect("a folder entry").path();
        if path.extension().is_none_or(|extension| extension != "json") {
            continue;
        }
        let text = fs::read_to_string(&path).expect("a recording");
        let recording: Recording = serde_json::from_str(&text)
            .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
        let (key, expected) = (recording.key.clone(), recording.checksum.clone());
        assert_eq!(checksum(&replay(recording, palette)), expected, "{key}");
        replayed += 1;
    }
    replayed
}

#[test]
fn replays_every_recording_of_the_game_to_its_stored_checksum() {
    let palette = read_palette();
    assert_eq!((palette.colors.len(), palette.names.len()), (33, 33));
    assert_eq!(palette.ramps.len(), 7);
    assert!(
        replay_folder("art", &palette) > 0,
        "no recordings in demo/art"
    );
}

#[test]
fn replays_every_recording_of_the_town_to_its_stored_checksum() {
    let palette = read_town_palette();
    assert_eq!((palette.colors.len(), palette.names.len()), (33, 33));
    assert_eq!(palette.ramps.len(), 9);
    assert!(
        replay_folder("pack", &palette) > 0,
        "no recordings in demo/pack"
    );
}
