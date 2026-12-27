//! Helpers shared by the integration tests: JSON comparison, temporary folders, PNG helpers, and clients for the app, in
//! process or over a real socket.
#![allow(dead_code)]

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use axum::Router;
use axum::body::Body;
use axum::http::{HeaderMap, HeaderName, HeaderValue, Request};
use base64::Engine as _;
use http_body_util::BodyExt;
use pixelator::contracts::{Input, parse};
use pixelator::server::{AppState, Options, begin_shutdown, create_app};
use pixelator_engine::types::PixelDocument;
use pixelator_render::png_codec::{self, RgbaImage};
use serde::de::DeserializeOwned;
use serde_json::{Value, json};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpStream;
use tower::ServiceExt;

/// Stands for any string inside an expected value.
pub const ANY_STRING: &str = "<any string>";
/// Stands for a property that must be missing inside an expected value.
pub const ABSENT: &str = "<absent>";

fn short(value: &Value) -> String {
    let text = value.to_string();
    if text.chars().count() > 300 {
        format!("{}…", text.chars().take(300).collect::<String>())
    } else {
        text
    }
}

/// The first difference between actual and expected; unless strict, objects may hold more than expected. Numbers compare by value; arrays always need the same length.
fn mismatch(actual: &Value, expected: &Value, strict: bool, path: &str) -> Option<String> {
    match expected {
        Value::String(text) if text == ANY_STRING => (!actual.is_string())
            .then(|| format!("{path}: expected any string, got {}", short(actual))),
        Value::Object(fields) => {
            let Value::Object(object) = actual else {
                return Some(format!("{path}: expected an object, got {}", short(actual)));
            };
            for (key, want) in fields {
                let here = format!("{path}.{key}");
                match object.get(key) {
                    None if want.as_str() == Some(ABSENT) => {}
                    None => return Some(format!("{here}: missing, expected {}", short(want))),
                    Some(got) if want.as_str() == Some(ABSENT) => {
                        return Some(format!("{here}: expected no value, got {}", short(got)));
                    }
                    Some(got) => {
                        if let Some(problem) = mismatch(got, want, strict, &here) {
                            return Some(problem);
                        }
                    }
                }
            }
            if strict && let Some(extra) = object.keys().find(|key| !fields.contains_key(*key)) {
                return Some(format!(
                    "{path}.{extra}: not expected, got {}",
                    short(&object[extra])
                ));
            }
            None
        }
        Value::Array(items) => {
            let Value::Array(got) = actual else {
                return Some(format!("{path}: expected an array, got {}", short(actual)));
            };
            if got.len() != items.len() {
                return Some(format!(
                    "{path}: expected {} items, got {}: {}",
                    items.len(),
                    got.len(),
                    short(actual)
                ));
            }
            got.iter()
                .zip(items)
                .enumerate()
                .find_map(|(index, (got, want))| {
                    mismatch(got, want, strict, &format!("{path}[{index}]"))
                })
        }
        Value::Number(want) => match actual {
            Value::Number(got) if got.as_f64() == want.as_f64() => None,
            _ => Some(format!(
                "{path}: expected {expected}, got {}",
                short(actual)
            )),
        },
        _ => (actual != expected)
            .then(|| format!("{path}: expected {expected}, got {}", short(actual))),
    }
}

/// Two JSON values are equal.
#[track_caller]
pub fn assert_json_eq(actual: &Value, expected: &Value) {
    if let Some(problem) = mismatch(actual, expected, true, "$") {
        panic!("differs at {problem}");
    }
}

/// Every expected property matches; objects may hold more.
#[track_caller]
pub fn assert_match(actual: &Value, expected: &Value) {
    if let Some(problem) = mismatch(actual, expected, false, "$") {
        panic!("does not match at {problem}");
    }
}

/// A request as the routes and the tools read it.
#[track_caller]
pub fn read<T: Input>(request: Value) -> T {
    parse(&request).unwrap_or_else(|error| panic!("{error}: {request}"))
}

