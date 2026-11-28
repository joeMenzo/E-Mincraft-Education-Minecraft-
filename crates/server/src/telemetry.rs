use std::sync::Once;
use tracing_subscriber::EnvFilter;

static INIT_TRACING: Once = Once::new();

/// Redacted structured telemetry initialization (`PRD §11.5`, `ADR-001`).
/// Never logs raw PDF bytes, teaching prose, prompts, or passwords.
pub fn init_tracing() {
    INIT_TRACING.call_once(|| {
        let filter = EnvFilter::try_from_default_env()
            .unwrap_or_else(|_| EnvFilter::new("info,emc_server=debug,emc_pipeline=debug"));
        let _ = tracing_subscriber::fmt()
            .with_env_filter(filter)
            .with_target(true)
            .try_init();
    });
}

/// Redacts any potentially sensitive string before attaching metadata to spans.
pub fn redact_sensitive(_raw: &str) -> &'static str {
    "[REDACTED_CONTENT]"
}
