//! Global fine-grained reactive signal stores (`AuthStore`, `ThemeStore`, `WorldSessionStore`).

pub mod session;

pub use session::{
    outbox_storage_key, snapshot_storage_key, ActivePopup, CaptionPulse, ClientSettings,
    ControlDeviceMode, PopupSource, SyncStatus, VisibleToast, WorldSessionStore,
};

use crate::net::ApiClient;
use emc_core::{AuthTokenDto, WorldTheme};
use emc_engine::ThemePalette;
use leptos::prelude::*;
use uuid::Uuid;

const STORAGE_AUTH_KEY: &str = "emc_auth_token_v1";
const STORAGE_FP_KEY: &str = "emc_device_fp_v1";
const STORAGE_THEME_KEY: &str = "emc_theme_v1";
const STORAGE_FACE_KEY: &str = "emc_face_v1";
const STORAGE_SCALE_KEY: &str = "emc_ui_scale_v1";
const STORAGE_MOTION_KEY: &str = "emc_reduced_motion_v1";
const STORAGE_CB_KEY: &str = "emc_cb_patterns_v1";

#[derive(Clone, Debug, Default, serde::Deserialize)]
pub struct RuntimeConfig {
    #[serde(default)]
    pub api_base_url: String,
}

#[derive(Clone, Copy, Debug)]
pub struct AuthStore {
    pub token: RwSignal<Option<AuthTokenDto>>,
    pub device_fingerprint: RwSignal<String>,
    pub api_base_url: RwSignal<String>,
    pub config_loaded: RwSignal<bool>,
    pub busy: RwSignal<bool>,
}

impl AuthStore {
    pub fn new() -> Self {
        let fp = read_storage(STORAGE_FP_KEY).unwrap_or_else(|| {
            let id = format!("fp_{}", Uuid::new_v4().simple());
            write_storage(STORAGE_FP_KEY, &id);
            id
        });
        let saved_token = read_storage(STORAGE_AUTH_KEY)
            .and_then(|raw| serde_json::from_str::<AuthTokenDto>(&raw).ok());
        Self {
            token: RwSignal::new(saved_token),
            device_fingerprint: RwSignal::new(fp),
            api_base_url: RwSignal::new(String::new()),
            config_loaded: RwSignal::new(false),
            busy: RwSignal::new(false),
        }
    }

    /// Loads runtime configuration from `/config.json` (same-origin static file) so one
    /// WASM build works identically across local dev, Vercel Preview, and Vercel Production.
    pub async fn load_runtime_config(&self) {
        if self.config_loaded.get_untracked() {
            return;
        }
        #[cfg(target_arch = "wasm32")]
        {
            let mut detected_base = String::new();
            if let Ok(resp) = gloo_net::http::Request::get("/config.json")
                .header("Cache-Control", "no-cache")
                .send()
                .await
            {
                if resp.ok() {
                    if let Ok(cfg) = resp.json::<RuntimeConfig>().await {
                        detected_base = cfg.api_base_url.trim().trim_end_matches('/').to_string();
                        self.api_base_url.set(detected_base.clone());
                    }
                }
            }
            if detected_base.is_empty() {
                // Probe same-origin `/healthz` to detect whether an `emc-server` API is attached
                // (e.g. local dev or container host). If hosted statically without a backend
                // (such as Vercel), automatically enable the in-browser WASM standalone engine.
                let mut has_backend = false;
                if let Ok(resp) = gloo_net::http::Request::get("/healthz")
                    .header("Cache-Control", "no-cache")
                    .send()
                    .await
                {
                    if resp.ok() {
                        if let Ok(val) = resp.json::<serde_json::Value>().await {
                            if val.get("service").and_then(|s| s.as_str()) == Some("emc-server") {
                                has_backend = true;
                            }
                        }
                    }
                }
                if has_backend {
                    crate::net::local_backend::disable_local_wasm_mode();
                } else {
                    crate::net::local_backend::enable_local_wasm_mode();
                }
            } else {
                crate::net::local_backend::disable_local_wasm_mode();
            }
        }
        self.config_loaded.set(true);
    }

    pub fn set_token(&self, dto: AuthTokenDto) {
        if let Ok(raw) = serde_json::to_string(&dto) {
            write_storage(STORAGE_AUTH_KEY, &raw);
        }
        self.token.set(Some(dto));
    }

    pub fn clear_token(&self) {
        remove_storage(STORAGE_AUTH_KEY);
        self.token.set(None);
    }

    pub fn is_registered(&self) -> bool {
        self.token
            .get()
            .is_some_and(|t| t.auth_kind != "guest" && t.email.is_some())
    }

    pub fn account_label(&self) -> String {
        match self.token.get() {
            Some(t) if t.auth_kind != "guest" => t
                .display_name
                .or(t.email)
                .unwrap_or_else(|| "Account".to_string()),
            _ => "Sign In".to_string(),
        }
    }

    pub fn api_client(&self) -> ApiClient {
        let tok = self.token.get_untracked().map(|t| t.access_token);
        let base = self.api_base_url.get_untracked();
        ApiClient::new(base, tok)
    }

