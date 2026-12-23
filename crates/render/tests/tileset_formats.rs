//! The tileset image and its Tiled, Godot and Unity descriptions.
mod common;

use common::*;
use pixelator_engine::types::{CreateDocumentInput, PixelDocument};
use pixelator_render::tileset_formats::{
    TilesetExportOptions, animated_tiles, godot_tileset, tiled_tileset, tiled_tileset_xml,
    tileset_layout, tileset_rgba, unity_tileset_manifest,
};
use serde_json::{Value, json};

fn palette() -> Vec<String> {
    strings(&["#00000000", "#FF0000", "#00FF00"])
}

fn run(doc: &PixelDocument, ops: Value) -> PixelDocument {
    apply(doc, ops, &full_scope(doc))
}

/// 2×1 tiles of 2×2 px: tile 0 red with a grass label and collision, tile 1 animated green/red over two frames.
fn sample() -> PixelDocument {
    let doc = create(CreateDocumentInput {
        palette: Some(palette()),
        tile_size: Some((2, 2)),
        frames: Some(frames(&[("a", Some(120)), ("b", Some(80))])),
        ..input(4, 2)
    });
    run(
        &doc,
        json!([
            { "op": "rows", "layerId": "base", "frameId": "a", "x": 0, "y": 0, "rows": ["1122", "1122"] },
            { "op": "rows", "layerId": "base", "frameId": "b", "x": 0, "y": 0, "rows": ["1111", "1111"] },
            { "op": "tileset", "terrainMode": "mixed", "terrains": [{ "name": "Gras", "color": "#33CC33" }] },
            { "op": "tile_properties", "tiles": [{ "id": 0, "name": "Wand \"Nord\"", "type": "wall", "probability": 0.5, "collision": [{ "x": 0, "y": 1, "width": 2, "height": 1 }], "terrain": [1, 1, 1, 0, 0, 0, 0, 0, 1] }] },
        ]),
    )
}

fn layout_json(doc: &PixelDocument, options: TilesetExportOptions) -> Value {
    serde_json::to_value(tileset_layout(doc, &options).unwrap()).unwrap()
}

#[test]
fn finds_animated_tiles_and_stacks_their_frames_as_further_rows() {
    let doc = sample();
    assert_eq!(animated_tiles(&doc).unwrap(), [1]);
    assert_match(
        &layout_json(&doc, TilesetExportOptions::default()),
        &json!({ "columns": 2, "rows": 1, "frames": 2, "tilesPerFrame": 2, "tileCount": 4, "imageWidth": 4, "imageHeight": 4, "margin": 0, "spacing": 0, "animated": [1] }),
    );
    let still = run(&sample(), json!([{ "op": "remove_frame", "frameId": "b" }]));
    assert_match(
        &layout_json(&still, TilesetExportOptions::default()),
        &json!({ "frames": 1, "tileCount": 2, "imageHeight": 2 }),
    );
}

#[test]
fn extrudes_tile_edges_into_margin_and_spacing() {
    let image = tileset_rgba(
        &sample(),
        &TilesetExportOptions {
            extrude: Some(1),
            spacing: Some(2),
        },
        None,
    )
    .unwrap();
    let layout = &image.layout;
    assert_match(
        &serde_json::to_value(layout).unwrap(),
        &json!({ "margin": 1, "spacing": 4, "imageWidth": 10, "imageHeight": 10 }),
    );
    let pixel = |x: i64, y: i64| {
        let at = ((y * layout.image_width + x) * 4) as usize;
        image.rgba[at..at + 4].to_vec()
    };
    assert_eq!(pixel(0, 0), [255, 0, 0, 255]);
    assert_eq!(pixel(3, 3), [255, 0, 0, 255]);
    assert_eq!(pixel(4, 1), [0, 0, 0, 0]);
    assert_eq!(pixel(7, 1), [0, 255, 0, 255]);
    assert_eq!(pixel(7, 7), [255, 0, 0, 255]);
    assert_message(
        tileset_layout(
            &sample(),
            &TilesetExportOptions {
                extrude: Some(5),
                spacing: None,
            },
        ),
        "Extrude",
    );
    assert_message(
        tileset_layout(&create(input(2, 2)), &TilesetExportOptions::default()),
        "tile grid",
    );
}

