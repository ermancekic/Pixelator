//! MCP over HTTP: sessions of agents, their expiry, the statistics and the switch in the editor.
use super::*;

/// The headers of an initialized MCP session.
struct Session(Vec<(String, String)>);

impl Session {
    fn headers(&self) -> Vec<(&str, &str)> {
        self.0
            .iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect()
    }

    /// The headers of a DELETE, which sends no body.
    fn without_content_type(&self) -> Vec<(&str, &str)> {
        self.headers()
            .into_iter()
            .filter(|(name, _)| *name != "content-type")
            .collect()
    }
}

async fn connect(app: &TestApp, name: &str, protocol_version: &str) -> Session {
    let response = app
        .mcp(&MCP_HEADERS, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": protocol_version, "capabilities": {}, "clientInfo": { "name": name, "version": "1.0.0" } } }))
        .await;
    assert_eq!(response.status, 200, "{}", response.text());
    assert!(
        response.json().get("error").is_none(),
        "{}",
        response.text()
    );
    let session_id = response
        .header("mcp-session-id")
        .expect("an MCP session ID");
    assert_eq!(
        response.json()["result"]["protocolVersion"],
        protocol_version
    );
    Session(vec![
        ("accept".into(), MCP_HEADERS[0].1.into()),
        ("content-type".into(), MCP_HEADERS[1].1.into()),
        ("mcp-protocol-version".into(), protocol_version.into()),
        ("mcp-session-id".into(), session_id),
    ])
}

/// The store is only busy on this thread, and the request waits for it on another.
#[allow(clippy::await_holding_lock)]
#[tokio::test]
async fn a_client_that_goes_away_during_a_request_no_longer_counts_as_active() {
    let app = TestApp::open();
    let session = connect(&app, "claude-code", "2025-11-25").await;
    let body = json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "list_projects" } }).to_string();
    {
        let _busy = app.state.store();
        let headers = session.headers();
        let request = app.inject("POST", "/mcp", &headers, body.clone());
        let answered = tokio::time::timeout(std::time::Duration::from_millis(100), request);
        assert!(answered.await.is_err());
    }
    let status = app.get("/api/mcp/status").await.json();
    assert_match(&status, &json!({ "activeRequests": 0 }));
    // Idle again, so the session expires after its five minutes.
    app.state.set_clock(Some(4_102_444_800_000));
    let late = app.inject("POST", "/mcp", &session.headers(), body).await;
    assert_eq!(late.status, 404);
}

#[tokio::test]
async fn tracks_claude_codex_and_antigravity_independently_including_multiple_sessions_and_explicit_disconnects()
 {
    let app = TestApp::open();
    let claude = connect(&app, "claude-code", LATEST).await;
    let codex = connect(&app, "codex-mcp-client", LATEST).await;
    let second_codex = connect(&app, "Codex Desktop", LATEST).await;
    let antigravity = connect(&app, "Antigravity IDE", LATEST).await;
    assert_json_eq(
        &status(&app).await["agents"],
        &json!({
            "claude": { "connected": true, "sessions": 1, "lastSeenAt": ANY_STRING },
            "codex": { "connected": true, "sessions": 2, "lastSeenAt": ANY_STRING },
            "antigravity": { "connected": true, "sessions": 1, "lastSeenAt": ANY_STRING },
        }),
    );
    let initialized = app
        .mcp(
            &codex.headers(),
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        )
        .await;
    assert_eq!(initialized.status, 202);
    let tools = app
        .mcp(
            &codex.headers(),
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list", "params": {} }),
        )
        .await;
    assert_eq!(tools.status, 200, "{}", tools.text());
    assert!(count(&tools.json()["result"]["tools"]) > 0);
    assert_eq!(
        app.inject("DELETE", "/mcp", &codex.without_content_type(), Vec::new())
            .await
            .status,
        200
    );
    assert_match(
        &status(&app).await["agents"]["codex"],
        &json!({ "connected": true, "sessions": 1 }),
    );
    assert_eq!(
        app.inject(
            "DELETE",
            "/mcp",
            &second_codex.without_content_type(),
            Vec::new()
        )
        .await
        .status,
        200
    );
    let disconnected = status(&app).await["agents"].clone();
    assert_match(
        &disconnected["codex"],
        &json!({ "connected": false, "sessions": 0, "lastSeenAt": ANY_STRING }),
    );
    assert_eq!(disconnected["claude"]["connected"], true);
    assert_eq!(disconnected["antigravity"]["connected"], true);
    assert_eq!(
        app.inject(
            "DELETE",
            "/mcp",
            &antigravity.without_content_type(),
            Vec::new()
        )
        .await
        .status,
        200
    );
    assert_match(
        &status(&app).await["agents"]["antigravity"],
        &json!({ "connected": false, "sessions": 0, "lastSeenAt": ANY_STRING }),
    );
    assert_eq!(
        stop(&app).await.json()["agents"]["claude"]["connected"],
        false
    );
    start(&app).await;
    assert_eq!(status(&app).await["agents"]["claude"]["connected"], false);
    assert_eq!(
        app.mcp(
            &claude.headers(),
            json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/list" })
        )
        .await
        .status,
        404
    );
}

