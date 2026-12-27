//! What the service refuses before anything changes: foreign pages, unreadable bodies and queries, unknown routes.
use super::*;

async fn rejects_before_a_rest_or_mcp_write(headers: &[(&str, &str)], code: &str) {
    let app = TestApp::open();
    let mut rest_headers = vec![("content-type", "application/json")];
    rest_headers.extend_from_slice(headers);
    let rest = app
        .inject(
            "POST",
            "/api/projects",
            &rest_headers,
            json!({ "name": "Rejected" }).to_string(),
        )
        .await;
    assert_eq!(rest.status, 403);
    assert_match(&rest.json(), &json!({ "error": { "code": code } }));
    let mut mcp_headers = MCP_HEADERS.to_vec();
    mcp_headers.extend_from_slice(headers);
    let mcp = app.mcp(&mcp_headers, json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": "create_project", "arguments": { "name": "Rejected" } } })).await;
    assert_eq!(mcp.status, 403);
    assert_match(&mcp.json(), &json!({ "error": { "code": code } }));
    let stop = app
        .inject("POST", "/api/mcp/stop", headers, Vec::new())
        .await;
    assert_eq!(stop.status, 403);
    assert_match(&stop.json(), &json!({ "error": { "code": code } }));
    assert_match(
        &status(&app).await,
        &json!({ "running": true, "requests": 0 }),
    );
    let projects = app.get("/api/projects").await;
    assert_json_eq(&projects.json(), &json!([]));
}

#[tokio::test]
async fn rejects_host_denied_before_a_rest_or_mcp_write() {
    rejects_before_a_rest_or_mcp_write(&[("host", "attacker.example")], "HOST_DENIED").await;
}

#[tokio::test]
async fn rejects_origin_denied_before_a_rest_or_mcp_write() {
    rejects_before_a_rest_or_mcp_write(&[("origin", "https://attacker.example")], "ORIGIN_DENIED")
        .await;
}

#[tokio::test]
async fn rejects_origin_denied_for_a_null_origin_before_a_rest_or_mcp_write() {
    rejects_before_a_rest_or_mcp_write(&[("origin", "null")], "ORIGIN_DENIED").await;
}

#[tokio::test]
async fn rejects_repeated_search_parameters_and_unknown_asset_types_as_invalid_input() {
    let app = TestApp::open();
    let (project, detail) = setup(&app).await;
    for query in [
        "q=a&q=b".to_string(),
        "type=other".into(),
        format!("projectId={}", project.id),
    ] {
        let response = app
            .get(&format!("/api/assets?projectId={}&{query}", project.id))
            .await;
        assert_eq!(response.status, 400, "{query}");
        assert_eq!(response.json()["error"]["code"], "INVALID_INPUT");
    }
    let valid = app
        .get(&format!(
            "/api/assets?projectId={}&q=Knight&type=",
            project.id
        ))
        .await;
    assert_eq!(valid.status, 200);
    assert_eq!(ids(&valid.json()), [json!(detail.asset.id)]);
}

#[tokio::test]
async fn returns_a_client_error_for_malformed_json_without_changing_stored_projects() {
    let app = TestApp::open();
    let response = app
        .inject(
            "POST",
            "/api/projects",
            &[("content-type", "application/json")],
            "{bad-json",
        )
        .await;
    assert_eq!(response.status, 400);
    assert_eq!(response.json()["error"]["code"], "INVALID_REQUEST");
    assert_json_eq(&app.get("/api/projects").await.json(), &json!([]));
}

#[tokio::test]
async fn unreadable_bodies_and_unknown_routes_answer_errors_in_the_services_own_shape() {
    let app = TestApp::open();
    let json = ("content-type", "application/json");
    let large = format!("{{\"name\":\"{}\"}}", "x".repeat(17 * 1024 * 1024));
    for (method, url, headers, body, status, code) in [
        (
            "POST",
            "/api/projects",
            vec![json],
            "",
            400,
            "INVALID_REQUEST",
        ),
        (
            "POST",
            "/api/projects",
            vec![json],
            large.as_str(),
            413,
            "INVALID_REQUEST",
        ),
        (
            "POST",
            "/api/projects",
            vec![("content-type", "text/plain")],
            "{}",
            415,
            "INVALID_REQUEST",
        ),
        (
            "POST",
            "/api/projects",
            vec![],
            "{}",
            415,
            "INVALID_REQUEST",
        ),
        (
            "POST",
            "/api/projects/import",
            vec![],
            "{}",
            415,
            "INVALID_REQUEST",
        ),
        (
            "POST",
            "/api/projects",
            vec![json],
            "[]",
            400,
            "INVALID_INPUT",
        ),
        ("GET", "/api/nothing", vec![], "", 404, "NOT_FOUND"),
        (
            "PUT",
            "/api/projects",
            vec![json],
            "{}",
            405,
            "METHOD_NOT_ALLOWED",
        ),
    ] {
        let response = app.inject(method, url, &headers, body).await;
        assert_eq!(response.status, status, "{method} {url} {headers:?}");
        assert_json_eq(
            &response.json(),
            &json!({ "error": { "code": code, "message": ANY_STRING } }),
        );
    }
    assert_json_eq(&app.get("/api/projects").await.json(), &json!([]));
}

#[tokio::test]
async fn an_error_names_the_path_what_was_expected_and_what_came() {
    let app = TestApp::open();
    let response = app
        .post(
            "/api/projects",
            json!({ "name": " ", "preset": "32-bit", "size": 1 }),
        )
        .await;
    assert_eq!(response.status, 400);
    let message = r#"name: expected text of 1 to 160 characters, received 0 characters; preset: expected one of "1-bit", "game-boy", "8-bit", "16-bit", received "32-bit"; unknown field "size""#;
    assert_json_eq(
        &response.json(),
        &json!({ "error": { "code": "INVALID_INPUT", "message": message } }),
    );
}

#[tokio::test]
async fn lists_only_limits_that_tell_an_agent_something() {
    let app = TestApp::open();
    let listed = app.rpc("tools/list", json!({}), 1).await;
    let schema = |name: &str| {
        let tools = listed["tools"].as_array().unwrap();
        let tool = tools.iter().find(|tool| tool["name"] == name).unwrap();
        tool["inputSchema"]["properties"].clone()
    };
    let read = schema("read_pixels");
    assert_json_eq(&read["assetId"], &json!({ "type": "string" }));
    assert_json_eq(
        &read["rect"]["properties"],
        &json!({
            "x": { "type": "integer", "minimum": 0 }, "y": { "type": "integer", "minimum": 0 },
            "width": { "type": "integer", "minimum": 1 }, "height": { "type": "integer", "minimum": 1 },
        }),
    );
    assert_match(
        &schema("create_project")["name"],
        &json!({ "minLength": 1, "maxLength": 160 }),
    );
    // What is not listed is still checked.
    let error = invalid_input(&app, "read_pixels", json!({ "assetId": "a".repeat(101) })).await;
    assert!(error.contains("text of 1 to 100 characters"), "{error}");
}