#[test]
fn writes_tiled_tilesets_with_properties_collision_objects_animations_and_a_wang_set() {
    let doc = sample();
    let layout = tileset_layout(&doc, &TilesetExportOptions::default()).unwrap();
    let tsj = tiled_tileset(&doc, "Wald", "Wald.tileset.png", &layout).unwrap();
    assert_match(
        &tsj,
        &json!({ "type": "tileset", "version": "1.10", "image": "Wald.tileset.png", "tilewidth": 2, "tileheight": 2, "tilecount": 4, "columns": 2, "imagewidth": 4, "imageheight": 4 }),
    );
    assert_json(
        &tsj["tiles"],
        &json!([
            {
                "id": 0, "type": "wall", "probability": 0.5, "properties": [{ "name": "name", "type": "string", "value": "Wand \"Nord\"" }],
                "objectgroup": { "draworder": "index", "id": 2, "name": "", "objects": [{ "id": 1, "name": "", "type": "", "rotation": 0, "visible": true, "x": 0, "y": 1, "width": 2, "height": 1 }], "opacity": 1, "type": "objectgroup", "visible": true, "x": 0, "y": 0 },
            },
            { "id": 1, "animation": [{ "tileid": 1, "duration": 120 }, { "tileid": 3, "duration": 80 }] },
        ]),
    );
    assert_json(
        &tsj["wangsets"],
        &json!([{ "name": "Terrain", "type": "mixed", "tile": -1, "colors": [{ "name": "Gras", "color": "#33CC33", "probability": 1, "tile": -1 }], "wangtiles": [{ "tileid": 0, "wangid": [1, 1, 1, 0, 0, 0, 0, 0] }] }]),
    );
    let tsx = tiled_tileset_xml(&doc, "Wald", "Wald.tileset.png", &layout).unwrap();
    assert!(tsx.contains(r#"<tileset version="1.10" tiledversion="1.11.2" name="Wald" tilewidth="2" tileheight="2" spacing="0" margin="0" tilecount="4" columns="2">"#));
    assert!(tsx.contains(r#"<property name="name" value="Wand &quot;Nord&quot;"/>"#));
    assert!(tsx.contains(r#"<frame tileid="3" duration="80"/>"#));
    assert!(tsx.contains(r#"<wangtile tileid="0" wangid="1,1,1,0,0,0,0,0"/>"#));
}

#[test]
fn writes_a_godot_4_tile_set_with_terrain_bits_physics_polygons_custom_data_and_animation_rows() {
    let text = godot_tileset(
        &sample(),
        "Wald.tileset.png",
        &tileset_layout(&sample(), &TilesetExportOptions::default()).unwrap(),
    )
    .unwrap();
    let tres: Vec<&str> = text.split('\n').collect();
    assert_eq!(
        tres[0],
        r#"[gd_resource type="TileSet" load_steps=3 format=3]"#
    );
    assert!(
        tres.contains(&r#"[ext_resource type="Texture2D" path="Wald.tileset.png" id="1_texture"]"#)
    );
    for line in [
        "texture_region_size = Vector2i(2, 2)",
        "0:0/0 = 0",
        "0:0/0/probability = 0.5",
        "0:0/0/terrain_set = 0",
        "0:0/0/terrain = 0",
        "0:0/0/terrains_peering_bit/top_side = 0",
        "0:0/0/terrains_peering_bit/top_right_corner = 0",
        "0:0/0/terrains_peering_bit/right_side = 0",
        "0:0/0/physics_layer_0/polygon_0/points = PackedVector2Array(-1, 0, 1, 0, 1, 1, -1, 1)",
        r#"0:0/0/custom_data_0 = "Wand \"Nord\"""#,
        r#"0:0/0/custom_data_1 = "wall""#,
        "1:0/animation_columns = 1",
        "1:0/animation_separation = Vector2i(0, 0)",
        "1:0/animation_frame_0/duration = 0.12",
        "1:0/animation_frame_1/duration = 0.08",
        "1:0/0 = 0",
        "tile_size = Vector2i(2, 2)",
        "physics_layer_0/collision_layer = 1",
        "terrain_set_0/mode = 0",
        r#"terrain_set_0/terrain_0/name = "Gras""#,
        "terrain_set_0/terrain_0/color = Color(0.2, 0.8, 0.2, 1)",
        r#"custom_data_layer_0/name = "name""#,
        "custom_data_layer_0/type = 4",
        r#"custom_data_layer_1/name = "type""#,
        r#"sources/0 = SubResource("TileSetAtlasSource_1")"#,
    ] {
        assert!(tres.contains(&line), "missing line {line}");
    }
    let position = |line: &str| tres.iter().position(|item| *item == line).unwrap();
    assert!(position("1:0/animation_frame_1/duration = 0.08") < position("1:0/0 = 0"));
}

#[test]
fn describes_tiles_for_unity_at_one_unit_per_tile_with_bottom_left_rectangles() {
    let doc = sample();
    let manifest = unity_tileset_manifest(
        "asset",
        "rev",
        "Wald",
        &doc,
        "Wald.tileset.png",
        &tileset_layout(&doc, &TilesetExportOptions::default()).unwrap(),
        None,
    )
    .unwrap();
    assert_match(
        &manifest,
        &json!({ "pixelsPerUnit": 2, "textureWidth": 4, "textureHeight": 4, "textureImporter": { "spriteMode": "Multiple", "filterMode": "Point" } }),
    );
    assert_json(
        &manifest["sprites"][0],
        &json!({ "name": "Wald_0", "rect": { "x": 0, "y": 2, "width": 2, "height": 2 }, "pivot": { "x": 0.5, "y": 0.5 } }),
    );
    assert_json(
        &manifest["animatedTiles"],
        &json!([{ "tile": "Wald_1", "frames": [{ "sprite": "Wald_1", "durationMs": 120 }, { "sprite": "Wald_3", "durationMs": 80 }] }]),
    );
    assert_json(
        &manifest["tiles"],
        &json!([{ "sprite": "Wald_0", "name": "Wand \"Nord\"", "type": "wall", "collision": [{ "x": 0, "y": 0, "width": 2, "height": 1 }] }]),
    );
}