async fn serves_workflow_resources_and_png_images_to_antigravity_over_mcp(protocol_version: &str) {
    let app = TestApp::open();
    let (_, detail) = setup(&app).await;
    let session = connect(&app, "antigravity", protocol_version).await;
    let headers = session.headers();
    let initialized = app
        .mcp(
            &headers,
            json!({ "jsonrpc": "2.0", "method": "notifications/initialized" }),
        )
        .await;
    assert_eq!(initialized.status, 202);
    let tools = app
        .mcp(
            &headers,
            json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" }),
        )
        .await
        .json();
    let names = tools["result"]["tools"]
        .as_array()
        .unwrap()
        .iter()
        .map(|tool| text(&tool["name"]).to_string())
        .collect::<Vec<_>>();
    assert!(
        names.iter().any(|name| name == "get_workflow")
            && names.iter().any(|name| name == "inspect_asset"),
        "{names:?}"
    );
    let workflow = app.mcp(&headers, json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "get_workflow", "arguments": {} } })).await.json();
    assert_ne!(workflow["result"]["isError"], json!(true));
    let content =
        serde_json::from_str::<Value>(text(&workflow["result"]["content"][0]["text"])).unwrap();
    assert_eq!(content["artistGuide"]["uri"], "pixelator://artist-guide");
    let resource = app.mcp(&headers, json!({ "jsonrpc": "2.0", "id": 4, "method": "resources/read", "params": { "uri": "pixelator://workflow" } })).await.json();
    let contents = &resource["result"]["contents"][0];
    assert_eq!(contents["uri"], "pixelator://workflow");
    assert!(text(&contents["text"]).contains("Pixel Artist"));
    let inspected = app
        .mcp(&headers, json!({ "jsonrpc": "2.0", "id": 5, "method": "tools/call", "params": { "name": "inspect_asset", "arguments": { "assetId": detail.asset.id, "scale": 1 } } }))
        .await
        .json();
    assert_ne!(inspected["result"]["isError"], json!(true));
    let image = inspected["result"]["content"]
        .as_array()
        .unwrap()
        .iter()
        .find(|content| content["type"] == "image")
        .expect("image content");
    assert_eq!(image["mimeType"], "image/png");
    let png = read_png(&from_base64(text(&image["data"])));
    assert_eq!((png.width, png.height), (8, 8));
    assert_match(
        &status(&app).await["agents"]["antigravity"],
        &json!({ "connected": true, "sessions": 1 }),
    );
    stop(&app).await;
    assert_match(
        &status(&app).await["agents"]["antigravity"],
        &json!({ "connected": false, "sessions": 0 }),
    );
}

#[tokio::test]
async fn serves_workflow_resources_and_png_images_to_antigravity_over_mcp_2024_11_05() {
    serves_workflow_resources_and_png_images_to_antigravity_over_mcp("2024-11-05").await;
}

