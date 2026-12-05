//! Interactive Design System Gallery (`/dev/design-tokens`) verifiable against
//! `ERP.html` artboards `AB-01..AB-07` and `PRD §10.1`.

use crate::state::ThemeStore;
use crate::ui::brand::BrandLockup;
use crate::ui::focus::{
    capture_active_element, focus_first_in_container, restore_focus, trap_tab_in_container,
};
use crate::ui::primitives::{
    BlockIcon, McButton, McButtonVariant, McChip, McDirtHeader, McIconButton, McPanel,
    McProgressBar, McProgressVariant, McSign, McSilverPanel, McToastFrame, McTooltip, PickaxeIcon,
};
use emc_core::ToolTier;
use emc_engine::{
    global_audio_settings, play_global_sound, set_global_muted, SoundCue, TextureLayer,
    ThemePalette, CORE_COLORS,
};
use leptos::prelude::*;

#[component]
pub fn DesignGalleryPage() -> impl IntoView {
    let theme_store = expect_context::<ThemeStore>();
    let active_tab = RwSignal::new(0u8);
    let crack_stage = RwSignal::new(4u8);
    let muted = RwSignal::new(global_audio_settings().muted);
    let modal_open = RwSignal::new(false);
    let modal_ref = NodeRef::<leptos::html::Div>::new();
    let prev_focus = StoredValue::new_local(None::<web_sys::HtmlElement>);

    let open_modal = Callback::new(move |_| {
        prev_focus.set_value(capture_active_element());
        modal_open.set(true);
        let _ = play_global_sound(&SoundCue::PopupOpen);
    });

    let close_modal = Callback::new(move |()| {
        modal_open.set(false);
        prev_focus.with_value(|el| restore_focus(el.as_ref()));
    });

    Effect::new(move |_| {
        if modal_open.get() {
            if let Some(el) = modal_ref.get() {
                focus_first_in_container(el.as_ref());
            }
        }
    });

    let prd_blocks = [
        (
            "Knowledge Ore",
            TextureLayer::KnowledgeOre,
            "+10 XP · CB #1",
        ),
        (
            "Insight Crystal",
            TextureLayer::InsightCrystal,
            "+15 XP · CB #2",
        ),
        (
            "Chapter Stone",
            TextureLayer::ChapterStone,
            "+10 XP · CB #1",
        ),
        ("Quiz Chest", TextureLayer::QuizChest, "+5/q · CB #4"),
        (
            "Beacon of Recall",
            TextureLayer::BeaconOfRecall,
            "+25/card · CB #7",
        ),
        ("Rune Door", TextureLayer::RuneDoor, "60% Gate · CB #3"),
        ("Lore Bookshelf", TextureLayer::LoreBookshelf, "Codex"),
        ("Story Campfire", TextureLayer::StoryCampfire, "+10 XP"),
        ("Border Bedrock", TextureLayer::BorderBedrock, "Unbreakable"),
        ("Formula Plinth", TextureLayer::FormulaPlinth, "CB #5"),
        ("Diagram Painting", TextureLayer::DiagramPainting, "CB #6"),
        ("Guardian Shrine", TextureLayer::GuardianShrine, "CB #8"),
    ];

    let core_swatches = [
        ("Grass Green", CORE_COLORS.grass_green),
        ("Dirt Brown", CORE_COLORS.dirt_brown),
        ("Stone Gray", CORE_COLORS.stone_gray),
        ("UI Silver", CORE_COLORS.ui_silver),
        ("XP Green", CORE_COLORS.xp_green),
        ("Gold", CORE_COLORS.gold),
        ("Diamond Cyan", CORE_COLORS.diamond_cyan),
        ("Redstone Red", CORE_COLORS.redstone_red),
        ("Deepslate", CORE_COLORS.deepslate),
    ];

    view! {
        <header class="mc-topbar">
            <BrandLockup />
            <div style="flex:1;" />
            <McChip tone="gold">"DESIGN SYSTEM GALLERY · AB-01..07"</McChip>
            <McIconButton
                aria_label="Toggle master mute"
                pressed=Signal::derive(move || !muted.get())
                on_click=Callback::new(move |_| {
                    let next = !muted.get_untracked();
                    muted.set(next);
                    set_global_muted(next);
                })
            >
                {move || if muted.get() { "🔇" } else { "🔊" }}
            </McIconButton>
        </header>

        <main class="mc-gallery">
            // Live Theme & Accessibility Controls (FR-307, FR-1102)
            <McPanel style="padding:16px;">
                <h1 class="mc-px" style="margin:0 0 12px;color:var(--gold);font-size:calc(20px * var(--ui-scale));">
                    "LIVE THEME & ACCESSIBILITY CONTROLS"
                </h1>
                <div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(210px,1fr));gap:12px;align-items:end;">
                    <div>
                        <label for="gal-theme" style="display:block;margin-bottom:4px;font-weight:700;">
                            "World Theme (FR-307)"
                        </label>
                        <select
                            id="gal-theme"
                            class="mc-select"
                            on:change=move |ev| {
                                let v = event_target_value(&ev);
                                theme_store.theme.set(ThemePalette::parse_theme_str(&v));
                            }
                        >
                            {ThemePalette::ALL.iter().map(|p| {
                                let attr = p.data_theme_attr;
                                let label = p.label;
                                view! {
                                    <option value=attr selected=move || theme_store.theme.get().as_str() == attr>
                                        {label}
                                    </option>
                                }
                            }).collect::<Vec<_>>()}
                        </select>
                    </div>

                    <div>
                        <label for="gal-scale" style="display:block;margin-bottom:4px;font-weight:700;">
                            {move || format!("UI Scale: {}%", theme_store.ui_scale_pct.get())}
                        </label>
                        <input
                            id="gal-scale"
                            class="mc-range"
                            type="range"
                            min="100"
                            max="150"
                            step="10"
                            prop:value=move || theme_store.ui_scale_pct.get().to_string()
                            on:input=move |ev| {
                                if let Ok(v) = event_target_value(&ev).parse::<u16>() {
                                    theme_store.ui_scale_pct.set(v.clamp(100, 150));
                                }
                            }
                        />
                    </div>

                    <McButton
                        variant=McButtonVariant::Stone
                        on_click=Callback::new(move |_| {
                            theme_store.readable_font.update(|v| *v = !*v);
                        })
                    >
                        {move || if theme_store.readable_font.get() {
                            "Font: Atkinson ✓"
                        } else {
                            "Font: Silkscreen"
                        }}
                    </McButton>

                    <McButton
                        variant=McButtonVariant::Stone
                        on_click=Callback::new(move |_| {
                            theme_store.reduced_motion.update(|v| *v = !*v);
                        })
                    >
                        {move || if theme_store.reduced_motion.get() {
                            "Reduced Motion: ON"
                        } else {
                            "Reduced Motion: OFF"
                        }}
                    </McButton>

                    <McButton
                        variant=McButtonVariant::Amethyst
                        on_click=Callback::new(move |_| {
                            theme_store.colorblind_patterns.update(|v| *v = !*v);
                        })
                    >
                        {move || if theme_store.colorblind_patterns.get() {
                            "CB Patterns: ON"
                        } else {
                            "CB Patterns: OFF"
                        }}
                    </McButton>
                </div>
            </McPanel>

            // AB-02: Core Palette Swatches
            <McPanel style="padding:16px;">
                <h2 class="mc-px" style="margin:0 0 12px;color:var(--accent);">"AB-02 · CORE PALETTE (PRD §10.1)"</h2>
                <div style="display:grid;grid-template-columns:repeat(auto-fill,minmax(160px,1fr));gap:10px;">
                    {core_swatches.into_iter().map(|(name, hex)| {
                        view! {
                            <div class="mc-panel--dark" style="padding:8px;">
                                <div style=format!("height:44px;background:{hex};box-shadow:0 0 0 2px #000;margin-bottom:6px;") />
                                <div style="font-weight:700;">{name}</div>
                                <code style="color:var(--gold);">{hex}</code>
                            </div>
                        }
                    }).collect::<Vec<_>>()}
                </div>
            </McPanel>

            // AB-03: Chrome Grammar (Buttons, Signs, Tooltips, Progress Bars, Toasts, Tabs)
            <McPanel style="padding:16px;">
                <h2 class="mc-px" style="margin:0 0 12px;color:var(--accent);">"AB-03 · MINECRAFT CHROME GRAMMAR"</h2>
                <div style="display:flex;flex-wrap:wrap;gap:10px;margin-bottom:16px;">
                    <McButton variant=McButtonVariant::Stone>"Stone Button"</McButton>
                    <McButton variant=McButtonVariant::Xp>"Got it! +25 XP"</McButton>
                    <McButton variant=McButtonVariant::Gold>"Advancement"</McButton>
                    <McButton variant=McButtonVariant::Amethyst>"Waypoint"</McButton>
                    <McButton variant=McButtonVariant::Danger>"Delete"</McButton>
                    <McButton disabled=Signal::derive(|| true)>"Disabled"</McButton>
                    <McButton variant=McButtonVariant::Gold on_click=open_modal>
                        "Test Focus-Trapped Modal"
                    </McButton>
                </div>

                <div style="display:grid;grid-template-columns:repeat(auto-fit,minmax(280px,1fr));gap:14px;">
                    <McSilverPanel>
                        <McDirtHeader
                            title=Signal::derive(|| "The Light Reactions".to_string())
                            icon=TextureLayer::KnowledgeOre
                        />
                        <div class="mc-tabs" role="tablist">
                            <button
                                type="button"
                                class="mc-tab"
                                role="tab"
                                aria-selected=move || if active_tab.get() == 0 { "true" } else { "false" }
                                on:click=move |_| active_tab.set(0)
                            >"📖 Learn"</button>
                            <button
                                type="button"
                                class="mc-tab"
                                role="tab"
                                aria-selected=move || if active_tab.get() == 1 { "true" } else { "false" }
                                on:click=move |_| active_tab.set(1)
                            >"🃏 Flash Cards"</button>
                            <button
                                type="button"
                                class="mc-tab"
                                role="tab"
                                aria-selected=move || if active_tab.get() == 2 { "true" } else { "false" }
                                on:click=move |_| active_tab.set(2)
                            >"❓ Quiz"</button>
                        </div>
                        <div style="padding:14px;">
                            <p style="margin:0 0 10px;">
                                {move || match active_tab.get() {
                                    0 => "Silver inventory panel with seamless active tab, wooden analogy sign, and WCAG AAA dark ink.",
                                    1 => "Interactive Flash Cards deck with active-recall prompts, page citations, flip states, and mastery tracking.",
                                    _ => "Beveled 4-option quiz cards with instant feedback and zero XP penalty on wrong answers.",
                                }}
                            </p>
                            <McSign title="💡 Think of it like…">
                                "Solar panels charging batteries for a kitchen that cooks later."
                            </McSign>
                        </div>
                    </McSilverPanel>

                    <div style="display:flex;flex-direction:column;gap:12px;">
                        <McTooltip title="Purple-Border Item Tooltip (#2D0A63)">
                            "Used for study callout cards and locked advancement requirement hints."
                        </McTooltip>
                        <McSign title="Parchment Too Long!" error=true role="alert">
                            "Friendly validation errors always render as beveled wooden signs (FR-101)."
                        </McSign>
                        <McToastFrame
                            heading="Advancement made!"
                            name="Getting an Education"
                            hint="Click for grounded insight (320×64, 5s dwell)"
                            icon=TextureLayer::GrassSide
                            on_click=Callback::new(|()| {
                                let _ = play_global_sound(&SoundCue::Advancement {
                                    name: "Getting an Education".to_string(),
                                });
                            })
                        />
                        <McProgressBar
                            pct=Signal::derive(|| 64.0)
                            variant=McProgressVariant::Dirt
                            label=Signal::derive(|| "Building World · 64%".to_string())
                        />
                        <McProgressBar
                            pct=Signal::derive(|| 75.0)
                            variant=McProgressVariant::Xp
                            label=Signal::derive(|| "Lv 4 · 300 / 400 XP".to_string())
                        />
                    </div>
                </div>
            </McPanel>

            // AB-04: Procedural 16x16 Block Taxonomy + 10-Stage Cracks + Pickaxe Tiers
            <McPanel style="padding:16px;">
                <div style="display:flex;flex-wrap:wrap;align-items:center;gap:14px;margin-bottom:12px;">
                    <h2 class="mc-px" style="margin:0;color:var(--accent);">"AB-04 · PROCEDURAL 16×16 BLOCKS (ZERO MOJANG ASSETS)"</h2>
                    <label style="margin-left:auto;display:flex;align-items:center;gap:8px;">
                        <span>{move || format!("Crack Stage: {}/10", crack_stage.get())}</span>
                        <input
                            type="range"
                            class="mc-range"
                            style="width:140px;"
                            min="0"
                            max="10"
                            prop:value=move || crack_stage.get().to_string()
                            on:input=move |ev| {
                                if let Ok(v) = event_target_value(&ev).parse::<u8>() {
                                    crack_stage.set(v.min(10));
                                }
                            }
                        />
                    </label>
                </div>
                <div class="mc-gallery-grid">
                    {prd_blocks.into_iter().map(|(label, layer, meta)| {
                        view! {
                            <div class="mc-panel--dark" style="padding:10px;display:flex;align-items:center;gap:12px;">
                                {move || view! {
                                    <BlockIcon layer=layer size_px=48 crack_stage=crack_stage.get() />
                                }}
                                <div>
                                    <div style="font-weight:700;">{label}</div>
                                    <div style="font-size:13px;color:var(--text-muted-on-dark);">{meta}</div>
                                </div>
                            </div>
                        }
                    }).collect::<Vec<_>>()}
                </div>

                <h3 class="mc-px" style="margin:18px 0 10px;color:var(--gold);">"LEARNING-GATED PICKAXE TIERS (§9.2)"</h3>
                <div style="display:flex;flex-wrap:wrap;gap:12px;">
                    {[
                        ("Wooden (Start)", ToolTier::Wooden),
                        ("Stone (5 KUs)", ToolTier::Stone),
                        ("Iron (15 KUs)", ToolTier::Iron),
                        ("Diamond (30 Mastered)", ToolTier::Diamond),
                    ].into_iter().map(|(lbl, tier)| {
                        view! {
                            <div class="mc-panel--dark" style="padding:10px 14px;display:flex;align-items:center;gap:10px;">
                                <PickaxeIcon tier=Signal::derive(move || tier) size_px=36 />
                                <span style="font-weight:700;">{lbl}</span>
                            </div>
                        }
                    }).collect::<Vec<_>>()}
                </div>
            </McPanel>
        </main>

        // Focus-trapped modal verification
        {move || {
            if modal_open.get() {
                Some(view! {
                    <div
                        class="mc-scrim"
                        role="dialog"
                        aria-modal="true"
                        aria-labelledby="gal-modal-title"
                        node_ref=modal_ref
                        on:keydown=move |ev| {
                            if ev.key() == "Escape" {
                                close_modal.run(());
                            } else if let Some(el) = modal_ref.get() {
                                trap_tab_in_container(&ev, el.as_ref());
                            }
                        }
                    >
                        <McSilverPanel style="width:min(520px,90vw);".to_string()>
                            <div class="mc-modal-pop">
                                <McDirtHeader
                                    title=Signal::derive(|| "Focus-Trapped Dialog".to_string())
                                    title_id="gal-modal-title"
                                    icon=TextureLayer::InsightCrystal
                                    on_close=close_modal
                                />
                                <div style="padding:16px;">
                                    <p style="margin-top:0;">
                                        "Press Tab / Shift+Tab to verify cyclic focus trapping, or press Esc to close and restore focus."
                                    </p>
                                    <div style="display:flex;gap:8px;justify-content:flex-end;">
                                        <McButton variant=McButtonVariant::Xp on_click=Callback::new(move |_| close_modal.run(()))>
                                            "Got it!"
                                        </McButton>
                                        <McButton on_click=Callback::new(move |_| close_modal.run(()))>
                                            "Close (Esc)"
                                        </McButton>
                                    </div>
                                </div>
                            </div>
                        </McSilverPanel>
                    </div>
                })
            } else {
                None
            }
        }}
    }
}
