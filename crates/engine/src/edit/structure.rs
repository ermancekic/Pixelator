//! Changing layers, frames, tags, the pivot and the canvas size.
use std::collections::HashMap;

use super::Edit;
use crate::document::{blank_raster, normalize_tag};
use crate::errors::{AppResult, require};
use crate::rules::{
    DEFAULT_FRAME_MS, MAX_FRAMES, MAX_LAYERS, check_canvas_size, coordinate, duration,
    duration_message, identifier, name, pivot_inside, unique,
};
use crate::tiles::tile_grid;
use crate::types::{
    AnimationTag, AnimationTagInput, Pivot, PixelDocument, PixelFrame, PixelLayer, Rect, TileInfo,
};
use crate::validate::{check, tag_issue};

/// Pixelorama's rule: a frame inserted inside a tag or directly after its last frame extends it; earlier frames shift it.
pub fn insert_frame_into_tags(tags: &[AnimationTag], index: i64) -> Vec<AnimationTag> {
    tags.iter()
        .map(|tag| {
            if index > tag.from && index <= tag.to + 1 {
                AnimationTag {
                    to: tag.to + 1,
                    ..tag.clone()
                }
            } else if index <= tag.from {
                AnimationTag {
                    from: tag.from + 1,
                    to: tag.to + 1,
                    ..tag.clone()
                }
            } else {
                tag.clone()
            }
        })
        .collect()
}

/// Removing a frame shrinks the tags containing it; a tag that loses its only frame disappears.
pub fn remove_frame_from_tags(tags: &[AnimationTag], index: i64) -> Vec<AnimationTag> {
    tags.iter()
        .filter_map(|tag| {
            if index < tag.from {
                Some(AnimationTag {
                    from: tag.from - 1,
                    to: tag.to - 1,
                    ..tag.clone()
                })
            } else if index > tag.to {
                Some(tag.clone())
            } else if tag.from == tag.to {
                None
            } else {
                Some(AnimationTag {
                    to: tag.to - 1,
                    ..tag.clone()
                })
            }
        })
        .collect()
}