#[tokio::test]
async fn serves_workflow_resources_and_png_images_to_antigravity_over_mcp_2025_03_26() {
    serves_workflow_resources_and_png_images_to_antigravity_over_mcp("2025-03-26").await;
}

#[tokio::test]
async fn serves_workflow_resources_and_png_images_to_antigravity_over_mcp_2025_06_18() {
    serves_workflow_resources_and_png_images_to_antigravity_over_mcp("2025-06-18").await;
}

#[tokio::test]
async fn expires_idle_client_sessions_and_refreshes_the_timeout_on_subsequent_requests() {
    let app = TestApp::open();
    let start = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap()
        .as_millis() as i64;
    app.state.set_clock(Some(start));
    let headers = connect(&app, "codex_cli_rs", LATEST).await;
    app.state.set_clock(Some(start + 299_000));
    assert_eq!(status(&app).await["agents"]["codex"]["connected"], true);
    app.mcp(
        &headers.headers(),
        json!({ "jsonrpc": "2.0", "id": 2, "method": "ping" }),
    )
    .await;
    app.state.set_clock(Some(start + 598_000));
    assert_eq!(status(&app).await["agents"]["codex"]["connected"], true);
    app.state.set_clock(Some(start + 599_000));
    assert_match(
        &status(&app).await["agents"]["codex"],
        &json!({ "connected": false, "sessions": 0 }),
    );
    assert_eq!(
        app.mcp(
            &headers.headers(),
            json!({ "jsonrpc": "2.0", "id": 3, "method": "ping" })
        )
        .await
        .status,
        404
    );
    app.state.set_clock(None);
}

#[tokio::test]
async fn does_not_mark_an_unknown_client_or_a_rejected_initialization_as_a_supported_agent() {
    let app = TestApp::open();
    connect(&app, "another-client", LATEST).await;
    app.mcp(&MCP_HEADERS, json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "clientInfo": { "name": "claude-code" } } })).await;
    assert_json_eq(
        &status(&app).await["agents"],
        &json!({
            "claude": { "connected": false, "sessions": 0, "lastSeenAt": null }, "codex": { "connected": false, "sessions": 0, "lastSeenAt": null },
            "antigravity": { "connected": false, "sessions": 0, "lastSeenAt": null },
        }),
    );
}

#[tokio::test]
async fn reads_only_the_version_and_the_name_of_a_client_and_leaves_the_rest_alone() {
    let app = TestApp::open();
    let params = json!({
        "protocolVersion": "2025-06-18",
        "capabilities": { "experimental": { "foo": true }, "roots": "yes" },
        "clientInfo": { "name": "claude-code", "icons": 5 },
    });
    let opened = app
        .mcp(
            &MCP_HEADERS,
            json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": params }),
        )
        .await;
    assert_eq!(opened.status, 200, "{}", opened.text());
    assert_eq!(
        opened.json()["result"]["protocolVersion"],
        json!("2025-06-18")
    );
    assert!(opened.header("mcp-session-id").is_some());
    assert_match(
        &status(&app).await["agents"]["claude"],
        &json!({ "connected": true, "sessions": 1 }),
    );
}