pub fn json_of<T: serde::Serialize + ?Sized>(value: &T) -> Value {
    serde_json::to_value(value).expect("serializable")
}

/// The fields of both objects; extra wins.
pub fn merged(mut base: Value, extra: Value) -> Value {
    if let (Value::Object(target), Value::Object(fields)) = (&mut base, extra) {
        target.extend(fields);
    }
    base
}

pub fn strings(items: &[&str]) -> Vec<String> {
    items.iter().map(|item| item.to_string()).collect()
}

/// A folder under the system temp folder, removed again when dropped.
pub struct TempDir(PathBuf);

impl TempDir {
    pub fn new(prefix: &str) -> TempDir {
        assert!(prefix.starts_with("pixelator-"));
        let path = std::env::temp_dir().join(format!("{prefix}{}", uuid::Uuid::new_v4().simple()));
        std::fs::create_dir_all(&path).expect("temporary folder");
        TempDir(path)
    }

    pub fn path(&self) -> &Path {
        &self.0
    }

    pub fn join(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}

impl Drop for TempDir {
    fn drop(&mut self) {
        let name = self
            .0
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        // Only folders this helper made are removed.
        if self.0.parent() == Some(std::env::temp_dir().as_path()) && name.starts_with("pixelator-")
        {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
}

pub fn base64(bytes: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(bytes)
}

pub fn from_base64(text: &str) -> Vec<u8> {
    base64::engine::general_purpose::STANDARD
        .decode(text)
        .expect("base64")
}

#[track_caller]
pub fn read_png(bytes: &[u8]) -> RgbaImage {
    png_codec::read(bytes).unwrap_or_else(|error| panic!("not a readable PNG: {error}"))
}

pub fn write_png(width: i64, height: i64, rgba: &[u8]) -> Vec<u8> {
    png_codec::write(width, height, rgba).expect("PNG")
}

pub fn png_base64(width: i64, height: i64, pixels: &[[u8; 4]]) -> String {
    base64(&write_png(width, height, &pixels.concat()))
}

/// The RGBA of one pixel.
pub fn at(png: &RgbaImage, x: usize, y: usize) -> [u8; 4] {
    let start = (y * png.width as usize + x) * 4;
    png.data[start..start + 4]
        .try_into()
        .expect("four channels")
}

/// Raster of a layer in a frame, addressed by position in the document's lists.
pub fn cel(doc: &PixelDocument, layer: usize, frame: usize) -> &[u8] {
    &doc.frames[frame].cels[doc.layers[layer].id.as_str()]
}

/// The last part of a path, on either separator.
pub fn file_name(path: &str) -> String {
    path.rsplit(['\\', '/']).next().unwrap_or(path).to_string()
}

/// Pathname and search of a URL.
pub fn path_of(url: &str) -> String {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    rest.find('/')
        .map_or_else(|| "/".to_string(), |start| rest[start..].to_string())
}

pub const PORT: u16 = 4317;

pub const MCP_HEADERS: [(&str, &str); 3] = [
    ("accept", "application/json, text/event-stream"),
    ("content-type", "application/json"),
    ("mcp-protocol-version", "2025-11-25"),
];

/// A complete response.
pub struct Res {
    pub status: u16,
    pub headers: HeaderMap,
    pub body: Vec<u8>,
}

impl Res {
    pub fn text(&self) -> String {
        String::from_utf8_lossy(&self.body).into_owned()
    }

    #[track_caller]
    pub fn json(&self) -> Value {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|error| panic!("not JSON ({error}): {}", self.text()))
    }

    #[track_caller]
    pub fn parse<T: DeserializeOwned>(&self) -> T {
        serde_json::from_slice(&self.body)
            .unwrap_or_else(|error| panic!("unexpected body ({error}): {}", self.text()))
    }

    pub fn header(&self, name: &str) -> Option<String> {
        self.headers
            .get(name)
            .and_then(|value| value.to_str().ok())
            .map(str::to_string)
    }
}

/// The app with an in-memory database and a throwaway data folder for exports.
pub struct TestApp {
    pub router: Router,
    pub state: Arc<AppState>,
    pub data: TempDir,
}

impl TestApp {
    pub fn open() -> TestApp {
        let data = TempDir::new("pixelator-server-");
        let options = Options {
            data_dir: data.path().to_path_buf(),
            database_path: Some(PathBuf::from(":memory:")),
            port: PORT,
            web_dir: None,
        };
        let (router, state) = create_app(options).expect("app");
        TestApp {
            router,
            state,
            data,
        }
    }

