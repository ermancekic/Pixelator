//! Artist runs: their budget, what was inspected and the reviews.
use std::collections::HashSet;

use pixelator_engine::AppError;
use pixelator_engine::types::{ArtistRun, Asset, Review, RunQuality, RunStatus};
use rusqlite::params;

use super::{Store, StoreResult, new_id, now, sql};
use crate::contracts::{ReviewInput, RunInput};
use crate::errors::internal;
use crate::run_limits::limits_of;

/// Frames recorded by inspect_asset for a run.
pub struct Inspected {
    pub inspected_frame_ids: Vec<String>,
    pub missing_frame_ids: Vec<String>,
}

impl Store {
    pub(super) fn put_run(&self, run: &ArtistRun) -> StoreResult<()> {
        let text = serde_json::to_string(run).map_err(internal)?;
        sql(self
            .db
            .prepare_cached("INSERT OR REPLACE INTO runs(id,data) VALUES(?,?)")
            .and_then(|mut statement| statement.execute(params![run.id, text])))?;
        Ok(())
    }

    pub fn list_runs(&self) -> StoreResult<Vec<ArtistRun>> {
        self.query_texts("SELECT data FROM runs ORDER BY rowid DESC", None)?
            .iter()
            .map(|text| serde_json::from_str(text).map_err(internal))
            .collect()
    }

    pub fn get_run(&self, id: &str) -> StoreResult<ArtistRun> {
        self.read("runs", id)
    }

    pub fn start_run(&self, input: RunInput) -> StoreResult<ArtistRun> {
        self.get_project(&input.project_id)?;
        if let Some(asset_id) = &input.asset_id
            && self.asset_metadata(asset_id)?.project_id != input.project_id
        {
            return Err(AppError::new(
                "RUN_ASSET",
                "Asset and project do not match.",
            ));
        }
        let timestamp = now();
        let run = ArtistRun {
            project_id: input.project_id,
            asset_id: input.asset_id,
            prompt: input.prompt,
            quality: input.quality,
            id: new_id("run"),
            status: RunStatus::Active,
            reviews: Vec::new(),
            inspected_revision_id: None,
            inspected_frame_ids: None,
            batch_count: 0,
            created_at: timestamp.clone(),
            updated_at: timestamp,
        };
        self.put_run(&run)?;
        self.changed("run", &run.project_id, run.asset_id.as_deref());
        Ok(run)
    }

    pub(super) fn require_active_run(&self, id: &str) -> StoreResult<ArtistRun> {
        let run = self.get_run(id)?;
        if run.status != RunStatus::Active {
            return Err(AppError::with_status(
                "RUN_INACTIVE",
                format!(
                    "The run is {}. Resume it or begin a new run first.",
                    run.status.as_str()
                ),
                409,
            ));
        }
        Ok(run)
    }

    /// The active run a drawing batch belongs to, as long as its budget lasts.
    pub(super) fn run_for_batch(&self, id: &str, asset: &Asset) -> StoreResult<ArtistRun> {
        let run = self.require_active_run(id)?;
        if run.project_id != asset.project_id
            || run.asset_id.as_ref().is_some_and(|id| *id != asset.id)
        {
            return Err(AppError::new("RUN_ASSET", "Run and asset do not match."));
        }
        let limits = limits_of(&run);
        if run.batch_count >= limits.batches || run.reviews.len() >= limits.reviews {
            return Err(AppError::new(
                "RUN_LIMIT",
                "The correction budget is used up. Review the current state and finish.",
            ));
        }
        Ok(run)
    }

    pub fn resume_run(&self, id: &str) -> StoreResult<ArtistRun> {
        self.transaction(|store| {
            let run = store.get_run(id)?;
            if run.status != RunStatus::Interrupted {
                return Err(AppError::new(
                    "RUN_STATUS",
                    "Only interrupted runs can be resumed.",
                ));
            }
            let resumed = ArtistRun {
                status: RunStatus::Active,
                inspected_revision_id: None,
                inspected_frame_ids: None,
                updated_at: now(),
                ..run
            };
            store.put_run(&resumed)?;
            Ok(resumed)
        })
    }

