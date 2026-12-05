//! Typed HTTP client matching `docs/openapi.yaml` 1:1 using `emc-core` DTOs exclusively.

use emc_core::{
    AdvancementDto, AnalyticsBatchDto, AskLibrarianRequest, AskLibrarianResponse, AuthGuestRequest,
    AuthMeDto, AuthMergeRequest, AuthPasswordResetConfirmRequest, AuthPasswordResetRequest,
    AuthPasswordResetRequestResponse, AuthSignInRequest, AuthSignUpRequest, AuthTokenDto,
    BillingPortalResponse, CheckoutSessionResponse, CreateBillingPortalRequest,
    CreateCheckoutSessionRequest, DuplicateUploadDto, ErrorCode, ExportKind, ExportRequest,
    ExportResponse, GuardianRequest, GuardianResponse, KnowledgeUnitDto, MindMapPayload,
    PatchWorldRequest, PlanEntitlementDto, PlanTier, PlansCatalogResponse, PlayerProgressDto,
    ProgressSyncRequest, ProgressSyncResponse, QuizAttemptRequest, QuizAttemptResponse,
    QuizFetchResponse, ReadingLevel, RegionDetailDto, ReviewsDueResponse, SignErrorEnvelope,
    SimplifyRequest, SimplifyResponse, UpdatePlanRequest, UploadAcceptedDto, WorldCardDto,
    WorldManifest, WorldTheme,
};
use serde::de::DeserializeOwned;
use serde::Serialize;

#[derive(Clone, Debug)]
pub enum ApiError {
    Sign(Box<SignErrorEnvelope>),
    Network(String),
    Decode(String),
}

impl ApiError {
    pub fn to_sign_envelope(&self) -> SignErrorEnvelope {
        match self {
            Self::Sign(env) => (**env).clone(),
            Self::Network(msg) => SignErrorEnvelope::from_code(
                ErrorCode::Internal,
                Some(format!("Connection issue: {msg}")),
                "en",
                "client-network",
            ),
            Self::Decode(msg) => SignErrorEnvelope::from_code(
                ErrorCode::Internal,
                Some(format!("Unexpected response payload: {msg}")),
                "en",
                "client-decode",
            ),
        }
    }

    pub fn is_network(&self) -> bool {
        matches!(self, Self::Network(_))
    }

    pub fn code(&self) -> Option<&str> {
        match self {
            Self::Sign(env) => Some(env.error.code.as_str()),
            _ => None,
        }
    }
}

#[derive(Clone, Debug)]
pub enum UploadOutcome {
    Accepted(UploadAcceptedDto),
    Duplicate(DuplicateUploadDto),
}

#[derive(Clone, Debug)]
pub enum ManifestFetchResult {
    NotModified,
    Fresh {
        manifest: Box<WorldManifest>,
        etag: Option<String>,
    },
}

#[derive(Clone, Debug, Default)]
pub struct UploadParams {
    pub password: Option<String>,
    pub keep_source: bool,
    pub theme_override: Option<WorldTheme>,
    pub force_english_teach: bool,
}

#[derive(Clone, Debug)]
pub struct ApiClient {
    base_url: String,
    token: Option<String>,
}

impl ApiClient {
    pub fn new(base_url: impl Into<String>, token: Option<String>) -> Self {
        let base = base_url.into().trim_end_matches('/').to_string();
        Self {
            base_url: base,
            token,
        }
    }

    pub fn with_token(&self, token: Option<String>) -> Self {
        Self {
            base_url: self.base_url.clone(),
            token,
        }
    }

    pub fn base_url(&self) -> &str {
        &self.base_url
    }

    pub fn token(&self) -> Option<&str> {
        self.token.as_deref()
    }

    pub fn url(&self, path: &str) -> String {
        if self.base_url.is_empty() {
            path.to_string()
        } else {
            format!("{}{}", self.base_url, path)
        }
    }