    /// One request through the app in process; a local Host header is added unless one is given.
    pub async fn inject(
        &self,
        method: &str,
        url: &str,
        headers: &[(&str, &str)],
        body: impl Into<Vec<u8>>,
    ) -> Res {
        let mut request = Request::builder().method(method).uri(url);
        if !headers
            .iter()
            .any(|(name, _)| name.eq_ignore_ascii_case("host"))
        {
            request = request.header("host", format!("127.0.0.1:{PORT}"));
        }
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        let response = self
            .router
            .clone()
            .oneshot(request.body(Body::from(body.into())).expect("request"))
            .await
            .expect("response");
        let status = response.status().as_u16();
        let headers = response.headers().clone();
        let body = response
            .into_body()
            .collect()
            .await
            .expect("body")
            .to_bytes()
            .to_vec();
        Res {
            status,
            headers,
            body,
        }
    }

    pub async fn get(&self, url: &str) -> Res {
        self.inject("GET", url, &[], Vec::new()).await
    }

    pub async fn delete(&self, url: &str) -> Res {
        self.inject("DELETE", url, &[], Vec::new()).await
    }

    /// A request with a JSON payload.
    pub async fn send(&self, method: &str, url: &str, payload: &Value) -> Res {
        self.inject(
            method,
            url,
            &[("content-type", "application/json")],
            payload.to_string(),
        )
        .await
    }

    pub async fn post(&self, url: &str, payload: Value) -> Res {
        self.send("POST", url, &payload).await
    }

    pub async fn patch(&self, url: &str, payload: Value) -> Res {
        self.send("PATCH", url, &payload).await
    }

    /// POST /mcp with the given headers.
    pub async fn mcp(&self, headers: &[(&str, &str)], message: Value) -> Res {
        self.inject("POST", "/mcp", headers, message.to_string())
            .await
    }

    /// A JSON-RPC request without a session; fails unless it gets a result.
    pub async fn rpc(&self, method: &str, params: Value, id: i64) -> Value {
        let response = self
            .mcp(
                &MCP_HEADERS,
                json!({ "jsonrpc": "2.0", "id": id, "method": method, "params": params }),
            )
            .await;
        assert_eq!(response.status, 200, "{}", response.text());
        let body = response.json();
        assert_match(&body, &json!({ "jsonrpc": "2.0", "id": id }));
        assert!(body.get("error").is_none(), "{}", body["error"]);
        body["result"].clone()
    }

    /// tools/call, the raw tool result, with the JSON of its text as "data".
    pub async fn call(&self, name: &str, arguments: Value) -> Value {
        let params = json!({ "name": name, "arguments": arguments });
        with_data(self.rpc("tools/call", params, 1).await)
    }

    /// tools/call that must succeed.
    pub async fn ok(&self, name: &str, arguments: Value) -> Value {
        let result = self.call(name, arguments).await;
        assert_ne!(result["isError"], json!(true), "{}", result["content"]);
        result
    }

    /// tools/call that must fail; the error the tool reported.
    pub async fn error(&self, name: &str, arguments: Value) -> Value {
        let result = self.call(name, arguments).await;
        assert_eq!(result["isError"], json!(true), "{}", result["content"]);
        error_of(&result)["error"].clone()
    }

