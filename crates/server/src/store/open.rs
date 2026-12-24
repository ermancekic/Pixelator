//! Opening the database for a service or for one message of an agent, migrating it and packing old revisions.
use std::path::Path;
use std::time::{Duration, Instant};

use pixelator_engine::AppError;
use pixelator_engine::types::{ArtistRun, RunStatus};
use rusqlite::{Connection, params};

use super::revisions::pack;
use super::{Store, StoreResult, now, sql};
use crate::errors::internal;

/// The error code while another process holds the database.
pub const IN_USE: &str = "DATABASE_IN_USE";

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
        store.transaction(Store::migrate)?;
        Ok(store)
    }

    /// Gives every revision a summary column, so lists need not read rasters.
    fn migrate(&self) -> StoreResult<()> {
        let summary_columns: i64 = sql(self.db.query_row(
            "SELECT count(*) FROM pragma_table_info('revisions') WHERE name='summary'",
            [],
            |row| row.get(0),
        ))?;
        let version: i64 = sql(self
            .db
            .query_row("PRAGMA user_version", [], |row| row.get(0)))?;
        if summary_columns == 0 {
            sql(self
                .db
                .execute_batch("ALTER TABLE revisions ADD COLUMN summary TEXT"))?;
        }
        if summary_columns == 0 || version < 2 {
            sql(self.db.execute_batch(
                "UPDATE revisions SET summary=json_remove(data,'$.document','$.operations','$.validation','$.runId') WHERE summary IS NULL AND typeof(data)='text'",
            ))?;
        }
        // Migrated summaries follow large raster payloads; a covering index avoids reading their overflow pages.
        sql(self.db.execute_batch(
            "CREATE INDEX IF NOT EXISTS revision_summary ON revisions(asset_id,summary); PRAGMA user_version=2",
        ))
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
                sql(store.db.execute(
                    "UPDATE revisions SET data=? WHERE id=?",
                    params![pack(data.as_bytes())?, id],
                ))?;
                Ok(())
            })?;
        }
        sql(self
            .db
            .execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);"))?;
        Ok((ids.len(), before, size()?))
    }
}
