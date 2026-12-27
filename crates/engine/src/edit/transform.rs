//! Moving, copying, flipping, mirroring, rotating and stamping regions.
use std::borrow::Cow;

use indexmap::IndexSet;

use super::pen::check_clip_point;
use super::{Edit, Target};
use crate::color::nearest_color;
use crate::document::composite_indices;
use crate::errors::{AppError, AppResult, require};
use crate::operations::{Axis, ColorMatch, Side, Stamp, StampMode};
use crate::rotation::{Rotation, Source};
use crate::rules::{coordinate, degrees, turning_point};
use crate::types::Rect;

pub(super) enum Transform {
    Move(i64, i64),
    Copy(i64, i64),
    Flip(Axis),
    Rotate(i64),
}

impl Edit<'_> {
    pub(super) fn transform(
        &mut self,
        target: &Target,
        rect: Option<Rect>,
        transform: Transform,
    ) -> AppResult<()> {
        let area = self.area_or_canvas(rect)?;
        match transform {
            Transform::Move(dx, dy) | Transform::Copy(dx, dy) => {
                coordinate(dx)?;
                coordinate(dy)?;
            }
            Transform::Rotate(turns) => {
                require((1..=3).contains(&turns), "INVALID_OPERATION", || {
                    "Rotation turns must be 1, 2 or 3 clockwise quarter turns.".to_string()
                })?;
            }
            Transform::Flip(_) => {}
        }
        let source = self.pixels(target).to_vec();
        let width = self.doc.width;
        let mut pen = self.pen(target);
        if !matches!(transform, Transform::Copy(..)) {
            for (x, y) in area.points() {
                pen.write(x, y, 0)?;
            }
        }
        let (right, bottom) = (area.width - 1, area.height - 1);
        for (from_x, from_y) in area.points() {
            let (x, y) = (from_x - area.x, from_y - area.y);
            let (to_x, to_y) = match transform {
                Transform::Move(dx, dy) | Transform::Copy(dx, dy) => (x + dx, y + dy),
                Transform::Flip(Axis::X) => (right - x, y),
                Transform::Flip(Axis::Y) => (x, bottom - y),
                Transform::Rotate(1) => (bottom - y, x),
                Transform::Rotate(2) => (right - x, bottom - y),
                Transform::Rotate(_) => (y, right - x),
            };
            pen.write(
                area.x + to_x,
                area.y + to_y,
                source[(from_y * width + from_x) as usize],
            )?;
        }
        Ok(())
    }

    /// Lifts an area, turns it by any angle around a pivot, by default its middle, and draws it over what lies there.
    pub(super) fn rotate_free(
        &mut self,
        target: &Target,
        angle: f64,
        pivot: Option<(f64, f64)>,
        rect: Option<Rect>,
    ) -> AppResult<()> {
        let area = self.area_or_canvas(rect)?;
        let angle = degrees(angle)?;
        let middle = (
            area.x as f64 + area.width as f64 / 2.0,
            area.y as f64 + area.height as f64 / 2.0,
        );
        let pivot = turning_point("pivot", pivot.unwrap_or(middle), self.doc.canvas())?;
        let pixels = Rotation::new(angle, pivot, (0, 0)).draw(&Source {
            pixels: self.pixels(target),
            width: self.doc.width,
            area,
        });
        let mut pen = self.pen(target);
        for (x, y) in area.points() {
            pen.write(x, y, 0)?;
        }
        for (x, y, value) in pixels {
            pen.write(x, y, value)?;
        }
        Ok(())
    }

    /// Copies one half onto the opposite one, mirrored. The middle line of an odd size has no counterpart and stays, and
    /// only the other half is written, so the drawn one may lie outside the edit scope.
    pub(super) fn mirror(
        &mut self,
        target: &Target,
        from: Side,
        rect: Option<Rect>,
    ) -> AppResult<()> {
        let area = self.area_or_canvas(rect)?;
        let (right, bottom) = (area.x + area.width - 1, area.y + area.height - 1);
        let (half_width, half_height) = (area.width / 2, area.height / 2);
        let other = match from {
            Side::Left => Rect::new(right - half_width + 1, area.y, half_width, area.height),
            Side::Right => Rect::new(area.x, area.y, half_width, area.height),
            Side::Top => Rect::new(area.x, bottom - half_height + 1, area.width, half_height),
            Side::Bottom => Rect::new(area.x, area.y, area.width, half_height),
        };
        let source = self.pixels(target).to_vec();
        let width = self.doc.width;
        let mut pen = self.pen(target);
        for (x, y) in other.points() {
            let (from_x, from_y) = match from {
                Side::Left | Side::Right => (area.x + right - x, y),
                Side::Top | Side::Bottom => (x, area.y + bottom - y),
            };
            pen.write(x, y, source[(from_y * width + from_x) as usize])?;
        }
        Ok(())
    }

    /// Offsets with wrap-around, like an image offset filter, to bring tile edges into the middle.
    pub(super) fn shift(
        &mut self,
        target: &Target,
        dx: i64,
        dy: i64,
        rect: Option<Rect>,
    ) -> AppResult<()> {
        let area = self.area_or_canvas(rect)?;
        let (dx, dy) = (coordinate(dx)?, coordinate(dy)?);
        let source = self.pixels(target).to_vec();
        let width = self.doc.width;
        let mut pen = self.pen(target);
        for (x, y) in area.points() {
            pen.write(
                area.x + (x - area.x + dx).rem_euclid(area.width),
                area.y + (y - area.y + dy).rem_euclid(area.height),
                source[(y * width + x) as usize],
            )?;
        }
        Ok(())
    }

    pub(super) fn stamp(&mut self, target: &Target, stamp: &Stamp) -> AppResult<()> {
        if let Some(asset_id) = &stamp.source_asset_id {
            return self.stamp_asset(target, asset_id, stamp);
        }
        // Reading another layer or frame does not need write scope, like a composite fill reference.
        let layer_id = stamp.source_layer_id.as_deref().unwrap_or(&target.layer);
        require(self.doc.layer(layer_id).is_some(), "UNKNOWN_LAYER", || {
            format!("Unknown layer: {layer_id}.")
        })?;
        let frame = match stamp.source_frame_id.as_deref() {
            None => target.frame,
            frame_id => self.frame_for(frame_id, false)?,
        };
        let area = self.area_or_canvas(stamp.rect)?;
        let (dx, dy) = self.stamp_offset(target, area, stamp)?;
        let source = self.doc.frames[frame].raster(layer_id).to_vec();
        let width = self.doc.width;
        let replace = stamp.mode == Some(StampMode::Replace);
        let mut pen = self.pen(target);
        for (x, y) in area.points() {
            let value = source[(y * width + x) as usize];
            if replace || value != 0 {
                pen.write(x + dx, y + dy, value)?;
            }
        }
        Ok(())
    }

    /// Stamps from another asset, read at its current revision; its colors are matched to this palette by value, not
    /// by index.
    fn stamp_asset(&mut self, target: &Target, asset_id: &str, stamp: &Stamp) -> AppResult<()> {
        let resolve = self.resolve_asset.ok_or_else(|| {
            AppError::new(
                "INVALID_OPERATION",
                "sourceAssetId needs a stored asset; it is not available in a preview.",
            )
        })?;
        let other = resolve(asset_id)?;
        let frame = match &stamp.source_frame_id {
            None => &other.frames[0],
            Some(id) => other.frame(id).ok_or_else(|| {
                let frames = comma_list(other.frames.iter().map(|frame| &frame.id));
                AppError::new(
                    "UNKNOWN_FRAME",
                    format!("The source asset has no frame {id}; its frames are {frames}."),
                )
            })?,
        };
        let indices = match &stamp.source_layer_id {
            None => Cow::Owned(composite_indices(&other, frame)),
            Some(id) => {
                require(other.layer(id).is_some(), "UNKNOWN_LAYER", || {
                    let layers = comma_list(other.layers.iter().map(|layer| &layer.id));
                    format!("The source asset has no layer {id}; its layers are {layers}.")
                })?;
                Cow::Borrowed(frame.raster(id))
            }
        };
        let area = stamp.rect.unwrap_or(other.canvas());
        require(area.within(other.canvas()), "INVALID_RECT", || {
            format!(
                "The source rect must lie inside the {}×{} source canvas.",
                other.width, other.height
            )
        })?;
        let (dx, dy) = self.stamp_offset(target, area, stamp)?;
        let nearest = stamp.color_match == Some(ColorMatch::Nearest);
        let palette = &self.doc.palette;
        let mapping: Vec<Option<usize>> = other
            .palette
            .iter()
            .enumerate()
            .map(|(index, hex)| {
                if index == 0 {
                    Some(0)
                } else if nearest {
                    Some(nearest_color(hex, palette))
                } else {
                    palette
                        .iter()
                        .position(|color| color.eq_ignore_ascii_case(hex))
                }
            })
            .collect();
        let replace = stamp.mode == Some(StampMode::Replace);
        let mut missing: IndexSet<String> = IndexSet::new();
        let mut pen = self.pen(target);
        for (x, y) in area.points() {
            let value = usize::from(indices[(y * other.width + x) as usize]);
            if !replace && value == 0 {
                continue;
            }
            match mapping[value] {
                Some(mapped) => pen.write(x + dx, y + dy, mapped as u8)?,
                None => {
                    missing.insert(other.palette[value].to_uppercase());
                }
            }
        }
        require(missing.is_empty(), "PALETTE_MISMATCH", || {
            let missing = comma_list(missing.iter());
            format!(
                "The source uses {missing}, which this palette lacks. Add the colors first or pass colorMatch \"nearest\"."
            )
        })
    }

    /// Validate the whole stamp, including transparent borders skipped in over mode.
    fn stamp_offset(&self, target: &Target, area: Rect, stamp: &Stamp) -> AppResult<(i64, i64)> {
        let dx = coordinate(stamp.dx.unwrap_or(0))?;
        let dy = coordinate(stamp.dy.unwrap_or(0))?;
        if target.clip {
            let canvas = self.doc.canvas();
            let (x, y) = (area.x + dx, area.y + dy);
            check_clip_point(canvas, x, y)?;
            check_clip_point(canvas, x + area.width - 1, y + area.height - 1)?;
        }
        Ok((dx, dy))
    }
}

/// "a, b, c", for messages.
fn comma_list<'a>(items: impl Iterator<Item = &'a String>) -> String {
    items.map(String::as_str).collect::<Vec<_>>().join(", ")
}
