//! Reusable Minecraft-authentic chrome primitives (`PRD §10.1`, `ERP.html`).

use crate::state::ThemeStore;
use emc_core::{ToolTier, WorldTheme};
use emc_engine::{pickaxe_svg_markup, play_global_sound, ProceduralAtlas, SoundCue, TextureLayer};
use leptos::prelude::*;
use std::cell::RefCell;
use std::collections::HashMap;

type BlockSvgCacheKey = (WorldTheme, u32, TextureLayer, bool, u8, bool);

thread_local! {
    static ATLAS_CACHE: RefCell<HashMap<(WorldTheme, u32), ProceduralAtlas>> =
        RefCell::new(HashMap::new());
    static BLOCK_SVG_CACHE: RefCell<HashMap<BlockSvgCacheKey, String>> =
        RefCell::new(HashMap::new());
}

fn cached_block_svg(
    theme: WorldTheme,
    seed: u32,
    layer: TextureLayer,
    cb: bool,
    crack_stage: u8,
    animate_emissive: bool,
) -> String {
    let key = (theme, seed, layer, cb, crack_stage, animate_emissive);
    BLOCK_SVG_CACHE.with(|cache| {
        if let Some(hit) = cache.borrow().get(&key) {
            return hit.clone();
        }
        let svg = ATLAS_CACHE.with(|atlases| {
            let mut map = atlases.borrow_mut();
            let atlas = map
                .entry((theme, seed))
                .or_insert_with(|| ProceduralAtlas::build(theme, seed));
            atlas.block_svg_markup(layer, cb, crack_stage, animate_emissive)
        });
        cache.borrow_mut().insert(key, svg.clone());
        svg
    })
}

/// Returns `true` when `text` contains any Arabic character so short titles, chips,
/// and inline labels switch to proper connected Arabic shaping without letter-spacing.
pub fn contains_arabic(text: &str) -> bool {
    text.chars().any(|ch| {
        matches!(
            ch,
            '\u{0600}'..='\u{06FF}'
                | '\u{0750}'..='\u{077F}'
                | '\u{08A0}'..='\u{08FF}'
                | '\u{FB50}'..='\u{FDFF}'
                | '\u{FE70}'..='\u{FEFF}'
        )
    })
}

/// Returns `true` when `text` contains Arabic/RTL script so the UI automatically switches
/// to native right-to-left typography (`dir="rtl"` + `.mc-rtl`).
pub fn is_rtl_text(text: &str) -> bool {
    let mut rtl = 0usize;
    let mut alpha = 0usize;
    for ch in text.chars() {
        if matches!(
            ch,
            '\u{0600}'..='\u{06FF}'
                | '\u{0750}'..='\u{077F}'
                | '\u{08A0}'..='\u{08FF}'
                | '\u{FB50}'..='\u{FDFF}'
                | '\u{FE70}'..='\u{FEFF}'
                | '\u{0590}'..='\u{05FF}'
        ) {
            rtl += 1;
            alpha += 1;
        } else if ch.is_alphabetic() {
            alpha += 1;
        }
    }
    rtl >= 2 && (rtl * 5 >= alpha.max(1))
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum McButtonVariant {
    #[default]
    Stone,
    Xp,
    Gold,
    Danger,
    Amethyst,
}

impl McButtonVariant {
    const fn class_name(self) -> &'static str {
        match self {
            Self::Stone => "mc-btn",
            Self::Xp => "mc-btn mc-btn--xp",
            Self::Gold => "mc-btn mc-btn--gold",
            Self::Danger => "mc-btn mc-btn--danger",
            Self::Amethyst => "mc-btn mc-btn--amethyst",
        }
    }
}

#[component]
pub fn McButton(
    #[prop(default = McButtonVariant::Stone)] variant: McButtonVariant,
    #[prop(default = false)] wide: bool,
    #[prop(into, default = Signal::derive(|| false))] disabled: Signal<bool>,
    #[prop(into, optional)] aria_label: Option<String>,
    #[prop(into, optional)] id: Option<String>,
    #[prop(into, optional)] on_click: Option<Callback<web_sys::MouseEvent>>,
    children: Children,
) -> impl IntoView {
    let class = if wide {
        format!("{} mc-btn--wide", variant.class_name())
    } else {
        variant.class_name().to_string()
    };

    view! {
        <button
            type="button"
            id=id
            class=class
            disabled=move || disabled.get()
            aria-label=aria_label
            on:click=move |ev| {
                if !disabled.get_untracked() {
                    let _ = play_global_sound(&SoundCue::UiClick);
                    if let Some(cb) = on_click {
                        cb.run(ev);
                    }
                }
            }
        >
            {children()}
        </button>
    }
}

