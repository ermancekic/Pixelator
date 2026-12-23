//! MCP over stdio: newline-delimited JSON-RPC from stdin. Without a running service each message is answered here, on
//! the database itself. While a service has the database open, or PIXELATOR_URL names one, messages are forwarded to it,
//! with a new session whenever that service has restarted or the old session expired.
use std::io::{BufRead, Write};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use pixelator_render::js::to_json_string;
use serde_json::{Value, json};

use crate::mcp::{self, ToolContext};
use crate::store::{IN_USE, Store, service_port};

const RESPONSE_LIMIT: u64 = 128 * 1024 * 1024;
/// How long a message waits while other processes use the database.
const BUSY_LIMIT: Duration = Duration::from_secs(30);

struct Bridge {
    agent: ureq::Agent,
    /// The service messages are forwarded to.
    url: String,
    /// The folder to work in without a service; None when PIXELATOR_URL names one.
    data_dir: Option<PathBuf>,
    protocol_version: String,
    session_id: Option<String>,
    initialization: Option<String>,
}

struct Reply {
    status: u16,
    session_id: Option<String>,
    body: String,
}

enum Failure {
    /// No service answered, so the message was not delivered.
    Unreachable,
    Other(String),
}

impl From<String> for Failure {
    fn from(message: String) -> Self {
        Failure::Other(message)
    }
}

impl Failure {
    fn message(self) -> String {
        match self {
            Failure::Unreachable => "Pixelator service unreachable. Run npm start.".into(),
            Failure::Other(message) => message,
        }
    }
}

/// The host of an http URL, as URL.hostname reads it.
fn hostname(url: &str) -> Option<String> {
    let rest = url
        .strip_prefix("http://")
        .or_else(|| url.strip_prefix("https://"))?;
    let authority = rest.split(['/', '?', '#']).next()?.rsplit('@').next()?;
    if authority.starts_with('[') {
        return authority
            .find(']')
            .map(|end| authority[..=end].to_ascii_lowercase());
    }
    Some(authority.split(':').next()?.to_ascii_lowercase())
}

impl Bridge {
    fn send(&self, body: &str) -> Result<Reply, Failure> {
        let mut request = self
            .agent
            .post(&self.url)
            .config()
            .timeout_global(Some(Duration::from_secs(30)))
            .build()
            .header("Content-Type", "application/json")
            .header("Accept", "application/json, text/event-stream")
            .header("MCP-Protocol-Version", &self.protocol_version);
        if let Some(session) = &self.session_id {
            request = request.header("MCP-Session-Id", session);
        }
        let response = request.send(body).map_err(describe)?;
        let status = response.status().as_u16();
        let session_id = response
            .headers()
            .get("mcp-session-id")
            .and_then(|value| value.to_str().ok())
            .map(str::to_string);
        let body = response
            .into_body()
            .into_with_config()
            .limit(RESPONSE_LIMIT)
            .read_to_string()
            .map_err(describe)?;
        Ok(Reply {
            status,
            session_id,
            body,
        })
    }

