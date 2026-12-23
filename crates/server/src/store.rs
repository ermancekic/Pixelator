//! SQLite storage: projects, assets, immutable revisions, idempotent requests and artist runs. Every write runs in an
//! immediate transaction; revisions are stored gzipped, and rows written by older versions stay readable as they are.
use std::collections::{HashMap, HashSet};
use std::io::{Read, Write};
use std::path::Path;
use std::time::{Duration, Instant};

use flate2::Compression;
use flate2::read::GzDecoder;
use flate2::write::GzEncoder;
use pixelator_engine::AppError;
use pixelator_engine::engine::{
    self, apply_operations, create_document, style_preset, upgrade_document, validate_document,
};
use pixelator_engine::types::*;
use rusqlite::{Connection, OptionalExtension, params};
use serde::Deserialize;
use serde_json::{Map, Value, json};
use sha2::{Digest, Sha256};

use crate::contracts;
use crate::schema::{Schema, public_message};

pub type StoreResult<T> = Result<T, AppError>;

/// Review rounds (first review included) and drawing batches a run may use, by the quality the task asks for.
pub fn run_limits(quality: RunQuality) -> (i64, i64, Option<i64>) {
    match quality {
        RunQuality::Draft => (2, 40, Some(5)),
        RunQuality::Standard => (4, 120, Some(10)),
        RunQuality::Polished => (8, 400, None),
    }
}

/// RUN_LIMITS as JSON, for get_workflow.
pub fn run_limits_json() -> Value {
    let mut out = Map::new();
    for quality in [
        RunQuality::Draft,
        RunQuality::Standard,
        RunQuality::Polished,
    ] {
        let (reviews, batches, minutes) = run_limits(quality);
        out.insert(
            quality.as_str().into(),
            json!({ "reviews": reviews, "batches": batches, "targetMinutes": minutes }),
        );
    }
    Value::Object(out)
}

pub fn run_budget(run: &ArtistRun) -> Value {
    let quality = run.quality.unwrap_or(RunQuality::Standard);
    let (reviews, batches, minutes) = run_limits(quality);
    json!({
        "quality": quality.as_str(),
        "reviews": { "used": run.reviews.len(), "max": reviews },
        "batches": { "used": run.batch_count, "max": batches },
        "targetMinutes": minutes,
    })
}

pub fn now() -> String {
    chrono::Utc::now()
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string()
}

fn new_id(prefix: &str) -> String {
    format!("{prefix}_{}", uuid::Uuid::new_v4())
}

/// A rejected request body, reported like the TypeScript service reported zod errors.
pub fn invalid_input(issues: &[crate::schema::Issue]) -> AppError {
    AppError::new("INVALID_INPUT", public_message(issues))
}

/// Validates a request body against a schema and reads it as T.
pub fn parse_as<T: serde::de::DeserializeOwned>(
    schema: &Schema,
    input: Value,
) -> StoreResult<(T, Value)> {
    let value = schema.parse_detailed(input).map_err(|(issues, partial)| {
        contracts::operation_error(&issues, &partial).unwrap_or_else(|| invalid_input(&issues))
    })?;
    let typed = serde_json::from_value(value.clone())
        .map_err(|error| AppError::new("INVALID_INPUT", format!(": {error}")))?;
    Ok((typed, value))
}

/// The error code while another process holds the database.
pub const IN_USE: &str = "DATABASE_IN_USE";

pub const INTERNAL_MESSAGE: &str = "An internal error occurred. Details are in the server log.";

/// An unexpected failure (SQLite, I/O, a corrupt row). Like the raw errors the TypeScript store threw, it keeps its
/// detail for the caller; the HTTP and MCP boundaries log that detail and answer with INTERNAL_MESSAGE.
pub fn internal(error: impl std::fmt::Display) -> AppError {
    AppError::with_status("INTERNAL_ERROR", error.to_string(), 500)
}

fn sql<T>(result: rusqlite::Result<T>) -> StoreResult<T> {
    result.map_err(internal)
}

/// JavaScript's localeCompare for the ASCII keys of a request: letters ignore case first, then lowercase sorts first.
fn locale_compare(a: &str, b: &str) -> std::cmp::Ordering {
    a.to_lowercase().cmp(&b.to_lowercase()).then_with(|| {
        for (x, y) in a.chars().zip(b.chars()) {
            if x != y {
                return match (x.is_lowercase(), y.is_lowercase()) {
                    (true, false) => std::cmp::Ordering::Less,
                    (false, true) => std::cmp::Ordering::Greater,
                    _ => x.cmp(&y),
                };
            }
        }
        a.len().cmp(&b.len())
    })
}

/// JSON.stringify of the value with object keys sorted, as the TypeScript service hashed request payloads.
fn stable_json(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => {
            let mut keys = map.keys().collect::<Vec<_>>();
            keys.sort_by(|a, b| locale_compare(a, b));
            out.push('{');
            for (index, key) in keys.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                out.push_str(&serde_json::to_string(key).unwrap_or_default());
                out.push(':');
                stable_json(&map[key.as_str()], out);
            }
            out.push('}');
        }
        Value::Array(items) => {
            out.push('[');
            for (index, item) in items.iter().enumerate() {
                if index > 0 {
                    out.push(',');
                }
                stable_json(item, out);
            }
            out.push(']');
        }
        Value::Number(number) => match number.as_f64() {
            Some(float) if number.is_f64() => out.push_str(&crate::schema::js_number_text(float)),
            _ => out.push_str(&number.to_string()),
        },
        other => out.push_str(&other.to_string()),
    }
}

