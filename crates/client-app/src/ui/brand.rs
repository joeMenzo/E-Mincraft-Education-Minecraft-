//! E-Minecraft Brand Lockup (`PRD §10.1`, `ERP AB-01`):
//! Official isometric voxel `E` logo (`/logo.svg`) + `E-MINECRAFT` pixel wordmark + "Education, block by block."

use leptos::prelude::*;
use leptos_router::components::A;

#[component]
pub fn BrandLockup(
    #[prop(default = true)] show_subtitle: bool,
    #[prop(default = "/")] href: &'static str,
) -> impl IntoView {
    view! {
        <A href=href attr:class="mc-brand">
            <img
                src="/logo.svg"
                alt="E-Minecraft Logo"
                width="44"
                height="44"
                style="display:block;width:44px;height:44px;flex:0 0 44px;box-shadow:0 0 0 2px #000;"
            />
            <span>
                <span class="mc-brand__wordmark">"E-MINECRAFT"</span>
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
