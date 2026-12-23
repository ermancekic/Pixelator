//! Tile addresses, terrain labels, template layouts and terrain maps.
use std::collections::HashSet;

use pixelator_engine::tiles::*;
use pixelator_engine::types::{
    AutotileTemplate, Rect, TerrainMode, TerrainType, TileInfo, Tileset,
};

fn keys() -> KeyTiles {
    KeyTiles {
        single: vec![1, 1, 1, 1],
        horizontal: vec![2, 2, 2, 2],
        vertical: vec![3, 3, 3, 3],
        cross: vec![4, 4, 4, 4],
        fill: vec![5, 5, 5, 5],
    }
}
const N: u8 = 1;
const NE: u8 = 2;
const E: u8 = 4;
const SE: u8 = 8;
const S: u8 = 16;
const SW: u8 = 32;
const W: u8 = 64;
const NW: u8 = 128;

mod tile_grid_and_terrain_sets {
    use super::*;

    #[test]
    fn addresses_tiles_row_by_row() {
        assert_eq!(
            tile_grid(16, 8, 64, 24),
            TileGrid {
                columns: 4,
                rows: 3,
                count: 12
            }
        );
        assert_eq!(tile_rect(16, 8, 64, 5), Rect::new(16, 8, 16, 8));
    }

    #[test]
    fn counts_47_blob_16_edge_and_15_non_empty_corner_combinations() {
        assert_eq!(blob_masks().len(), 47);
        assert!(!blob_masks().contains(&NE));
        assert!(blob_masks().contains(&(N | NE | E)));
        assert_eq!(edge_masks().len(), 16);
        assert_eq!(corner_masks().len(), 15);
        assert_eq!(wang_of(N | E | NE, 2), vec![2, 2, 2, 0, 0, 0, 0, 0, 2]);
    }

    #[test]
    fn lays_out_templates_eight_tiles_wide_with_the_key_tiles_first() {
        let blob = autotile_layout(AutotileTemplate::Blob);
        assert_eq!(blob.len(), 47);
        assert_eq!(
            blob[..5]
                .iter()
                .map(|cell| (cell.key, cell.mask))
                .collect::<Vec<_>>(),
            vec![
                (Some(KeyTile::Single), Some(0)),
                (Some(KeyTile::Horizontal), Some(E | W)),
                (Some(KeyTile::Vertical), Some(N | S)),
                (Some(KeyTile::Cross), Some(N | E | S | W)),
                (Some(KeyTile::Fill), Some(255)),
            ]
        );
        assert_eq!((blob[5].column, blob[5].row), (5, 0));
        assert_eq!(
            blob.iter()
                .map(|cell| cell.mask)
                .collect::<HashSet<_>>()
                .len(),
            47
        );
        assert_eq!(autotile_layout(AutotileTemplate::Edge).len(), 16);
        assert_eq!(
            autotile_layout(AutotileTemplate::Corner)
                .iter()
                .filter(|cell| cell.mask.is_none())
                .count(),
            5
        );
        assert_eq!(
            [
                template_rows(AutotileTemplate::Blob),
                template_rows(AutotileTemplate::Edge),
                template_rows(AutotileTemplate::Corner)
            ],
            [6, 2, 3]
        );
    }

    #[test]
    fn builds_blob_quarters_from_the_key_tile_that_matches_each_corner_situation() {
        // 2x2 tiles: one pixel per quarter (top-left, top-right, bottom-left, bottom-right).
        assert_eq!(
            compose_tile(&keys(), AutotileTemplate::Blob, 0, 2, 2),
            vec![1, 1, 1, 1]
        );
        assert_eq!(
            compose_tile(&keys(), AutotileTemplate::Blob, N | E | NE, 2, 2),
            vec![3, 5, 1, 2]
        );
        assert_eq!(
            compose_tile(&keys(), AutotileTemplate::Blob, N | E | S | W | NE, 2, 2),
            vec![4, 5, 4, 4]
        );
        assert_eq!(
            compose_tile(&keys(), AutotileTemplate::Edge, N | W, 2, 2),
            vec![4, 3, 2, 1]
        );
    }

    #[test]
    fn samples_corner_tiles_from_key_tiles_shifted_by_half_a_tile() {
        let shifted = KeyTiles {
            fill: vec![10, 11, 12, 13],
            ..keys()
        };
        assert_eq!(
            compose_tile(&shifted, AutotileTemplate::Corner, NE | SE | SW | NW, 2, 2),
            vec![13, 12, 11, 10]
        );
        assert_eq!(
            compose_tile(&keys(), AutotileTemplate::Corner, NW, 2, 2),
            vec![1, 0, 0, 0]
        );
        assert_eq!(
            compose_tile(&keys(), AutotileTemplate::Corner, NW | NE, 2, 2),
            vec![2, 2, 0, 0]
        );
    }