    /// Answers one message: on the database while it is free, else through the service that has it open.
    fn answer(
        &mut self,
        line: &str,
        message: &Value,
        method: &str,
    ) -> Result<Option<Value>, String> {
        let Some(data_dir) = self.data_dir.clone() else {
            return self.forward(line, method).map_err(Failure::message);
        };
        let database = data_dir.join("pixelator.sqlite");
        let database = database.to_string_lossy();
        let started = Instant::now();
        loop {
            match Store::open_between(&database) {
                Ok(store) => return Ok(self.answer_here(&store, &data_dir, line, message, method)),
                Err(error) if error.code != IN_USE || started.elapsed() > BUSY_LIMIT => {
                    return Err(error.message);
                }
                Err(_) => {}
            }
            // Without a port another agent has the database for a moment, or a service is just starting.
            if let Some(port) = service_port(&database) {
                self.url = format!("http://127.0.0.1:{port}/mcp");
                match self.forward(line, method) {
                    Err(Failure::Unreachable) => {}
                    other => return other.map_err(Failure::message),
                }
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    fn answer_here(
        &mut self,
        store: &Store,
        data_dir: &Path,
        line: &str,
        message: &Value,
        method: &str,
    ) -> Option<Value> {
        // A service that had a session has stopped; the next one gets a new session.
        self.session_id = None;
        let context = ToolContext {
            store,
            export_dir: &data_dir.join("exports"),
            base_url: None,
        };
        let response = mcp::handle_message(&context, message)?;
        if method == "initialize" {
            self.initialized(line, &response);
        }
        Some(response)
    }

    /// Keeps the client's initialize request, to open later sessions with it.
    fn initialized(&mut self, line: &str, response: &Value) {
        if let Some(version) = response
            .pointer("/result/protocolVersion")
            .and_then(Value::as_str)
        {
            self.protocol_version = version.to_string();
            self.initialization = Some(line.to_string());
        }
    }

    /// Opens a session with the client's initialize request.
    fn connect(&mut self, initialization: &str) -> Result<(), Failure> {
        self.session_id = None;
        let reply = self.send(initialization)?;
        if !(200..300).contains(&reply.status) {
            return Err(format!("HTTP {}", reply.status).into());
        }
        let initialized: Value =
            serde_json::from_str(&reply.body).map_err(|error| error.to_string())?;
        let Some(version) = initialized
            .pointer("/result/protocolVersion")
            .and_then(Value::as_str)
        else {
            return Err("MCP reconnect failed.".to_string().into());
        };
        self.protocol_version = version.to_string();
        self.session_id = reply.session_id;
        self.send(&json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string())?;
        Ok(())
    }

    fn forward(&mut self, line: &str, method: &str) -> Result<Option<Value>, Failure> {
        let initializing = method == "initialize";
        if initializing {
            self.session_id = None;
        }
        let initialization = self.initialization.clone().filter(|_| !initializing);
        if self.session_id.is_none()
            && let Some(initialization) = &initialization
        {
            self.connect(initialization)?;
        }
        let mut reply = self.send(line)?;
        if reply.status == 404
            && self.session_id.is_some()
            && let Some(initialization) = &initialization
        {
            self.connect(initialization)?;
            reply = self.send(line)?;
        }
        if reply.status == 202 || reply.status == 204 {
            return Ok(None);
        }
        if !(200..300).contains(&reply.status) {
            return Err(format!("HTTP {}", reply.status).into());
        }
        let result: Value = serde_json::from_str(&reply.body).map_err(|error| error.to_string())?;
        if initializing {
            self.session_id = reply.session_id;
            self.initialized(line, &result);
        }
        Ok(Some(result))
    }

    fn close(&self) {
        if let Some(session) = &self.session_id {
            let request = self
                .agent
                .delete(&self.url)
                .config()
                .timeout_global(Some(Duration::from_secs(2)))
                .build()
                .header("Accept", "application/json, text/event-stream")
                .header("MCP-Protocol-Version", &self.protocol_version)
                .header("MCP-Session-Id", session);
            // A stopped service has already closed the session.
            let _ = request.call();
        }
    }
}

fn describe(error: ureq::Error) -> Failure {
    Failure::Other(match error {
        ureq::Error::ConnectionFailed | ureq::Error::HostNotFound => return Failure::Unreachable,
        ureq::Error::Io(error) if error.kind() == std::io::ErrorKind::ConnectionRefused => {
            return Failure::Unreachable;
        }
        ureq::Error::Io(_) => {
            "The connection to the Pixelator service broke off. Check the current state before repeating a change."
                .into()
        }
        ureq::Error::Timeout(_) => "The operation was aborted due to timeout".into(),
        ureq::Error::BodyExceedsLimit(limit) => format!(
            "Pixelator response exceeds {} MiB. Request fewer frames with frameIds or use read_pixels for a region.",
            limit / 1024 / 1024
        ),
        other => other.to_string(),
    })
}

fn write_line(out: &mut impl Write, value: &Value) {
    let _ = writeln!(out, "{}", to_json_string(value));
    let _ = out.flush();
}

pub fn run(data_dir: &Path) -> Result<(), String> {
    let url = std::env::var("PIXELATOR_URL").ok();
    if let Some(url) = &url
        && !hostname(url)
            .is_some_and(|host| ["localhost", "127.0.0.1", "[::1]"].contains(&host.as_str()))
    {
        return Err("PIXELATOR_URL must be local.".into());
    }
    // A fresh connection per message tells a stopped service, which never got it, from one that failed on it.
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .max_idle_connections(0)
        .build()
        .into();
    let mut bridge = Bridge {
        agent,
        data_dir: url.is_none().then(|| data_dir.to_path_buf()),
        url: url.unwrap_or_default(),
        protocol_version: "2025-11-25".into(),
        session_id: None,
        initialization: None,
    };
    let stdin = std::io::stdin();
    let mut stdout = std::io::stdout();
    for line in stdin.lock().lines() {
        let Ok(line) = line else { break };
        if line.trim().is_empty() {
            continue;
        }
        let parsed: Value = match serde_json::from_str(&line) {
            Ok(parsed) => parsed,
            Err(_) => {
                write_line(
                    &mut stdout,
                    &json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32700, "message": "Invalid JSON" } }),
                );
                continue;
            }
        };
        let valid = parsed.as_object().is_some_and(|object| {
            object.get("jsonrpc").and_then(Value::as_str) == Some("2.0")
                && object.get("method").is_some_and(Value::is_string)
                && object
                    .get("id")
                    .is_none_or(|id| id.is_null() || id.is_string() || id.is_number())
        });
        if !valid {
            write_line(
                &mut stdout,
                &json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32600, "message": "Invalid JSON-RPC request" } }),
            );
            continue;
        }
        let id = parsed.get("id").cloned();
        let method = parsed
            .get("method")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        match bridge.answer(&line, &parsed, &method) {
            Ok(Some(result)) if id.is_some() => write_line(&mut stdout, &result),
            Ok(_) => {}
            Err(message) => {
                if let Some(id) = id {
                    write_line(
                        &mut stdout,
                        &json!({ "jsonrpc": "2.0", "id": id, "error": { "code": -32603, "message": message } }),
                    );
                }
            }
        }
    }
    bridge.close();
    Ok(())
}
