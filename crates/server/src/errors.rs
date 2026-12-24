//! Unexpected failures such as SQLite, I/O or a corrupt row: what the caller gets, the log keeps and clients see.
use pixelator_engine::AppError;

const PUBLIC_MESSAGE: &str = "An internal error occurred. Details are in the server log.";

/// An unexpected failure with its detail, which only the log may show.
pub fn internal(error: impl std::fmt::Display) -> AppError {
    AppError::with_status("INTERNAL_ERROR", error.to_string(), 500)
}

/// An error as clients may see it: the detail of an unexpected failure goes to the log.
pub fn for_client(error: AppError) -> AppError {
    if error.status < 500 {
        return error;
    }
    if error.message != PUBLIC_MESSAGE {
        eprintln!("pixelator: {error}");
    }
    internal(PUBLIC_MESSAGE)
}
