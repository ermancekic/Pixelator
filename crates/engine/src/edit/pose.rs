//! Posing a figure: its parts lie on layers of their own and turn around joints, so that one drawing gives many frames.
use std::collections::{HashMap, HashSet};

use super::{Edit, Target};
use crate::errors::{AppError, AppResult};
use crate::operations::{Pose, PoseMove, PosePart};
use crate::rotation::{Rotation, Source};
use crate::rules::{MAX_FRAMES, MAX_LAYERS, coordinate, degrees, fail, turning_point};

/// Where a part has come to: its angle with those of its parents, and how far its joint has moved.
#[derive(Clone, Copy)]
struct Placed {
    joint: (f64, f64),
    degrees: f64,
    shift: (i64, i64),
}

impl Placed {
    /// Where a point of the drawing that hangs on this part has come to.
    fn carry(&self, (x, y): (f64, f64)) -> (f64, f64) {
        let (sin, cos) = self.degrees.to_radians().sin_cos();
        let (dx, dy) = (x - self.joint.0, y - self.joint.1);
        (
            self.joint.0 + self.shift.0 as f64 + cos * dx - sin * dy,
            self.joint.1 + self.shift.1 as f64 + sin * dx + cos * dy,
        )
    }
}

/// Places every part, parents first. Joints move by whole pixels, so parts that only move keep their pixels.
fn place(parts: &[PosePart], moves: &[PoseMove]) -> AppResult<Vec<Placed>> {
    let mut placed: Vec<Placed> = Vec::with_capacity(parts.len());
    let mut by_layer: HashMap<&str, usize> = HashMap::new();
    for (index, part) in parts.iter().enumerate() {
        let own = moves.iter().find(|entry| entry.layer_id == part.layer_id);
        let turn = degrees(own.and_then(|entry| entry.degrees).unwrap_or(0.0))?;
        let dx = coordinate(own.and_then(|entry| entry.dx).unwrap_or(0))?;
        let dy = coordinate(own.and_then(|entry| entry.dy).unwrap_or(0))?;
        let parent = part.parent.as_ref().map(|id| placed[by_layer[id.as_str()]]);
        let (x, y) = parent.map_or(part.joint, |parent| parent.carry(part.joint));
        placed.push(Placed {
            joint: part.joint,
            degrees: parent.map_or(0.0, |parent| parent.degrees) + turn,
            shift: (
                (x - part.joint.0).round() as i64 + dx,
                (y - part.joint.1).round() as i64 + dy,
            ),
        });
        by_layer.insert(&part.layer_id, index);
    }
    Ok(placed)
}

impl Edit<'_> {
    pub(super) fn pose(
        &mut self,
        source_frame_id: &str,
        parts: &[PosePart],
        poses: &[Pose],
    ) -> AppResult<()> {
        let invalid = |message: String| fail("INVALID_POSE", message);
        if !(1..=MAX_LAYERS).contains(&parts.len()) || !(1..=MAX_FRAMES).contains(&poses.len()) {
            return invalid(format!(
                "A pose needs 1..{MAX_LAYERS} parts and 1..{MAX_FRAMES} frames."
            ));
        }
        let canvas = self.doc.canvas();
        let mut known: HashSet<&str> = HashSet::new();
        for part in parts {
            let id = part.layer_id.as_str();
            if let Some(parent) = part.parent.as_deref().filter(|id| !known.contains(id)) {
                return invalid(format!(
                    "Part {id} needs its parent {parent} listed before it."
                ));
            }
            if !known.insert(id) {
                return invalid(format!("Part {id} is listed twice."));
            }
            turning_point("joint", part.joint, canvas)?;
        }
        // Every part as it is drawn, read before a pose changes the source frame itself.
        let source = self.frame_for(Some(source_frame_id), false)?;
        let mut drawings = Vec::with_capacity(parts.len());
        for part in parts {
            self.layer_for(&part.layer_id, true)?;
            drawings.push(self.doc.frames[source].raster(&part.layer_id).to_vec());
        }
        let mut posed: HashSet<&str> = HashSet::new();
        for pose in poses {
            let frame = pose.frame_id.as_str();
            if !posed.insert(frame) {
                return invalid(format!("Frame {frame} is posed twice."));
            }
            let mut moved: HashSet<&str> = HashSet::new();
            for PoseMove { layer_id, .. } in &pose.moves {
                if !known.contains(layer_id.as_str()) || !moved.insert(layer_id) {
                    return invalid(format!(
                        "Frame {frame} moves {layer_id}, which is no part or is listed twice."
                    ));
                }
            }
            let mut pixels: Vec<Vec<(i64, i64, u8)>> = place(parts, &pose.moves)?
                .iter()
                .zip(&drawings)
                .map(|(placed, drawing)| {
                    Rotation::new(placed.degrees, placed.joint, placed.shift).draw(&Source {
                        pixels: drawing,
                        width: canvas.width,
                        area: canvas,
                    })
                })
                .collect();
            if let Some(ground) = pose.ground {
                coordinate(ground)?;
                let lowest = pixels.iter().flatten().map(|(_, y, _)| *y).max();
                let shift = lowest.map_or(0, |lowest| ground - lowest);
                for (_, y, _) in pixels.iter_mut().flatten() {
                    *y += shift;
                }
            }
            for (part, pixels) in parts.iter().zip(pixels) {
                self.replace_raster(&part.layer_id, frame, &pixels)
                    .map_err(|error| AppError {
                        message: format!(
                            "{} (frame {frame}, layer {})",
                            error.message, part.layer_id
                        ),
                        ..error
                    })?;
            }
        }
        Ok(())
    }

    /// Makes these pixels everything a layer shows in a frame. pose has checked that the layer may change.
    fn replace_raster(
        &mut self,
        layer_id: &str,
        frame_id: &str,
        pixels: &[(i64, i64, u8)],
    ) -> AppResult<()> {
        let canvas = self.doc.canvas();
        let target = Target {
            frame: self.frame_for(Some(frame_id), true)?,
            layer: layer_id.to_string(),
            clip: false,
        };
        let mut raster = vec![0; canvas.width as usize * canvas.height as usize];
        let mut pen = self.pen(&target);
        for &(x, y, value) in pixels {
            if canvas.contains(x, y) {
                raster[(y * canvas.width + x) as usize] = value;
            } else {
                pen.write(x, y, value)?;
            }
        }
        for ((x, y), value) in canvas.points().zip(raster) {
            pen.write(x, y, value)?;
        }
        Ok(())
    }
}