#[component]
pub fn McIconButton(
    #[prop(into)] aria_label: String,
    #[prop(into, optional)] id: Option<String>,
    #[prop(into, default = Signal::derive(|| false))] pressed: Signal<bool>,
    #[prop(into, optional)] on_click: Option<Callback<web_sys::MouseEvent>>,
    children: Children,
) -> impl IntoView {
    view! {
        <button
            type="button"
            id=id
            class="mc-icon-btn"
            aria-label=aria_label
            aria-pressed=move || if pressed.get() { "true" } else { "false" }
            on:click=move |ev| {
                let _ = play_global_sound(&SoundCue::UiClick);
                if let Some(cb) = on_click {
                    cb.run(ev);
                }
            }
        >
            {children()}
        </button>
    }
}

#[component]
pub fn McPanel(
    #[prop(default = false)] dark: bool,
    #[prop(into, optional)] class: Option<String>,
    #[prop(into, optional)] style: Option<String>,
    children: Children,
) -> impl IntoView {
    let base = if dark {
        "mc-panel mc-panel--dark"
    } else {
        "mc-panel"
    };
    let cls = match class {
        Some(extra) if !extra.is_empty() => format!("{base} {extra}"),
        _ => base.to_string(),
    };
    view! {
        <div class=cls style=style>
            {children()}
        </div>
    }
}

#[component]
pub fn McSilverPanel(
    #[prop(into, optional)] style: Option<String>,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="mc-panel--silver" style=style>
            {children()}
        </div>
    }
}

#[component]
pub fn McDirtHeader(
    #[prop(into)] title: Signal<String>,
    #[prop(default = TextureLayer::KnowledgeOre)] icon: TextureLayer,
    #[prop(default = true)] bob_icon: bool,
    #[prop(into, optional)] title_id: Option<String>,
    #[prop(into, optional)] on_close: Option<Callback<()>>,
    #[prop(into, optional)] close_locked: Option<Signal<bool>>,
) -> impl IntoView {
    view! {
        <div class="mc-dirt-header">
            <BlockIcon layer=icon size_px=32 bob=bob_icon />
            <h2
                class=move || {
                    let t = title.get();
                    if contains_arabic(&t) || is_rtl_text(&t) {
                        "mc-dirt-header__title mc-rtl"
                    } else {
                        "mc-dirt-header__title"
                    }
                }
                dir=move || {
                    let t = title.get();
                    if contains_arabic(&t) || is_rtl_text(&t) {
                        "rtl"
                    } else {
                        "ltr"
                    }
                }
                lang=move || {
                    let t = title.get();
                    if contains_arabic(&t) { "ar" } else { "en" }
                }
                id=title_id
            >
                {move || title.get()}
            </h2>
            {on_close.map(|cb| {
                view! {
                    <button
                        type="button"
                        class="mc-close-btn"
                        aria-label=move || {
                            if close_locked.map(|s| s.get()).unwrap_or(false) {
                                "Answer the quiz correctly to unlock & close"
                            } else {
                                "Close (Esc)"
                            }
                        }
                        title=move || {
                            if close_locked.map(|s| s.get()).unwrap_or(false) {
                                "Pass the Quiz to close this popup"
                            } else {
                                "Close (Esc)"
                            }
                        }
                        on:click=move |_| {
                            let _ = play_global_sound(&SoundCue::UiClick);
                            cb.run(());
                        }
                    >
                        {move || if close_locked.map(|s| s.get()).unwrap_or(false) { "🔒" } else { "✕" }}
                    </button>
                }
            })}
        </div>
    }
}

#[component]
pub fn McSign(
    #[prop(into, optional)] title: Option<String>,
    #[prop(default = false)] error: bool,
    #[prop(into, optional)] role: Option<String>,
    children: Children,
) -> impl IntoView {
    let cls = if error {
        "mc-sign mc-sign--error"
    } else {
        "mc-sign"
    };
    view! {
        <div class=cls role=role>
            {title.map(|t| {
                let is_ar = contains_arabic(&t);
                let rtl = is_ar || is_rtl_text(&t);
                let title_cls = if rtl {
                    "mc-sign__title mc-rtl"
                } else {
                    "mc-sign__title"
                };
                view! {
                    <div
                        class=title_cls
                        dir=if rtl { "rtl" } else { "ltr" }
                        lang=if is_ar { "ar" } else { "en" }
                    >
                        {t}
                    </div>
                }
            })}
            <div>{children()}</div>
        </div>
    }
}

