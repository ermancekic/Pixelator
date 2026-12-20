//! Pixelator's local service: the HTTP API for the editor, the MCP server for agents, SQLite storage and the stdio bridge.
pub mod contracts;
pub mod mcp;
pub mod media;
pub mod schema;
pub mod server;
pub mod stdio;
pub mod store;
pub mod tool_text;
