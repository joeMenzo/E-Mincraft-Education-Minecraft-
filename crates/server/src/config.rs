use std::env;

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub env_name: String,
    pub bind_addr: String,
    pub public_base_url: String,
    pub jwt_secret: String,
    pub master_kek: [u8; 32],
    pub llm_provider: String,
    pub llm_api_key: Option<String>,
    pub llm_large_model: String,
    pub llm_mid_model: String,
    pub llm_judge_model: String,
    pub gemini_thinking_level: String,
    pub embedding_provider: String,
    pub style_grade_tolerance: f32,
    pub max_world_cost_microdollars: u64,
    pub enable_ocr: bool,
    pub enable_librarian: bool,
    pub enable_exports: bool,
    pub static_dir: Option<String>,
    pub cors_origins: Vec<String>,
    pub admin_api_key: Option<String>,
    pub stripe_secret_key: Option<String>,
    pub stripe_webhook_secret: Option<String>,
    pub stripe_price_plus: Option<String>,
    pub stripe_price_pro: Option<String>,
    pub stripe_price_ultra: Option<String>,
    pub stripe_api_base: String,
    pub public_app_url: String,
}

impl Default for AppConfig {
    fn default() -> Self {
        Self::from_env()
    }
}

impl AppConfig {
    pub fn from_env() -> Self {
        let env_name = env::var("EMC_ENV").unwrap_or_else(|_| "development".to_string());
        let bind_addr = env::var("EMC_BIND_ADDR")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| {
                let port = env::var("PORT")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| "8080".to_string());
                format!("0.0.0.0:{port}")
            });
        let public_base_url =
            env::var("EMC_PUBLIC_BASE_URL").unwrap_or_else(|_| "http://localhost:8080".to_string());
        let jwt_secret = env::var("EMC_JWT_SECRET")
            .unwrap_or_else(|_| "dev-only-jwt-secret-key-must-be-at-least-32-bytes".to_string());

        let kek_hex = env::var("EMC_MASTER_KEK_HEX").unwrap_or_else(|_| {
            "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20".to_string()
        });
        let mut master_kek = [0x42u8; 32];
        if let Ok(decoded) = hex::decode(kek_hex) {
            if decoded.len() == 32 {
                master_kek.copy_from_slice(&decoded);
            }
        }

        let llm_provider = env::var("EMC_LLM_PROVIDER").unwrap_or_else(|_| "auto".to_string());
        let llm_api_key = env::var("EMC_LLM_API_KEY")
            .ok()
            .filter(|s| !s.is_empty())
            .or_else(|| env::var("OPENAI_API_KEY").ok().filter(|s| !s.is_empty()))
            .or_else(|| env::var("GEMINI_API_KEY").ok().filter(|s| !s.is_empty()))
            .or_else(|| env::var("GOOGLE_API_KEY").ok().filter(|s| !s.is_empty()));
        let llm_large_model = env::var("EMC_LLM_LARGE_MODEL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                env::var("EMC_GEMINI_MODEL")
                    .ok()
                    .filter(|s| !s.trim().is_empty())
            })
            .unwrap_or_else(|| {
                if llm_provider.eq_ignore_ascii_case("openai")
                    || llm_provider.eq_ignore_ascii_case("chatgpt")
                    || (llm_provider.eq_ignore_ascii_case("auto")
                        && env::var("OPENAI_API_KEY")
                            .ok()
                            .filter(|s| !s.is_empty())
                            .is_some())
                {
                    "gpt-4o-mini".to_string()
                } else {
                    "gemini-4-hydrogen".to_string()
                }
            });
        let llm_mid_model =
            env::var("EMC_LLM_MID_MODEL").unwrap_or_else(|_| "gemini-4-hydrogen".to_string());
        let llm_judge_model =
            env::var("EMC_LLM_JUDGE_MODEL").unwrap_or_else(|_| "gemini-4-hydrogen".to_string());
        let gemini_thinking_level = env::var("EMC_GEMINI_THINKING_LEVEL")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| "MEDIUM".to_string());
        let embedding_provider =
            env::var("EMC_EMBEDDING_PROVIDER").unwrap_or_else(|_| "candle".to_string());
        let style_grade_tolerance = env::var("EMC_STYLE_GRADE_TOLERANCE")
            .ok()
            .and_then(|v| v.parse::<f32>().ok())
            .unwrap_or(0.4);
        let max_world_cost_microdollars = env::var("EMC_MAX_WORLD_COST_MICRODOLLARS")
            .ok()
            .and_then(|v| v.parse::<u64>().ok())
            .unwrap_or(600_000);
        let enable_ocr = env::var("EMC_ENABLE_OCR")
            .map(|v| v == "true" || v == "1")
            .unwrap_or(false);
        let enable_librarian = env::var("EMC_ENABLE_LIBRARIAN")
            .map(|v| v != "false" && v != "0")
            .unwrap_or(true);
        let enable_exports = env::var("EMC_ENABLE_EXPORTS")
            .map(|v| v != "false" && v != "0")
            .unwrap_or(true);
        let static_dir = env::var("EMC_STATIC_DIR")
            .ok()
            .filter(|s| !s.trim().is_empty())
            .or_else(|| {
                let candidate = std::path::Path::new("crates/client-app/dist");
                if candidate.join("index.html").exists() {
                    Some(candidate.to_string_lossy().to_string())
                } else {
                    None
                }
            });

        let cors_origins: Vec<String> = env::var("EMC_CORS_ORIGINS")
            .unwrap_or_default()
            .split(',')
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .collect();
        let admin_api_key = env::var("EMC_ADMIN_API_KEY")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let stripe_secret_key = env::var("STRIPE_SECRET_KEY")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let stripe_webhook_secret = env::var("STRIPE_WEBHOOK_SECRET")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let stripe_price_plus = env::var("STRIPE_PRICE_PLUS")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let stripe_price_pro = env::var("STRIPE_PRICE_PRO")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let stripe_price_ultra = env::var("STRIPE_PRICE_ULTRA")
            .ok()
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        let stripe_api_base = env::var("STRIPE_API_BASE")
            .ok()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| "https://api.stripe.com/v1".to_string());
        let public_app_url = env::var("EMC_PUBLIC_APP_URL")
            .ok()
            .map(|s| s.trim().trim_end_matches('/').to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| public_base_url.trim_end_matches('/').to_string());

        Self {
            env_name,
            bind_addr,
            public_base_url,
            jwt_secret,
            master_kek,
            llm_provider,
            llm_api_key,
            llm_large_model,
            llm_mid_model,
            llm_judge_model,
            gemini_thinking_level,
            embedding_provider,
            style_grade_tolerance,
            max_world_cost_microdollars,
            enable_ocr,
            enable_librarian,
            enable_exports,
            static_dir,
            cors_origins,
            admin_api_key,
            stripe_secret_key,
            stripe_webhook_secret,
            stripe_price_plus,
            stripe_price_pro,
            stripe_price_ultra,
            stripe_api_base,
            public_app_url,
        }
    }

    pub fn is_production(&self) -> bool {
        self.env_name.eq_ignore_ascii_case("production")
    }

    pub fn is_stripe_checkout_configured(&self) -> bool {
        self.stripe_secret_key
            .as_deref()
            .is_some_and(|k| !k.is_empty())
    }

    pub fn stripe_price_id_for(&self, plan: emc_core::PlanTier) -> Option<&str> {
        match plan {
            emc_core::PlanTier::Plus => self.stripe_price_plus.as_deref(),
            emc_core::PlanTier::Pro => self.stripe_price_pro.as_deref(),
            emc_core::PlanTier::Ultra => self.stripe_price_ultra.as_deref(),
            emc_core::PlanTier::Free => None,
        }
    }

    pub fn plan_for_stripe_price_id(&self, price_id: &str) -> Option<emc_core::PlanTier> {
        if self.stripe_price_plus.as_deref() == Some(price_id) {
            Some(emc_core::PlanTier::Plus)
        } else if self.stripe_price_pro.as_deref() == Some(price_id) {
            Some(emc_core::PlanTier::Pro)
        } else if self.stripe_price_ultra.as_deref() == Some(price_id) {
            Some(emc_core::PlanTier::Ultra)
        } else {
            None
        }
    }

    /// Fails fast in production if dev-default secrets are left configured (`REV-005`).
    pub fn validate_for_startup(&self) -> Result<(), String> {
        if self.is_production() {
            if self.jwt_secret.len() < 32
                || self.jwt_secret.contains("dev-only")
                || self.jwt_secret.contains("change-in-production")
            {
                return Err(
                    "EMC_JWT_SECRET must be set to a unique >=32-byte secret in production"
                        .to_string(),
                );
            }
            let dev_kek: [u8; 32] = [
                1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23,
                24, 25, 26, 27, 28, 29, 30, 31, 32,
            ];
            if self.master_kek == dev_kek || self.master_kek == [0x42u8; 32] {
                return Err(
                    "EMC_MASTER_KEK_HEX must be set to a unique 32-byte hex key in production"
                        .to_string(),
                );
            }
        }
        Ok(())
    }
}
