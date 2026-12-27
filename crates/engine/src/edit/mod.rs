//! Applying a batch of operations: what the edit scope allows, which raster each operation draws on, and the way from
//! the operations to a new document with its diff and validation report. The editor computes previews with a TypeScript
//! copy of these rules, so pixels and error messages (the editor translates them by their exact text) match it.
mod diff;
mod draw;
mod palette;
mod pen;
mod pose;
mod structure;
mod tiles;
mod transform;

use std::collections::HashSet;

use serde::Serialize;

use crate::errors::{AppError, AppResult, require};
use crate::operations::{Draw, DrawOp, FrameIds, Operation, StructureOp};
use crate::rules::{MAX_FRAMES, MAX_LAYERS, MAX_OPERATIONS, coordinate, fail, id_list};
use crate::types::{EditScope, PixelDiff, PixelDocument, Rect, ValidationReport};
use crate::validate::{assert_document, validate_document};

use diff::diff_documents;
use pen::{Pen, WriteArea, check_clip_point, check_rect, reach};
use transform::Transform;

pub use structure::{insert_frame_into_tags, remove_frame_from_tags};

/// What a batch returns: the new document, what changed and its validation report.
#[derive(Clone, Debug, PartialEq, Serialize)]
pub struct AppliedOperations {
    pub document: PixelDocument,
    pub diff: PixelDiff,
    pub validation: ValidationReport,
    /// Notes that did not stop the batch, such as opaque pixels clipped at the canvas edge.
    pub warnings: Vec<String>,
}

/// Reads another asset at its current revision, for a stamp with sourceAssetId.
pub type ResolveAsset<'a> = &'a dyn Fn(&str) -> AppResult<PixelDocument>;

/// Applies a batch atomically: every operation must succeed, the result must be valid and every changed pixel must lie
/// inside the edit scope. The input is never changed. An error inside the batch names its entry ("operations[i] (op): ").
pub fn apply_operations(
    original: &PixelDocument,
    operations: &[Operation],
    scope: &EditScope,
    resolve_asset: Option<ResolveAsset<'_>>,
) -> AppResult<AppliedOperations> {
    let edit = Edit::run(original, operations, scope, resolve_asset)?;
    let validation = validate_document(&edit.doc);
    if !validation.valid {
        let first = validation.issues.first();
        return fail(
            first.map_or("INVALID_DOCUMENT", |issue| issue.code.as_str()),
            first.map_or("Invalid operation result.", |issue| issue.message.as_str()),
        );
    }
    let diff = diff_documents(
        original,
        &edit.doc,
        &edit.allowed_layers,
        edit.allowed_frames.as_ref(),
        &edit.area,
    )?;
    Ok(AppliedOperations {
        document: edit.doc,
        diff,
        validation,
        warnings: edit.warnings,
    })
}

/// The raster a drawing operation writes, and whether it may drop pixels beyond the canvas.
struct Target {
    /// Position of the frame in the document.
    frame: usize,
    layer: String,
    clip: bool,
}

/// A batch in progress: the copy being edited and what the edit scope allows.
struct Edit<'a> {
    doc: PixelDocument,
    scope: &'a EditScope,
    area: WriteArea,
    /// Layers the batch may write; layers it adds join them.
    allowed_layers: HashSet<String>,
    /// Frames the batch may write, None for every frame; frames it adds join them.
    allowed_frames: Option<HashSet<String>>,
    /// No rect and every layer and frame in scope, as at the start of the batch.
    full_scope: bool,
    resolve_asset: Option<ResolveAsset<'a>>,
    /// How many opaque pixels the running operation clipped so far.
    clipped: i64,
    warnings: Vec<String>,
}

