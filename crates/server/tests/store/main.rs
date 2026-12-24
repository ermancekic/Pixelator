//! The store itself, on a database in memory or in a temporary folder.
#[path = "../common/mod.rs"]
mod common;

mod assets;
mod deletion;
mod png_import;
mod project_files;
mod replay;
mod runs;
mod storage;

use std::sync::{Arc, Mutex};

use common::*;
use pixelator::contracts::{ProjectUpdate, RunInput, parse};
use pixelator::run_limits::{run_budget, run_limits_json};
use pixelator::store::{ApplyResult, ProjectImport, Store};
use pixelator_engine::AppError;
use pixelator_engine::types::*;
use rusqlite::{Connection, params};
use serde_json::{Value, json};

fn open(path: &str) -> Store {
    Store::open(path).expect("store")
}

trait ImportJson {
    fn import_json(&self, bundle: Value) -> Result<Project, AppError>;
}

impl ImportJson for Store {
    /// A project file as the import route reads it.
    fn import_json(&self, bundle: Value) -> Result<Project, AppError> {
        self.import_project(ProjectImport::parse(&bundle.to_string())?)
    }
}

fn request(revision_id: &str, request_id: &str, extra: Value) -> Value {
    merged(
        json!({
            "expectedRevision": revision_id, "requestId": request_id, "actor": "agent", "label": request_id,
            "editScope": { "layerIds": ["body"] },
            "operations": [{ "op": "pixels", "layerId": "body", "points": [[1, 1, 1], [2, 1, 1]] }],
        }),
        extra,
    )
}

fn setup_in(store: Store) -> (Store, Project, AssetDetail) {
    let project = store
        .create_project(read(json!({ "name": "Dark Fantasy" })))
        .unwrap();
    let detail = store.create_asset(read(json!({ "projectId": project.id, "name": "Skeleton", "type": "character", "width": 8, "height": 8 }))).unwrap();
    (store, project, detail)
}

fn setup() -> (Store, Project, AssetDetail) {
    setup_in(open(":memory:"))
}

#[track_caller]
fn app_error<T>(result: Result<T, AppError>, code: &str, status: u16) -> AppError {
    let Err(error) = result else {
        panic!("expected the AppError {code}, the call succeeded")
    };
    assert_eq!(
        (error.code.as_str(), error.status),
        (code, status),
        "{error}"
    );
    error
}

/// What a replay must repeat of an apply result.
fn parts(result: ApplyResult) -> (Asset, Revision, PixelDiff) {
    (result.asset, result.revision, result.diff)
}

fn detail_of(result: &ApplyResult) -> AssetDetail {
    AssetDetail {
        asset: result.asset.clone(),
        revision: result.revision.clone(),
    }
}

fn texts(db: &Connection, query: &str) -> Vec<String> {
    let mut statement = db.prepare(query).unwrap();
    statement
        .query_map([], |row| row.get::<_, String>(0))
        .unwrap()
        .collect::<Result<_, _>>()
        .unwrap()
}

fn row_count(db: &Connection, query: &str) -> usize {
    let mut statement = db.prepare(query).unwrap();
    let mut rows = statement.query([]).unwrap();
    let mut count = 0;
    while rows.next().unwrap().is_some() {
        count += 1;
    }
    count
}

/// store.on('change', ...) collecting every event.
fn changes_of(store: &mut Store) -> Arc<Mutex<Vec<Value>>> {
    let changes = Arc::new(Mutex::new(Vec::new()));
    let sink = changes.clone();
    store.on_change(Box::new(move |event| sink.lock().unwrap().push(event)));
    changes
}

fn summary_of(revision: &Revision) -> Value {
    json!({ "id": revision.id, "assetId": revision.asset_id, "parentId": revision.parent_id, "label": revision.label, "actor": revision.actor, "createdAt": revision.created_at })
}

fn bundle_of(store: &Store, project_id: &str) -> Value {
    json_of(&store.export_project(project_id).unwrap())
}

/// The document as version 1 stored it: the first frame's rasters on the layers, no frames or tags.
fn downgrade(document: &PixelDocument) -> Value {
    let mut value = json_of(document);
    let object = value.as_object_mut().unwrap();
    object.remove("frames");
    object.remove("tags");
    object.insert("schemaVersion".into(), json!(1));
    let layers = document
        .layers
        .iter()
        .map(|layer| {
            merged(
                json_of(layer),
                json!({ "pixels": document.frames[0].cels[layer.id.as_str()] }),
            )
        })
        .collect::<Vec<_>>();
    object.insert("layers".into(), json!(layers));
    value
}
