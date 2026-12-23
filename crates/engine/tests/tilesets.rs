//! Tile grids, their metadata and autotile templates.
mod common;

use common::*;
use pixelator_engine::document::create_document;
use pixelator_engine::types::{
    CreateDocumentInput, EditScope, PixelDocument, Rect, TerrainMode, TerrainType, TileInfo,
    Tileset,
};
use pixelator_engine::validate::validate_document;
use serde_json::json;

fn full(doc: &PixelDocument) -> EditScope {
    EditScope {
        layer_ids: layer_ids(doc),
        allow_layer_changes: Some(true),
        ..EditScope::default()
    }
}
fn tiled(columns: i64, rows: i64, size: i64) -> PixelDocument {
    create_document(&CreateDocumentInput {
        tile_size: Some((size, size)),
        ..options(columns * size, rows * size)
    })
    .unwrap()
}
fn tiles_of(doc: &PixelDocument) -> Vec<TileInfo> {
    doc.tileset.as_ref().expect("a tile grid").tiles.clone()
}
fn named_tile(id: i64, name: &str) -> TileInfo {
    TileInfo {
        name: Some(name.to_string()),
        ..TileInfo::bare(id)
    }
}

#[test]
fn sets_validates_and_removes_a_tile_grid_with_terrains_and_per_tile_metadata() {
    let doc = make(8, 4);
    throws(
        run_in(
            &doc,
            vec![op(
                json!({ "op": "tileset", "tileWidth": 3, "tileHeight": 4 }),
            )],
            &full(&doc),
        ),
        "TILE_GRID",
    );
    throws(
        run_in(
            &doc,
            vec![op(
                json!({ "op": "tileset", "tileWidth": 4, "tileHeight": 4 }),
            )],
            &scope(json!({ "layerIds": ["base"] })),
        ),
        "LAYER_CHANGE_FORBIDDEN",
    );
    let mut next = run_in(
        &doc,
        vec![op(json!({ "op": "tileset", "tileWidth": 4, "tileHeight": 4, "terrainMode": "edge", "terrains": [{ "name": "Weg", "color": "#aa5500" }] }))],
        &full(&doc),
    )
    .unwrap()
    .document;
    assert_eq!(
        next.tileset,
        Some(Tileset {
            tile_width: 4,
            tile_height: 4,
            terrain_mode: TerrainMode::Edge,
            terrains: vec![TerrainType {
                name: "Weg".to_string(),
                color: "#AA5500".to_string()
            }],
            tiles: vec![],
        })
    );
    next = run_in(
        &next,
        vec![op(json!({ "op": "tile_properties", "tiles": [{ "id": 1, "name": "Weg", "type": "ground", "probability": 0.5, "collision": [{ "x": 0, "y": 2, "width": 4, "height": 2 }], "terrain": [1, 0, 1, 0, 0, 0, 0, 0, 1] }] }))],
        &full(&next),
    )
    .unwrap()
    .document;
    let labeled = TileInfo {
        id: 1,
        name: Some("Weg".to_string()),
        kind: Some("ground".to_string()),
        probability: Some(0.5),
        collision: Some(vec![Rect::new(0, 2, 4, 2)]),
        terrain: Some(vec![1, 0, 1, 0, 0, 0, 0, 0, 1]),
    };
    assert_eq!(tiles_of(&next), vec![labeled.clone()]);
    assert!(validate_document(&next).valid);
    let cleared = run_in(
        &next,
        vec![op(json!({ "op": "tile_properties", "tiles": [{ "id": 1, "name": null, "collision": null, "probability": null, "type": null, "terrain": null }] }))],
        &full(&next),
    )
    .unwrap()
    .document;
    assert_eq!(tiles_of(&cleared), vec![]);
    throws(
        run_in(
            &next,
            vec![op(
                json!({ "op": "tile_properties", "tiles": [{ "id": 2, "name": "x" }] }),
            )],
            &full(&next),
        ),
        "INVALID_TILE",
    );
    throws(
        run_in(
            &next,
            vec![op(
                json!({ "op": "tile_properties", "tiles": [{ "id": 0, "terrain": [0, 1, 0, 0, 0, 0, 0, 0, 0] }] }),
            )],
            &full(&next),
        ),
        "INVALID_TILESET",
    );
    throws(
        run_in(
            &next,
            vec![op(
                json!({ "op": "tile_properties", "tiles": [{ "id": 0, "collision": [{ "x": 2, "y": 0, "width": 3, "height": 1 }] }] }),
            )],
            &full(&next),
        ),
        "INVALID_TILESET",
    );
    let mixed = run_in(
        &next,
        vec![op(
            json!({ "op": "tileset", "terrainMode": "corner", "terrains": [] }),
        )],
        &full(&next),
    )
    .unwrap()
    .document;
    assert_eq!(
        tiles_of(&mixed),
        vec![TileInfo {
            terrain: None,
            ..labeled
        }]
    );
    assert_eq!(
        tiles_of(
            &run_in(
                &next,
                vec![op(
                    json!({ "op": "tileset", "tileWidth": 2, "tileHeight": 2 })
                )],
                &full(&next)
            )
            .unwrap()
            .document
        ),
        vec![]
    );
    assert_eq!(
        run_in(
            &next,
            vec![op(json!({ "op": "remove_tileset" }))],
            &full(&next)
        )
        .unwrap()
        .document
        .tileset,
        None
    );
    throws(
        run_in(
            &doc,
            vec![op(json!({ "op": "remove_tileset" }))],
            &full(&doc),
        ),
        "NO_TILESET",
    );
}

