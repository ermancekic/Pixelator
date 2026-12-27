//! Aseprite files: what a document keeps on the way there and back, and files made elsewhere, built here chunk by chunk.
mod common;

use std::io::Write;

use common::*;
use flate2::Compression;
use flate2::write::ZlibEncoder;
use pixelator_engine::document::composite;
use pixelator_engine::presets::style_preset;
use pixelator_engine::types::{
    AssetType, CreateDocumentInput, Pivot, PixelDocument, PixelStyle, ProjectStyle, TagDirection,
};
use pixelator_render::aseprite::{document_from_aseprite, write_aseprite};
use serde_json::{Value, json};

fn style() -> ProjectStyle {
    style_preset(PixelStyle::SixteenBit)
}

fn paint(doc: &PixelDocument, ops: Value) -> PixelDocument {
    apply(doc, ops, &full_scope(doc))
}

fn read(bytes: &[u8]) -> (PixelDocument, Vec<String>) {
    document_from_aseprite(bytes, &style(), AssetType::Item).unwrap()
}

fn code(bytes: &[u8], style: &ProjectStyle) -> String {
    let error = document_from_aseprite(bytes, style, AssetType::Item).unwrap_err();
    error.code
}

/// A file as Aseprite writes it: its color depth, transparent index and frames of chunks.
struct Build {
    depth: u16,
    transparent: u8,
    flags: u32,
    grid: (u16, u16),
    size: (u16, u16),
    frames: Vec<(u16, Vec<Vec<u8>>)>,
}

impl Build {
    fn new(depth: u16, size: (u16, u16)) -> Self {
        Build {
            depth,
            transparent: 0,
            flags: 1,
            grid: (0, 0),
            size,
            frames: Vec::new(),
        }
    }
    fn frame(mut self, duration: u16, chunks: Vec<Vec<u8>>) -> Self {
        self.frames.push((duration, chunks));
        self
    }
    fn bytes(&self) -> Vec<u8> {
        let mut body = Vec::new();
        for (duration, chunks) in &self.frames {
            let size: usize = chunks.iter().map(Vec::len).sum();
            body.extend((size as u32 + 16).to_le_bytes());
            body.extend(0xF1FA_u16.to_le_bytes());
            // As in files with many chunks, only the new field holds the count.
            let old_count: u16 = if chunks.is_empty() { 0 } else { 0xFFFF };
            body.extend(old_count.to_le_bytes());
            body.extend(duration.to_le_bytes());
            body.extend([0; 2]);
            body.extend((chunks.len() as u32).to_le_bytes());
            body.extend(chunks.concat());
        }
        let mut out = (body.len() as u32 + 128).to_le_bytes().to_vec();
        for value in [
            0xA5E0,
            self.frames.len() as u16,
            self.size.0,
            self.size.1,
            self.depth,
        ] {
            out.extend(value.to_le_bytes());
        }
        out.extend(self.flags.to_le_bytes());
        out.extend([0; 10]);
        out.push(self.transparent);
        out.extend([0; 11]);
        out.extend(self.grid.0.to_le_bytes());
        out.extend(self.grid.1.to_le_bytes());
        out.resize(128, 0);
        out.extend(body);
        out
    }
}

fn chunk(kind: u16, parts: &[&[u8]]) -> Vec<u8> {
    let data = parts.concat();
    let mut out = (data.len() as u32 + 6).to_le_bytes().to_vec();
    out.extend(kind.to_le_bytes());
    out.extend(data);
    out
}