    #[test]
    fn derives_the_center_terrain_when_only_positions_are_labeled() {
        assert_eq!(
            effective_terrain(Some(&[1, 0, 2, 0, 2, 0, 0, 0, 0]), TerrainMode::Edge),
            Some(vec![1, 0, 2, 0, 2, 0, 0, 0, 2])
        );
        assert_eq!(
            effective_terrain(Some(&[0, 0, 0, 0, 0, 0, 0, 0, 0]), TerrainMode::Mixed),
            None
        );
    }
}

mod terrain_maps {
    use super::*;

    fn labeled(masks: Vec<u8>) -> Vec<TileInfo> {
        masks
            .into_iter()
            .enumerate()
            .map(|(id, mask)| TileInfo {
                terrain: Some(wang_of(mask, 1)),
                ..TileInfo::bare(id as i64)
            })
            .collect()
    }
    fn blob_tileset() -> Tileset {
        Tileset {
            tile_width: 1,
            tile_height: 1,
            terrain_mode: TerrainMode::Mixed,
            terrains: vec![TerrainType {
                name: "Gras".to_string(),
                color: "#00FF00".to_string(),
            }],
            tiles: labeled(blob_masks()),
        }
    }
    /// The position of a mask among the blob masks, as a tile ID.
    fn id(mask: u8) -> Option<i64> {
        Some(
            blob_masks()
                .iter()
                .position(|&blob| blob == mask)
                .map_or(-1, |index| index as i64),
        )
    }

    #[test]
    fn chooses_the_tile_whose_neighbors_match_and_reports_missing_combinations() {
        let mut tileset = blob_tileset();
        assert_eq!(missing_combinations(&tileset, 1), Vec::<u8>::new());
        let map = terrain_map(&tileset, 1, &[".#.", "###", ".#."]);
        assert_eq!((map.columns, map.rows, map.missing), (3, 3, 0));
        assert_eq!(
            map.tiles,
            vec![
                None,
                id(S),
                None,
                id(E),
                id(N | E | S | W),
                id(W),
                None,
                id(N),
                None
            ]
        );
        tileset
            .tiles
            .retain(|tile| Some(tile.id) != id(N | E | S | W));
        assert_eq!(missing_combinations(&tileset, 1), vec![N | E | S | W]);
        assert_eq!(
            terrain_map(&tileset, 1, &[".#.", "###", ".#."]).tiles[4],
            Some(-1)
        );
    }

    #[test]
    fn reads_corner_sets_at_grid_vertices_and_prefers_more_probable_tiles() {
        let mut tileset = Tileset {
            tile_width: 1,
            tile_height: 1,
            terrain_mode: TerrainMode::Corner,
            terrains: vec![TerrainType {
                name: "Sand".to_string(),
                color: "#FFFF00".to_string(),
            }],
            tiles: labeled(corner_masks()),
        };
        let northwest = Some(
            corner_masks()
                .iter()
                .position(|&mask| mask == NW)
                .map_or(-1, |index| index as i64),
        );
        let map = terrain_map(&tileset, 1, &["#.", ".."]);
        assert_eq!(
            map,
            TerrainMap {
                columns: 1,
                rows: 1,
                missing: 0,
                tiles: vec![northwest]
            }
        );
        tileset.tiles.push(TileInfo {
            terrain: Some(wang_of(NW, 1)),
            probability: Some(0.0),
            ..TileInfo::bare(99)
        });
        assert_eq!(
            terrain_map(&tileset, 1, &["#.", ".."]).tiles,
            vec![northwest]
        );
    }

    #[test]
    fn renders_map_cells_from_tile_pixels_and_marks_missing_tiles() {
        let mut tileset = blob_tileset();
        tileset.tiles.retain(|tile| tile.id == 0);
        let map = terrain_map(&tileset, 1, &["#.", "##"]);
        let palette = ["#00000000", "#102030"].map(String::from);
        let mut indices = vec![0u8; 47];
        indices[0] = 1;
        let (width, height, rgba) = render_terrain_map(&map, &tileset, &indices, &palette, 47);
        assert_eq!((width, height), (2, 2));
        assert_eq!(rgba[0..4], [255, 0, 255, 255]);
        assert_eq!(rgba[4..8], [0, 0, 0, 0]);
    }
}
