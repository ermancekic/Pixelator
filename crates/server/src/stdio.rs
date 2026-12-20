//! The stdio bridge: forwards newline-delimited JSON-RPC from stdin to the running service and opens a new session on
//! its own when the service has restarted or the old one expired.
use std::io::{BufRead, Write};
use std::time::Duration;

use serde_json::{Value, json};

const RESPONSE_LIMIT: u64 = 128 * 1024 * 1024;
const DEFAULT_URL: &str = "http://127.0.0.1:4317/mcp";

struct Bridge {
    agent: ureq::Agent,
    url: String,
    protocol_version: String,
    session_id: Option<String>,
    initialization: Option<String>,
}

struct Reply {
    status: u16,
    session_id: Option<String>,
    body: String,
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
    fn send(&self, body: &str) -> Result<Reply, String> {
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

    fn forward(&mut self, line: &str, method: &str) -> Result<Option<Value>, String> {
        if method == "initialize" {
            self.session_id = None;
        }
        let mut reply = self.send(line)?;
        if reply.status == 404
            && self.session_id.is_some()
            && method != "initialize"
            && let Some(initialization) = self.initialization.clone()
        {
            self.session_id = None;
            let reconnected = self.send(&initialization)?;
            if !(200..300).contains(&reconnected.status) {
                return Err(format!("HTTP {}", reconnected.status));
            }
            let initialized: Value =
                serde_json::from_str(&reconnected.body).map_err(|error| error.to_string())?;
            let Some(version) = initialized
                .pointer("/result/protocolVersion")
                .and_then(Value::as_str)
            else {
                return Err("MCP reconnect failed.".into());
            };
            self.protocol_version = version.to_string();
            self.session_id = reconnected.session_id;
            self.send(
                &json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }).to_string(),
            )?;
            reply = self.send(line)?;
        }
        if reply.status == 202 || reply.status == 204 {
            return Ok(None);
        }
        if !(200..300).contains(&reply.status) {
            return Err(format!("HTTP {}", reply.status));
        }
        let result: Value = serde_json::from_str(&reply.body).map_err(|error| error.to_string())?;
        if method == "initialize"
            && let Some(version) = result
                .pointer("/result/protocolVersion")
                .and_then(Value::as_str)
        {
            self.protocol_version = version.to_string();
            self.session_id = reply.session_id;
            self.initialization = Some(line.to_string());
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

fn describe(error: ureq::Error) -> String {
    match error {
        ureq::Error::Timeout(_) => "The operation was aborted due to timeout".into(),
        ureq::Error::Io(_) | ureq::Error::ConnectionFailed | ureq::Error::HostNotFound => {
            "Pixelator service unreachable. Run npm start.".into()
        }
        ureq::Error::BodyExceedsLimit(limit) => format!(
            "Pixelator response exceeds {} MiB. Request fewer frames with frameIds or use read_pixels for a region.",
            limit / 1024 / 1024
        ),
        other => other.to_string(),
    }
}

fn write_line(out: &mut impl Write, value: &Value) {
    let _ = writeln!(out, "{value}");
    let _ = out.flush();
}

pub fn run() -> Result<(), String> {
    let url = std::env::var("PIXELATOR_URL").unwrap_or_else(|_| DEFAULT_URL.into());
    if !hostname(&url)
        .is_some_and(|host| ["localhost", "127.0.0.1", "[::1]"].contains(&host.as_str()))
    {
        return Err("PIXELATOR_URL must be local.".into());
    }
    let agent: ureq::Agent = ureq::Agent::config_builder()
        .http_status_as_error(false)
        .build()
        .into();
    let mut bridge = Bridge {
        agent,
        url,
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
        match bridge.forward(&line, &method) {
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
