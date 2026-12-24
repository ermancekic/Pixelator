//! What routes take and answer: JSON checked against a schema, and errors in one shape.
use axum::body::Bytes;
use axum::extract::rejection::BytesRejection;
use axum::extract::{FromRequest, FromRequestParts, Request};
use axum::http::request::Parts;
use axum::http::{HeaderMap, Method, StatusCode, Uri, header};
use axum::response::{IntoResponse, Response};
use pixelator_engine::AppError;
use serde::Serialize;
use serde_json::{Value, json};

use super::blocking;
use crate::contracts::{self, Input};
use crate::errors::{for_client, internal};

pub const JSON_TYPE: &str = "application/json; charset=utf-8";

/// A value as a JSON answer.
pub struct Json<T>(pub T);

impl<T: Serialize> IntoResponse for Json<T> {
    fn into_response(self) -> Response {
        match serde_json::to_vec(&self.0) {
            Ok(text) => ([(header::CONTENT_TYPE, JSON_TYPE)], text).into_response(),
            Err(error) => ApiError(internal(error)).into_response(),
        }
    }
}

/// A failed request: {error: {code, message, operationIndex?}} with the error's status.
pub struct ApiError(pub AppError);

impl From<AppError> for ApiError {
    fn from(error: AppError) -> Self {
        ApiError(error)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let error = for_client(self.0);
        let status =
            StatusCode::from_u16(error.status).unwrap_or(StatusCode::INTERNAL_SERVER_ERROR);
        let mut body = json!({ "code": error.code, "message": error.message });
        if let Some(index) = error.operation_index {
            body["operationIndex"] = json!(index);
        }
        (status, Json(json!({ "error": body }))).into_response()
    }
}

pub async fn not_found(method: Method, uri: Uri) -> ApiError {
    let message = format!("Route {method} {} was not found.", uri.path());
    ApiError(AppError::with_status("NOT_FOUND", message, 404))
}

pub async fn method_not_allowed(method: Method, uri: Uri) -> ApiError {
    let message = format!("{} does not take {method} requests.", uri.path());
    ApiError(AppError::with_status("METHOD_NOT_ALLOWED", message, 405))
}

/// A body that is no JSON (400) or does not say that it is (415).
pub fn unreadable(status: u16) -> AppError {
    AppError::with_status(
        "INVALID_REQUEST",
        "The request could not be read. Check the JSON and Content-Type.",
        status,
    )
}

/// Why a body did not arrive in full.
pub fn body_error(rejection: BytesRejection) -> AppError {
    if rejection.status() == StatusCode::PAYLOAD_TOO_LARGE {
        return AppError::with_status(
            "INVALID_REQUEST",
            "The request exceeds the size limit of 16 MB.",
            413,
        );
    }
    unreadable(400)
}

/// Whether a request says that its body is JSON.
pub fn is_json(headers: &HeaderMap) -> bool {
    let essence = headers
        .get(header::CONTENT_TYPE)
        .and_then(|value| value.to_str().ok())
        .and_then(|value| value.split(';').next())
        .map(|essence| essence.trim().to_ascii_lowercase());
    essence.is_some_and(|essence| essence == "application/json" || essence.ends_with("+json"))
}

pub fn read_json(text: &[u8]) -> Result<Value, AppError> {
    serde_json::from_slice(text).map_err(|_| unreadable(400))
}

/// The text of a JSON body, for a route that reads it in its own way.
pub struct JsonText(pub Bytes);

impl<S: Send + Sync> FromRequest<S> for JsonText {
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, ApiError> {
        if !is_json(request.headers()) {
            return Err(unreadable(415).into());
        }
        let text = Bytes::from_request(request, state)
            .await
            .map_err(body_error)?;
        Ok(JsonText(text))
    }
}

/// A JSON body as the request type T.
pub struct Body<T>(pub T);

impl<S: Send + Sync, T: Input + Send + 'static> FromRequest<S> for Body<T> {
    type Rejection = ApiError;

    async fn from_request(request: Request, state: &S) -> Result<Self, ApiError> {
        let JsonText(text) = JsonText::from_request(request, state).await?;
        let input = blocking(move || contracts::parse(&read_json(&text)?)).await?;
        Ok(Body(input))
    }
}

/// The query of a URL as the request type T.
pub struct Query<T>(pub T);

impl<S: Send + Sync, T: Input> FromRequestParts<S> for Query<T> {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, _: &S) -> Result<Self, ApiError> {
        let query = parts.uri.query().unwrap_or("");
        Ok(Query(contracts::parse_query(query)?))
    }
}