    async fn send_json<Req: Serialize, Resp: DeserializeOwned>(
        &self,
        method: &str,
        path: &str,
        body: Option<&Req>,
    ) -> Result<Resp, ApiError> {
        let url = self.url(path);
        let req = match method {
            "GET" => gloo_net::http::Request::get(&url),
            "POST" => gloo_net::http::Request::post(&url),
            "PUT" => gloo_net::http::Request::put(&url),
            "PATCH" => gloo_net::http::Request::patch(&url),
            "DELETE" => gloo_net::http::Request::delete(&url),
            _ => gloo_net::http::Request::get(&url),
        };
        let req = if let Some(tok) = &self.token {
            req.header("Authorization", &format!("Bearer {tok}"))
        } else {
            req
        };
        let resp = if let Some(payload) = body {
            req.json(payload)
                .map_err(|e| ApiError::Decode(e.to_string()))?
                .send()
                .await
                .map_err(|e| ApiError::Network(e.to_string()))?
        } else {
            req.send()
                .await
                .map_err(|e| ApiError::Network(e.to_string()))?
        };
        parse_json_response(resp).await
    }

    async fn send_empty_status(&self, method: &str, path: &str) -> Result<u16, ApiError> {
        let url = self.url(path);
        let req = match method {
            "POST" => gloo_net::http::Request::post(&url),
            "DELETE" => gloo_net::http::Request::delete(&url),
            _ => gloo_net::http::Request::get(&url),
        };
        let req = if let Some(tok) = &self.token {
            req.header("Authorization", &format!("Bearer {tok}"))
        } else {
            req
        };
        let resp = req
            .send()
            .await
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if resp.ok() {
            Ok(resp.status())
        } else {
            Err(parse_error_response(resp).await)
        }
    }

