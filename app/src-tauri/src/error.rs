//! The single error type the frontend receives from commands.

#[derive(serde::Serialize, Debug)]
#[serde(rename_all = "camelCase")]
pub struct CommandError {
    pub code: myshared_core::ErrorCode,
    pub message: String,
}

impl From<myshared_core::CoreError> for CommandError {
    fn from(e: myshared_core::CoreError) -> Self {
        CommandError {
            code: e.code(),
            message: e.to_string(),
        }
    }
}
