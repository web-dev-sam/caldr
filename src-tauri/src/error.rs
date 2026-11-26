use caldr_core::NameError;
use caldr_store::StoreError;
use serde::Serialize;
use specta::Type;

/// What a command answers instead of its result; the frontend decodes it with the generated schema.
#[derive(Debug, Serialize, Type)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub(crate) enum AppError {
    InvalidName { reason: NameError },
    Storage { message: String },
    WorkerStopped,
}

impl From<NameError> for AppError {
    fn from(reason: NameError) -> Self {
        Self::InvalidName { reason }
    }
}

impl From<StoreError> for AppError {
    fn from(error: StoreError) -> Self {
        eprintln!("caldr storage: {error}");
        Self::Storage {
            message: error.to_string(),
        }
    }
}
