//! Typed API client (`emc-core` DTOs only), authenticated SSE reader, and IndexedDB persistence.

pub mod api;
pub mod idb;
pub mod local_backend;
pub mod sse;

pub use api::{ApiClient, ApiError, ManifestFetchResult, UploadOutcome};
pub use idb::idb_put_async;
#[cfg(target_arch = "wasm32")]
pub use sse::stream_authenticated_sse;
pub use sse::{SseFrame, SseFrameParser};
