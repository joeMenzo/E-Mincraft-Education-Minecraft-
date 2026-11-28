//! `emc-pipeline`: 11-stage transformation pipeline, LLM gateway, 4 verification gates, and Two-Phase Spawn-First SSE orchestrator.

pub mod ai_llm;
pub mod embeddings;
pub mod gates;
pub mod llm;
pub mod orchestrator;
pub mod prompts;

pub use ai_llm::*;
pub use embeddings::*;
pub use gates::*;
pub use llm::*;
pub use orchestrator::*;
pub use prompts::*;
