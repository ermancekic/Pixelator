//! SQLite storage: projects, assets, immutable revisions, idempotent requests and artist runs. Every write runs in an
//! immediate transaction; revisions are stored gzipped, and rows written by older versions stay readable as they are.
use pixelator_engine::AppError;
use rusqlite::{Connection, OptionalExtension};
use serde_json::{Value, json};

use crate::errors::internal;

mod bundle;
mod library;
mod open;
mod revisions;
mod runs;

pub use bundle::{ProjectBundle, ProjectImport};
pub use open::{IN_USE, announce_service, service_port};
pub use revisions::ApplyResult;
pub use runs::Inspected;

pub type StoreResult<T> = Result<T, AppError>;
pub type ChangeListener = Box<dyn Fn(Value) + Send + Sync>;

pub struct Store {
    db: Connection,
    // Keep ownership through recovery and until SQLite closes. The OS releases it even on a crash.
    _owner: Option<std::fs::File>,
    listener: Option<ChangeListener>,
}

/// The current time as the service writes it: ISO 8601 in UTC with milliseconds.
pub fn now() -> String {
    chrono::Utc::now()
        .format("%Y-%m-%dT%H:%M:%S%.3fZ")
        .to_string()
}

fn new_id(prefix: &str) -> String {
    format!("{prefix}_{}", uuid::Uuid::new_v4())
}

fn sql<T>(result: rusqlite::Result<T>) -> StoreResult<T> {
    result.map_err(internal)
}

impl Store {
    /// The SQLite connection, for maintenance and tests.
    pub fn db(&self) -> &Connection {
        &self.db
    }

    /// Called with {type, projectId, assetId?} after every change, for the editor's event stream.
    pub fn on_change(&mut self, listener: ChangeListener) {
        self.listener = Some(listener);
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

    /// The first column of every row a query finds.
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
}
