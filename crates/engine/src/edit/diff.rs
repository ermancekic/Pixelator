//! What a batch changed, and the proof that it stayed inside the edit scope.
use std::collections::{HashMap, HashSet};

use indexmap::IndexSet;

use super::pen::WriteArea;
use crate::document::composite_indices;
use crate::errors::{AppResult, require};
use crate::types::{PixelDiff, PixelDocument, Rect};

/// Compares two valid documents and enforces that every changed pixel lies inside the write scope.
pub(super) fn diff_documents(
    original: &PixelDocument,
    doc: &PixelDocument,
    layers: &HashSet<String>,
    frames: Option<&HashSet<String>>,
    area: &WriteArea,
) -> AppResult<PixelDiff> {
    let width = doc.width;
    let cells = doc.cells();
    if original.width != doc.width || original.height != doc.height {
        // A resized canvas was authorized by resize_canvas, which requires full scope; every remaining pixel counts as changed.
        return Ok(PixelDiff {
            changed_pixels: cells as i64 * doc.frames.len() as i64,
            changed_layers: doc.layers.iter().map(|layer| layer.id.clone()).collect(),
            changed_frames: doc.frames.iter().map(|frame| frame.id.clone()).collect(),
            bounding_box: Some(doc.canvas()),
        });
    }
    // Rendered colors compare case-insensitively, so each distinct color gets one number.
    let mut color_numbers: HashMap<String, usize> = HashMap::new();
    let mut number_of = |hex: &String| {
        let next = color_numbers.len();
        *color_numbers.entry(hex.to_uppercase()).or_insert(next)
    };
    let before_palette: Vec<usize> = original.palette.iter().map(&mut number_of).collect();
    let after_palette: Vec<usize> = doc.palette.iter().map(&mut number_of).collect();
    // Stored pixels compare by index and by the exact color of that palette slot.
    let same_slot: Vec<bool> = (0..=u8::MAX as usize)
        .map(|index| original.palette.get(index) == doc.palette.get(index))
        .collect();
    let same_palette = original.palette == doc.palette;
    let mut layer_ids: IndexSet<&str> = original
        .layers
        .iter()
        .map(|layer| layer.id.as_str())
        .collect();
    layer_ids.extend(doc.layers.iter().map(|layer| layer.id.as_str()));
    let mut frame_ids: IndexSet<&str> = original
        .frames
        .iter()
        .map(|frame| frame.id.as_str())
        .collect();
    frame_ids.extend(doc.frames.iter().map(|frame| frame.id.as_str()));
    let mut changed_layers: HashSet<&str> = HashSet::new();
    for &id in &layer_ids {
        let old = original.layers.iter().position(|layer| layer.id == id);
        let new = doc.layers.iter().position(|layer| layer.id == id);
        let changed = match (old, new) {
            (Some(a), Some(b)) => {
                let (old, new) = (&original.layers[a], &doc.layers[b]);
                old.name != new.name
                    || old.visible != new.visible
                    || old.locked != new.locked
                    || a != b
            }
            _ => true,
        };
        if changed {
            changed_layers.insert(id);
        }
    }
    let position = |i: usize| (i as i64 % width, i as i64 / width);
    let mut union = vec![false; cells];
    let mut marks = vec![false; cells];
    let mut changed_pixels = 0i64;
    let mut changed_frames = Vec::new();
    for &frame_id in &frame_ids {
        let old_index = original
            .frames
            .iter()
            .position(|frame| frame.id == frame_id);
        let new_index = doc.frames.iter().position(|frame| frame.id == frame_id);
        let old_frame = old_index.map(|index| &original.frames[index]);
        let new_frame = new_index.map(|index| &doc.frames[index]);
        // Added and removed frames were authorized by their structure operation; existing frames are checked pixel by pixel.
        let checked = old_frame.is_some() && new_frame.is_some();
        let writable = frames.is_none_or(|frames| frames.contains(frame_id));
        let mut frame_changed = match (old_frame, new_frame) {
            (Some(old), Some(new)) => old.duration_ms != new.duration_ms || old_index != new_index,
            _ => true,
        };
        marks.fill(false);
        let before = old_frame.map(|frame| composite_indices(original, frame));
        let after = new_frame.map(|frame| composite_indices(doc, frame));
        for (i, mark) in marks.iter_mut().enumerate() {
            let a = match &before {
                Some(before) => before_palette.get(before[i] as usize),
                None => before_palette.first(),
            };
            let b = match &after {
                Some(after) => after_palette.get(after[i] as usize),
                None => after_palette.first(),
            };
            if a == b {
                continue;
            }
            if checked {
                let (x, y) = position(i);
                require(writable && area.writable(x, y), "SCOPE_VIOLATION", || {
                    "Rendered pixels changed outside the edit scope.".to_string()
                })?;
            }
            *mark = true;
        }
        for &layer_id in &layer_ids {
            let old_pixels = old_frame.and_then(|frame| frame.cels.get(layer_id));
            let new_pixels = new_frame.and_then(|frame| frame.cels.get(layer_id));
            if same_palette && old_pixels.is_some() && old_pixels == new_pixels {
                continue;
            }
            for (i, mark) in marks.iter_mut().enumerate() {
                let a = old_pixels
                    .and_then(|pixels| pixels.get(i))
                    .copied()
                    .unwrap_or(0);
                let b = new_pixels
                    .and_then(|pixels| pixels.get(i))
                    .copied()
                    .unwrap_or(0);
                if a == b && same_slot[a as usize] {
                    continue;
                }
                changed_layers.insert(layer_id);
                *mark = true;
                if checked {
                    let (x, y) = position(i);
                    require(
                        layers.contains(layer_id) && writable && area.writable(x, y),
                        "SCOPE_VIOLATION",
                        || "Stored pixels changed outside the edit scope.".to_string(),
                    )?;
                }
            }
        }
        for (marked, united) in marks.iter().zip(union.iter_mut()) {
            if *marked {
                changed_pixels += 1;
                *united = true;
                frame_changed = true;
            }
        }
        if frame_changed {
            changed_frames.push(frame_id.to_string());
        }
    }
    let (mut x0, mut y0, mut x1, mut y1) = (doc.width, doc.height, -1, -1);
    for (i, _) in union.iter().enumerate().filter(|(_, united)| **united) {
        let (x, y) = position(i);
        (x0, y0, x1, y1) = (x0.min(x), y0.min(y), x1.max(x), y1.max(y));
    }
    Ok(PixelDiff {
        changed_pixels,
        changed_layers: layer_ids
            .iter()
            .filter(|id| changed_layers.contains(*id))
            .map(|id| id.to_string())
            .collect(),
        changed_frames,
        bounding_box: (x1 >= 0).then(|| Rect::new(x0, y0, x1 - x0 + 1, y1 - y0 + 1)),
    })
}