impl<'a> Edit<'a> {
    fn run(
        original: &PixelDocument,
        operations: &[Operation],
        scope: &'a EditScope,
        resolve_asset: Option<ResolveAsset<'a>>,
    ) -> AppResult<Self> {
        assert_document(original)?;
        require(
            (1..=MAX_OPERATIONS).contains(&operations.len()),
            "INVALID_BATCH",
            || format!("A batch must contain 1..{MAX_OPERATIONS} operations."),
        )?;
        require(
            id_list(&scope.layer_ids, MAX_LAYERS),
            "INVALID_SCOPE",
            || "Scope must contain unique layer IDs.".to_string(),
        )?;
        let frame_ids = scope.frame_ids.as_deref();
        require(
            frame_ids.is_none_or(|ids| id_list(ids, MAX_FRAMES)),
            "INVALID_SCOPE",
            || "frameIds must contain unique frame IDs.".to_string(),
        )?;
        let area = WriteArea::new(scope, original.canvas())?;
        require(
            scope
                .layer_ids
                .iter()
                .all(|id| original.layer(id).is_some()),
            "INVALID_SCOPE",
            || "Scope contains an unknown layer.".to_string(),
        )?;
        require(
            frame_ids.is_none_or(|ids| ids.iter().all(|id| original.frame(id).is_some())),
            "INVALID_SCOPE",
            || "Scope contains an unknown frame.".to_string(),
        )?;
        let mut edit = Edit {
            doc: original.clone(),
            scope,
            area,
            allowed_layers: scope.layer_ids.iter().cloned().collect(),
            allowed_frames: frame_ids.map(|ids| ids.iter().cloned().collect()),
            full_scope: false,
            resolve_asset,
            clipped: 0,
            warnings: Vec::new(),
        };
        edit.full_scope = edit.area.rect.is_none() && edit.all_layers() && edit.all_frames();
        for (index, operation) in operations.iter().enumerate() {
            edit.clipped = 0;
            // Names the failing operation, so an agent can fix one entry of a rejected batch instead of guessing.
            edit.operation(operation)
                .map_err(|error| error.at_operation(index, Some(operation.name())))?;
            if edit.clipped > 0 {
                edit.warnings.push(format!(
                    "operations[{index}] ({}): {} opaque pixels beyond the {}×{} canvas were clipped.",
                    operation.name(),
                    edit.clipped,
                    edit.doc.width,
                    edit.doc.height
                ));
            }
        }
        Ok(edit)
    }

    fn operation(&mut self, operation: &Operation) -> AppResult<()> {
        match operation {
            Operation::Structure(op) => self.change_structure(op),
            Operation::Draw(draw, op) => {
                for frame_id in self.frames_of(draw)? {
                    self.draw(draw, frame_id.as_deref(), op)?;
                }
                Ok(())
            }
        }
    }

    /// The frames a drawing operation runs on, one after another; None stands for the only editable frame. "all" is
    /// resolved when the operation runs, so frames added earlier in the batch count.
    fn frames_of(&self, draw: &Draw) -> AppResult<Vec<Option<String>>> {
        let Some(frame_ids) = &draw.frame_ids else {
            return Ok(vec![draw.frame_id.clone()]);
        };
        require(draw.frame_id.is_none(), "INVALID_OPERATION", || {
            "Give frameId or frameIds, not both.".to_string()
        })?;
        match frame_ids {
            FrameIds::All => {
                let ids = self.doc.frames.iter().map(|frame| &frame.id);
                Ok(ids
                    .filter(|id| self.frame_allowed(id))
                    .cloned()
                    .map(Some)
                    .collect())
            }
            FrameIds::List(ids) => {
                require(id_list(ids, MAX_FRAMES), "INVALID_FRAMES", || {
                    "frameIds must list unique frame IDs or be \"all\".".to_string()
                })?;
                Ok(ids.iter().cloned().map(Some).collect())
            }
        }
    }

    fn draw(&mut self, draw: &Draw, frame_id: Option<&str>, op: &DrawOp) -> AppResult<()> {
        // An autotile also labels tiles, so it needs the permission for that before it looks at its target.
        if matches!(op, DrawOp::Autotile(_)) {
            self.require_layer_changes()?;
        }
        let target = &self.target(draw, frame_id)?;
        match op {
            DrawOp::Pixels { points } => self.points(target, points),
            DrawOp::Patch { area, pixels } => self.patch(target, *area, pixels),
            DrawOp::Rows(rows) => self.rows(target, rows),
            DrawOp::Line {
                x1,
                y1,
                x2,
                y2,
                color,
            } => self.line(target, (*x1, *y1), (*x2, *y2), *color),
            DrawOp::Rect(shape) => self.rect(target, shape),
            DrawOp::Ellipse(shape) => self.ellipse(target, shape),
            DrawOp::Polygon {
                points,
                paint,
                filled,
            } => self.polygon(target, points, paint, filled.unwrap_or(true)),
            DrawOp::Curve { points, color } => self.curve(target, points, *color),
            DrawOp::Fill(fill) => self.fill(target, fill),
            DrawOp::Gradient(gradient) => self.gradient(target, gradient),
            DrawOp::Move { dx, dy, rect } => {
                self.transform(target, *rect, Transform::Move(*dx, *dy))
            }
            DrawOp::Copy { dx, dy, rect } => {
                self.transform(target, *rect, Transform::Copy(*dx, *dy))
            }
            DrawOp::Flip { axis, rect } => self.transform(target, *rect, Transform::Flip(*axis)),
            DrawOp::Mirror { from, rect } => self.mirror(target, *from, *rect),
            DrawOp::Rotate { turns, rect } => {
                self.transform(target, *rect, Transform::Rotate(*turns))
            }
            DrawOp::RotateFree {
                degrees,
                pivot,
                rect,
            } => self.rotate_free(target, *degrees, *pivot, *rect),
            DrawOp::Replace { from, to, rect } => self.replace(target, *from, *to, *rect),
            DrawOp::Outline(outline) => self.outline(target, outline),
            DrawOp::Shift { dx, dy, rect } => self.shift(target, *dx, *dy, *rect),
            DrawOp::Autotile(autotile) => self.autotile(target, autotile),
            DrawOp::Stamp(stamp) => self.stamp(target, stamp),
        }
    }

