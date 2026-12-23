//! MCP over stdio, the real binary: on the database itself without a service, and as the bridge against a scripted MCP
//! endpoint and against the app (the bridge tests are a port of tests/stdio.test.ts).
mod common;

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use axum::body::Bytes;
use axum::extract::State;
use axum::http::{HeaderMap, HeaderValue, Method, StatusCode};
use axum::response::{IntoResponse, Response};
use common::*;
use pixelator::server::{Options, create_app};
use pixelator::store::announce_service;
use serde_json::{Map, Value, json};

/// The bridge process; killed when dropped, as the TypeScript test killed it in finally.
struct Bridge(Child);

impl Bridge {
    fn spawn(url: &str) -> Bridge {
        let child = Command::new(env!("CARGO_BIN_EXE_pixelator"))
            .arg("stdio")
            .env("PIXELATOR_URL", url)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()
            .expect("the pixelator binary");
        Bridge(child)
    }

    /// The exit code once the bridge has exited.
    async fn exited(&mut self, limit: Duration, stderr: impl Fn() -> String) -> Option<i32> {
        let started = Instant::now();
        loop {
            if let Some(status) = self.0.try_wait().expect("bridge status") {
                return status.code();
            }
            if started.elapsed() > limit {
                let _ = self.0.kill();
                panic!("stdio bridge did not exit: {}", stderr());
            }
            tokio::time::sleep(Duration::from_millis(20)).await;
        }
    }
}

impl Drop for Bridge {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

/// A pipe read to its end on its own thread; the text so far stays readable while it runs.
struct Collected {
    text: Arc<Mutex<String>>,
    reader: std::thread::JoinHandle<()>,
}

impl Collected {
    fn start(mut pipe: impl Read + Send + 'static) -> Collected {
        let text = Arc::new(Mutex::new(String::new()));
        let sink = text.clone();
        let reader = std::thread::spawn(move || {
            let mut buffer = [0u8; 4096];
            while let Ok(read) = pipe.read(&mut buffer) {
                if read == 0 {
                    break;
                }
                sink.lock()
                    .unwrap()
                    .push_str(&String::from_utf8_lossy(&buffer[..read]));
            }
        });
        Collected { text, reader }
    }

    fn so_far(&self) -> String {
        self.text.lock().unwrap().clone()
    }