    /// Records frames an agent saw in full. Inspections of one revision add up, so a long animation can be viewed in
    /// legible parts.
    pub fn inspected(
        &self,
        run_id: &str,
        asset_id: &str,
        revision_id: &str,
        frame_ids: Option<&[String]>,
    ) -> StoreResult<Inspected> {
        self.transaction(|store| {
            let run = store.require_active_run(run_id)?;
            if run.asset_id.as_deref() != Some(asset_id) {
                return Err(AppError::new(
                    "RUN_ASSET",
                    "The image does not belong to this run.",
                ));
            }
            if store.asset_metadata(asset_id)?.head_revision_id != revision_id {
                return Err(AppError::with_status(
                    "REVISION_CONFLICT",
                    "Only the current revision can be inspected for completion.",
                    409,
                ));
            }
            let all = store
                .get_revision(asset_id, Some(revision_id))?
                .document
                .frames
                .iter()
                .map(|frame| frame.id.clone())
                .collect::<Vec<_>>();
            let mut seen = HashSet::new();
            let same_revision = run.inspected_revision_id.as_deref() == Some(revision_id);
            if same_revision {
                seen.extend(run.inspected_frame_ids.clone().unwrap_or_default());
            }
            seen.extend(
                frame_ids
                    .map(<[String]>::to_vec)
                    .unwrap_or_else(|| all.clone()),
            );
            let inspected_frame_ids = all
                .iter()
                .filter(|id| seen.contains(*id))
                .cloned()
                .collect::<Vec<_>>();
            if !same_revision || run.inspected_frame_ids.as_ref() != Some(&inspected_frame_ids) {
                store.put_run(&ArtistRun {
                    inspected_revision_id: Some(revision_id.to_string()),
                    inspected_frame_ids: Some(inspected_frame_ids.clone()),
                    updated_at: now(),
                    ..run
                })?;
            }
            Ok(Inspected {
                inspected_frame_ids,
                missing_frame_ids: all.into_iter().filter(|id| !seen.contains(id)).collect(),
            })
        })
    }

    pub fn record_review(&self, run_id: &str, input: ReviewInput) -> StoreResult<ArtistRun> {
        let result = self.transaction(|store| {
            let mut run = store.require_active_run(run_id)?;
            let current = match &run.asset_id {
                Some(asset_id)
                    if run.inspected_revision_id.as_deref() == Some(input.revision_id.as_str()) =>
                {
                    store.asset_metadata(asset_id)?.head_revision_id == input.revision_id
                }
                _ => false,
            };
            if !current {
                return Err(AppError::new(
                    "INSPECTION_REQUIRED",
                    "First look at exactly the current revision with inspect_asset.",
                ));
            }
            let reviews = limits_of(&run).reviews;
            if run.reviews.len() >= reviews {
                return Err(AppError::new(
                    "RUN_LIMIT",
                    format!(
                        "At most one first review and {} correction rounds for a {} run.",
                        reviews - 1,
                        run.quality.unwrap_or(RunQuality::Standard).as_str()
                    ),
                ));
            }
            run.updated_at = now();
            run.reviews.push(Review {
                revision_id: input.revision_id,
                observations: input.observations,
                issues: input.issues,
                reviewer: input.reviewer,
                created_at: run.updated_at.clone(),
            });
            store.put_run(&run)?;
            Ok(run)
        })?;
        self.changed("run", &result.project_id, result.asset_id.as_deref());
        Ok(result)
    }

    pub fn finish_run(&self, id: &str, status: RunStatus) -> StoreResult<ArtistRun> {
        let result = self.transaction(|store| {
            let run = store.require_active_run(id)?;
            if status == RunStatus::Completed {
                let Some(asset_id) = &run.asset_id else {
                    return Err(AppError::new("ASSET_REQUIRED", "The run has no asset."));
                };
                let revision = store.get_asset(asset_id)?.revision;
                let review = run.reviews.last();
                if run.inspected_revision_id.as_deref() != Some(revision.id.as_str()) || review.map(|review| review.revision_id.as_str()) != Some(revision.id.as_str()) {
                    return Err(AppError::new("REVIEW_REQUIRED", "The final revision must be inspected and reviewed."));
                }
                // Older runs recorded no frame coverage; they predate animation and inspected their only frame.
                let shown: HashSet<String> = run.inspected_frame_ids.clone().unwrap_or_else(|| vec![revision.document.frames[0].id.clone()]).into_iter().collect();
                if revision.document.frames.iter().any(|frame| !shown.contains(&frame.id)) {
                    return Err(AppError::new(
                        "REVIEW_REQUIRED",
                        "For animations the inspections of the final revision must show every frame, as one sprite sheet or in several parts.",
                    ));
                }
                if !revision.validation.valid || revision.validation.opaque_pixels == 0 || review.is_some_and(|review| !review.issues.is_empty()) {
                    return Err(AppError::new("NEEDS_REVIEW", "Open issues or an empty asset only allow needs_review."));
                }
            }
            let updated = ArtistRun { status, updated_at: now(), ..run };
            store.put_run(&updated)?;
            Ok(updated)
        })?;
        self.changed("run", &result.project_id, result.asset_id.as_deref());
        Ok(result)
    }
}