    fn change_structure(&mut self, op: &StructureOp) -> AppResult<()> {
        match op {
            StructureOp::AddFrame {
                id,
                index,
                duration_ms,
            } => self.add_frame(id, *index, *duration_ms),
            StructureOp::DuplicateFrame {
                frame_id,
                id,
                index,
            } => self.duplicate_frame(frame_id, id, *index),
            StructureOp::RemoveFrame { frame_id } => self.remove_frame(frame_id),
            StructureOp::ReorderFrames { frame_ids } => self.reorder_frames(frame_ids),
            StructureOp::FrameDuration {
                frame_ids,
                duration_ms,
            } => self.frame_duration(frame_ids, *duration_ms),
            StructureOp::SetTags { tags } => self.set_tags(tags),
            StructureOp::AddLayer { id, name } => self.add_layer(id, name),
            StructureOp::DuplicateLayer { layer_id, id, name } => {
                self.duplicate_layer(layer_id, id, name)
            }
            StructureOp::RemoveLayer { layer_id } => self.remove_layer(layer_id),
            StructureOp::UpdateLayer {
                layer_id,
                name,
                visible,
                locked,
            } => self.update_layer(layer_id, name.as_deref(), *visible, *locked),
            StructureOp::ReorderLayers { layer_ids } => self.reorder_layers(layer_ids),
            StructureOp::MergeLayers { layer_ids } => self.merge_layers(layer_ids),
            StructureOp::ResizeCanvas {
                width,
                height,
                offset_x,
                offset_y,
            } => self.resize_canvas(*width, *height, *offset_x, *offset_y),
            StructureOp::Pivot { x, y } => self.pivot(*x, *y),
            StructureOp::Palette {
                colors,
                remap,
                max_colors,
                names,
                ramps,
            } => self.palette(
                colors,
                *remap,
                *max_colors,
                names.as_deref(),
                ramps.as_deref(),
            ),
            StructureOp::PaletteNames { names, ramps } => {
                self.palette_names(names.as_deref(), ramps.as_deref())
            }
            StructureOp::Tileset {
                tile_width,
                tile_height,
                terrain_mode,
                terrains,
            } => self.tileset(
                *tile_width,
                *tile_height,
                *terrain_mode,
                terrains.as_deref(),
            ),
            StructureOp::RemoveTileset {} => self.remove_tileset(),
            StructureOp::Pose {
                source_frame_id,
                parts,
                poses,
            } => self.pose(source_frame_id, parts, poses),
            StructureOp::TileProperties { tiles } => self.tile_properties(tiles),
        }
    }

    fn all_layers(&self) -> bool {
        self.doc
            .layers
            .iter()
            .all(|layer| self.allowed_layers.contains(&layer.id))
    }
    fn all_frames(&self) -> bool {
        self.allowed_frames.as_ref().is_none_or(|allowed| {
            self.doc
                .frames
                .iter()
                .all(|frame| allowed.contains(&frame.id))
        })
    }
    fn frame_allowed(&self, id: &str) -> bool {
        self.allowed_frames
            .as_ref()
            .is_none_or(|allowed| allowed.contains(id))
    }

