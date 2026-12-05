use emc_pipeline::{
    DeterministicEmbeddingProvider, EmbeddingProvider, GeminiEmbeddingProvider, LlmGateway,
    MockLlm, PipelineOrchestrator, RealLlmGateway, RemoteLlmBackend, StageArtifactCache,
};
use emc_server::{
    config::AppConfig, init_redacted_tracing, routes::build_router, run_demo_loop, state::AppState,
};
use std::sync::Arc;
use tokio::net::TcpListener;

fn build_orchestrator_from_config(cfg: &AppConfig) -> PipelineOrchestrator {
    let provider = cfg.llm_provider.to_ascii_lowercase();
    if provider == "mock" {
        tracing::info!("AI provider: mock (deterministic key-free mode)");
        return PipelineOrchestrator::default();
    }

    let openai_key = std::env::var("OPENAI_API_KEY")
        .ok()
        .filter(|s| !s.is_empty());
    let gemini_key = std::env::var("GEMINI_API_KEY")
        .ok()
        .filter(|s| !s.is_empty())
        .or_else(|| {
            std::env::var("GOOGLE_API_KEY")
                .ok()
                .filter(|s| !s.is_empty())
        });

    let chosen: Option<(RemoteLlmBackend, Option<String>)> = match provider.as_str() {
        "openai" | "chatgpt" => cfg.llm_api_key.clone().or(openai_key).map(|api_key| {
            let base_url = std::env::var("EMC_OPENAI_BASE_URL")
                .unwrap_or_else(|_| "https://api.openai.com/v1".to_string());
            (
                RemoteLlmBackend::OpenAi {
                    api_key,
                    base_url,
                    model: cfg.llm_large_model.clone(),
                },
                gemini_key,
            )
        }),
        "gemini" => cfg
            .llm_api_key
            .clone()
            .or(gemini_key.clone())
            .map(|api_key| {
                let emb_key = api_key.clone();
                (
                    RemoteLlmBackend::Gemini {
                        api_key,
                        model: cfg.llm_large_model.clone(),
                        thinking_level: Some(cfg.gemini_thinking_level.clone()),
                    },
                    Some(emb_key),
                )
            }),
        "auto" => {
            if let Some(api_key) = openai_key {
                let base_url = std::env::var("EMC_OPENAI_BASE_URL")
                    .unwrap_or_else(|_| "https://api.openai.com/v1".to_string());
                Some((
                    RemoteLlmBackend::OpenAi {
                        api_key,
                        base_url,
                        model: cfg.llm_large_model.clone(),
                    },
                    gemini_key,
                ))
            } else if let Some(api_key) = gemini_key.or_else(|| cfg.llm_api_key.clone()) {
                let emb_key = api_key.clone();
                Some((
                    RemoteLlmBackend::Gemini {
                        api_key,
                        model: cfg.llm_large_model.clone(),
                        thinking_level: Some(cfg.gemini_thinking_level.clone()),
                    },
                    Some(emb_key),
                ))
            } else {
                None
            }
        }
        _ => None,
    };

    if let Some((backend, emb_gemini_key)) = chosen {
        tracing::info!(
            provider = backend.provider_name(),
            model = backend.model_name(),
            "AI provider enabled for live PDF summarization and quiz generation"
        );
        let llm: Arc<dyn LlmGateway> = Arc::new(RealLlmGateway::new(backend));
        let embedder: Arc<dyn EmbeddingProvider> = match emb_gemini_key {
            Some(k) => Arc::new(GeminiEmbeddingProvider::new(k)),
            None => Arc::new(DeterministicEmbeddingProvider),
        };
        PipelineOrchestrator::new(llm, embedder, StageArtifactCache::new())
    } else {
        tracing::warn!("No OPENAI_API_KEY or GEMINI_API_KEY found; falling back to local MockLlm");
        PipelineOrchestrator::new(
            Arc::new(MockLlm::new()),
            Arc::new(DeterministicEmbeddingProvider),
            StageArtifactCache::new(),
        )
    }
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    init_redacted_tracing();
    if std::env::args().any(|a| a == "--demo") {
        return run_demo_loop().await;
    }

    let cfg = AppConfig::from_env();
    cfg.validate_for_startup()
        .map_err(|msg| anyhow::anyhow!("Invalid production configuration: {msg}"))?;
    let bind_addr = cfg.bind_addr.clone();
    let orchestrator = build_orchestrator_from_config(&cfg);
    let state = AppState::new(cfg, orchestrator);
    let app = build_router(state);
    let listener = TcpListener::bind(&bind_addr).await?;
    tracing::info!(bind_addr = %bind_addr, "E-Minecraft backend server listening");
    axum::serve(listener, app).await?;
    Ok(())
}
