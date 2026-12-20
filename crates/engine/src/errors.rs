use std::fmt;

/// An expected, user-facing error with a stable code. `operation_index` names the entry of a rejected batch.
#[derive(Clone, Debug, PartialEq)]
pub struct AppError {
    pub code: String,
    pub message: String,
    pub status: u16,
    pub operation_index: Option<usize>,
}

impl AppError {
    /// A client error (HTTP 400), the status of every engine failure.
    pub fn new(code: impl Into<String>, message: impl Into<String>) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            status: 400,
            operation_index: None,
        }
    }

    pub fn with_status(code: impl Into<String>, message: impl Into<String>, status: u16) -> Self {
        Self {
            code: code.into(),
            message: message.into(),
            status,
            operation_index: None,
        }
    }

    /// Names the failing entry of a batch: the message gains an `operations[i] (op): ` prefix.
    pub fn at_operation(mut self, index: usize, op: Option<&str>) -> Self {
        let place = match op {
            Some(op) => format!("operations[{index}] ({op})"),
            None => format!("operations[{index}]"),
        };
        self.message = format!("{place}: {}", self.message);
        self.operation_index = Some(index);
        self
    }
}

impl fmt::Display for AppError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.code, self.message)
    }
}

impl std::error::Error for AppError {}

/// Fails with `code` and `message` unless `condition` holds.
pub fn require(
    condition: bool,
    code: &str,
    message: impl FnOnce() -> String,
) -> Result<(), AppError> {
    if condition {
        Ok(())
    } else {
        Err(AppError::new(code, message()))
    }
}

pub type AppResult<T> = Result<T, AppError>;