    fn require_layer_changes(&self) -> AppResult<()> {
        require(
            self.full_scope && self.scope.allow_layer_changes == Some(true),
            "LAYER_CHANGE_FORBIDDEN",
            || {
                "Layer and document metadata changes require full scope and allowLayerChanges."
                    .to_string()
            },
        )
    }
    fn require_frame_changes(&self) -> AppResult<()> {
        require(
            self.area.rect.is_none()
                && self.all_layers()
                && self.scope.allow_frame_changes == Some(true),
            "FRAME_CHANGE_FORBIDDEN",
            || {
                "Frame, timing and tag changes require every layer in scope, no rect and allowFrameChanges.".to_string()
            },
        )
    }

    /// A layer by ID that the batch may use; writable also requires it to be unlocked.
    fn layer_for(&self, id: &str, writable: bool) -> AppResult<usize> {
        let index = self
            .doc
            .layers
            .iter()
            .position(|layer| layer.id == id)
            .ok_or_else(|| AppError::new("UNKNOWN_LAYER", format!("Unknown layer: {id}.")))?;
        require(self.allowed_layers.contains(id), "SCOPE_VIOLATION", || {
            format!("Layer {id} is outside the edit scope.")
        })?;
        if writable {
            require(!self.doc.layers[index].locked, "LAYER_LOCKED", || {
                format!("Layer {id} is locked.")
            })?;
        }
        Ok(index)
    }
    /// A frame by ID; without one, the only frame of the scope or of the document. writable requires it in scope.
    fn frame_for(&self, value: Option<&str>, writable: bool) -> AppResult<usize> {
        let id = match value {
            Some(id) => id,
            None => match self.scope.frame_ids.as_deref() {
                Some([only]) => only.as_str(),
                _ if self.doc.frames.len() == 1 => self.doc.frames[0].id.as_str(),
                _ => {
                    return fail(
                        "FRAME_REQUIRED",
                        "frameId is required when several frames are editable.",
                    );
                }
            },
        };
        let index = self
            .doc
            .frames
            .iter()
            .position(|frame| frame.id == id)
            .ok_or_else(|| AppError::new("UNKNOWN_FRAME", format!("Unknown frame: {id}.")))?;
        if writable {
            require(self.frame_allowed(id), "SCOPE_VIOLATION", || {
                format!("Frame {id} is outside the edit scope.")
            })?;
        }
        Ok(index)
    }

    fn target(&self, draw: &Draw, frame_id: Option<&str>) -> AppResult<Target> {
        self.layer_for(&draw.layer_id, true)?;
        Ok(Target {
            frame: self.frame_for(frame_id, true)?,
            layer: draw.layer_id.clone(),
            clip: draw.clip == Some(true),
        })
    }

    fn pixels(&self, target: &Target) -> &[u8] {
        self.doc.frames[target.frame].raster(&target.layer)
    }

    fn pen(&mut self, target: &Target) -> Pen<'_> {
        let canvas = self.doc.canvas();
        Pen::new(
            self.doc.frames[target.frame].raster_mut(&target.layer),
            canvas,
            &self.area,
            target.clip,
            &mut self.clipped,
        )
    }

    /// A rectangle of an operation, or the whole canvas.
    fn area_or_canvas(&self, rect: Option<Rect>) -> AppResult<Rect> {
        let canvas = self.doc.canvas();
        check_rect(rect.unwrap_or(canvas), canvas, "Rectangle")
    }

    /// Bound vertices before rasterizing edges, even when the ink is transparent.
    fn clip_point(&self, target: &Target, x: i64, y: i64) -> AppResult<(i64, i64)> {
        let (x, y) = (coordinate(x)?, coordinate(y)?);
        if target.clip {
            check_clip_point(self.doc.canvas(), x, y)?;
        }
        Ok((x, y))
    }

    /// The box of a shape: on the canvas, or with clip at most one canvas size beyond its edges.
    fn shape_rect(&self, target: &Target, rect: Rect, what: &str) -> AppResult<Rect> {
        let canvas = self.doc.canvas();
        if !target.clip {
            return check_rect(rect, canvas, what);
        }
        require(rect.within(reach(canvas)), "INVALID_RECT", || {
            format!(
                "{what} (x {}, y {}, {}×{}) must have positive integer dimensions and reach at most one canvas size beyond the {}×{} canvas with clip.",
                rect.x, rect.y, rect.width, rect.height, canvas.width, canvas.height
            )
        })?;
        Ok(rect)
    }
}