/// The next MCP status the editor's event stream delivers.
async fn next_status(events: &mut EventStream) -> Value {
    loop {
        let frame = events
            .next_frame()
            .await
            .expect("Event stream closed before status arrived");
        if let Some(data) = frame.strip_prefix("data: ") {
            let event: Value = serde_json::from_str(data).unwrap();
            assert_eq!(event["type"], "mcp");
            return event["status"].clone();
        }
    }
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn streams_the_initial_status_in_flight_requests_and_start_stop_changes_to_the_editor() {
    let app = TestApp::open();
    let server = app.listen().await;
    let mut events = EventStream::open(server.port, "/api/events").await;
    assert_match(
        &next_status(&mut events).await,
        &json!({ "running": true, "requests": 0, "activeRequests": 0 }),
    );
    app.rpc("tools/list", json!({}), 1).await;
    assert_match(
        &next_status(&mut events).await,
        &json!({ "requests": 1, "activeRequests": 1 }),
    );
    assert_match(
        &next_status(&mut events).await,
        &json!({ "requests": 1, "activeRequests": 0 }),
    );
    stop(&app).await;
    assert_match(
        &next_status(&mut events).await,
        &json!({ "running": false }),
    );
    start(&app).await;
    assert_match(
        &next_status(&mut events).await,
        &json!({ "running": true, "requests": 1 }),
    );
    drop(events);
    server.close().await;
}

#[tokio::test]
async fn reports_real_request_statistics_and_stops_mcp_without_stopping_the_editor_or_losing_data()
{
    let app = TestApp::open();
    let (project, _) = setup(&app).await;
    let initial_response = app.get("/api/mcp/status").await;
    assert_eq!(
        initial_response.header("cache-control").as_deref(),
        Some("no-store")
    );
    assert_json_eq(
        &initial_response.json(),
        &json!({
            "running": true, "endpoint": "http://127.0.0.1:4317/mcp", "startedAt": ANY_STRING, "requests": 0, "toolCalls": 0, "activeRequests": 0, "lastRequestAt": null,
            "agents": { "claude": { "connected": false, "sessions": 0, "lastSeenAt": null }, "codex": { "connected": false, "sessions": 0, "lastSeenAt": null }, "antigravity": { "connected": false, "sessions": 0, "lastSeenAt": null } },
        }),
    );
    app.rpc("tools/list", json!({}), 1).await;
    app.rpc(
        "tools/call",
        json!({ "name": "list_projects", "arguments": {} }),
        1,
    )
    .await;
    let before_stop = status(&app).await;
    assert_match(
        &before_stop,
        &json!({ "running": true, "requests": 2, "toolCalls": 1, "activeRequests": 0, "lastRequestAt": ANY_STRING }),
    );

    let stopped = stop(&app).await;
    assert_eq!(stopped.status, 200);
    assert_json_eq(
        &stopped.json(),
        &merged(before_stop, json!({ "running": false, "startedAt": null })),
    );
    let blocked = app.mcp(&MCP_HEADERS, json!({ "jsonrpc": "2.0", "id": 42, "method": "tools/call", "params": { "name": "create_project", "arguments": { "name": "Blocked" } } })).await;
    assert_eq!(blocked.status, 503);
    assert_match(
        &blocked.json(),
        &json!({ "jsonrpc": "2.0", "id": 42, "error": { "code": -32000 } }),
    );
    assert_json_eq(
        &app.get("/api/projects").await.json(),
        &json!([json_of(&project)]),
    );
    assert_eq!(app.get("/api/health").await.status, 200);
    assert_json_eq(&stop(&app).await.json(), &stopped.json());

    let restarted = start(&app).await;
    assert_eq!(restarted.status, 200);
    assert_match(
        &restarted.json(),
        &json!({ "running": true, "startedAt": ANY_STRING, "requests": 2, "toolCalls": 1 }),
    );
    assert_json_eq(&start(&app).await.json(), &restarted.json());
    app.rpc(
        "tools/call",
        json!({ "name": "list_projects", "arguments": {} }),
        1,
    )
    .await;
    assert_match(
        &status(&app).await,
        &json!({ "running": true, "requests": 3, "toolCalls": 2, "activeRequests": 0 }),
    );
    assert_eq!(
        app.inject("POST", "/api/mcp/restart", &[], Vec::new())
            .await
            .status,
        400
    );
    assert_match(
        &status(&app).await,
        &json!({ "running": true, "requests": 3 }),
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn shuts_down_with_an_open_editor_event_stream_instead_of_waiting_for_the_browser_to_disconnect()
 {
    let app = TestApp::open();
    let server = app.listen().await;
    let mut events = EventStream::open(server.port, "/api/events").await;
    events.read().await.expect("the first event");
    let closed = tokio::time::timeout(Duration::from_millis(1500), server.close()).await;
    assert!(
        closed.is_ok(),
        "the server waited for the open event stream"
    );
    drop(events);
}
