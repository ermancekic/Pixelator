//! Revisions: how they are stored and read, drawing batches, restores, and the replay of repeated requests.
use std::io::{Read, Write};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use pixelator_engine::AppError;
use pixelator_engine::edit::apply_operations;
use pixelator_engine::types::*;
use pixelator_engine::upgrade::upgrade_document;
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use super::{Store, StoreResult, new_id, now, sql};
use crate::contracts::{ApplyRequest, LABEL_LIMIT, RestoreRequest};
use crate::errors::internal;

pub(super) const RESTORE_PREFIX: &str = "Restored: ";
/// Requests of one asset that can be repeated without a second change. A repeat that is older still changes nothing: the
/// revision it expects is no longer the current one.
const REPEATABLE_REQUESTS: i64 = 100;

#[derive(Clone, Debug, Serialize)]
pub struct ApplyResult {
    pub asset: Asset,
    pub revision: Revision,
    pub diff: PixelDiff,
    /// Notes that did not stop the batch, such as clipped pixels; a replay returns them again.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub warnings: Vec<String>,
}

/// What a replayed request answered the first time.
struct Replayed {
    asset: Asset,
    revision: Revision,
    diff: Option<PixelDiff>,
    warnings: Vec<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct StoredRequest {
    revision_id: Option<String>,
    diff: Option<PixelDiff>,
    #[serde(default)]
    warnings: Vec<String>,
    revision: Option<Value>,
    asset: Option<Asset>,
}

/// Identifies what a request asks for, so that its ID cannot be used again for something else.
fn request_hash(method: &str, request: &impl Serialize) -> StoreResult<String> {
    let mut content = serde_json::to_value(request).map_err(internal)?;
    content.sort_all_objects();
    let digest = Sha256::digest(format!("{method} {content}"));
    Ok(digest.iter().map(|byte| format!("{byte:02x}")).collect())
}

/// Revision data as the database keeps it.
pub(super) fn pack(json: &[u8]) -> StoreResult<Vec<u8>> {
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(json).map_err(internal)?;
    encoder.finish().map_err(internal)
}

/// Revisions written before animation support are lifted on read; the database itself is never rewritten.
fn upgrade_revision(mut value: Value) -> StoreResult<Revision> {
    if let Some(document) = value.get_mut("document") {
        *document = upgrade_document(document.take());
    }
    serde_json::from_value(value).map_err(internal)
}

fn read_revision(data: rusqlite::types::Value) -> StoreResult<Revision> {
    let text = match data {
        rusqlite::types::Value::Text(text) => text,
        rusqlite::types::Value::Blob(bytes) => {
            let mut text = String::new();
            GzDecoder::new(bytes.as_slice())
                .read_to_string(&mut text)
                .map_err(internal)?;
            text
        }
        other => return Err(internal(format!("unexpected revision data {other:?}"))),
    };
    // Current documents read straight into their types; only older shapes take the slower way through upgrade.
    if let Ok(revision) = serde_json::from_str::<Revision>(&text)
        && revision.document.schema_version == 2
    {
        return Ok(revision);
    }
    upgrade_revision(serde_json::from_str(&text).map_err(internal)?)
}

/// The start of a text within a limit, which counts UTF-16 units; a character that would straddle it is left out.
pub(super) fn text_prefix(text: &str, mut remaining: usize) -> &str {
    for (index, ch) in text.char_indices() {
        let Some(left) = remaining.checked_sub(ch.len_utf16()) else {
            return &text[..index];
        };
        remaining = left;
    }
    text
}

impl Store {
    pub(super) fn insert_revision(&self, revision: &Revision) -> StoreResult<()> {
        let summary = RevisionSummary {
            id: revision.id.clone(),
            asset_id: revision.asset_id.clone(),
            parent_id: revision.parent_id.clone(),
            label: revision.label.clone(),
            actor: revision.actor,
            created_at: revision.created_at.clone(),
        };
        let mut summary = json!(summary);
        summary["validation"] = json!(revision.validation);
        let summary = summary.to_string();
        let packed = pack(&serde_json::to_vec(revision).map_err(internal)?)?;
        sql(self
            .db
            .prepare_cached("INSERT INTO revisions(id,asset_id,summary,data) VALUES(?,?,?,?)")
            .and_then(|mut statement| {
                statement.execute(params![revision.id, revision.asset_id, summary, packed])
            }))?;
        Ok(())
    }

    pub fn get_revision(&self, asset_id: &str, revision_id: Option<&str>) -> StoreResult<Revision> {
        let id = match revision_id {
            Some(id) => id.to_string(),
            None => self.asset_metadata(asset_id)?.head_revision_id,
        };
        let revision = read_revision(self.read_raw("revisions", &id)?)?;
        if revision.asset_id != asset_id {
            return Err(AppError::new(
                "WRONG_ASSET",
                "The revision belongs to another asset.",
            ));
        }
        Ok(revision)
    }