    /// The whole text once the pipe has closed.
    fn finish(self) -> String {
        let Collected { text, reader } = self;
        reader.join().expect("pipe reader");
        text.lock().unwrap().clone()
    }
}

/// What the scripted endpoint saw.
#[derive(Default)]
struct Script {
    forwarded: Vec<Value>,
    disconnected: Vec<String>,
    initializations: usize,
    tool_requests: usize,
}

async fn scripted(
    State(script): State<Arc<Mutex<Script>>>,
    method: Method,
    headers: HeaderMap,
    body: Bytes,
) -> Response {
    let header = |name: &str| {
        headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
    };
    let mut script = script.lock().unwrap();
    if method == Method::DELETE {
        script
            .disconnected
            .push(header("mcp-session-id").unwrap_or_default());
        return StatusCode::OK.into_response();
    }
    let input: Value = serde_json::from_slice(&body).expect("a JSON body");
    let mut record = Map::new();
    if let Some(id) = input.get("id") {
        record.insert("id".into(), id.clone());
    }
    record.insert("method".into(), input["method"].clone());
    if let Some(version) = header("mcp-protocol-version") {
        record.insert("protocolVersion".into(), json!(version));
    }
    if let Some(session) = header("mcp-session-id") {
        record.insert("sessionId".into(), json!(session));
    }
    script.forwarded.push(Value::Object(record));
    let reply = |status: StatusCode, body: String| {
        let mut response = (status, body).into_response();
        response
            .headers_mut()
            .insert("content-type", HeaderValue::from_static("application/json"));
        response
    };
    match input["method"].as_str() {
        Some("initialize") => {
            script.initializations += 1;
            let result = json!({ "jsonrpc": "2.0", "id": input["id"], "result": { "protocolVersion": "2025-06-18", "capabilities": {}, "serverInfo": { "name": "test", "version": "1" } } });
            let mut response = reply(StatusCode::OK, result.to_string());
            response.headers_mut().insert(
                "mcp-session-id",
                HeaderValue::from_str(&format!("session-{}", script.initializations)).unwrap(),
            );
            response
        }
        Some("notifications/initialized") => reply(StatusCode::ACCEPTED, String::new()),
        _ => {
            script.tool_requests += 1;
            if script.tool_requests == 1 {
                reply(StatusCode::NOT_FOUND, "{}".into())
            } else {
                reply(
                    StatusCode::SERVICE_UNAVAILABLE,
                    json!({ "error": { "code": "UNAVAILABLE", "message": "Temporary failure" } })
                        .to_string(),
                )
            }
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn bridge_reads_responses_past_the_default_ten_mib_limit() {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    // JSON whitespace exercises the reader's limit without a huge test result on stdout.
    // Read the POST before sending the large response so the socket cannot close with unread data.
    let app = axum::Router::new().fallback(|_: Bytes| async {
        " ".repeat(10 * 1024 * 1024) + r#"{"jsonrpc":"2.0","id":7,"result":{"ok":true}}"#
    });
    let server = tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    let mut bridge = Bridge::spawn(&format!("http://127.0.0.1:{port}/mcp"));
    let stdout = Collected::start(bridge.0.stdout.take().unwrap());
    let stderr = Collected::start(bridge.0.stderr.take().unwrap());
    writeln!(
        bridge.0.stdin.take().unwrap(),
        "{}",
        json!({"jsonrpc":"2.0","id":7,"method":"tools/call"})
    )
    .unwrap();
    let code = bridge
        .exited(Duration::from_secs(10), || stderr.so_far())
        .await;
    assert_eq!(code, Some(0), "{}", stderr.finish());
    let response: Value = serde_json::from_str(&stdout.finish()).unwrap();
    assert_eq!(response["result"]["ok"], true, "{response}");
    server.abort();
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn rejects_invalid_envelopes_reconnects_expired_sessions_wraps_http_failures_and_disconnects_on_exit()
 {
    let script = Arc::new(Mutex::new(Script::default()));
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .unwrap();
    let port = listener.local_addr().unwrap().port();
    let endpoint = axum::Router::new()
        .fallback(scripted)
        .with_state(script.clone());
    let server = tokio::spawn(async move { axum::serve(listener, endpoint).await.unwrap() });
    let mut bridge = Bridge::spawn(&format!("http://127.0.0.1:{port}/mcp"));
    let stdout = Collected::start(bridge.0.stdout.take().unwrap());
    let stderr = Collected::start(bridge.0.stderr.take().unwrap());
    let invalid = [
        json!(null),
        json!([]),
        json!({ "jsonrpc": "2.0", "id": 9 }),
        json!({ "jsonrpc": "1.0", "id": 10, "method": "tools/list" }),
    ];
    let mut lines = invalid.to_vec();
    lines.push(json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": "test", "version": "1" } } }));
    lines.push(json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }));
    {
        let mut stdin = bridge.0.stdin.take().unwrap();
        stdin
            .write_all(
                (lines
                    .iter()
                    .map(Value::to_string)
                    .collect::<Vec<_>>()
                    .join("\n")
                    + "\n")
                    .as_bytes(),
            )
            .unwrap();
    }
    let code = bridge
        .exited(Duration::from_secs(8), || stderr.so_far())
        .await;
    assert_eq!(code, Some(0), "{}", stderr.finish());
    let stdout = stdout.finish();
    let messages = stdout
        .trim()
        .split('\n')
        .map(|line| serde_json::from_str::<Value>(line).unwrap())
        .collect::<Vec<_>>();
    assert_eq!(messages.len(), invalid.len() + 2, "{stdout}");
    for rejected in &messages[..invalid.len()] {
        assert_match(
            rejected,
            &json!({ "jsonrpc": "2.0", "id": null, "error": { "code": -32600 } }),
        );
    }
    assert_match(
        &messages[invalid.len()],
        &json!({ "jsonrpc": "2.0", "id": 1, "result": { "protocolVersion": "2025-06-18" } }),
    );
    assert_match(
        &messages[invalid.len() + 1],
        &json!({ "jsonrpc": "2.0", "id": 2, "error": { "code": -32603 } }),
    );
    assert!(
        messages[invalid.len() + 1]["error"]["message"]
            .as_str()
            .unwrap()
            .contains("HTTP 503"),
        "{}",
        messages[invalid.len() + 1]
    );
    let script = script.lock().unwrap();
    assert_json_eq(
        &json!(script.forwarded),
        &json!([
            { "id": 1, "method": "initialize", "protocolVersion": "2025-11-25" },
            { "id": 2, "method": "tools/list", "protocolVersion": "2025-06-18", "sessionId": "session-1" },
            { "id": 1, "method": "initialize", "protocolVersion": "2025-06-18" },
            { "method": "notifications/initialized", "protocolVersion": "2025-06-18", "sessionId": "session-2" },
            { "id": 2, "method": "tools/list", "protocolVersion": "2025-06-18", "sessionId": "session-2" },
        ]),
    );
    assert_eq!(script.disconnected, ["session-2"]);
    server.abort();
}

async fn shows_the_agent_over_stdio_as_connected_and_removes_its_session_when_stdin_closes(
    name: &str,
    agent: &str,
) {
    let app = TestApp::open();
    let server = app.listen().await;
    let mut bridge = Bridge::spawn(&format!("http://127.0.0.1:{}/mcp", server.port));
    let (sender, mut lines) = tokio::sync::mpsc::unbounded_channel::<String>();
    let stdout = bridge.0.stdout.take().unwrap();
    std::thread::spawn(move || {
        for line in BufReader::new(stdout).lines() {
            let Ok(line) = line else { break };
            if sender.send(line).is_err() {
                break;
            }
        }
    });
    let stderr = Collected::start(bridge.0.stderr.take().unwrap());
    let mut stdin = bridge.0.stdin.take().unwrap();
    let initialize = json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-11-25", "capabilities": {}, "clientInfo": { "name": name, "version": "1" } } });
    writeln!(stdin, "{initialize}").unwrap();
    stdin.flush().unwrap();
    let initialized = tokio::time::timeout(Duration::from_secs(5), lines.recv())
        .await
        .expect("an answer within 5 s")
        .expect("a line");
    assert_eq!(
        serde_json::from_str::<Value>(&initialized).unwrap()["result"]["serverInfo"]["name"],
        "pixelator"
    );
    assert_match(
        &app.get("/api/mcp/status").await.json()["agents"][agent],
        &json!({ "connected": true, "sessions": 1 }),
    );
    drop(stdin);
    assert_eq!(
        bridge
            .exited(Duration::from_secs(5), || stderr.so_far())
            .await,
        Some(0),
        "{}",
        stderr.so_far()
    );
    assert_match(
        &app.get("/api/mcp/status").await.json()["agents"][agent],
        &json!({ "connected": false, "sessions": 0 }),
    );
    server.close().await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shows_claude_code_over_stdio_as_connected_and_removes_its_session_when_stdin_closes() {
    shows_the_agent_over_stdio_as_connected_and_removes_its_session_when_stdin_closes(
        "claude-code",
        "claude",
    )
    .await;
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shows_antigravity_over_stdio_as_connected_and_removes_its_session_when_stdin_closes() {
    shows_the_agent_over_stdio_as_connected_and_removes_its_session_when_stdin_closes(
        "Antigravity",
        "antigravity",
    )
    .await;
}

/// An agent over stdio that only knows the data folder.
struct Agent {
    bridge: Bridge,
    stdin: ChildStdin,
    stdout: BufReader<ChildStdout>,
    requests: i64,
}

impl Agent {
    fn start(data_dir: &Path) -> Agent {
        let mut child = Command::new(env!("CARGO_BIN_EXE_pixelator"))
            .arg("stdio")
            .env("PIXELATOR_DATA_DIR", data_dir)
            .env_remove("PIXELATOR_URL")
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()
            .expect("the pixelator binary");
        let mut agent = Agent {
            stdin: child.stdin.take().unwrap(),
            stdout: BufReader::new(child.stdout.take().unwrap()),
            bridge: Bridge(child),
            requests: 0,
        };
        let initialized = agent.request("initialize", json!({ "protocolVersion": "2025-06-18", "capabilities": {}, "clientInfo": { "name": "claude-code", "version": "1" } }));
        assert_eq!(initialized["protocolVersion"], "2025-06-18");
        assert_eq!(initialized["serverInfo"]["name"], "pixelator");
        writeln!(
            agent.stdin,
            "{}",
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })
        )
        .unwrap();
        agent
    }

    #[track_caller]
    fn request(&mut self, method: &str, params: Value) -> Value {
        self.requests += 1;
        let request =
            json!({ "jsonrpc": "2.0", "id": self.requests, "method": method, "params": params });
        writeln!(self.stdin, "{request}").unwrap();
        let mut line = String::new();
        self.stdout.read_line(&mut line).unwrap();
        let answer: Value = serde_json::from_str(&line).expect("a JSON line");
        assert_eq!(answer["id"], self.requests, "{answer}");
        assert!(answer.get("error").is_none(), "{answer}");
        answer["result"].clone()
    }

    /// tools/call that must succeed, the raw tool result.
    #[track_caller]
    fn call(&mut self, name: &str, arguments: Value) -> Value {
        let result = self.request(
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        );
        assert_ne!(result["isError"], json!(true), "{}", result["content"]);
        result
    }

    /// The structured content of tools/call.
    #[track_caller]
    fn data(&mut self, name: &str, arguments: Value) -> Value {
        self.call(name, arguments)["structuredContent"].clone()
    }

    #[track_caller]
    fn new_project(&mut self, name: &str) -> Value {
        self.data("create_project", json!({ "name": name }))["id"].clone()
    }

    #[track_caller]
    fn project_names(&mut self) -> Vec<String> {
        let listed = self.data("list_projects", json!({}));
        let mut names = listed["projects"]
            .as_array()
            .unwrap()
            .iter()
            .map(|project| project["name"].as_str().unwrap().to_string())
            .collect::<Vec<_>>();
        names.sort();
        names
    }
}

#[test]
fn draws_a_whole_run_without_a_service_and_exits_when_stdin_closes() {
    let data = TempDir::new("pixelator-headless-");
    let mut agent = Agent::start(data.path());
    let project = agent.new_project("Headless");
    let run = agent.data(
        "start_run",
        json!({ "projectId": project, "prompt": "Red block" }),
    );
    let created = agent.data("create_asset", json!({ "projectId": project, "runId": run["id"], "name": "Block", "type": "prop", "width": 8, "height": 8 }));
    let asset = &created["asset"]["id"];
    let layer = &created["revision"]["document"]["layers"][0]["id"];
    let drawn = agent.data(
        "apply_operations",
        json!({
            "assetId": asset, "runId": run["id"], "expectedRevision": created["revision"]["id"], "requestId": "block",
            "editScope": { "layerIds": [layer] },
            "operations": [{ "op": "rect", "layerId": layer, "x": 1, "y": 1, "width": 6, "height": 6, "color": 1, "filled": true }],
        }),
    );
    let seen = agent.call(
        "inspect_asset",
        json!({ "assetId": asset, "runId": run["id"], "scale": 1, "background": "none" }),
    );
    let image = image_of(&seen);
    assert_eq!((image.width, image.height), (8, 8));
    agent.data("record_review", json!({ "runId": run["id"], "revisionId": drawn["revisionId"], "observations": "A plain block with a one pixel margin.", "issues": [] }));
    let finished = agent.data(
        "finish_run",
        json!({ "runId": run["id"], "status": "completed" }),
    );
    assert_eq!(finished["status"], "completed");

    // No service, so no download links; the file itself is there.
    let exported = agent.data("export_asset", json!({ "assetId": asset }));
    assert!(exported.get("downloadUrl").is_none(), "{exported}");
    assert!(
        exported["files"][0].get("downloadUrl").is_none(),
        "{exported}"
    );
    let path = Path::new(exported["path"].as_str().unwrap());
    assert!(path.starts_with(data.join("exports")), "{exported}");
    assert_eq!(read_png(&std::fs::read(path).unwrap()).width, 8);

    let Agent {
        mut bridge, stdin, ..
    } = agent;
    drop(stdin);
    assert_eq!(bridge.0.wait().unwrap().code(), Some(0));
}

#[test]
fn agents_without_a_service_share_the_database_and_keep_their_runs() {
    let data = TempDir::new("pixelator-headless-");
    let mut first = Agent::start(data.path());
    let project = first.new_project("Shared");
    let run = first.data(
        "start_run",
        json!({ "projectId": project, "prompt": "Shared run" }),
    );
    std::thread::scope(|scope| {
        for index in 0..3 {
            let folder = data.path();
            scope.spawn(move || {
                let mut agent = Agent::start(folder);
                for step in 0..5 {
                    agent.new_project(&format!("Agent {index} step {step}"));
                }
            });
        }
        for _ in 0..10 {
            first.project_names();
        }
    });
    assert_eq!(first.project_names().len(), 16);
    let run = first.data("get_run", json!({ "runId": run["id"] }));
    assert_eq!(run["status"], "active");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn moves_to_a_service_that_starts_and_back_to_the_database_when_it_stops() {
    let data = TempDir::new("pixelator-headless-");
    let mut agent = Agent::start(data.path());
    agent.new_project("Before");

    let (router, state) = create_app(Options {
        data_dir: data.path().to_path_buf(),
        database_path: None,
        port: PORT,
        web_dir: None,
    })
    .expect("app");
    let server = listen(router, state.clone()).await;
    let port = server.port;
    announce_service(data.join("pixelator.sqlite").to_str().unwrap(), port).unwrap();
    agent.new_project("During");
    assert_eq!(agent.project_names(), ["Before", "During"]);
    let status = http_request(port, "GET", "/api/mcp/status", &[], &[]).await;
    assert_match(
        &status.json(),
        &json!({ "toolCalls": 2, "agents": { "claude": { "connected": true, "sessions": 1 } } }),
    );

    server.close().await;
    drop(state);
    agent.new_project("After");
    assert_eq!(agent.project_names(), ["After", "Before", "During"]);
}
