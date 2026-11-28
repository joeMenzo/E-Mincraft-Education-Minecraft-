//! E-Minecraft Brand Lockup (`PRD §10.1`, `ERP AB-01`):
//! Grass-block `E` + `-MINECRAFT` pixel wordmark + "Education, block by block."

use crate::ui::primitives::BlockIcon;
use emc_engine::TextureLayer;
use leptos::prelude::*;
use leptos_router::components::A;

#[component]
pub fn BrandLockup(
    #[prop(default = true)] show_subtitle: bool,
    #[prop(default = "/")] href: &'static str,
) -> impl IntoView {
    view! {
        <A href=href attr:class="mc-brand">
            <span class="mc-brand__e" aria-hidden="true">
                <span style="position:absolute;inset:0;">
                    <BlockIcon layer=TextureLayer::GrassSide size_px=40 />
                </span>
                <span class="mc-brand__e-letter">"E"</span>
            </span>
            <span>
                <span class="mc-brand__wordmark">"-MINECRAFT"</span>
                {move || {
                    if show_subtitle {
                        Some(view! {
                            <span class="mc-brand__sub">"Education, block by block."</span>
                        })
                    } else {
                        None
                    }
                }}
            </span>
        </A>
    }
}
