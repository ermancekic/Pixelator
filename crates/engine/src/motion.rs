//! How much changes from frame to frame, so that a jump in an animation shows in numbers and not only to the eye.
use serde::Serialize;

use crate::document::composite_indices;
use crate::types::{PixelDocument, TagDirection};

/// The visible pixels that differ between two frames that follow each other.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct MotionStep {
    pub from: String,
    pub to: String,
    pub changed_pixels: i64,
}

/// The steps of one tag, or of the whole timeline without tags. A loop that starts over ends with the step from its last
/// frame to its first.
#[derive(Clone, Debug, PartialEq, Eq, Serialize)]
pub struct Motion {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    pub steps: Vec<MotionStep>,
}

/// The motion of every animation in a valid document; a single frame has none.
pub fn motion(doc: &PixelDocument) -> Vec<Motion> {
    let rasters: Vec<Vec<u8>> = doc
        .frames
        .iter()
        .map(|frame| composite_indices(doc, frame))
        .collect();
    let steps = |from: usize, to: usize, starts_over: bool| {
        let step = |a: usize, b: usize| MotionStep {
            from: doc.frames[a].id.clone(),
            to: doc.frames[b].id.clone(),
            changed_pixels: rasters[a]
                .iter()
                .zip(&rasters[b])
                .filter(|(before, after)| before != after)
                .count() as i64,
        };
        let mut steps: Vec<MotionStep> = (from..to).map(|index| step(index, index + 1)).collect();
        // With two frames the way back is the same step again.
        if starts_over && to - from > 1 {
            steps.push(step(to, from));
        }
        steps
    };
    let mut motions: Vec<Motion> = if doc.tags.is_empty() {
        vec![Motion {
            tag: None,
            steps: steps(0, doc.frames.len() - 1, true),
        }]
    } else {
        doc.tags
            .iter()
            .map(|tag| Motion {
                tag: Some(tag.name.clone()),
                steps: steps(
                    tag.from as usize,
                    tag.to as usize,
                    tag.looping && tag.direction != TagDirection::Pingpong,
                ),
            })
            .collect()
    };
    motions.retain(|motion| !motion.steps.is_empty());
    motions
}