    /// `POST /api/auth/guest`
    pub async fn auth_guest(
        &self,
        device_fingerprint: Option<String>,
    ) -> Result<AuthTokenDto, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return Ok(crate::net::local_backend::auth_guest());
        }
        let body = AuthGuestRequest { device_fingerprint };
        self.send_json("POST", "/api/auth/guest", Some(&body)).await
    }

    /// `POST /api/auth/merge`
    pub async fn auth_merge(&self, req: &AuthMergeRequest) -> Result<AuthTokenDto, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return Ok(crate::net::local_backend::auth_merge(req));
        }
        self.send_json("POST", "/api/auth/merge", Some(req)).await
    }

    /// `POST /api/auth/signup`
    pub async fn auth_signup(&self, req: &AuthSignUpRequest) -> Result<AuthTokenDto, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::auth_signup(req);
        }
        self.send_json("POST", "/api/auth/signup", Some(req)).await
    }

    /// `POST /api/auth/signin`
    pub async fn auth_signin(&self, req: &AuthSignInRequest) -> Result<AuthTokenDto, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::auth_signin(req);
        }
        self.send_json("POST", "/api/auth/signin", Some(req)).await
    }

    /// `POST /api/auth/signout`
    pub async fn auth_signout(&self) -> Result<(), ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            crate::net::local_backend::auth_signout();
            return Ok(());
        }
        let _ = self.send_empty_status("POST", "/api/auth/signout").await?;
        Ok(())
    }

    /// `GET /api/auth/me`
    pub async fn auth_me(&self) -> Result<AuthMeDto, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return Ok(crate::net::local_backend::auth_me());
        }
        self.send_json::<(), _>("GET", "/api/auth/me", None).await
    }

    /// `POST /api/auth/password-reset/request`
    pub async fn request_password_reset(
        &self,
        email: String,
    ) -> Result<AuthPasswordResetRequestResponse, ApiError> {
        let req = AuthPasswordResetRequest { email };
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::request_password_reset(&req);
        }
        self.send_json("POST", "/api/auth/password-reset/request", Some(&req))
            .await
    }

    /// `POST /api/auth/password-reset/confirm`
    pub async fn confirm_password_reset(
        &self,
        req: &AuthPasswordResetConfirmRequest,
    ) -> Result<AuthTokenDto, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::confirm_password_reset(req);
        }
        self.send_json("POST", "/api/auth/password-reset/confirm", Some(req))
            .await
    }

    /// `DELETE /api/users/me/data`
    pub async fn delete_my_data(&self) -> Result<(), ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            crate::net::local_backend::delete_my_data();
            return Ok(());
        }
        let _ = self
            .send_empty_status("DELETE", "/api/users/me/data")
            .await?;
        Ok(())
    }

    /// `POST /api/documents` (multipart/form-data with optional `AbortSignal`)
    pub async fn upload_document(
        &self,
        file: &web_sys::File,
        params: &UploadParams,
        abort_signal: Option<&web_sys::AbortSignal>,
    ) -> Result<UploadOutcome, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            #[cfg(target_arch = "wasm32")]
            {
                let buf = wasm_bindgen_futures::JsFuture::from(file.array_buffer())
                    .await
                    .map_err(|e| ApiError::Network(format!("Failed to read PDF bytes: {e:?}")))?;
                let bytes = js_sys::Uint8Array::new(&buf).to_vec();
                return crate::net::local_backend::upload_pdf_bytes(&file.name(), &bytes, params);
            }
            #[cfg(not(target_arch = "wasm32"))]
            {
                return Err(ApiError::Network(
                    "In-browser PDF upload requires wasm32".to_string(),
                ));
            }
        }
        let form = web_sys::FormData::new().map_err(|e| ApiError::Network(format!("{e:?}")))?;
        form.append_with_blob_and_filename("file", file, &file.name())
            .map_err(|e| ApiError::Network(format!("{e:?}")))?;
        if let Some(pw) = &params.password {
            if !pw.is_empty() {
                let _ = form.append_with_str("password", pw);
            }
        }
        let _ = form.append_with_str(
            "keep_source",
            if params.keep_source { "true" } else { "false" },
        );
        if let Some(theme) = params.theme_override {
            let _ = form.append_with_str("theme_override", theme.as_str());
        }
        if params.force_english_teach {
            let _ = form.append_with_str("force_english_teach", "true");
        }

        let mut builder = gloo_net::http::Request::post(&self.url("/api/documents"));
        if let Some(tok) = &self.token {
            builder = builder.header("Authorization", &format!("Bearer {tok}"));
        }
        if let Some(sig) = abort_signal {
            builder = builder.abort_signal(Some(sig));
        }
        let resp = builder
            .body(form)
            .map_err(|e| ApiError::Network(e.to_string()))?
            .send()
            .await
            .map_err(|e| ApiError::Network(e.to_string()))?;

        if resp.status() == 200 {
            let dup: DuplicateUploadDto = resp
                .json()
                .await
                .map_err(|e| ApiError::Decode(e.to_string()))?;
            Ok(UploadOutcome::Duplicate(dup))
        } else if resp.status() == 202 || resp.ok() {
            let acc: UploadAcceptedDto = resp
                .json()
                .await
                .map_err(|e| ApiError::Decode(e.to_string()))?;
            Ok(UploadOutcome::Accepted(acc))
        } else {
            Err(parse_error_response(resp).await)
        }
    }

    /// `DELETE /api/documents/{id}?delete_world=...`
    pub async fn delete_document(&self, doc_id: &str, delete_world: bool) -> Result<(), ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::delete_document(doc_id, delete_world);
        }
        let path = format!("/api/documents/{doc_id}?delete_world={delete_world}");
        let _ = self.send_empty_status("DELETE", &path).await?;
        Ok(())
    }

    /// `POST /api/documents/{id}/restore`
    pub async fn restore_document(&self, doc_id: &str) -> Result<(), ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::restore_document(doc_id);
        }
        let path = format!("/api/documents/{doc_id}/restore");
        let _ = self.send_empty_status("POST", &path).await?;
        Ok(())
    }

    /// `POST /api/documents/{id}/retry`
    pub async fn retry_document(
        &self,
        doc_id: &str,
        force_english_teach: bool,
        rebuild: bool,
    ) -> Result<UploadAcceptedDto, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::retry_document(doc_id);
        }
        let path = format!(
            "/api/documents/{doc_id}/retry?force_english_teach={force_english_teach}&rebuild={rebuild}"
        );
        self.send_json::<(), UploadAcceptedDto>("POST", &path, None)
            .await
    }

    /// `GET /api/worlds`
    pub async fn list_worlds(&self) -> Result<Vec<WorldCardDto>, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return Ok(crate::net::local_backend::list_worlds());
        }
        self.send_json::<(), Vec<WorldCardDto>>("GET", "/api/worlds", None)
            .await
    }

    /// `PATCH /api/worlds/{id}`
    pub async fn patch_world(
        &self,
        world_id: &str,
        req: &PatchWorldRequest,
    ) -> Result<WorldCardDto, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::patch_world(world_id, req);
        }
        self.send_json("PATCH", &format!("/api/worlds/{world_id}"), Some(req))
            .await
    }

    /// `GET /api/worlds/{id}/manifest` with optional `If-None-Match` ETag support.
    pub async fn get_manifest(
        &self,
        world_id: &str,
        if_none_match: Option<&str>,
    ) -> Result<ManifestFetchResult, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::get_manifest(world_id);
        }
        let mut req =
            gloo_net::http::Request::get(&self.url(&format!("/api/worlds/{world_id}/manifest")));
        if let Some(tok) = &self.token {
            req = req.header("Authorization", &format!("Bearer {tok}"));
        }
        if let Some(etag) = if_none_match {
            req = req.header("If-None-Match", etag);
        }
        let resp = req
            .send()
            .await
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if resp.status() == 304 {
            return Ok(ManifestFetchResult::NotModified);
        }
        if !resp.ok() {
            return Err(parse_error_response(resp).await);
        }
        let etag = resp.headers().get("etag");
        let manifest: WorldManifest = resp
            .json()
            .await
            .map_err(|e| ApiError::Decode(e.to_string()))?;
        Ok(ManifestFetchResult::Fresh {
            manifest: Box::new(manifest),
            etag,
        })
    }

    /// `GET /api/worlds/{id}/regions/{rid}`
    pub async fn get_region(
        &self,
        world_id: &str,
        region_id: &str,
    ) -> Result<RegionDetailDto, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::get_region(world_id, region_id);
        }
        self.send_json::<(), RegionDetailDto>(
            "GET",
            &format!("/api/worlds/{world_id}/regions/{region_id}"),
            None,
        )
        .await
    }

    /// `GET /api/worlds/{id}/progress`
    pub async fn get_progress(&self, world_id: &str) -> Result<PlayerProgressDto, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::get_progress(world_id);
        }
        self.send_json::<(), PlayerProgressDto>(
            "GET",
            &format!("/api/worlds/{world_id}/progress"),
            None,
        )
        .await
    }

    /// `PUT /api/worlds/{id}/progress`
    pub async fn put_progress(
        &self,
        world_id: &str,
        req: &ProgressSyncRequest,
    ) -> Result<ProgressSyncResponse, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::put_progress(world_id, req);
        }
        self.send_json(
            "PUT",
            &format!("/api/worlds/{world_id}/progress"),
            Some(req),
        )
        .await
    }

    /// `GET /api/worlds/{id}/advancements`
    pub async fn get_advancements(&self, world_id: &str) -> Result<Vec<AdvancementDto>, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::get_advancements(world_id);
        }
        self.send_json::<(), Vec<AdvancementDto>>(
            "GET",
            &format!("/api/worlds/{world_id}/advancements"),
            None,
        )
        .await
    }

    /// `POST /api/worlds/{id}/guardian`
    pub async fn post_guardian(
        &self,
        world_id: &str,
        req: &GuardianRequest,
    ) -> Result<GuardianResponse, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::post_guardian(world_id, req);
        }
        self.send_json(
            "POST",
            &format!("/api/worlds/{world_id}/guardian"),
            Some(req),
        )
        .await
    }

    /// `POST /api/worlds/{id}/export`
    pub async fn export_world(
        &self,
        world_id: &str,
        kind: ExportKind,
    ) -> Result<ExportResponse, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::export_world(world_id, kind);
        }
        let req = ExportRequest { kind };
        self.send_json(
            "POST",
            &format!("/api/worlds/{world_id}/export"),
            Some(&req),
        )
        .await
    }

    /// `GET /api/worlds/{id}/reviews/due`
    pub async fn get_reviews_due(&self, world_id: &str) -> Result<ReviewsDueResponse, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::get_reviews_due(world_id);
        }
        self.send_json::<(), ReviewsDueResponse>(
            "GET",
            &format!("/api/worlds/{world_id}/reviews/due"),
            None,
        )
        .await
    }

    /// `GET /api/kus/{id}?level=...`
    pub async fn get_ku(
        &self,
        ku_id: &str,
        level: Option<ReadingLevel>,
    ) -> Result<KnowledgeUnitDto, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::get_ku(ku_id);
        }
        let path = match level {
            Some(lvl) => format!("/api/kus/{ku_id}?level={}", lvl.as_str()),
            None => format!("/api/kus/{ku_id}"),
        };
        self.send_json::<(), KnowledgeUnitDto>("GET", &path, None)
            .await
    }

    /// `POST /api/kus/{id}/simplify`
    pub async fn simplify_ku(
        &self,
        ku_id: &str,
        req: &SimplifyRequest,
    ) -> Result<SimplifyResponse, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::simplify_ku(ku_id, req);
        }
        self.send_json("POST", &format!("/api/kus/{ku_id}/simplify"), Some(req))
            .await
    }

    /// `GET /api/kus/{id}/mindmap`
    pub async fn get_mindmap(&self, ku_id: &str) -> Result<MindMapPayload, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::get_mindmap(ku_id);
        }
        self.send_json::<(), MindMapPayload>("GET", &format!("/api/kus/{ku_id}/mindmap"), None)
            .await
    }

    /// `POST /api/kus/{id}/ask` (P1 Librarian)
    pub async fn ask_librarian(
        &self,
        ku_id: &str,
        question: String,
    ) -> Result<AskLibrarianResponse, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::ask_librarian_async(ku_id, &question).await;
        }
        let req = AskLibrarianRequest { question };
        self.send_json("POST", &format!("/api/kus/{ku_id}/ask"), Some(&req))
            .await
    }

    /// `GET /api/quizzes/{id}`
    pub async fn get_quiz(&self, quiz_id: &str) -> Result<QuizFetchResponse, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::get_quiz(quiz_id);
        }
        self.send_json::<(), QuizFetchResponse>("GET", &format!("/api/quizzes/{quiz_id}"), None)
            .await
    }

    /// `POST /api/quizzes/{id}/attempts`
    pub async fn submit_quiz(
        &self,
        quiz_id: &str,
        req: &QuizAttemptRequest,
    ) -> Result<QuizAttemptResponse, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::submit_quiz(quiz_id, req);
        }
        self.send_json(
            "POST",
            &format!("/api/quizzes/{quiz_id}/attempts"),
            Some(req),
        )
        .await
    }

    /// `GET /api/plans`
    pub async fn get_plans(&self) -> Result<PlansCatalogResponse, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return Ok(crate::net::local_backend::get_plans());
        }
        self.send_json::<(), _>("GET", "/api/plans", None).await
    }

    /// `GET /api/billing/me`
    pub async fn get_billing_entitlement(&self) -> Result<PlanEntitlementDto, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return Ok(crate::net::local_backend::get_billing_entitlement());
        }
        self.send_json::<(), _>("GET", "/api/billing/me", None)
            .await
    }

    /// `PUT /api/billing/plan` (Free downgrade only; paid tiers require Stripe Checkout)
    pub async fn update_plan(&self, plan: PlanTier) -> Result<PlanEntitlementDto, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return crate::net::local_backend::update_plan(plan);
        }
        let body = UpdatePlanRequest { plan };
        self.send_json("PUT", "/api/billing/plan", Some(&body))
            .await
    }

    /// `POST /api/billing/checkout-session` (or Vercel `/api/billing/checkout` in standalone WASM mode)
    pub async fn create_checkout_session(
        &self,
        plan: PlanTier,
        success_url: Option<String>,
        cancel_url: Option<String>,
    ) -> Result<CheckoutSessionResponse, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            let me = crate::net::local_backend::auth_me();
            let Some(email) = me.email.filter(|e| !e.is_empty()) else {
                return Err(ApiError::Sign(Box::new(SignErrorEnvelope::from_code(
                    ErrorCode::Forbidden,
                    Some("Please sign up or sign in to a registered account before starting Stripe Checkout.".to_string()),
                    "en",
                    "local-checkout-auth",
                ))));
            };
            let payload = serde_json::json!({
                "plan": plan,
                "email": email,
                "user_id": me.user_id,
                "success_url": success_url,
                "cancel_url": cancel_url,
            });
            return self
                .send_json("POST", "/api/billing/checkout", Some(&payload))
                .await;
        }
        let req = CreateCheckoutSessionRequest {
            plan,
            success_url,
            cancel_url,
        };
        self.send_json("POST", "/api/billing/checkout-session", Some(&req))
            .await
    }

    /// `POST /api/billing/portal-session`
    pub async fn create_billing_portal_session(
        &self,
        return_url: Option<String>,
    ) -> Result<BillingPortalResponse, ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return Err(ApiError::Sign(Box::new(SignErrorEnvelope::from_code(
                ErrorCode::PaymentRequired,
                Some("Stripe Billing Portal requires an attached emc-server backend with an active Stripe subscription.".to_string()),
                "en",
                "local-portal",
            ))));
        }
        let req = CreateBillingPortalRequest { return_url };
        self.send_json("POST", "/api/billing/portal-session", Some(&req))
            .await
    }

    /// `POST /api/events`
    pub async fn post_analytics(&self, batch: &AnalyticsBatchDto) -> Result<(), ApiError> {
        if crate::net::local_backend::is_local_wasm_mode() {
            return Ok(());
        }
        let url = self.url("/api/events");
        let mut req = gloo_net::http::Request::post(&url);
        if let Some(tok) = &self.token {
            req = req.header("Authorization", &format!("Bearer {tok}"));
        }
        let resp = req
            .json(batch)
            .map_err(|e| ApiError::Decode(e.to_string()))?
            .send()
            .await
            .map_err(|e| ApiError::Network(e.to_string()))?;
        if resp.ok() {
            Ok(())
        } else {
            Err(parse_error_response(resp).await)
        }
    }
}

