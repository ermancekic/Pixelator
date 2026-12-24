//! What an artist run may use, by the quality its task asks for.
use pixelator_engine::types::{ArtistRun, RunQuality};
use serde::Serialize;
use serde_json::{Map, Value, json};

/// Review rounds (the first review included), drawing batches and the minutes to aim for.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct RunLimits {
    pub reviews: usize,
    pub batches: i64,
    pub target_minutes: Option<i64>,
}

pub fn run_limits(quality: RunQuality) -> RunLimits {
    let (reviews, batches, target_minutes) = match quality {
        RunQuality::Draft => (2, 40, Some(5)),
        RunQuality::Standard => (4, 120, Some(10)),
        RunQuality::Polished => (8, 400, None),
    };
    RunLimits {
        reviews,
        batches,
        target_minutes,
    }
}

/// The limits of a stored run; one without a quality is a standard run.
pub fn limits_of(run: &ArtistRun) -> RunLimits {
    run_limits(run.quality.unwrap_or(RunQuality::Standard))
}

/// Every quality with its limits, for get_workflow.
pub fn run_limits_json() -> Value {
    [
        RunQuality::Draft,
        RunQuality::Standard,
        RunQuality::Polished,
    ]
    .into_iter()
    .map(|quality| (quality.as_str().to_string(), json!(run_limits(quality))))
    .collect::<Map<_, _>>()
    .into()
}

pub fn run_budget(run: &ArtistRun) -> Value {
    let limits = limits_of(run);
    json!({
        "quality": run.quality.unwrap_or(RunQuality::Standard),
        "reviews": { "used": run.reviews.len(), "max": limits.reviews },
        "batches": { "used": run.batch_count, "max": limits.batches },
        "targetMinutes": limits.target_minutes,
    })
}