    pub fn list_revisions(&self, asset_id: &str) -> StoreResult<Vec<Revision>> {
        self.asset_metadata(asset_id)?;
        let mut statement = sql(self
            .db
            .prepare_cached("SELECT data FROM revisions WHERE asset_id=? ORDER BY rowid DESC"))?;
        let rows =
            sql(statement.query_map([asset_id], |row| row.get::<_, rusqlite::types::Value>(0)))?;
        let mut revisions = Vec::new();
        for row in rows {
            revisions.push(read_revision(sql(row)?)?);
        }
        Ok(revisions)
    }

    pub fn list_revision_summaries(&self, asset_id: &str) -> StoreResult<Vec<Value>> {
        self.revision_summaries(asset_id, false)
    }

    pub(crate) fn revision_summaries(
        &self,
        asset_id: &str,
        with_validation: bool,
    ) -> StoreResult<Vec<Value>> {
        self.asset_metadata(asset_id)?;
        self.query_texts("SELECT summary FROM revisions INDEXED BY revision_summary WHERE asset_id=? ORDER BY rowid DESC", Some(asset_id))?
            .iter()
            .map(|text| {
                let mut summary: Map<String, Value> = serde_json::from_str(text).map_err(internal)?;
                if with_validation {
                    summary.shift_remove("assetId");
                    // Old summaries lack validation. Read at most one legacy raster at a time.
                    if !summary.contains_key("validation") {
                        let id = summary.get("id").and_then(Value::as_str).ok_or_else(|| internal("Missing revision ID"))?;
                        let revision = self.get_revision(asset_id, Some(id))?;
                        summary.insert("validation".into(), json!(revision.validation));
                    }
                } else {
                    summary.shift_remove("validation");
                }
                Ok(Value::Object(summary))
            })
            .collect()
    }

    fn replay(
        &self,
        asset_id: &str,
        request_id: &str,
        hash: &str,
    ) -> StoreResult<Option<Replayed>> {
        let row = sql(self
            .db
            .prepare_cached("SELECT hash,data FROM requests WHERE id=?")
            .and_then(|mut statement| {
                statement
                    .query_row([format!("{asset_id}:{request_id}")], |row| {
                        Ok((row.get::<_, String>(0)?, row.get::<_, String>(1)?))
                    })
                    .optional()
            }))?;
        let Some((stored_hash, data)) = row else {
            return Ok(None);
        };
        if stored_hash != hash {
            return Err(AppError::with_status(
                "IDEMPOTENCY_CONFLICT",
                "This requestId was already used with different content.",
                409,
            ));
        }
        let stored: StoredRequest = serde_json::from_str(&data).map_err(internal)?;
        let revision = match stored.revision {
            Some(value) => upgrade_revision(value)?,
            None => self.get_revision(asset_id, stored.revision_id.as_deref())?,
        };
        let asset = match stored.asset {
            Some(snapshot) => snapshot,
            None => {
                // Older compact records only stored a revision ID. Restore all metadata it carries.
                let mut asset = self.asset_metadata(asset_id)?;
                asset.head_revision_id = revision.id.clone();
                asset.updated_at = revision.created_at.clone();
                asset.style.width = revision.document.width;
                asset.style.height = revision.document.height;
                asset
            }
        };
        Ok(Some(Replayed {
            asset,
            revision,
            diff: stored.diff,
            warnings: stored.warnings,
        }))
    }

    fn save_request(
        &self,
        asset: &Asset,
        request_id: &str,
        hash: &str,
        revision: &Revision,
        diff: Option<&PixelDiff>,
        warnings: &[String],
    ) -> StoreResult<()> {
        let asset_id = &asset.id;
        let mut record = json!({ "revisionId": revision.id, "asset": asset });
        if let Some(diff) = diff {
            record["diff"] = serde_json::to_value(diff).map_err(internal)?;
        }
        if !warnings.is_empty() {
            record["warnings"] = json!(warnings);
        }
        sql(self.db.execute(
            "INSERT INTO requests(id,hash,data) VALUES(?,?,?)",
            params![format!("{asset_id}:{request_id}"), hash, record.to_string()],
        ))?;
        // ';' follows ':', so this range holds every request of the asset and the primary key finds it.
        sql(self.db.execute(
            "DELETE FROM requests WHERE id>?1 AND id<?2 AND rowid NOT IN (SELECT rowid FROM requests WHERE id>?1 AND id<?2 ORDER BY rowid DESC LIMIT ?3)",
            params![format!("{asset_id}:"), format!("{asset_id};"), REPEATABLE_REQUESTS],
        ))?;
        Ok(())
    }