#[component]
pub fn McTooltip(
    #[prop(into, optional)] title: Option<String>,
    #[prop(into, optional)] style: Option<String>,
    children: Children,
) -> impl IntoView {
    view! {
        <div class="mc-tooltip" style=style>
            {title.map(|t| view! { <div class="mc-tooltip__title">{t}</div> })}
            <div>{children()}</div>
        </div>
    }
}

#[component]
pub fn McToastFrame(
    #[prop(into)] heading: String,
    #[prop(into)] name: String,
    #[prop(into, optional)] hint: Option<String>,
    #[prop(default = TextureLayer::Gold)] icon: TextureLayer,
    #[prop(into, optional)] on_click: Option<Callback<()>>,
) -> impl IntoView {
    view! {
        <button
            type="button"
            class="mc-toast"
            role="status"
            on:click=move |_| {
                let _ = play_global_sound(&SoundCue::UiClick);
                if let Some(cb) = on_click {
                    cb.run(());
                }
            }
        >
            <BlockIcon layer=icon size_px=32 />
            <div style="min-width:0;flex:1;">
                <div class="mc-toast__heading">{heading}</div>
                <div class="mc-toast__name">{name}</div>
                {hint.map(|h| view! { <div class="mc-toast__hint">{h}</div> })}
            </div>
        </button>
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum McProgressVariant {
    #[default]
    Dirt,
    Xp,
    Accent,
}

#[component]
pub fn McProgressBar(
    #[prop(into)] pct: Signal<f32>,
    #[prop(default = McProgressVariant::Dirt)] variant: McProgressVariant,
    #[prop(into, optional)] label: Option<Signal<String>>,
) -> impl IntoView {
    let cls = match variant {
        McProgressVariant::Dirt => "mc-progress",
        McProgressVariant::Xp => "mc-progress mc-progress--xp",
        McProgressVariant::Accent => "mc-progress mc-progress--accent",
    };
    view! {
        <div
            class=cls
            role="progressbar"
            aria-valuemin="0"
            aria-valuemax="100"
            aria-valuenow=move || pct.get().clamp(0.0, 100.0).round() as i32
        >
            <div
                class="mc-progress__fill"
                style=move || format!("width:{:.1}%;", pct.get().clamp(0.0, 100.0))
            />
            {label.map(|lbl| view! { <span class="mc-progress__label">{move || lbl.get()}</span> })}
        </div>
    }
}

#[component]
pub fn McChip(
    #[prop(into, optional)] tone: Option<&'static str>,
    children: Children,
) -> impl IntoView {
    let cls = match tone {
        Some("gold") => "mc-chip mc-chip--gold",
        Some("xp") => "mc-chip mc-chip--xp",
        Some("red") => "mc-chip mc-chip--red",
        Some("amethyst") => "mc-chip mc-chip--amethyst",
        _ => "mc-chip",
    };
    view! {
        <span class=cls>{children()}</span>
    }
}

/// Renders a crisp procedural 16x16 block texture icon using `emc_engine::ProceduralAtlas`,
/// automatically reflecting the active `WorldTheme`, colorblind pattern toggle, and reduced-motion.
#[component]
pub fn BlockIcon(
    layer: TextureLayer,
    #[prop(default = 32)] size_px: u32,
    #[prop(default = false)] bob: bool,
    #[prop(default = 0)] crack_stage: u8,
    #[prop(default = 0x9F27_C0DE)] seed: u32,
) -> impl IntoView {
    let theme_store = use_context::<ThemeStore>();
    let svg = Memo::new(move |_| {
        let (theme, cb, reduced) = match theme_store {
            Some(ts) => (
                ts.theme.get(),
                ts.colorblind_patterns.get(),
                ts.reduced_motion.get(),
            ),
            None => (emc_core::WorldTheme::ClassicOverworld, false, false),
        };
        cached_block_svg(theme, seed, layer, cb, crack_stage, !reduced)
    });

    let cls = if bob {
        "mc-block-icon mc-bob"
    } else {
        "mc-block-icon"
    };

    view! {
        <span
            class=cls
            style=format!("width:{size_px}px;height:{size_px}px;")
            inner_html=move || svg.get()
            aria-hidden="true"
        />
    }
}

/// Renders a pure-geometry procedural 16x16 pickaxe sprite for any `ToolTier`.
#[component]
pub fn PickaxeIcon(
    #[prop(into)] tier: Signal<ToolTier>,
    #[prop(default = 32)] size_px: u32,
) -> impl IntoView {
    view! {
        <span
            class="mc-block-icon"
            style=format!("width:{size_px}px;height:{size_px}px;")
            inner_html=move || pickaxe_svg_markup(tier.get())
            aria-hidden="true"
        />
    }
}