#[test]
fn keeps_tile_metadata_with_its_pixels_when_the_canvas_grows_or_shrinks_by_whole_tiles() {
    let mut doc = tiled(2, 2, 2);
    doc = run_in(&doc, vec![op(json!({ "op": "tile_properties", "tiles": [{ "id": 1, "name": "b" }, { "id": 3, "name": "d" }] }))], &full(&doc)).unwrap().document;
    let grown = run_in(
        &doc,
        vec![op(
            json!({ "op": "resize_canvas", "width": 6, "height": 4, "offsetX": 2 }),
        )],
        &full(&doc),
    )
    .unwrap()
    .document;
    assert_eq!(
        tiles_of(&grown),
        vec![named_tile(2, "b"), named_tile(5, "d")]
    );
    let cropped = run_in(
        &doc,
        vec![op(
            json!({ "op": "resize_canvas", "width": 2, "height": 4, "offsetX": -2 }),
        )],
        &full(&doc),
    )
    .unwrap()
    .document;
    assert_eq!(
        tiles_of(&cropped),
        vec![named_tile(0, "b"), named_tile(1, "d")]
    );
    throws(
        run_in(
            &doc,
            vec![op(
                json!({ "op": "resize_canvas", "width": 5, "height": 4 }),
            )],
            &full(&doc),
        ),
        "TILE_GRID",
    );
}

#[test]
fn offsets_a_region_with_wrap_around() {
    let doc = run(&make(4, 1), vec![base_points(&[[0, 0, 1], [3, 0, 2]])])
        .unwrap()
        .document;
    assert_eq!(
        *cel(
            &run(
                &doc,
                vec![op(
                    json!({ "op": "shift", "layerId": "base", "dx": 1, "dy": 0 })
                )]
            )
            .unwrap()
            .document,
            0,
            0
        ),
        vec![2, 1, 0, 0]
    );
    assert_eq!(
        *cel(&run(&doc, vec![op(json!({ "op": "shift", "layerId": "base", "dx": -1, "dy": 3, "rect": { "x": 0, "y": 0, "width": 2, "height": 1 } }))]).unwrap().document, 0, 0),
        vec![0, 1, 0, 2]
    );
}

#[test]
fn completes_a_blob_template_from_five_key_tiles_and_labels_it_as_a_mixed_terrain() {
    let mut doc = tiled(8, 6, 2);
    // Key tiles as 2x2 tiles in a single color each: single, horizontal, vertical, cross, fill.
    doc = run(&doc, vec![op(json!({ "op": "rows", "layerId": "base", "x": 0, "y": 0, "rows": ["1122331122", "1122331122"] }))]).unwrap().document;
    let blob = || op(json!({ "op": "autotile", "layerId": "base", "template": "blob" }));
    let filled = run_in(&doc, vec![blob()], &full(&doc)).unwrap();
    let result = &filled.document;
    let tileset = result.tileset.as_ref().unwrap();
    assert_eq!(tileset.terrain_mode, TerrainMode::Mixed);
    assert_eq!(
        tileset.terrains,
        vec![TerrainType {
            name: "Terrain 1".to_string(),
            color: "#6DAA2C".to_string()
        }]
    );
    assert_eq!(tileset.tiles.len(), 47);
    assert_eq!(
        tileset.tiles[0],
        TileInfo {
            terrain: Some(vec![0, 0, 0, 0, 0, 0, 0, 0, 1]),
            ..TileInfo::bare(0)
        }
    );
    assert!(
        !validate_document(result)
            .issues
            .iter()
            .any(|issue| issue.code == "TERRAIN_INCOMPLETE")
    );
    assert!(filled.diff.changed_pixels > 100);
    throws(
        run_in(&tiled(7, 6, 2), vec![blob()], &full(&tiled(7, 6, 2))),
        "TEMPLATE_DOES_NOT_FIT",
    );
    throws(
        run_in(&tiled(8, 6, 3), vec![blob()], &full(&tiled(8, 6, 3))),
        "TILE_SIZE",
    );
    throws(
        run_in(
            &make(16, 12),
            vec![op(
                json!({ "op": "autotile", "layerId": "base", "template": "edge" }),
            )],
            &full(&make(16, 12)),
        ),
        "NO_TILESET",
    );
    let edge = run_in(&tiled(8, 3, 2), vec![op(json!({ "op": "autotile", "layerId": "base", "template": "edge", "y": 1, "terrain": 2 }))], &full(&tiled(8, 3, 2)))
        .unwrap()
        .document;
    let edge_tiles = edge.tileset.as_ref().unwrap();
    assert_eq!(edge_tiles.terrain_mode, TerrainMode::Edge);
    assert_eq!(
        edge_tiles
            .terrains
            .iter()
            .map(|terrain| terrain.name.as_str())
            .collect::<Vec<_>>(),
        vec!["Terrain 1", "Terrain 2"]
    );
    assert_eq!(
        edge_tiles
            .tiles
            .iter()
            .map(|tile| tile.id)
            .collect::<Vec<_>>(),
        (8..24).collect::<Vec<_>>()
    );
    let incomplete = run_in(
        result,
        vec![op(
            json!({ "op": "tile_properties", "tiles": [{ "id": 46, "terrain": null }] }),
        )],
        &full(result),
    )
    .unwrap()
    .document;
    let report = validate_document(&incomplete);
    let issue = report
        .issues
        .iter()
        .find(|issue| issue.code == "TERRAIN_INCOMPLETE")
        .expect("a terrain warning");
    assert!(
        issue.message.contains("1 mixed combinations"),
        "{}",
        issue.message
    );
}