    fn append_revision(&self, asset: &mut Asset, revision: &Revision) -> StoreResult<()> {
        self.insert_revision(revision)?;
        asset.head_revision_id = revision.id.clone();
        asset.updated_at = revision.created_at.clone();
        // The asset style records the current canvas size, which resize_canvas and restores can change.
        asset.style.width = revision.document.width;
        asset.style.height = revision.document.height;
        self.put_asset(asset)
    }

    /// Runs a batch of operations on the expected revision and stores the result as a new one.
    pub fn apply(&self, asset_id: &str, request: ApplyRequest) -> StoreResult<ApplyResult> {
        let hash = request_hash("apply", &request)?;
        let result = self.transaction(|store| {
            if let Some(replayed) = store.replay(asset_id, &request.request_id, &hash)? {
                return Ok(ApplyResult {
                    asset: replayed.asset,
                    revision: replayed.revision,
                    diff: replayed.diff.unwrap_or(PixelDiff {
                        changed_pixels: 0,
                        changed_layers: vec![],
                        changed_frames: vec![],
                        bounding_box: None,
                    }),
                    warnings: replayed.warnings,
                });
            }
            let AssetDetail {
                mut asset,
                revision: base,
            } = store.get_asset(asset_id)?;
            if base.id != request.expected_revision {
                return Err(AppError::with_status(
                    "REVISION_CONFLICT",
                    "The asset has changed in the meantime. Reload the current revision.",
                    409,
                ));
            }
            let run = match &request.run_id {
                Some(run_id) => Some(store.run_for_batch(run_id, &asset)?),
                None => None,
            };
            let resolve = |id: &str| store.get_asset(id).map(|detail| detail.revision.document);
            let applied = apply_operations(
                &base.document,
                &request.operations.operations,
                &request.edit_scope,
                Some(&resolve),
            )?;
            let revision = Revision {
                id: new_id("rev"),
                asset_id: asset_id.to_string(),
                parent_id: Some(base.id),
                document: applied.document,
                label: request.label.unwrap_or_else(|| "Pixels edited".into()),
                actor: request.actor.unwrap_or(Actor::Human),
                run_id: request.run_id,
                operations: request.operations.json,
                validation: applied.validation,
                created_at: now(),
            };
            store.append_revision(&mut asset, &revision)?;
            if let Some(run) = run {
                store.put_run(&ArtistRun {
                    asset_id: Some(asset_id.to_string()),
                    batch_count: run.batch_count + 1,
                    inspected_revision_id: None,
                    inspected_frame_ids: None,
                    updated_at: revision.created_at.clone(),
                    ..run
                })?;
            }
            store.save_request(
                &asset,
                &request.request_id,
                &hash,
                &revision,
                Some(&applied.diff),
                &applied.warnings,
            )?;
            Ok(ApplyResult {
                asset,
                revision,
                diff: applied.diff,
                warnings: applied.warnings,
            })
        })?;
        self.changed("asset", &result.asset.project_id, Some(asset_id));
        Ok(result)
    }

    /// Stores the state of an earlier revision as a new one.
    pub fn restore(&self, asset_id: &str, request: RestoreRequest) -> StoreResult<AssetDetail> {
        let hash = request_hash("restore", &request)?;
        let result = self.transaction(|store| {
            if let Some(replayed) = store.replay(asset_id, &request.request_id, &hash)? {
                return Ok(AssetDetail {
                    asset: replayed.asset,
                    revision: replayed.revision,
                });
            }
            let mut asset = store.asset_metadata(asset_id)?;
            if asset.head_revision_id != request.expected_revision {
                return Err(AppError::with_status(
                    "REVISION_CONFLICT",
                    "The current revision has changed.",
                    409,
                ));
            }
            let source = store.get_revision(asset_id, Some(&request.revision_id))?;
            let revision = Revision {
                id: new_id("rev"),
                parent_id: Some(request.expected_revision),
                actor: request.actor.unwrap_or(Actor::Human),
                run_id: None,
                label: request.label.unwrap_or_else(|| {
                    let label = text_prefix(&source.label, LABEL_LIMIT - RESTORE_PREFIX.len());
                    format!("{RESTORE_PREFIX}{label}")
                }),
                operations: Vec::new(),
                created_at: now(),
                ..source
            };
            store.append_revision(&mut asset, &revision)?;
            store.save_request(&asset, &request.request_id, &hash, &revision, None, &[])?;
            Ok(AssetDetail { asset, revision })
        })?;
        self.changed("asset", &result.asset.project_id, Some(asset_id));
        Ok(result)
    }
}