impl Edit<'_> {
    /// Checks the ID and name of a layer the batch wants to add.
    fn check_new_layer(&self, id: &str, layer_name: &str) -> AppResult<()> {
        require(identifier(id) && name(layer_name), "INVALID_LAYER", || {
            "New layer needs a valid ID and name.".to_string()
        })?;
        require(
            self.doc.layers.len() < MAX_LAYERS && self.doc.layer(id).is_none(),
            "INVALID_LAYERS",
            || "Layer limit exceeded or ID already exists.".to_string(),
        )
    }

    pub(super) fn add_layer(&mut self, id: &str, layer_name: &str) -> AppResult<()> {
        self.require_layer_changes()?;
        self.check_new_layer(id, layer_name)?;
        self.doc.layers.push(PixelLayer {
            id: id.to_string(),
            name: layer_name.to_string(),
            visible: true,
            locked: false,
        });
        let cells = self.doc.cells();
        for frame in &mut self.doc.frames {
            frame.cels.insert(id.to_string(), blank_raster(cells)?);
        }
        self.allowed_layers.insert(id.to_string());
        Ok(())
    }

    pub(super) fn duplicate_layer(
        &mut self,
        layer_id: &str,
        id: &str,
        layer_name: &str,
    ) -> AppResult<()> {
        self.require_layer_changes()?;
        let source = self.layer_for(layer_id, false)?;
        self.check_new_layer(id, layer_name)?;
        let copy = PixelLayer {
            id: id.to_string(),
            name: layer_name.to_string(),
            ..self.doc.layers[source]
        };
        self.doc.layers.insert(source + 1, copy);
        for frame in &mut self.doc.frames {
            let pixels = frame.raster(layer_id).to_vec();
            frame.cels.insert(id.to_string(), pixels);
        }
        self.allowed_layers.insert(id.to_string());
        Ok(())
    }

    pub(super) fn remove_layer(&mut self, layer_id: &str) -> AppResult<()> {
        self.require_layer_changes()?;
        let index = self.layer_for(layer_id, true)?;
        require(self.doc.layers.len() > 1, "INVALID_LAYERS", || {
            "Cannot remove the last layer.".to_string()
        })?;
        self.doc.layers.remove(index);
        for frame in &mut self.doc.frames {
            frame.cels.shift_remove(layer_id);
        }
        Ok(())
    }

    pub(super) fn update_layer(
        &mut self,
        layer_id: &str,
        layer_name: Option<&str>,
        visible: Option<bool>,
        locked: Option<bool>,
    ) -> AppResult<()> {
        self.require_layer_changes()?;
        let index = self.layer_for(layer_id, false)?;
        require(layer_name.is_none_or(name), "INVALID_LAYER", || {
            "Invalid layer name.".to_string()
        })?;
        let layer = &mut self.doc.layers[index];
        if let Some(layer_name) = layer_name {
            layer.name = layer_name.to_string();
        }
        layer.visible = visible.unwrap_or(layer.visible);
        layer.locked = locked.unwrap_or(layer.locked);
        Ok(())
    }

    pub(super) fn reorder_layers(&mut self, layer_ids: &[String]) -> AppResult<()> {
        self.require_layer_changes()?;
        let complete = layer_ids.len() == self.doc.layers.len()
            && unique(layer_ids)
            && layer_ids.iter().all(|id| self.doc.layer(id).is_some());
        require(complete, "INVALID_LAYERS", || {
            "Reorder must contain every layer exactly once.".to_string()
        })?;
        let position = positions(layer_ids);
        self.doc
            .layers
            .sort_by_key(|layer| position[layer.id.as_str()]);
        Ok(())
    }

    pub(super) fn merge_layers(&mut self, layer_ids: &[String]) -> AppResult<()> {
        self.require_layer_changes()?;
        require(
            layer_ids.len() >= 2 && unique(layer_ids),
            "INVALID_LAYERS",
            || "Merging needs at least two different layers.".to_string(),
        )?;
        let merged = layer_ids
            .iter()
            .map(|id| self.layer_for(id, true))
            .collect::<AppResult<Vec<_>>>()?;
        require(
            merged.iter().all(|&index| self.doc.layers[index].visible),
            "INVALID_LAYERS",
            || "Only visible layers can be merged.".to_string(),
        )?;
        let mut positions = merged;
        positions.sort_unstable();
        let (first, last) = (positions[0], positions[positions.len() - 1]);
        // A visible layer between the merged ones would change the rendered image once its neighbors collapse.
        require(
            self.doc.layers[first..=last]
                .iter()
                .all(|layer| !layer.visible || layer_ids.contains(&layer.id)),
            "INVALID_LAYERS",
            || "Visible layers between merged layers must be merged as well.".to_string(),
        )?;
        let target = self.doc.layers[first].id.clone();
        let sources: Vec<String> = positions[1..]
            .iter()
            .map(|&index| self.doc.layers[index].id.clone())
            .collect();
        for frame in &mut self.doc.frames {
            for source in &sources {
                let upper = frame.raster(source).to_vec();
                frame.cels.shift_remove(source);
                for (pixel, &value) in frame.raster_mut(&target).iter_mut().zip(&upper) {
                    if value != 0 {
                        *pixel = value;
                    }
                }
            }
        }
        self.doc.layers.retain(|layer| !sources.contains(&layer.id));
        Ok(())
    }

    /// Checks the ID of a frame the batch wants to add, and where it goes; without an index it goes to the fallback.
    fn check_new_frame(&self, id: &str, index: Option<i64>, fallback: usize) -> AppResult<usize> {
        require(identifier(id), "INVALID_FRAME_ID", || {
            "New frame needs a valid ID.".to_string()
        })?;
        let count = self.doc.frames.len();
        require(
            count < MAX_FRAMES && self.doc.frame(id).is_none(),
            "INVALID_FRAMES",
            || "Frame limit exceeded or ID already exists.".to_string(),
        )?;
        let index = index.unwrap_or(fallback as i64);
        require(
            (0..=count as i64).contains(&index),
            "INVALID_FRAMES",
            || format!("Frame index must be in 0..{count}."),
        )?;
        Ok(index as usize)
    }

    fn insert_frame(&mut self, index: usize, frame: PixelFrame) {
        if let Some(allowed) = &mut self.allowed_frames {
            allowed.insert(frame.id.clone());
        }
        self.doc.frames.insert(index, frame);
        self.doc.tags = insert_frame_into_tags(&self.doc.tags, index as i64);
    }

    pub(super) fn add_frame(
        &mut self,
        id: &str,
        index: Option<i64>,
        duration_ms: Option<i64>,
    ) -> AppResult<()> {
        self.require_frame_changes()?;
        let index = self.check_new_frame(id, index, self.doc.frames.len())?;
        require(
            duration_ms.is_none_or(duration),
            "INVALID_DURATION",
            duration_message,
        )?;
        let cells = self.doc.cells();
        let cels = self
            .doc
            .layers
            .iter()
            .map(|layer| Ok((layer.id.clone(), blank_raster(cells)?)))
            .collect::<AppResult<_>>()?;
        let frame = PixelFrame {
            id: id.to_string(),
            duration_ms: duration_ms.unwrap_or(DEFAULT_FRAME_MS),
            cels,
        };
        self.insert_frame(index, frame);
        Ok(())
    }

    pub(super) fn duplicate_frame(
        &mut self,
        frame_id: &str,
        id: &str,
        index: Option<i64>,
    ) -> AppResult<()> {
        self.require_frame_changes()?;
        let source = self.frame_for(Some(frame_id), false)?;
        let index = self.check_new_frame(id, index, source + 1)?;
        let frame = PixelFrame {
            id: id.to_string(),
            ..self.doc.frames[source].clone()
        };
        self.insert_frame(index, frame);
        Ok(())
    }

    pub(super) fn remove_frame(&mut self, frame_id: &str) -> AppResult<()> {
        self.require_frame_changes()?;
        let index = self.frame_for(Some(frame_id), true)?;
        require(self.doc.frames.len() > 1, "INVALID_FRAMES", || {
            "Cannot remove the last frame.".to_string()
        })?;
        self.doc.frames.remove(index);
        self.doc.tags = remove_frame_from_tags(&self.doc.tags, index as i64);
        Ok(())
    }

    pub(super) fn reorder_frames(&mut self, frame_ids: &[String]) -> AppResult<()> {
        self.require_frame_changes()?;
        require(self.all_frames(), "SCOPE_VIOLATION", || {
            "Reordering frames requires every frame in scope.".to_string()
        })?;
        let complete = frame_ids.len() == self.doc.frames.len()
            && unique(frame_ids)
            && frame_ids.iter().all(|id| self.doc.frame(id).is_some());
        require(complete, "INVALID_FRAMES", || {
            "Reorder must contain every frame exactly once.".to_string()
        })?;
        let position = positions(frame_ids);
        self.doc
            .frames
            .sort_by_key(|frame| position[frame.id.as_str()]);
        Ok(())
    }

    pub(super) fn frame_duration(
        &mut self,
        frame_ids: &[String],
        duration_ms: i64,
    ) -> AppResult<()> {
        self.require_frame_changes()?;
        require(
            !frame_ids.is_empty() && unique(frame_ids),
            "INVALID_FRAMES",
            || "frameIds must list unique frames.".to_string(),
        )?;
        require(duration(duration_ms), "INVALID_DURATION", duration_message)?;
        for id in frame_ids {
            let index = self.frame_for(Some(id), true)?;
            self.doc.frames[index].duration_ms = duration_ms;
        }
        Ok(())
    }

    pub(super) fn set_tags(&mut self, tags: &[AnimationTagInput]) -> AppResult<()> {
        self.require_frame_changes()?;
        let tags: Vec<AnimationTag> = tags.iter().map(normalize_tag).collect();
        check(tag_issue(&tags, self.doc.frames.len()))?;
        self.doc.tags = tags;
        Ok(())
    }

    pub(super) fn pivot(&mut self, x: f64, y: f64) -> AppResult<()> {
        self.require_layer_changes()?;
        let pivot = Pivot { x, y };
        require(
            pivot_inside(pivot, self.doc.width, self.doc.height),
            "INVALID_PIVOT",
            || "Pivot must lie within canvas edges.".to_string(),
        )?;
        self.doc.pivot = pivot;
        Ok(())
    }

    pub(super) fn resize_canvas(
        &mut self,
        width: i64,
        height: i64,
        offset_x: Option<i64>,
        offset_y: Option<i64>,
    ) -> AppResult<()> {
        self.require_layer_changes()?;
        check_canvas_size(width, height)?;
        let (dx, dy) = (
            coordinate(offset_x.unwrap_or(0))?,
            coordinate(offset_y.unwrap_or(0))?,
        );
        let target = Rect::new(0, 0, width, height);
        let (old_width, old_height) = (self.doc.width, self.doc.height);
        if let Some(tileset) = &mut self.doc.tileset {
            // Tile IDs follow the grid; whole-tile changes keep each tile's metadata with its pixels.
            let (tw, th) = (tileset.tile_width, tileset.tile_height);
            require(
                width % tw == 0 && height % th == 0 && dx % tw == 0 && dy % th == 0,
                "TILE_GRID",
                || {
                    format!(
                        "With a {tw}×{th} tile grid, size and offset must be multiples of the tile size. Remove the tile grid first for other sizes."
                    )
                },
            )?;
            let before = tile_grid(tw, th, old_width, old_height);
            let after = tile_grid(tw, th, width, height);
            let mut tiles: Vec<TileInfo> = tileset
                .tiles
                .drain(..)
                .filter_map(|tile| {
                    let column = tile.id % before.columns + dx / tw;
                    let row = tile.id / before.columns + dy / th;
                    (column >= 0 && row >= 0 && column < after.columns && row < after.rows).then(
                        || TileInfo {
                            id: row * after.columns + column,
                            ..tile
                        },
                    )
                })
                .collect();
            tiles.sort_by_key(|tile| tile.id);
            tileset.tiles = tiles;
        }
        let cells = (width * height) as usize;
        let PixelDocument { frames, layers, .. } = &mut self.doc;
        for frame in frames.iter_mut() {
            for layer in layers.iter() {
                let mut pixels = blank_raster(cells)?;
                for (i, &value) in frame.raster(&layer.id).iter().enumerate() {
                    if value == 0 {
                        continue;
                    }
                    let (x, y) = (i as i64 % old_width + dx, i as i64 / old_width + dy);
                    if target.contains(x, y) {
                        pixels[(y * width + x) as usize] = value;
                    } else {
                        require(!layer.locked, "LAYER_LOCKED", || {
                            format!("Cropping would remove pixels of locked layer {}.", layer.id)
                        })?;
                    }
                }
                frame.cels.insert(layer.id.clone(), pixels);
            }
        }
        self.doc.width = width;
        self.doc.height = height;
        let pivot = self.doc.pivot;
        self.doc.pivot = Pivot {
            x: (pivot.x + dx as f64).clamp(0.0, width as f64),
            y: (pivot.y + dy as f64).clamp(0.0, height as f64),
        };
        Ok(())
    }
}

/// The position of each ID in a list.
fn positions(ids: &[String]) -> HashMap<&str, usize> {
    ids.iter()
        .enumerate()
        .map(|(position, id)| (id.as_str(), position))
        .collect()
}
