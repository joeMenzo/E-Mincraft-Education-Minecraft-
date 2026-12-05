//! Top-level Leptos CSR Router covering all 4 P0 product screens (`PRD §10.2`) + Design Gallery.

use crate::state::{AuthStore, ThemeStore};
use crate::ui::{
    AccountPage, BuildingWorldPage, DesignGalleryPage, LandingPage, PricingPage, WorldLibraryPage,
    WorldPage,
};
use leptos::prelude::*;
use leptos_router::components::{Route, Router, Routes, A};
use leptos_router::path;

#[component]
pub fn App() -> impl IntoView {
    let auth = AuthStore::new();
    let theme_store = ThemeStore::new();

    provide_context(auth);
    provide_context(theme_store);

    #[cfg(target_arch = "wasm32")]
    {
        wasm_bindgen_futures::spawn_local(async move {
            auth.load_runtime_config().await;
        });
    }

    Effect::new(move |_| {
        let _ = theme_store.theme.get();
        let _ = theme_store.readable_font.get();
        let _ = theme_store.ui_scale_pct.get();
        let _ = theme_store.reduced_motion.get();
        let _ = theme_store.colorblind_patterns.get();
        theme_store.apply_to_document();
    });

    view! {
        <Router>
            <div class="emc-app-shell">
                <Routes fallback=|| view! { <NotFoundPage /> }>
                    <Route path=path!("/") view=LandingPage />
                    <Route path=path!("/account") view=AccountPage />
                    <Route path=path!("/signin") view=AccountPage />
                    <Route path=path!("/signup") view=AccountPage />
                    <Route path=path!("/pricing") view=PricingPage />
                    <Route path=path!("/build/:doc_id") view=BuildingWorldPage />
                    <Route path=path!("/world/:world_id") view=WorldPage />
                    <Route path=path!("/library") view=WorldLibraryPage />
                    <Route path=path!("/dev/design-tokens") view=DesignGalleryPage />
                </Routes>
            </div>
        </Router>
    }
}

#[component]
fn NotFoundPage() -> impl IntoView {
    view! {
        <main style="padding:32px;max-width:640px;margin:0 auto;display:flex;flex-direction:column;gap:14px;">
            <h1 class="mc-px" style="font-size:24px;color:var(--gold);">
                "Missing Chunk (404)"
            </h1>
            <p>"That coordinate isn't charted in E-Minecraft yet."</p>
            <div>
                <A href="/" attr:class="mc-btn mc-btn--primary">
                    "Return to Upload"
                </A>
            </div>
        </main>
    }
}