    /// Serves the app on a free local port.
    pub async fn listen(&self) -> Server {
        listen(self.router.clone(), self.state.clone()).await
    }
}

/// A tool result with the JSON it wrote as text under "data"; images come before the text.
#[track_caller]
pub fn with_data(mut result: Value) -> Value {
    let content = result["content"].as_array().expect("content");
    let texts: Vec<&Value> = content
        .iter()
        .filter(|item| item["type"] == "text")
        .collect();
    assert_eq!(texts.len(), 1, "one text in {result}");
    let data = serde_json::from_str(texts[0]["text"].as_str().expect("text")).expect("JSON text");
    assert!(
        result.get("structuredContent").is_none(),
        "the answer comes once"
    );
    result["data"] = data;
    result
}

/// The JSON a failed tool wrote into its first text content.
#[track_caller]
pub fn error_of(result: &Value) -> Value {
    serde_json::from_str(result["content"][0]["text"].as_str().expect("text content"))
        .expect("JSON text")
}

/// The decoded PNG images of a tool result, in order.
pub fn images_of(result: &Value) -> Vec<RgbaImage> {
    result["content"]
        .as_array()
        .expect("content")
        .iter()
        .filter(|content| content["type"] == "image")
        .map(|content| read_png(&from_base64(content["data"].as_str().expect("image data"))))
        .collect()
}

/// The first image of a tool result.
#[track_caller]
pub fn image_of(result: &Value) -> RgbaImage {
    images_of(result).into_iter().next().expect("an image")
}

/// The app served on a real socket.
pub struct Server {
    pub port: u16,
    stop: Option<tokio::sync::oneshot::Sender<()>>,
    handle: Option<tokio::task::JoinHandle<()>>,
}

impl Server {
    /// Stops the service: event streams and MCP sessions end, then the server finishes.
    pub async fn close(mut self) {
        if let Some(stop) = self.stop.take() {
            let _ = stop.send(());
        }
        if let Some(handle) = self.handle.take() {
            handle.await.expect("server task");
        }
    }
}

pub async fn listen(router: Router, state: Arc<AppState>) -> Server {
    let listener = tokio::net::TcpListener::bind(("127.0.0.1", 0))
        .await
        .expect("listener");
    let port = listener.local_addr().expect("address").port();
    let (stop, stopped) = tokio::sync::oneshot::channel::<()>();
    let handle = tokio::spawn(async move {
        axum::serve(listener, router)
            .with_graceful_shutdown(async move {
                let _ = stopped.await;
                begin_shutdown(&state);
            })
            .await
            .expect("serve");
    });
    Server {
        port,
        stop: Some(stop),
        handle: Some(handle),
    }
}

fn find(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// Moves the complete chunks of a chunked body from raw to body; true once the last chunk arrived.
fn dechunk(raw: &mut Vec<u8>, body: &mut Vec<u8>) -> bool {
    loop {
        let Some(line_end) = find(raw, b"\r\n") else {
            return false;
        };
        let size_line = String::from_utf8_lossy(&raw[..line_end]).into_owned();
        let size = usize::from_str_radix(size_line.split(';').next().unwrap_or("").trim(), 16)
            .expect("chunk size");
        if raw.len() < line_end + 2 + size + 2 {
            return false;
        }
        body.extend_from_slice(&raw[line_end + 2..line_end + 2 + size]);
        raw.drain(..line_end + 2 + size + 2);
        if size == 0 {
            return true;
        }
    }
}

fn parse_head(head: &[u8]) -> (u16, HeaderMap) {
    let text = String::from_utf8_lossy(head).into_owned();
    let mut lines = text.split("\r\n");
    let status = lines
        .next()
        .and_then(|line| line.split(' ').nth(1))
        .and_then(|code| code.parse().ok())
        .expect("status line");
    let mut headers = HeaderMap::new();
    for line in lines {
        if let Some((name, value)) = line.split_once(':') {
            headers.append(
                HeaderName::from_bytes(name.trim().as_bytes()).expect("header name"),
                HeaderValue::from_str(value.trim()).expect("header value"),
            );
        }
    }
    (status, headers)
}

fn is_chunked(headers: &HeaderMap) -> bool {
    headers
        .get("transfer-encoding")
        .is_some_and(|value| value.as_bytes().eq_ignore_ascii_case(b"chunked"))
}

/// One request over a real connection, read to its end.
pub async fn http_request(
    port: u16,
    method: &str,
    path: &str,
    headers: &[(&str, &str)],
    body: &[u8],
) -> Res {
    let mut stream = TcpStream::connect(("127.0.0.1", port))
        .await
        .expect("connect");
    let mut head = format!(
        "{method} {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\nconnection: close\r\ncontent-length: {}\r\n",
        body.len()
    );
    for (name, value) in headers {
        head.push_str(&format!("{name}: {value}\r\n"));
    }
    head.push_str("\r\n");
    stream.write_all(head.as_bytes()).await.expect("write");
    stream.write_all(body).await.expect("write");
    let mut raw = Vec::new();
    tokio::time::timeout(Duration::from_secs(30), stream.read_to_end(&mut raw))
        .await
        .expect("a response within 30 s")
        .expect("read");
    let end = find(&raw, b"\r\n\r\n").expect("response head");
    let (status, headers) = parse_head(&raw[..end]);
    let mut rest = raw[end + 4..].to_vec();
    let body = if is_chunked(&headers) {
        let mut body = Vec::new();
        dechunk(&mut rest, &mut body);
        body
    } else {
        rest
    };
    Res {
        status,
        headers,
        body,
    }
}

/// A server-sent event stream read over a real connection.
pub struct EventStream {
    stream: TcpStream,
    raw: Vec<u8>,
    body: Vec<u8>,
    ended: bool,
}

impl EventStream {
    pub async fn open(port: u16, path: &str) -> EventStream {
        let mut stream = TcpStream::connect(("127.0.0.1", port))
            .await
            .expect("connect");
        stream.write_all(format!("GET {path} HTTP/1.1\r\nhost: 127.0.0.1:{port}\r\naccept: text/event-stream\r\n\r\n").as_bytes()).await.expect("write");
        let mut raw = Vec::new();
        let end = loop {
            if let Some(end) = find(&raw, b"\r\n\r\n") {
                break end;
            }
            let mut buffer = [0u8; 4096];
            let read = tokio::time::timeout(Duration::from_secs(10), stream.read(&mut buffer))
                .await
                .expect("a response head within 10 s")
                .expect("read");
            assert!(read > 0, "the connection closed before the response head");
            raw.extend_from_slice(&buffer[..read]);
        };
        let (status, headers) = parse_head(&raw[..end]);
        assert_eq!(status, 200);
        assert!(is_chunked(&headers), "a streamed body");
        raw.drain(..end + 4);
        let mut events = EventStream {
            stream,
            raw,
            body: Vec::new(),
            ended: false,
        };
        events.ended = dechunk(&mut events.raw, &mut events.body);
        events
    }

    /// Reads more of the body; false once it ended.
    async fn more(&mut self) -> bool {
        if self.ended {
            return false;
        }
        let mut buffer = [0u8; 4096];
        let read = tokio::time::timeout(Duration::from_secs(10), self.stream.read(&mut buffer))
            .await
            .expect("event stream data within 10 s")
            .unwrap_or(0);
        if read == 0 {
            self.ended = true;
            return false;
        }
        self.raw.extend_from_slice(&buffer[..read]);
        self.ended = dechunk(&mut self.raw, &mut self.body);
        true
    }

    /// The body data that arrives next.
    pub async fn read(&mut self) -> Option<Vec<u8>> {
        while self.body.is_empty() {
            if !self.more().await {
                return None;
            }
        }
        Some(std::mem::take(&mut self.body))
    }

    /// The next event: the text up to a blank line.
    pub async fn next_frame(&mut self) -> Option<String> {
        loop {
            if let Some(end) = find(&self.body, b"\n\n") {
                let frame = String::from_utf8_lossy(&self.body[..end]).into_owned();
                self.body.drain(..end + 2);
                return Some(frame);
            }
            if !self.more().await {
                return None;
            }
        }
    }
}
