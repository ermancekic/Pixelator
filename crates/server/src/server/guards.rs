//! Only local access, and only from the editor's own pages.
use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};
use pixelator_engine::AppError;

use super::Shared;
use super::answers::ApiError;

/// Refuses other hosts, which a rebound DNS name would use, and other websites.
pub async fn local_only(State(state): State<Shared>, request: Request, next: Next) -> Response {
    match check(request.headers(), state.port) {
        Ok(()) => next.run(request).await,
        Err(error) => ApiError(error).into_response(),
    }
}

fn check(headers: &HeaderMap, port: u16) -> Result<(), AppError> {
    let text = |name: HeaderName| headers.get(name).map(|value| value.to_str().unwrap_or(""));
    let host = text(header::HOST).unwrap_or("");
    // An IPv6 address has colons of its own inside brackets.
    let name = match host.split_once(']') {
        Some((address, _)) => &host[..=address.len()],
        None => host.split(':').next().unwrap_or(""),
    };
    if !["127.0.0.1", "localhost", "[::1]"].contains(&name) {
        return Err(AppError::with_status(
            "HOST_DENIED",
            "Only local access is allowed.",
            403,
        ));
    }
    let Some(origin) = text(header::ORIGIN) else {
        return Ok(());
    };
    let known = origin.strip_prefix("http://").is_some_and(|address| {
        // Browsers leave out port 80. The second port is Vite's, which serves the editor during development.
        let (name, from) = address.split_once(':').unwrap_or((address, "80"));
        ["127.0.0.1", "localhost"].contains(&name)
            && [port, 5173].iter().any(|known| from == known.to_string())
    });
    if known {
        return Ok(());
    }
    Err(AppError::with_status(
        "ORIGIN_DENIED",
        "This browser origin is not allowed.",
        403,
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn takes_only_the_editors_own_origins() {
        let allowed = |origin: &'static str, port| {
            let mut headers = HeaderMap::new();
            headers.insert(header::HOST, "localhost".parse().unwrap());
            headers.insert(header::ORIGIN, origin.parse().unwrap());
            check(&headers, port).is_ok()
        };
        assert!(allowed("http://127.0.0.1:4317", 4317));
        assert!(allowed("http://localhost:5173", 4317));
        assert!(allowed("http://localhost", 80));
        for other in [
            "http://localhost",
            "http://localhost:4318",
            "https://localhost:4317",
            "http://localhost:4317.example",
            "http://localhost.example:4317",
            "null",
        ] {
            assert!(!allowed(other, 4317), "{other}");
        }
    }
}