fn words(values: &[u16]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn longs(values: &[u32]) -> Vec<u8> {
    values
        .iter()
        .flat_map(|value| value.to_le_bytes())
        .collect()
}

fn text(text: &str) -> Vec<u8> {
    [&words(&[text.len() as u16]), text.as_bytes()].concat()
}

fn zipped(bytes: &[u8]) -> Vec<u8> {
    let mut encoder = ZlibEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(bytes).unwrap();
    encoder.finish().unwrap()
}

/// flags, type and level of a layer with the normal blend mode, unless others are given.
fn layer(flags: u16, kind: u16, level: u16, name: &str, blend: u16, opacity: u8) -> Vec<u8> {
    let head = words(&[flags, kind, level, 0, 0, blend]);
    chunk(0x2004, &[&head, &[opacity, 0, 0, 0], &text(name)])
}

fn cel(layer: u16, (x, y): (i16, i16), kind: u16, data: &[u8]) -> Vec<u8> {
    let place = [x.to_le_bytes(), y.to_le_bytes()].concat();
    chunk(
        0x2005,
        &[
            &words(&[layer]),
            &place,
            &[255],
            &words(&[kind]),
            &[0; 7],
            data,
        ],
    )
}

fn image(layer: u16, at: (i16, i16), size: (u16, u16), pixels: &[u8]) -> Vec<u8> {
    let data = [words(&[size.0, size.1]), zipped(pixels)].concat();
    cel(layer, at, 2, &data)
}

/// Entries of RGBA with a name, or without one when it is empty.
fn palette(entries: &[([u8; 4], &str)]) -> Vec<u8> {
    let count = entries.len() as u32;
    let mut data = [longs(&[count, 0, count - 1]), vec![0; 8]].concat();
    for (rgba, name) in entries {
        data.extend(words(&[u16::from(!name.is_empty())]));
        data.extend(rgba);
        if !name.is_empty() {
            data.extend(text(name));
        }
    }
    chunk(0x2019, &[&data])
}

const RED: [u8; 4] = [255, 0, 0, 255];
const BLUE: [u8; 4] = [0, 0, 255, 255];
const NONE: [u8; 4] = [0, 0, 0, 0];

/// The visible colors of a frame, row by row: r, b or a dot.
fn shown(doc: &PixelDocument, frame: usize) -> Vec<String> {
    let rgba = composite(doc, Some(&doc.frames[frame].id)).unwrap();
    let letters: Vec<char> = rgba
        .as_chunks::<4>()
        .0
        .iter()
        .map(|&pixel| match pixel {
            RED => 'r',
            BLUE => 'b',
            [_, _, _, 0] => '.',
            _ => '?',
        })
        .collect();
    letters
        .chunks(doc.width as usize)
        .map(|row| row.iter().collect())
        .collect()
}

#[test]
fn keeps_layers_frames_tags_and_color_names_on_the_way_there_and_back() {
    let doc = create(CreateDocumentInput {
        palette: Some(strings(&["#00000000", "#FF0000", "#0000FF", "#00FF00"])),
        palette_names: Some(strings(&["", "blood", "", "Größe"])),
        layers: Some(layers(&[("body", "Body"), ("left-arm", "Left arm")])),
        frames: Some(frames(&[
            ("frame-1", Some(120)),
            ("frame-2", Some(80)),
            ("frame-3", None),
        ])),
        max_colors: Some(32),
        ..input(7, 5)
    });
    let doc = paint(
        &doc,
        json!([
            { "op": "rows", "layerId": "body", "frameId": "frame-1", "x": 2, "y": 1, "rows": ["1.2", "211"] },
            { "op": "pixels", "layerId": "left-arm", "frameId": "frame-1", "points": [[6, 4, 2]] },
            { "op": "pixels", "layerId": "left-arm", "frameId": "frame-3", "points": [[0, 0, 1]] },
            { "op": "update_layer", "layerId": "left-arm", "visible": false },
            { "op": "update_layer", "layerId": "body", "locked": true },
            { "op": "set_tags", "tags": [
                { "name": "walk", "from": 0, "to": 1, "direction": "pingpong" },
                { "name": "fall", "from": 1, "to": 2, "direction": "reverse", "loop": false },
            ] },
        ]),
    );
    let (back, notes) = read(&write_aseprite(&doc).unwrap());
    assert_eq!(notes, Vec::<String>::new());
    assert_eq!(back, doc);
}

/// A tags chunk with one tag over the first two frames.
fn tag(name: &str, direction: u8, repeat: u16) -> Vec<u8> {
    let head = [words(&[1]), vec![0; 8], words(&[0, 1]), vec![direction]].concat();
    chunk(0x2018, &[&head, &words(&[repeat]), &[0; 10], &text(name)])
}

#[test]
fn writes_how_often_a_tag_plays_as_aseprite_counts_it() {
    let doc = create(CreateDocumentInput {
        frames: Some(frames(&[("a", None), ("b", None), ("c", None)])),
        ..input(2, 2)
    });
    // Aseprite counts each direction of a ping-pong, so there and back once is 2.
    for (direction, looping, code, repeat) in [
        ("forward", true, 0, 0),
        ("forward", false, 0, 1),
        ("reverse", false, 1, 1),
        ("pingpong", true, 2, 0),
        ("pingpong", false, 2, 2),
    ] {
        let tagged = paint(
            &doc,
            json!([{ "op": "set_tags", "tags": [{ "name": "swing", "from": 0, "to": 2, "direction": direction, "loop": looping }] }]),
        );
        let file = write_aseprite(&tagged).unwrap();
        let name = file.windows(5).position(|part| part == b"swing").unwrap();
        // Before the name: its length, ten empty bytes, the repeat count and the direction.
        assert_eq!(
            file[name - 15..name - 12],
            [code, repeat, 0],
            "{direction} {looping}"
        );
        let (back, notes) = read(&file);
        assert_eq!(
            (back.tags, notes),
            (tagged.tags, Vec::new()),
            "{direction} {looping}"
        );
    }
}

#[test]
fn notes_a_playback_that_a_tag_cannot_keep() {
    let count = "Tag swing plays once; its repeat count is not kept.";
    let start = "Tag swing starts at its first frame instead of its last one.";
    for (direction, repeat, expected, looping, notes) in [
        (0, 3, TagDirection::Forward, false, vec![count]),
        (1, 1, TagDirection::Reverse, false, vec![]),
        // One way of a ping-pong is a plain playback.
        (2, 1, TagDirection::Forward, false, vec![]),
        (3, 1, TagDirection::Reverse, false, vec![]),
        (2, 4, TagDirection::Pingpong, false, vec![count]),
        (3, 0, TagDirection::Pingpong, true, vec![start]),
        (3, 5, TagDirection::Pingpong, false, vec![start, count]),
    ] {
        let first = vec![
            layer(3, 0, 0, "Base", 0, 255),
            tag("swing", direction, repeat),
        ];
        let file = Build::new(32, (1, 1))
            .frame(100, first)
            .frame(100, Vec::new());
        let (doc, found) = read(&file.bytes());
        let tag = &doc.tags[0];
        assert_eq!(
            (tag.direction, tag.looping),
            (expected, looping),
            "{direction} {repeat}"
        );
        assert_eq!(found, notes, "{direction} {repeat}");
    }
}

#[test]
fn writes_the_tile_grid_and_reads_it_for_tilesets_only() {
    let doc = create(CreateDocumentInput {
        palette: Some(strings(&["#00000000", "#FF0000"])),
        tile_size: Some((4, 2)),
        ..input(8, 4)
    });
    let file = write_aseprite(&doc).unwrap();
    let (tiles, _) = document_from_aseprite(&file, &style(), AssetType::Tileset).unwrap();
    let grid = tiles.tileset.unwrap();
    assert_eq!((grid.tile_width, grid.tile_height), (4, 2));
    assert_eq!(read(&file).0.tileset, None);
    let (hero, _) = document_from_aseprite(&file, &style(), AssetType::Character).unwrap();
    assert_eq!(hero.pivot, Pivot { x: 4.0, y: 4.0 });
}

#[test]
fn reads_colors_links_and_images_that_reach_beyond_the_canvas() {
    let file = Build::new(32, (3, 2))
        .frame(
            90,
            vec![
                layer(3, 0, 0, "Base", 0, 255),
                image(0, (-1, 0), (3, 1), &[BLUE, RED, NONE].concat()),
            ],
        )
        .frame(5, vec![cel(0, (0, 0), 1, &words(&[0]))])
        .frame(
            100,
            vec![cel(0, (2, 1), 0, &[words(&[1, 1]), BLUE.to_vec()].concat())],
        );
    let (doc, notes) = read(&file.bytes());
    assert_eq!(shown(&doc, 0), ["r..", "..."]);
    assert_eq!(shown(&doc, 1), ["r..", "..."]);
    assert_eq!(shown(&doc, 2), ["...", "..b"]);
    assert_eq!(doc.palette, ["#00000000", "#FF0000", "#0000FF"]);
    // A frame shows for at least 10 ms.
    let durations: Vec<i64> = doc.frames.iter().map(|frame| frame.duration_ms).collect();
    assert_eq!(durations, [90, 10, 100]);
    assert!(notes.is_empty(), "{notes:?}");

    let gray = Build::new(16, (2, 1)).frame(
        100,
        vec![
            layer(3, 0, 0, "Gray", 0, 255),
            image(0, (0, 0), (2, 1), &[128, 255, 9, 0]),
        ],
    );
    assert_eq!(read(&gray.bytes()).0.palette, ["#00000000", "#808080"]);
}

#[test]
fn shows_the_transparent_index_on_a_background_only() {
    let mut file = Build::new(8, (2, 1)).frame(
        100,
        vec![
            palette(&[(BLUE, "sea"), (RED, ""), ([0, 0, 255, 0], "")]),
            layer(3 | 8, 0, 0, "Background", 0, 255),
            layer(3, 0, 0, "Top", 0, 255),
            image(0, (0, 0), (2, 1), &[2, 1]),
            image(1, (0, 0), (2, 1), &[2, 2]),
        ],
    );
    file.transparent = 2;
    let (doc, _) = read(&file.bytes());
    assert_eq!(shown(&doc, 0), ["br"]);
    assert_eq!(doc.palette, ["#00000000", "#0000FF", "#FF0000"]);
    assert_eq!(doc.palette_names, Some(strings(&["", "sea", ""])));
}

#[test]
fn names_layers_after_their_groups_and_notes_what_an_asset_cannot_hold() {
    let mut file = Build::new(32, (1, 1)).frame(
        100,
        vec![
            layer(2, 1, 0, "Arms", 0, 0),
            layer(3, 0, 1, "Left", 0, 255),
            layer(3, 0, 1, "Left", 1, 255),
            layer(1, 0, 0, "  ", 0, 128),
            layer(3 | 64, 0, 0, "Photo", 0, 100),
            image(4, (0, 0), (1, 1), &[1, 2, 3, 4]),
            chunk(0x2022, &[&longs(&[0, 0, 0]), &text("hitbox")]),
        ],
    );
    let (doc, notes) = read(&file.bytes());
    let layers: Vec<_> = doc
        .layers
        .iter()
        .map(|layer| {
            (
                layer.id.as_str(),
                layer.name.as_str(),
                layer.visible,
                layer.locked,
            )
        })
        .collect();
    assert_eq!(
        layers,
        [
            ("arms-left", "Arms/Left", false, false),
            ("arms-left-2", "Arms/Left", false, false),
            ("layer", "Layer", true, true),
        ]
    );
    let blended = "Opacity and blend modes are not kept; these layers show at full strength:";
    assert_eq!(
        notes,
        [
            "Groups are not kept; their layers are named Group/Layer.",
            "Reference layer Photo is left out.",
            "Slices are left out.",
            &format!("{blended} Arms/Left,   ."),
        ]
    );
    // Only files that say so give their groups an opacity.
    file.flags = 3;
    let notes = read(&file.bytes()).1;
    assert_eq!(notes[3], format!("{blended} Arms, Arms/Left,   ."));
}

#[test]
fn draws_tilemaps_with_flipped_tiles() {
    let tiles = [[NONE; 4], [RED, BLUE, NONE, NONE]].concat().concat();
    let tileset = |kind: u32| {
        let data = zipped(&tiles);
        let head = [
            longs(&[7, kind, 2]),
            words(&[2, 2, 1]),
            vec![0; 14],
            text("Ground"),
        ]
        .concat();
        chunk(0x2023, &[&head, &longs(&[data.len() as u32]), &data])
    };
    let (flip_x, flip_y, swap) = (0x8000_0000, 0x4000_0000, 0x2000_0000);
    let map = [1, 1 | flip_x, 1 | flip_y, 1 | swap, 0, 1 | swap | flip_x];
    let cel_data = [
        words(&[6, 1, 32]),
        longs(&[0x1FFF_FFFF, flip_x, flip_y, swap]),
        vec![0; 10],
        zipped(&longs(&map)),
    ]
    .concat();
    let tilemap = [&layer(3, 2, 0, "Map", 0, 255)[..], &longs(&[7])].concat();
    // The tileset ID belongs to the layer chunk.
    let tilemap = chunk(0x2004, &[&tilemap[6..]]);
    let file =
        Build::new(32, (12, 2)).frame(100, vec![tileset(2), tilemap, cel(0, (0, 0), 3, &cel_data)]);
    let (doc, notes) = read(&file.bytes());
    assert_eq!(shown(&doc, 0), ["rbbr..r....r", "....rbb....b"]);
    assert_eq!(notes, ["Tilemap layer Map became plain pixels."]);
}

#[test]
fn takes_the_palette_along_when_the_project_has_room_for_it() {
    let green = [0, 255, 0, 255];
    let file = Build::new(8, (2, 1))
        .frame(
            100,
            vec![
                palette(&[(NONE, ""), (green, "grass"), (RED, "blood"), (RED, "again")]),
                layer(3, 0, 0, "Base", 0, 255),
                image(0, (0, 0), (2, 1), &[3, 2]),
            ],
        )
        .bytes();
    let (doc, _) = read(&file);
    assert_eq!(doc.palette, ["#00000000", "#00FF00", "#FF0000"]);
    assert_eq!(doc.palette_names, Some(strings(&["", "grass", "blood"])));
    assert_eq!(shown(&doc, 0), ["rr"]);
    let small = ProjectStyle {
        max_colors: 1,
        ..style()
    };
    let locked = ProjectStyle {
        palette_locked: true,
        ..style()
    };
    for style in [small, locked] {
        let (doc, _) = document_from_aseprite(&file, &style, AssetType::Item).unwrap();
        assert_eq!(doc.palette, ["#00000000", "#FF0000"]);
        assert_eq!(shown(&doc, 0), ["rr"]);
    }
}

#[test]
fn refuses_what_would_change_the_picture_or_exceed_an_asset() {
    let one = |pixel: [u8; 4]| {
        Build::new(32, (1, 1))
            .frame(
                100,
                vec![
                    layer(3, 0, 0, "Base", 0, 255),
                    image(0, (0, 0), (1, 1), &pixel),
                ],
            )
            .bytes()
    };
    assert_eq!(code(&one([255, 0, 0, 128]), &style()), "PARTIAL_ALPHA");
    let two = Build::new(32, (2, 1))
        .frame(
            100,
            vec![
                layer(3, 0, 0, "Base", 0, 255),
                image(0, (0, 0), (2, 1), &[RED, BLUE].concat()),
            ],
        )
        .bytes();
    let small = ProjectStyle {
        max_colors: 1,
        ..style()
    };
    assert_eq!(code(&two, &small), "PALETTE_LIMIT");
    let mut long = Build::new(32, (1, 1));
    long.frames = vec![(100, Vec::new()); 65];
    assert_eq!(code(&long.bytes(), &style()), "INVALID_FRAMES");
    let deep = (0..33).map(|_| layer(3, 0, 0, "Base", 0, 255)).collect();
    let deep = Build::new(32, (1, 1)).frame(100, deep).bytes();
    assert_eq!(code(&deep, &style()), "INVALID_LAYERS");
    // Images of 16 million pixels each, which take a few kilobytes packed.
    let blank = zipped(&vec![0; 4096 * 4096]);
    let huge = |layer| {
        cel(
            layer,
            (0, 0),
            2,
            &[words(&[4096, 4096]), blank.clone()].concat(),
        )
    };
    let chunks = (0..9)
        .map(|_| layer(3, 0, 0, "Base", 0, 255))
        .chain((0..9).map(huge))
        .collect();
    let bomb = Build::new(8, (1, 1)).frame(100, chunks).bytes();
    assert!(bomb.len() < 200_000);
    assert_eq!(code(&bomb, &style()), "ASEPRITE_SIZE");
    for wrong in [&b""[..], b"GIF89a", &[0; 200]] {
        assert_eq!(code(wrong, &style()), "ASEPRITE_REQUIRED");
    }
}

#[test]
fn answers_damaged_files_with_an_error_instead_of_a_crash() {
    let doc = create(CreateDocumentInput {
        palette: Some(strings(&["#00000000", "#FF0000", "#0000FF"])),
        palette_names: Some(strings(&["", "blood", "sea"])),
        frames: Some(frames(&[("a", None), ("b", None)])),
        ..input(6, 4)
    });
    let doc = paint(
        &doc,
        json!([
            { "op": "ellipse", "layerId": "base", "frameIds": "all", "x": 1, "y": 0, "width": 4, "height": 4, "color": 1 },
            { "op": "set_tags", "tags": [{ "name": "walk", "from": 0, "to": 1 }] },
        ]),
    );
    let file = write_aseprite(&doc).unwrap();
    for length in 0..file.len() {
        assert!(
            document_from_aseprite(&file[..length], &style(), AssetType::Item).is_err(),
            "{length}"
        );
    }
    // Every byte in turn with other values: any answer will do, as long as there is one.
    for at in 0..file.len() {
        for value in [0, 1, 0x7F, 0x80, 0xFF, file[at].wrapping_add(1)] {
            let mut damaged = file.clone();
            damaged[at] = value;
            let _ = document_from_aseprite(&damaged, &style(), AssetType::Item);
        }
    }
}