fn hash(value: &Value) -> String {
    let mut text = String::new();
    stable_json(value, &mut text);
    let digest = Sha256::digest(text.as_bytes());
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

fn pack_revision(revision: &Revision) -> StoreResult<Vec<u8>> {
    let text = serde_json::to_vec(revision).map_err(internal)?;
    let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
    encoder.write_all(&text).map_err(internal)?;
    encoder.finish().map_err(internal)
}

/// Revisions written before animation support are lifted on read; the database itself is never rewritten.
fn upgrade_revision_value(mut value: Value) -> Value {
    if let Some(document) = value.get_mut("document") {
        *document = upgrade_document(document.take());
    }
    value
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
    let value: Value = serde_json::from_str(&text).map_err(internal)?;
    serde_json::from_value(upgrade_revision_value(value)).map_err(internal)
}

// The wire limit counts UTF-16 units. Stop before a character that would straddle it.
fn text_prefix(text: &str, mut remaining: usize) -> &str {
    for (index, ch) in text.char_indices() {
        let Some(left) = remaining.checked_sub(ch.len_utf16()) else {
            return &text[..index];
        };
        remaining = left;
    }
    text
}

const RESTORE_PREFIX: &str = "Restored: ";

fn is_blank(document: &PixelDocument) -> bool {
    document.frames.iter().all(|frame| {
        frame
            .cels
            .values()
            .all(|pixels| pixels.iter().all(|&index| index == 0))
    })
}

fn upper(colors: &[String]) -> Vec<String> {
    colors.iter().map(|color| color.to_uppercase()).collect()
}

/// A document from a project or asset style, which proves the style can hold an asset.
fn check_style(style: &ProjectStyle) -> StoreResult<()> {
    create_document(&CreateDocumentInput {
        width: style.width,
        height: style.height,
        palette: Some(style.palette.clone()),
        max_colors: Some(style.max_colors),
        palette_locked: Some(style.palette_locked),
        palette_names: style.palette_names.clone(),
        ramps: style.ramps.clone(),
        layers: Some(vec![LayerInput {
            id: "check".into(),
            name: "Check".into(),
        }]),
        ..Default::default()
    })
    .map(|_| ())
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct CreateAssetInput {
    pub project_id: String,
    pub name: String,
    #[serde(rename = "type")]
    pub kind: AssetType,
    #[serde(default)]
    pub tags: Option<Vec<String>>,
    #[serde(default)]
    pub width: Option<i64>,
    #[serde(default)]
    pub height: Option<i64>,
    #[serde(default)]
    pub palette: Option<Vec<String>>,
    #[serde(default)]
    pub max_colors: Option<i64>,
    #[serde(default)]
    pub palette_names: Option<Vec<String>>,
    #[serde(default)]
    pub ramps: Option<Vec<ColorRamp>>,
    #[serde(default)]
    pub layers: Option<Vec<LayerInput>>,
    #[serde(default)]
    pub frames: Option<Vec<FrameInput>>,
    #[serde(default)]
    pub animation_tags: Option<Vec<AnimationTagInput>>,
    #[serde(default)]
    pub tile_width: Option<i64>,
    #[serde(default)]
    pub tile_height: Option<i64>,
    #[serde(default)]
    pub source_asset_id: Option<String>,
    #[serde(default)]
    pub run_id: Option<String>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ApplyRequest {
    expected_revision: String,
    request_id: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    actor: Option<Actor>,
    #[serde(default)]
    run_id: Option<String>,
    edit_scope: EditScope,
    operations: Vec<Operation>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RestoreInput {
    revision_id: String,
    expected_revision: String,
    request_id: String,
    #[serde(default)]
    label: Option<String>,
    #[serde(default)]
    actor: Option<Actor>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct RunInput {
    project_id: String,
    #[serde(default)]
    asset_id: Option<String>,
    prompt: String,
    #[serde(default)]
    quality: Option<RunQuality>,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ReviewInput {
    revision_id: String,
    observations: String,
    issues: Vec<String>,
    #[serde(default)]
    reviewer: Option<Reviewer>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct ProjectInput {
    name: String,
    #[serde(default)]
    preset: Option<PixelStyle>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct ProjectUpdate {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    style: Option<ProjectStyle>,
}

#[derive(Clone, Debug, Default, Deserialize)]
struct AssetUpdate {
    #[serde(default)]
    name: Option<String>,
    #[serde(default)]
    tags: Option<Vec<String>>,
}

#[derive(Clone, Debug)]
pub struct ApplyResult {
    pub asset: Asset,
    pub revision: Revision,
    pub diff: PixelDiff,
    /// Notes that did not stop the batch, such as clipped pixels; a replay returns them again.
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
    #[serde(default)]
    revision_id: Option<String>,
    #[serde(default)]
    diff: Option<PixelDiff>,
    #[serde(default)]
    warnings: Vec<String>,
    #[serde(default)]
    revision: Option<Value>,
    #[serde(default)]
    asset: Option<Asset>,
}

/// Frames recorded by inspect_asset for a run.
pub struct Inspected {
    pub inspected_frame_ids: Vec<String>,
    pub missing_frame_ids: Vec<String>,
}

pub type ChangeListener = Box<dyn Fn(Value) + Send + Sync>;

pub struct Store {
    db: Connection,
    // Keep ownership through recovery and until SQLite closes. The OS releases it even on a crash.
    _owner: Option<std::fs::File>,
    listener: Option<ChangeListener>,
}

/// The file beside the database that names the port of the service working on it.
fn service_file(path: &str) -> String {
    format!("{path}.port")
}

/// Tells agents over stdio where the service that has this database open listens. Call it as the database's owner.
pub fn announce_service(path: &str, port: u16) -> std::io::Result<()> {
    std::fs::write(service_file(path), port.to_string())
}

/// The port of the service that has this database open, as far as one announced itself.
pub fn service_port(path: &str) -> Option<u16> {
    std::fs::read_to_string(service_file(path))
        .ok()?
        .parse()
        .ok()
}

impl Store {
    /// Opens the database for a service: runs its predecessor left active become interrupted.
    pub fn open(path: &str) -> StoreResult<Store> {
        let store = Store::open_between(path)?;
        for run in store.list_runs()? {
            if run.status == RunStatus::Active {
                store.put_run(&ArtistRun {
                    status: RunStatus::Interrupted,
                    updated_at: now(),
                    ..run
                })?;
            }
        }
        Ok(store)
    }

    /// Like `open`, but waits up to ten seconds for agents without a service, who take the database for one message at
    /// a time.
    pub fn open_when_free(path: &str) -> StoreResult<Store> {
        let started = Instant::now();
        loop {
            match Store::open(path) {
                Err(error)
                    if error.code == IN_USE && started.elapsed() < Duration::from_secs(10) =>
                {
                    std::thread::sleep(Duration::from_millis(10));
                }
                other => return other,
            }
        }
    }

    /// Opens the database for one message of an agent without a service. Active runs stay active, because their agents
    /// go on with the next message.
    pub fn open_between(path: &str) -> StoreResult<Store> {
        let (db, owner) = if path == ":memory:" {
            (sql(Connection::open_in_memory())?, None)
        } else {
            if let Some(parent) = Path::new(path).parent()
                && !parent.as_os_str().is_empty()
            {
                std::fs::create_dir_all(parent).map_err(internal)?;
            }
            let owner = std::fs::File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .open(format!("{path}.lock"))
                .map_err(internal)?;
            owner.try_lock().map_err(|error| match error {
                std::fs::TryLockError::WouldBlock => {
                    AppError::new(IN_USE, "Another Pixelator process is using this database.")
                }
                std::fs::TryLockError::Error(err) => internal(err),
            })?;
            // Whoever announced itself here has stopped, or the lock would be taken.
            let _ = std::fs::remove_file(service_file(path));
            (sql(Connection::open(path))?, Some(owner))
        };
        sql(db.execute_batch(
            "PRAGMA journal_mode=WAL; PRAGMA foreign_keys=ON; PRAGMA busy_timeout=3000;
      CREATE TABLE IF NOT EXISTS projects (id TEXT PRIMARY KEY, data TEXT NOT NULL);
      CREATE TABLE IF NOT EXISTS assets (id TEXT PRIMARY KEY, project_id TEXT NOT NULL REFERENCES projects(id), data TEXT NOT NULL);
      CREATE TABLE IF NOT EXISTS revisions (id TEXT PRIMARY KEY, asset_id TEXT NOT NULL REFERENCES assets(id), summary TEXT, data TEXT NOT NULL);
      CREATE INDEX IF NOT EXISTS asset_project ON assets(project_id);
      CREATE INDEX IF NOT EXISTS revision_asset ON revisions(asset_id);
      CREATE TABLE IF NOT EXISTS requests (id TEXT PRIMARY KEY, hash TEXT NOT NULL, data TEXT NOT NULL);
      CREATE TABLE IF NOT EXISTS runs (id TEXT PRIMARY KEY, data TEXT NOT NULL);",
        ))?;
        let store = Store {
            db,
            _owner: owner,
            listener: None,
        };
        store.transaction(|store| {
            let has_summary = {
                let mut statement = sql(store.db.prepare("PRAGMA table_info(revisions)"))?;
                let names = sql(statement.query_map([], |row| row.get::<_, String>("name")))?;
                let mut found = false;
                for name in names {
                    if sql(name)? == "summary" {
                        found = true;
                    }
                }
                found
            };
            let version: i64 = sql(store.db.query_row("PRAGMA user_version", [], |row| row.get(0)))?;
            if !has_summary {
                sql(store.db.execute_batch("ALTER TABLE revisions ADD COLUMN summary TEXT"))?;
            }
            if !has_summary || version < 2 {
                sql(store.db.execute_batch(
                    "UPDATE revisions SET summary=json_remove(data,'$.document','$.operations','$.validation','$.runId') WHERE summary IS NULL AND typeof(data)='text'",
                ))?;
            }
            // Migrated summaries follow large raster payloads; a covering index avoids reading their overflow pages.
            sql(store.db.execute_batch("CREATE INDEX IF NOT EXISTS revision_summary ON revisions(asset_id,summary)"))?;
            sql(store.db.execute_batch("PRAGMA user_version=2"))?;
            Ok(())
        })?;
        Ok(store)
    }

    /// The SQLite connection, public like the TypeScript store's `db`: for maintenance and tests.
    pub fn db(&self) -> &Connection {
        &self.db
    }

    /// Called with {type, projectId, assetId?} after every change, for the editor's event stream.
    pub fn on_change(&mut self, listener: ChangeListener) {
        self.listener = Some(listener);
    }

    /// Rewrites revisions stored as plain JSON in the packed form and returns the file space; run it while nothing
    /// else uses the database.
    pub fn compact(&self) -> StoreResult<(usize, i64, i64)> {
        let size = || {
            sql(self.db.query_row("SELECT page_count * page_size AS size FROM pragma_page_count(), pragma_page_size()", [], |row| row.get::<_, i64>(0)))
        };
        let before = size()?;
        let ids = {
            let mut statement = sql(self
                .db
                .prepare("SELECT id FROM revisions WHERE typeof(data)='text'"))?;
            let rows = sql(statement.query_map([], |row| row.get::<_, String>(0)))?;
            rows.collect::<rusqlite::Result<Vec<_>>>()
                .map_err(internal)?
        };
        for id in &ids {
            self.transaction(|store| {
                let data: String = sql(store.db.query_row(
                    "SELECT data FROM revisions WHERE id=?",
                    [id],
                    |row| row.get(0),
                ))?;
                let mut encoder = GzEncoder::new(Vec::new(), Compression::default());
                encoder.write_all(data.as_bytes()).map_err(internal)?;
                let packed = encoder.finish().map_err(internal)?;
                sql(store.db.execute(
                    "UPDATE revisions SET data=? WHERE id=?",
                    params![packed, id],
                ))?;
                Ok(())
            })?;
        }
        sql(self
            .db
            .execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);"))?;
        Ok((ids.len(), before, size()?))
    }

    fn transaction<T>(&self, work: impl FnOnce(&Store) -> StoreResult<T>) -> StoreResult<T> {
        sql(self.db.execute_batch("BEGIN IMMEDIATE"))?;
        match work(self) {
            Ok(result) => {
                sql(self.db.execute_batch("COMMIT"))?;
                Ok(result)
            }
            Err(error) => {
                let _ = self.db.execute_batch("ROLLBACK");
                Err(error)
            }
        }
    }

    fn read_raw(&self, table: &str, id: &str) -> StoreResult<rusqlite::types::Value> {
        let row = sql(self
            .db
            .prepare_cached(&format!("SELECT data FROM {table} WHERE id=?"))
            .and_then(|mut statement| {
                statement
                    .query_row([id], |row| row.get::<_, rusqlite::types::Value>(0))
                    .optional()
            }))?;
        row.ok_or_else(|| {
            AppError::with_status("NOT_FOUND", format!("{table} {id} was not found."), 404)
        })
    }

    fn read<T: serde::de::DeserializeOwned>(&self, table: &str, id: &str) -> StoreResult<T> {
        match self.read_raw(table, id)? {
            rusqlite::types::Value::Text(text) => serde_json::from_str(&text).map_err(internal),
            other => Err(internal(format!("unexpected {table} data {other:?}"))),
        }
    }

    fn put_asset(&self, asset: &Asset) -> StoreResult<()> {
        let text = serde_json::to_string(asset).map_err(internal)?;
        sql(self
            .db
            .prepare_cached("UPDATE assets SET data=? WHERE id=?")
            .and_then(|mut statement| statement.execute(params![text, asset.id])))?;
        Ok(())
    }

    fn put_run(&self, run: &ArtistRun) -> StoreResult<()> {
        let text = serde_json::to_string(run).map_err(internal)?;
        sql(self
            .db
            .prepare_cached("INSERT OR REPLACE INTO runs(id,data) VALUES(?,?)")
            .and_then(|mut statement| statement.execute(params![run.id, text])))?;
        Ok(())
    }

    fn insert_revision(&self, revision: &Revision) -> StoreResult<()> {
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
        let packed = pack_revision(revision)?;
        sql(self
            .db
            .prepare_cached("INSERT INTO revisions(id,asset_id,summary,data) VALUES(?,?,?,?)")
            .and_then(|mut statement| {
                statement.execute(params![revision.id, revision.asset_id, summary, packed])
            }))?;
        Ok(())
    }

    fn changed(&self, kind: &str, project_id: &str, asset_id: Option<&str>) {
        if let Some(listener) = &self.listener {
            let mut event = json!({ "type": kind, "projectId": project_id });
            if let Some(asset_id) = asset_id {
                event["assetId"] = json!(asset_id);
            }
            listener(event);
        }
    }

    fn query_texts(&self, query: &str, param: Option<&str>) -> StoreResult<Vec<String>> {
        let mut statement = sql(self.db.prepare_cached(query))?;
        let rows = match param {
            Some(param) => sql(statement.query_map([param], |row| row.get::<_, String>(0)))?
                .collect::<rusqlite::Result<Vec<_>>>(),
            None => sql(statement.query_map([], |row| row.get::<_, String>(0)))?
                .collect::<rusqlite::Result<Vec<_>>>(),
        };
        rows.map_err(internal)
    }

    pub fn list_projects(&self) -> StoreResult<Vec<Project>> {
        self.query_texts("SELECT data FROM projects ORDER BY rowid", None)?
            .iter()
            .map(|text| serde_json::from_str(text).map_err(internal))
            .collect()
    }

    pub fn get_project(&self, id: &str) -> StoreResult<Project> {
        self.read("projects", id)
    }

    /// Every project with its asset count, latest change and up to four most recently changed assets, in one query.
    pub fn project_overview(&self) -> StoreResult<Vec<ProjectOverview>> {
        let previews = 4;
        let rows = {
            let mut statement = sql(self.db.prepare_cached(
                "SELECT project_id AS projectId, json_extract(data,'$.id') AS id, json_extract(data,'$.name') AS name, json_extract(data,'$.headRevisionId') AS headRevisionId, json_extract(data,'$.updatedAt') AS updatedAt FROM assets ORDER BY updatedAt DESC, rowid DESC",
            ))?;
            let mapped = sql(statement.query_map([], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, String>(4)?,
                ))
            }))?;
            mapped
                .collect::<rusqlite::Result<Vec<_>>>()
                .map_err(internal)?
        };
        Ok(self
            .list_projects()?
            .into_iter()
            .map(|project| {
                let assets = rows
                    .iter()
                    .filter(|row| row.0 == project.id)
                    .collect::<Vec<_>>();
                ProjectOverview {
                    asset_count: assets.len(),
                    updated_at: assets
                        .first()
                        .map(|row| row.4.clone())
                        .unwrap_or_else(|| project.created_at.clone()),
                    previews: assets
                        .iter()
                        .take(previews)
                        .map(|row| AssetPreview {
                            id: row.1.clone(),
                            name: row.2.clone(),
                            head_revision_id: row.3.clone(),
                        })
                        .collect(),
                    project,
                }
            })
            .collect())
    }

    pub fn create_project(&self, input: Value) -> StoreResult<Project> {
        let (parsed, _): (ProjectInput, _) = parse_as(&contracts::project_input(), input)?;
        let project = Project {
            id: new_id("project"),
            name: parsed.name,
            style: style_preset(parsed.preset.unwrap_or(PixelStyle::SixteenBit)),
            created_at: now(),
        };
        let text = serde_json::to_string(&project).map_err(internal)?;
        sql(self.db.execute(
            "INSERT INTO projects(id,data) VALUES(?,?)",
            params![project.id, text],
        ))?;
        self.changed("project", &project.id, None);
        Ok(project)
    }

    pub fn update_project(&self, id: &str, input: Value) -> StoreResult<Project> {
        let (changes, _): (ProjectUpdate, _) = parse_as(&contracts::project_update(), input)?;
        let result = self.transaction(|store| {
            let mut project = store.get_project(id)?;
            if let Some(name) = changes.name {
                project.name = name;
            }
            if let Some(style) = changes.style {
                project.style = style;
            }
            check_style(&project.style)?;
            let text = serde_json::to_string(&project).map_err(internal)?;
            sql(store
                .db
                .execute("UPDATE projects SET data=? WHERE id=?", params![text, id]))?;
            Ok(project)
        })?;
        self.changed("project", id, None);
        Ok(result)
    }

    pub fn delete_project(&self, id: &str) -> StoreResult<Value> {
        self.transaction(|store| {
            store.get_project(id)?;
            sql(store.db.execute(
                "UPDATE assets SET data=json_remove(data,'$.sourceAssetId') WHERE json_extract(data,'$.sourceAssetId') IN (SELECT id FROM assets WHERE project_id=?)",
                [id],
            ))?;
            sql(store.db.execute("DELETE FROM requests WHERE substr(id,1,instr(id,':')-1) IN (SELECT id FROM assets WHERE project_id=?)", [id]))?;
            sql(store.db.execute("DELETE FROM runs WHERE json_extract(data,'$.projectId')=?", [id]))?;
            sql(store.db.execute("DELETE FROM revisions WHERE asset_id IN (SELECT id FROM assets WHERE project_id=?)", [id]))?;
            sql(store.db.execute("DELETE FROM assets WHERE project_id=?", [id]))?;
            sql(store.db.execute("DELETE FROM projects WHERE id=?", [id]))?;
            Ok(())
        })?;
        self.changed("project-deleted", id, None);
        Ok(json!({ "id": id }))
    }

    pub fn list_assets(
        &self,
        project_id: &str,
        q: Option<&str>,
        kind: Option<&str>,
    ) -> StoreResult<Vec<Asset>> {
        self.get_project(project_id)?;
        let query = q.unwrap_or("").to_lowercase();
        let words = query.split_whitespace().collect::<Vec<_>>();
        let kind = kind.unwrap_or("");
        let mut assets = Vec::new();
        for text in self.query_texts(
            "SELECT data FROM assets WHERE project_id=? ORDER BY rowid DESC",
            Some(project_id),
        )? {
            let asset: Asset = serde_json::from_str(&text).map_err(internal)?;
            let haystack = format!(
                "{} {} {}",
                asset.name,
                asset.tags.join(" "),
                asset.style.preset.as_str()
            )
            .to_lowercase();
            if (kind.is_empty() || asset.kind.as_str() == kind)
                && words.iter().all(|word| haystack.contains(word))
            {
                assets.push(asset);
            }
        }
        Ok(assets)
    }

    pub(crate) fn asset_metadata(&self, id: &str) -> StoreResult<Asset> {
        self.read("assets", id)
    }

    pub fn get_asset(&self, id: &str) -> StoreResult<AssetDetail> {
        let asset = self.asset_metadata(id)?;
        let revision = self.get_revision(id, Some(&asset.head_revision_id))?;
        Ok(AssetDetail { asset, revision })
    }

    pub fn delete_asset(&self, id: &str, expected_name: Option<&str>) -> StoreResult<Value> {
        let asset = self.transaction(|store| {
            let asset = store.asset_metadata(id)?;
            if expected_name.is_some_and(|name| name != asset.name) {
                return Err(AppError::with_status("ASSET_RENAMED", "The asset has been renamed. Check its name before deleting it.", 409));
            }
            sql(store.db.execute("UPDATE assets SET data=json_remove(data,'$.sourceAssetId') WHERE json_extract(data,'$.sourceAssetId')=?", [id]))?;
            sql(store.db.execute("DELETE FROM requests WHERE substr(id,1,instr(id,':')-1)=?", [id]))?;
            sql(store.db.execute("DELETE FROM runs WHERE json_extract(data,'$.assetId')=?", [id]))?;
            sql(store.db.execute("DELETE FROM revisions WHERE asset_id=?", [id]))?;
            sql(store.db.execute("DELETE FROM assets WHERE id=?", [id]))?;
            Ok(asset)
        })?;
        self.changed("asset-deleted", &asset.project_id, Some(id));
        Ok(json!({ "id": id, "projectId": asset.project_id }))
    }

    /// Renames or retags an asset; metadata only, so no revision is added.
    pub fn update_asset(&self, id: &str, input: Value) -> StoreResult<Asset> {
        let (changes, _): (AssetUpdate, _) = parse_as(&contracts::asset_update(), input)?;
        if changes.name.is_none() && changes.tags.is_none() {
            return Err(AppError::new(
                "NOTHING_TO_UPDATE",
                "Give a new name or tags.",
            ));
        }
        let (asset, changed) = self.transaction(|store| {
            let mut asset: Asset = store.read("assets", id)?;
            if changes.name.as_ref().is_none_or(|name| name == &asset.name)
                && changes.tags.as_ref().is_none_or(|tags| tags == &asset.tags)
            {
                return Ok((asset, false));
            }
            if let Some(name) = changes.name {
                asset.name = name;
            }
            if let Some(tags) = changes.tags {
                asset.tags = tags;
            }
            asset.updated_at = now();
            store.put_asset(&asset)?;
            Ok((asset, true))
        })?;
        if changed {
            self.changed("asset", &asset.project_id, Some(id));
        }
        Ok(asset)
    }

    pub fn get_revision(&self, asset_id: &str, revision_id: Option<&str>) -> StoreResult<Revision> {
        let id = match revision_id {
            Some(id) => id.to_string(),
            None => self.read::<Asset>("assets", asset_id)?.head_revision_id,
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
        self.get_asset(asset_id)?;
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
        self.read::<Asset>("assets", asset_id)?;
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

    fn insert_asset(
        &self,
        input: &CreateAssetInput,
        document: Option<PixelDocument>,
        actor: Actor,
    ) -> StoreResult<AssetDetail> {
        let project = self.get_project(&input.project_id)?;
        if let Some(source) = &input.source_asset_id {
            self.get_asset(source)?;
        }
        let project_palette = upper(&project.style.palette);
        if let Some(palette) = &input.palette
            && project.style.palette_locked
            && palette
                .iter()
                .enumerate()
                .any(|(index, color)| index > 0 && !project_palette.contains(&color.to_uppercase()))
        {
            return Err(AppError::new(
                "PALETTE_LOCKED",
                "Colors must be part of the locked project palette.",
            ));
        }
        let width = input.width.unwrap_or(project.style.width);
        let height = input.height.unwrap_or(project.style.height);
        if input.tile_width.is_some() != input.tile_height.is_some() {
            return Err(AppError::new(
                "INVALID_TILESET",
                "tileWidth and tileHeight go together.",
            ));
        }
        let character = input.kind == AssetType::Character;
        // Role names and ramps belong to a palette; an asset with its own palette starts without the project's.
        let document = match document {
            Some(document) => document,
            None => create_document(&CreateDocumentInput {
                width,
                height,
                palette: Some(
                    input
                        .palette
                        .clone()
                        .unwrap_or_else(|| project.style.palette.clone()),
                ),
                max_colors: Some(input.max_colors.unwrap_or(project.style.max_colors)),
                palette_locked: Some(project.style.palette_locked),
                palette_names: input.palette_names.clone().or_else(|| {
                    if input.palette.is_some() {
                        None
                    } else {
                        project.style.palette_names.clone()
                    }
                }),
                ramps: input.ramps.clone().or_else(|| {
                    if input.palette.is_some() {
                        None
                    } else {
                        project.style.ramps.clone()
                    }
                }),
                layers: Some(input.layers.clone().unwrap_or_else(|| {
                    vec![LayerInput {
                        id: "body".into(),
                        name: if character { "Body" } else { "Base" }.into(),
                    }]
                })),
                frames: input.frames.clone(),
                tags: input.animation_tags.clone(),
                pivot: Some(Pivot {
                    x: width as f64 / 2.0,
                    y: if character {
                        height as f64
                    } else {
                        height as f64 / 2.0
                    },
                }),
                tile_size: input.tile_width.zip(input.tile_height),
            })?,
        };
        let validation = validate_document(&document);
        if !validation.valid {
            let message = validation
                .issues
                .iter()
                .filter(|issue| issue.severity == Severity::Error)
                .map(|issue| issue.message.as_str())
                .collect::<Vec<_>>()
                .join(" ");
            return Err(AppError::new("INVALID_DOCUMENT", message));
        }
        let timestamp = now();
        // Side and front views describe characters; other assets of such a project face the viewer. Top-down,
        // three-quarter and isometric apply to everything.
        let perspective = if character
            || !matches!(
                project.style.perspective,
                Perspective::Front | Perspective::Side
            ) {
            project.style.perspective
        } else {
            Perspective::Front
        };
        let style = ProjectStyle {
            width: document.width,
            height: document.height,
            palette: document.palette.clone(),
            max_colors: document.max_colors,
            perspective,
            palette_names: document.palette_names.clone(),
            ramps: document.ramps.clone(),
            ..project.style.clone()
        };
        let asset = Asset {
            id: new_id("asset"),
            project_id: input.project_id.clone(),
            name: input.name.clone(),
            kind: input.kind,
            tags: input.tags.clone().unwrap_or_default(),
            head_revision_id: new_id("rev"),
            source_asset_id: input.source_asset_id.clone(),
            style,
            created_at: timestamp.clone(),
            updated_at: timestamp.clone(),
        };
        let revision = Revision {
            id: asset.head_revision_id.clone(),
            asset_id: asset.id.clone(),
            parent_id: None,
            document,
            label: if actor == Actor::Import {
                "PNG imported"
            } else {
                "Asset created"
            }
            .into(),
            actor,
            run_id: input.run_id.clone(),
            operations: Vec::new(),
            validation,
            created_at: timestamp.clone(),
        };
        let text = serde_json::to_string(&asset).map_err(internal)?;
        sql(self.db.execute(
            "INSERT INTO assets(id,project_id,data) VALUES(?,?,?)",
            params![asset.id, asset.project_id, text],
        ))?;
        self.insert_revision(&revision)?;
        if let Some(run_id) = &input.run_id {
            let run = self.require_active_run(run_id)?;
            if run.project_id != project.id
                || run.asset_id.as_ref().is_some_and(|id| *id != asset.id)
            {
                return Err(AppError::new(
                    "RUN_ASSET",
                    "The run belongs to another project or asset.",
                ));
            }
            self.put_run(&ArtistRun {
                asset_id: Some(asset.id.clone()),
                updated_at: timestamp,
                ..run
            })?;
        }
        Ok(AssetDetail { asset, revision })
    }

    pub fn create_asset(&self, input: Value) -> StoreResult<AssetDetail> {
        let (parsed, _): (CreateAssetInput, _) = parse_as(&contracts::create_asset_input(), input)?;
        if parsed.source_asset_id.is_some() {
            return Err(AppError::new(
                "USE_VARIANT",
                "Use create_variant for copies.",
            ));
        }
        let actor = if parsed.run_id.is_some() {
            Actor::Agent
        } else {
            Actor::Human
        };
        let result = self.transaction(|store| store.insert_asset(&parsed, None, actor))?;
        self.changed("asset", &result.asset.project_id, Some(&result.asset.id));
        Ok(result)
    }

    pub fn import_document(
        &self,
        input: Value,
        document: PixelDocument,
    ) -> StoreResult<AssetDetail> {
        let (parsed, _): (CreateAssetInput, _) = parse_as(&contracts::create_asset_input(), input)?;
        let document_value = serde_json::to_value(&document).map_err(internal)?;
        contracts::document()
            .parse(document_value)
            .map_err(|issues| crate::store::invalid_input(&issues))?;
        let mut document = document;
        let project = self.get_project(&parsed.project_id)?;
        if project.style.palette_locked && validate_document(&document).valid && is_blank(&document)
        {
            document.palette = project.style.palette.clone();
            document.max_colors = project.style.max_colors;
            document.palette_locked = true;
        }
        let project_palette = upper(&project.style.palette);
        if document.max_colors > project.style.max_colors
            || document.palette.iter().skip(1).any(|color| {
                project.style.palette_locked && !project_palette.contains(&color.to_uppercase())
            })
        {
            return Err(AppError::new(
                "PALETTE_LIMIT",
                "The image does not match the project color rules.",
            ));
        }
        let result =
            self.transaction(|store| store.insert_asset(&parsed, Some(document), Actor::Import))?;
        self.changed("asset", &result.asset.project_id, Some(&result.asset.id));
        Ok(result)
    }

    pub fn create_variant(&self, asset_id: &str, name: &str) -> StoreResult<AssetDetail> {
        let base = self.get_asset(asset_id)?;
        let (input, _): (CreateAssetInput, _) = parse_as(
            &contracts::create_asset_input(),
            json!({ "projectId": base.asset.project_id, "name": name, "type": base.asset.kind, "tags": base.asset.tags, "sourceAssetId": asset_id }),
        )?;
        let result = self.transaction(|store| {
            let mut detail =
                store.insert_asset(&input, Some(base.revision.document.clone()), Actor::Human)?;
            detail.asset.style = base.asset.style.clone();
            store.put_asset(&detail.asset)?;
            Ok(detail)
        })?;
        self.changed("asset", &result.asset.project_id, Some(&result.asset.id));
        Ok(result)
    }

    fn replay(
        &self,
        asset_id: &str,
        request_id: &str,
        payload: &Value,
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
        if stored_hash != hash(payload) {
            return Err(AppError::with_status(
                "IDEMPOTENCY_CONFLICT",
                "This requestId was already used with different content.",
                409,
            ));
        }
        let stored: StoredRequest = serde_json::from_str(&data).map_err(internal)?;
        let revision = match stored.revision {
            Some(value) => {
                serde_json::from_value(upgrade_revision_value(value)).map_err(internal)?
            }
            None => self.get_revision(asset_id, stored.revision_id.as_deref())?,
        };
        let asset = match stored.asset {
            Some(snapshot) => snapshot,
            None => {
                // Older compact records only stored a revision ID. Restore all metadata it carries.
                let mut asset: Asset = self.read("assets", asset_id)?;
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
        payload: &Value,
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
            params![
                format!("{asset_id}:{request_id}"),
                hash(payload),
                record.to_string()
            ],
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

    pub fn apply(&self, asset_id: &str, input: Value) -> StoreResult<ApplyResult> {
        let (request, value): (ApplyRequest, Value) = parse_as(&contracts::apply_request(), input)?;
        let mut payload = Map::new();
        payload.insert("method".into(), json!("apply"));
        if let Value::Object(fields) = &value {
            payload.extend(fields.clone());
        }
        let payload = Value::Object(payload);
        let operations_value = value
            .get("operations")
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let result = self.transaction(|store| {
            if let Some(replayed) = store.replay(asset_id, &request.request_id, &payload)? {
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
            let mut run = None;
            if let Some(run_id) = &request.run_id {
                let current = store.require_active_run(run_id)?;
                if current.project_id != asset.project_id
                    || current.asset_id.as_ref().is_some_and(|id| id != asset_id)
                {
                    return Err(AppError::new("RUN_ASSET", "Run and asset do not match."));
                }
                let (reviews, batches, _) =
                    run_limits(current.quality.unwrap_or(RunQuality::Standard));
                if current.batch_count >= batches || current.reviews.len() as i64 >= reviews {
                    return Err(AppError::new(
                        "RUN_LIMIT",
                        "The correction budget is used up. Review the current state and finish.",
                    ));
                }
                run = Some(current);
            }
            let resolve = |id: &str| store.get_asset(id).map(|detail| detail.revision.document);
            let applied = apply_operations(
                &base.document,
                &request.operations,
                &request.edit_scope,
                Some(&resolve),
            )?;
            let revision = Revision {
                id: new_id("rev"),
                asset_id: asset_id.to_string(),
                parent_id: Some(base.id.clone()),
                document: applied.document,
                label: request
                    .label
                    .clone()
                    .unwrap_or_else(|| "Pixels edited".into()),
                actor: request.actor.unwrap_or(Actor::Human),
                run_id: request.run_id.clone(),
                operations: operations_value.clone(),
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
                &payload,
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

    pub fn restore(&self, asset_id: &str, input: Value) -> StoreResult<AssetDetail> {
        let (request, value): (RestoreInput, Value) = parse_as(&contracts::restore_input(), input)?;
        let mut payload = Map::new();
        payload.insert("method".into(), json!("restore"));
        if let Value::Object(fields) = &value {
            payload.extend(fields.clone());
        }
        let payload = Value::Object(payload);
        let result = self.transaction(|store| {
            if let Some(replayed) = store.replay(asset_id, &request.request_id, &payload)? {
                return Ok(AssetDetail {
                    asset: replayed.asset,
                    revision: replayed.revision,
                });
            }
            let AssetDetail {
                mut asset,
                revision: current,
            } = store.get_asset(asset_id)?;
            if current.id != request.expected_revision {
                return Err(AppError::with_status(
                    "REVISION_CONFLICT",
                    "The current revision has changed.",
                    409,
                ));
            }
            let source = store.get_revision(asset_id, Some(&request.revision_id))?;
            let revision = Revision {
                id: new_id("rev"),
                parent_id: Some(current.id.clone()),
                actor: request.actor.unwrap_or(Actor::Human),
                run_id: None,
                label: request.label.clone().unwrap_or_else(|| {
                    format!(
                        "{RESTORE_PREFIX}{}",
                        text_prefix(&source.label, contracts::LABEL_LIMIT - RESTORE_PREFIX.len())
                    )
                }),
                operations: Vec::new(),
                created_at: now(),
                ..source
            };
            store.append_revision(&mut asset, &revision)?;
            store.save_request(&asset, &request.request_id, &payload, &revision, None, &[])?;
            Ok(AssetDetail { asset, revision })
        })?;
        self.changed("asset", &result.asset.project_id, Some(asset_id));
        Ok(result)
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

    pub fn start_run(&self, input: Value) -> StoreResult<ArtistRun> {
        let (parsed, _): (RunInput, _) = parse_as(&contracts::run_input(), input)?;
        self.get_project(&parsed.project_id)?;
        if let Some(asset_id) = &parsed.asset_id
            && self.get_asset(asset_id)?.asset.project_id != parsed.project_id
        {
            return Err(AppError::new(
                "RUN_ASSET",
                "Asset and project do not match.",
            ));
        }
        let timestamp = now();
        let run = ArtistRun {
            project_id: parsed.project_id,
            asset_id: parsed.asset_id,
            prompt: parsed.prompt,
            quality: parsed.quality,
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

    fn require_active_run(&self, id: &str) -> StoreResult<ArtistRun> {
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
            let revision = store.get_asset(asset_id)?.revision;
            if revision.id != revision_id {
                return Err(AppError::with_status(
                    "REVISION_CONFLICT",
                    "Only the current revision can be inspected for completion.",
                    409,
                ));
            }
            let all = revision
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

    pub fn record_review(&self, run_id: &str, input: Value) -> StoreResult<ArtistRun> {
        let (parsed, _): (ReviewInput, _) = parse_as(&contracts::review_input(), input)?;
        let result = self.transaction(|store| {
            let run = store.require_active_run(run_id)?;
            let current = match &run.asset_id {
                Some(asset_id)
                    if run.inspected_revision_id.as_deref()
                        == Some(parsed.revision_id.as_str()) =>
                {
                    store.get_asset(asset_id)?.revision.id == parsed.revision_id
                }
                _ => false,
            };
            if !current {
                return Err(AppError::new(
                    "INSPECTION_REQUIRED",
                    "First look at exactly the current revision with inspect_asset.",
                ));
            }
            let quality = run.quality.unwrap_or(RunQuality::Standard);
            let (reviews, _, _) = run_limits(quality);
            if run.reviews.len() as i64 >= reviews {
                return Err(AppError::new(
                    "RUN_LIMIT",
                    format!(
                        "At most one first review and {} correction rounds for a {} run.",
                        reviews - 1,
                        quality.as_str()
                    ),
                ));
            }
            let mut updated = run.clone();
            updated.reviews.push(Review {
                revision_id: parsed.revision_id.clone(),
                observations: parsed.observations.clone(),
                issues: parsed.issues.clone(),
                reviewer: parsed.reviewer,
                created_at: now(),
            });
            updated.updated_at = now();
            store.put_run(&updated)?;
            Ok(updated)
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

    pub fn export_project(&self, id: &str) -> StoreResult<ProjectBundle> {
        let assets = self.list_assets(id, None, None)?;
        let mut revisions = Vec::new();
        for asset in &assets {
            revisions.extend(self.list_revisions(&asset.id)?);
        }
        let runs = self
            .list_runs()?
            .into_iter()
            .filter(|run| run.project_id == id)
            .collect::<Vec<_>>();
        Ok(ProjectBundle::new(
            self.get_project(id)?,
            assets,
            revisions,
            runs,
        ))
    }

    pub fn export_asset(&self, asset_id: &str) -> StoreResult<ProjectBundle> {
        let asset = self.get_asset(asset_id)?.asset;
        let runs = self
            .list_runs()?
            .into_iter()
            .filter(|run| run.asset_id.as_deref() == Some(asset_id))
            .collect::<Vec<_>>();
        let project = self.get_project(&asset.project_id)?;
        let revisions = self.list_revisions(asset_id)?;
        Ok(ProjectBundle::new(project, vec![asset], revisions, runs))
    }

    pub fn import_project(&self, mut input: Value) -> StoreResult<Project> {
        // Old restores kept prepending the prefix even when the original label filled the limit.
        if let Some(Value::Array(rows)) = input.get_mut("revisions") {
            for row in rows {
                if let Some(Value::String(label)) = row.get_mut("label")
                    && label.starts_with(RESTORE_PREFIX)
                    && label
                        .trim_start_matches(RESTORE_PREFIX)
                        .encode_utf16()
                        .count()
                        <= contracts::LABEL_LIMIT
                {
                    label.truncate(text_prefix(label, contracts::LABEL_LIMIT).len());
                }
            }
        }
        let parsed = contracts::project_bundle()
            .parse(input)
            .map_err(|issues| invalid_input(&issues))?;
        let bundle: ImportBundle = {
            let mut parsed = parsed;
            if let Some(Value::Array(revisions)) = parsed.get_mut("revisions") {
                for revision in revisions.iter_mut() {
                    *revision = upgrade_revision_value(revision.take());
                }
            }
            serde_json::from_value(parsed)
                .map_err(|error| AppError::new("INVALID_INPUT", format!(": {error}")))?
        };
        let runs = bundle.runs.clone().unwrap_or_default();
        let asset_ids: HashSet<&str> = bundle
            .assets
            .iter()
            .map(|asset| asset.id.as_str())
            .collect();
        let revision_ids: HashSet<&str> = bundle
            .revisions
            .iter()
            .map(|revision| revision.id.as_str())
            .collect();
        let run_ids: HashSet<&str> = runs.iter().map(|run| run.id.as_str()).collect();
        if asset_ids.len() != bundle.assets.len()
            || revision_ids.len() != bundle.revisions.len()
            || run_ids.len() != runs.len()
        {
            return Err(AppError::new(
                "INVALID_IMPORT",
                "Duplicate asset, revision or run IDs.",
            ));
        }
        let revision_map: HashMap<&str, &ImportRevision> = bundle
            .revisions
            .iter()
            .map(|revision| (revision.id.as_str(), revision))
            .collect();
        check_style(&bundle.project.style)?;
        for asset in &bundle.assets {
            if asset.project_id != bundle.project.id
                || !bundle.revisions.iter().any(|revision| {
                    revision.id == asset.head_revision_id && revision.asset_id == asset.id
                })
            {
                return Err(AppError::new(
                    "INVALID_IMPORT",
                    "An asset has no valid head revision.",
                ));
            }
            check_style(&asset.style)?;
        }
        let mut validations = Vec::with_capacity(bundle.revisions.len());
        for revision in &bundle.revisions {
            let parent_ok = match &revision.parent_id {
                Some(parent) => bundle
                    .revisions
                    .iter()
                    .any(|other| &other.id == parent && other.asset_id == revision.asset_id),
                None => true,
            };
            if !asset_ids.contains(revision.asset_id.as_str()) || !parent_ok {
                return Err(AppError::new(
                    "INVALID_IMPORT",
                    "Invalid revision assignment.",
                ));
            }
            let report = validate_document(&revision.document);
            if !report.valid {
                return Err(AppError::new(
                    "INVALID_IMPORT",
                    "The project file contains invalid raster data.",
                ));
            }
            validations.push(report);
            if let Some(run_id) = &revision.run_id
                && !runs.iter().any(|run| {
                    &run.id == run_id && run.asset_id.as_deref() == Some(revision.asset_id.as_str())
                })
            {
                return Err(AppError::new(
                    "INVALID_IMPORT",
                    "A revision references an invalid run.",
                ));
            }
        }
        let mut checked: HashSet<&str> = HashSet::new();
        for revision in &bundle.revisions {
            let mut path: Vec<&str> = Vec::new();
            let mut seen: HashSet<&str> = HashSet::new();
            let mut cursor = Some(revision.id.as_str());
            while let Some(id) = cursor {
                if checked.contains(id) {
                    break;
                }
                if !seen.insert(id) {
                    return Err(AppError::new(
                        "INVALID_IMPORT",
                        "The revision history contains a cycle.",
                    ));
                }
                path.push(id);
                cursor = revision_map
                    .get(id)
                    .and_then(|revision| revision.parent_id.as_deref());
            }
            checked.extend(path);
        }
        for run in &runs {
            if run.project_id != bundle.project.id
                || run
                    .asset_id
                    .as_ref()
                    .is_some_and(|id| !asset_ids.contains(id.as_str()))
            {
                return Err(AppError::new(
                    "INVALID_IMPORT",
                    "A run references an invalid project or asset.",
                ));
            }
            let mut reviewed = run
                .reviews
                .iter()
                .map(|review| review.revision_id.as_str())
                .collect::<Vec<_>>();
            if let Some(id) = &run.inspected_revision_id {
                reviewed.push(id);
            }
            if reviewed.iter().any(|id| {
                run.asset_id.is_none()
                    || revision_map
                        .get(id)
                        .map(|revision| revision.asset_id.as_str())
                        != run.asset_id.as_deref()
            }) {
                return Err(AppError::new(
                    "INVALID_IMPORT",
                    "A run reviews an invalid revision.",
                ));
            }
        }
        let project = self.transaction(|store| {
            let short_name = text_prefix(&bundle.project.name, 151);
            let project = Project {
                id: new_id("project"),
                name: format!("{short_name} (Import)"),
                style: bundle.project.style.clone(),
                created_at: now(),
            };
            let assets: HashMap<&str, String> = bundle
                .assets
                .iter()
                .map(|asset| (asset.id.as_str(), new_id("asset")))
                .collect();
            let revisions: HashMap<&str, String> = bundle
                .revisions
                .iter()
                .map(|revision| (revision.id.as_str(), new_id("rev")))
                .collect();
            let run_map: HashMap<&str, String> = runs
                .iter()
                .map(|run| (run.id.as_str(), new_id("run")))
                .collect();
            let text = serde_json::to_string(&project).map_err(internal)?;
            sql(store.db.execute(
                "INSERT INTO projects(id,data) VALUES(?,?)",
                params![project.id, text],
            ))?;
            for source in bundle.assets.iter().rev() {
                let asset = Asset {
                    id: assets[source.id.as_str()].clone(),
                    project_id: project.id.clone(),
                    name: source.name.clone(),
                    kind: source.kind,
                    tags: source.tags.clone(),
                    head_revision_id: revisions[source.head_revision_id.as_str()].clone(),
                    source_asset_id: source
                        .source_asset_id
                        .as_ref()
                        .and_then(|id| assets.get(id.as_str()).cloned()),
                    style: source.style.clone(),
                    created_at: source.created_at.clone(),
                    updated_at: source.updated_at.clone(),
                };
                let text = serde_json::to_string(&asset).map_err(internal)?;
                sql(store.db.execute(
                    "INSERT INTO assets(id,project_id,data) VALUES(?,?,?)",
                    params![asset.id, project.id, text],
                ))?;
            }
            for (source, validation) in bundle.revisions.iter().zip(validations.iter()).rev() {
                let revision = Revision {
                    id: revisions[source.id.as_str()].clone(),
                    asset_id: assets[source.asset_id.as_str()].clone(),
                    parent_id: source
                        .parent_id
                        .as_ref()
                        .map(|id| revisions[id.as_str()].clone()),
                    document: source.document.clone(),
                    label: source.label.clone(),
                    actor: source.actor,
                    run_id: source
                        .run_id
                        .as_ref()
                        .and_then(|id| run_map.get(id.as_str()).cloned()),
                    operations: source.operations.clone(),
                    validation: validation.clone(),
                    created_at: source.created_at.clone(),
                };
                store.insert_revision(&revision)?;
            }
            for source in runs.iter().rev() {
                let run = ArtistRun {
                    id: run_map[source.id.as_str()].clone(),
                    project_id: project.id.clone(),
                    asset_id: source
                        .asset_id
                        .as_ref()
                        .and_then(|id| assets.get(id.as_str()).cloned()),
                    status: if source.status == RunStatus::Active {
                        RunStatus::Interrupted
                    } else {
                        source.status
                    },
                    inspected_revision_id: source
                        .inspected_revision_id
                        .as_ref()
                        .and_then(|id| revisions.get(id.as_str()).cloned()),
                    reviews: source
                        .reviews
                        .iter()
                        .map(|review| Review {
                            revision_id: revisions[review.revision_id.as_str()].clone(),
                            ..review.clone()
                        })
                        .collect(),
                    ..source.clone()
                };
                store.put_run(&run)?;
            }
            Ok(project)
        })?;
        self.changed("project", &project.id, None);
        Ok(project)
    }
}

/// A project file: the project with assets, their whole revision history and runs.
#[derive(Clone, Debug, serde::Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectBundle {
    pub kind: &'static str,
    pub schema_version: i64,
    pub project: Project,
    pub assets: Vec<Asset>,
    pub revisions: Vec<Revision>,
    pub runs: Vec<ArtistRun>,
}

impl ProjectBundle {
    fn new(
        project: Project,
        assets: Vec<Asset>,
        revisions: Vec<Revision>,
        runs: Vec<ArtistRun>,
    ) -> Self {
        ProjectBundle {
            kind: "pixelator-project",
            schema_version: 2,
            project,
            assets,
            revisions,
            runs,
        }
    }
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportProject {
    id: String,
    name: String,
    style: ProjectStyle,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportRevision {
    id: String,
    asset_id: String,
    parent_id: Option<String>,
    document: PixelDocument,
    label: String,
    actor: Actor,
    #[serde(default)]
    run_id: Option<String>,
    operations: Vec<Value>,
    created_at: String,
}

#[derive(Clone, Debug, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ImportBundle {
    project: ImportProject,
    assets: Vec<Asset>,
    revisions: Vec<ImportRevision>,
    #[serde(default)]
    runs: Option<Vec<ArtistRun>>,
}

/// Engine constants the MCP tools publish.
pub use engine::{MAX_FRAMES, MAX_TAGS};