async fn parse_json_response<T: DeserializeOwned>(
    resp: gloo_net::http::Response,
) -> Result<T, ApiError> {
    if resp.ok() {
        resp.json::<T>()
            .await
            .map_err(|e| ApiError::Decode(e.to_string()))
    } else {
        Err(parse_error_response(resp).await)
    }
}

async fn parse_error_response(resp: gloo_net::http::Response) -> ApiError {
    let status = resp.status();
    let text = resp.text().await.unwrap_or_default();
    if let Ok(env) = serde_json::from_str::<SignErrorEnvelope>(&text) {
        return ApiError::Sign(Box::new(env));
    }
    let code = match status {
        401 => ErrorCode::Unauthenticated,
        402 => ErrorCode::PaymentRequired,
        403 => ErrorCode::Forbidden,
        404 => ErrorCode::NotFound,
        409 => ErrorCode::RevisionConflict,
        413 => ErrorCode::DocumentTooLarge,
        429 => ErrorCode::RateLimited,
        _ => ErrorCode::Internal,
    };
    let custom = if text.trim().is_empty() {
        None
    } else {
        Some(text)
    };
    ApiError::Sign(Box::new(SignErrorEnvelope::from_code(
        code,
        custom,
        "en",
        format!("http-{status}"),
    )))
}
