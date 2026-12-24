//! Pixelator's local service: the HTTP API for the editor, the MCP server for agents, SQLite storage and the stdio bridge.
use std::sync::{Mutex, MutexGuard, PoisonError};

pub mod contracts;
pub mod errors;
pub mod folders;
pub mod guide;
pub mod mcp;
pub mod png_import;
pub mod run_limits;
pub mod schema;
pub mod server;
pub mod stdio;
pub mod store;
pub mod tool_text;
pub mod tools;

/// Locks a value whose changes are complete at any point, so a panic elsewhere does not make it unusable.
pub(crate) fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}