    /// Ensures a valid guest JWT exists (FR-1001), calling `POST /api/auth/guest` if needed.
    pub async fn ensure_guest_token(&self) -> Result<ApiClient, crate::net::ApiError> {
        self.load_runtime_config().await;
        let base = self.api_base_url.get_untracked();
        if let Some(existing) = self.token.get_untracked() {
            return Ok(ApiClient::new(base, Some(existing.access_token)));
        }
        self.busy.set(true);
        let fp = self.device_fingerprint.get_untracked();
        let client = ApiClient::new(base.clone(), None);
        let res = client.auth_guest(Some(fp)).await;
        self.busy.set(false);
        let dto = res?;
        let access = dto.access_token.clone();
        self.set_token(dto);
        Ok(ApiClient::new(base, Some(access)))
    }
}

impl Default for AuthStore {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Clone, Copy, Debug)]
pub struct ThemeStore {
    pub theme: RwSignal<WorldTheme>,
    pub readable_font: RwSignal<bool>,
    pub ui_scale_pct: RwSignal<u16>,
    pub reduced_motion: RwSignal<bool>,
    pub colorblind_patterns: RwSignal<bool>,
}

impl ThemeStore {
    pub fn new() -> Self {
        let theme = read_storage(STORAGE_THEME_KEY)
            .map(|s| ThemePalette::parse_theme_str(&s))
            .unwrap_or(WorldTheme::ClassicOverworld);
        let readable_font = read_storage(STORAGE_FACE_KEY).as_deref() == Some("hyper");
        let ui_scale_pct = read_storage(STORAGE_SCALE_KEY)
            .and_then(|s| s.parse::<u16>().ok())
            .map(|v| v.clamp(100, 150))
            .unwrap_or(100);
        let system_reduced = detect_prefers_reduced_motion();
        let reduced_motion = match read_storage(STORAGE_MOTION_KEY).as_deref() {
            Some("true") => true,
            Some("false") => false,
            _ => system_reduced,
        };
        let colorblind_patterns = read_storage(STORAGE_CB_KEY).as_deref() == Some("true");

        let store = Self {
            theme: RwSignal::new(theme),
            readable_font: RwSignal::new(readable_font),
            ui_scale_pct: RwSignal::new(ui_scale_pct),
            reduced_motion: RwSignal::new(reduced_motion),
            colorblind_patterns: RwSignal::new(colorblind_patterns),
        };
        store.apply_to_document();
        store
    }

    pub fn apply_to_document(&self) {
        let theme = self.theme.get_untracked();
        let readable = self.readable_font.get_untracked();
        let scale = self.ui_scale_pct.get_untracked().clamp(100, 150);
        let reduced = self.reduced_motion.get_untracked();
        let cb = self.colorblind_patterns.get_untracked();

        write_storage(STORAGE_THEME_KEY, theme.as_str());
        write_storage(STORAGE_FACE_KEY, if readable { "hyper" } else { "pixel" });
        write_storage(STORAGE_SCALE_KEY, &scale.to_string());
        write_storage(STORAGE_MOTION_KEY, if reduced { "true" } else { "false" });
        write_storage(STORAGE_CB_KEY, if cb { "true" } else { "false" });

        #[cfg(target_arch = "wasm32")]
        {
            if let Some(doc) = web_sys::window().and_then(|w| w.document()) {
                if let Some(root) = doc.document_element() {
                    let palette = ThemePalette::for_theme(theme);
                    let _ = root.set_attribute("data-theme", palette.data_theme_attr);
                    let _ =
                        root.set_attribute("data-face", if readable { "hyper" } else { "pixel" });
                    let _ = root.set_attribute("data-motion", if reduced { "off" } else { "on" });
                    let _ = root.set_attribute("data-cb", if cb { "on" } else { "off" });
                    if let Ok(html) = wasm_bindgen::JsCast::dyn_into::<web_sys::HtmlElement>(root) {
                        let scale_f = f32::from(scale) / 100.0;
                        let _ = html
                            .style()
                            .set_property("--ui-scale", &format!("{scale_f:.2}"));
                    }
                }
            }
        }
    }
}

impl Default for ThemeStore {
    fn default() -> Self {
        Self::new()
    }
}

fn detect_prefers_reduced_motion() -> bool {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| {
                w.match_media("(prefers-reduced-motion: reduce)")
                    .ok()
                    .flatten()
            })
            .map(|mq| mq.matches())
            .unwrap_or(false)
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        false
    }
}

pub fn read_storage(key: &str) -> Option<String> {
    #[cfg(target_arch = "wasm32")]
    {
        web_sys::window()
            .and_then(|w| w.local_storage().ok().flatten())
            .and_then(|s| s.get_item(key).ok().flatten())
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = key;
        None
    }
}

pub fn write_storage(key: &str, value: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = storage.set_item(key, value);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = (key, value);
    }
}

pub fn remove_storage(key: &str) {
    #[cfg(target_arch = "wasm32")]
    {
        if let Some(storage) = web_sys::window().and_then(|w| w.local_storage().ok().flatten()) {
            let _ = storage.remove_item(key);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = key;
    }
}
