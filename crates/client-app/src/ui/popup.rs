//! Knowledge Popup — The Star Feature (`PRD §10.4`, `FR-501–507`, `FR-602/603`).
//! - 640x480 logical, integer-scaled, clamped <=90vw/85vh (<768px near-fullscreen, same chrome)
//! - 48px dirt header + 32x32 bobbing block icon + pixel title + 24px close button
//! - Inventory tabs: Learn / Mind Map (COMPLETELY OMITTED from DOM when unavailable!) / Quiz
//! - Wooden sign analogy + provenance chip (page numbers ONLY) + connection hook -> waypoint
//! - Got it! +25 XP / Explain Simpler (8->5->eli5 cached) / Take Quiz
//! - 120ms pop entrance, Enchanting-Glyph skeleton, focus trap, E/Esc close, per-KU tab memory.

use crate::state::{AuthStore, PopupSource, WorldSessionStore};
use crate::ui::focus::{
    capture_active_element, focus_first_in_container, is_text_input_focused, restore_focus,
    trap_tab_in_container,
};
use crate::ui::mindmap::MindMapView;
use crate::ui::primitives::{McButton, McButtonVariant, McChip, McDirtHeader, McSign};
use crate::ui::quiz::QuizTabView;
use emc_core::{
    GameplayEventType, KnowledgeUnitDto, MindMapPayload, PopupTab, ReadingLevel, SimplifyRequest,
    AI_DISCLOSURE_TEXT,
};
use emc_engine::{play_global_sound, SoundCue, TextureLayer};
use leptos::prelude::*;
use wasm_bindgen_futures::spawn_local;

#[component]
pub fn KnowledgePopupModal(
    #[prop(into)] on_closed: Callback<()>,
    #[prop(into, optional)] on_open_atlas: Option<Callback<()>>,
) -> impl IntoView {
    let auth = expect_context::<AuthStore>();
    let session = expect_context::<WorldSessionStore>();
    let modal_ref = NodeRef::<leptos::html::Div>::new();
    let prev_focus = StoredValue::new_local(None::<web_sys::HtmlElement>);
    let simplifying = RwSignal::new(false);
    let loading_mm = RwSignal::new(false);
    let lock_warning = RwSignal::new(false);

    #[cfg(feature = "p1-librarian")]
    let librarian_q = RwSignal::new(String::new());
    #[cfg(feature = "p1-librarian")]
    let librarian_ans = RwSignal::new(Option::<emc_core::AskLibrarianResponse>::None);

    // Focus trap setup + restore on close
    Effect::new(move |_| {
        if session.active_popup.get().is_some() {
            if prev_focus.with_value(|v| v.is_none()) {
                prev_focus.set_value(capture_active_element());
            }
            if let Some(el) = modal_ref.get() {
                focus_first_in_container(el.as_ref());
            }
        } else {
            #[cfg(feature = "p1-tts")]
            cancel_tts();
            prev_focus.with_value(|el| restore_focus(el.as_ref()));
            prev_focus.set_value(None);
        }
    });

    // Fetch missing KU or MindMap on demand when popup opens
    Effect::new(move |_| {
        let Some(active) = session.active_popup.get() else {
            return;
        };
        if let PopupSource::Ku { ref ku_id, .. } = active.source {
            let kid = ku_id.clone();
            let has_ku = session.kus.get_untracked().contains_key(&kid);
            if !has_ku {
                let kid2 = kid.clone();
                spawn_local(async move {
                    let api = auth.api_client();
                    if let Ok(ku) = api.get_ku(&kid2, None).await {
                        session.kus.update(|m| {
                            m.insert(kid2, ku);
                        });
                    }
                });
            }
            let ku_mm_avail = session
                .kus
                .get_untracked()
                .get(&kid)
                .map(|k| k.mindmap_available)
                .unwrap_or(false);
            let has_mm = session.mindmaps.get_untracked().contains_key(&kid);
            if ku_mm_avail && !has_mm {
                loading_mm.set(true);
                spawn_local(async move {
                    let api = auth.api_client();
                    if let Ok(mm) = api.get_mindmap(&kid).await {
                        session.mindmaps.update(|m| {
                            m.insert(kid, mm);
                        });
                    }
                    loading_mm.set(false);
                });
            }
        }
    });

    let do_close = Callback::new(move |()| {
        if !session.can_close_active_popup() {
            lock_warning.set(true);
            session.play_cue(&SoundCue::QuizWrong);
            session.active_popup_tab.set(PopupTab::Quiz);
            return;
        }
        lock_warning.set(false);
        #[cfg(feature = "p1-tts")]
        cancel_tts();
        session.close_popup();
        on_closed.run(());
    });

    let switch_tab = move |ku_id: Option<String>, tab: PopupTab| {
        let _ = play_global_sound(&SoundCue::UiClick);
        session.active_popup_tab.set(tab);
        if let Some(kid) = ku_id {
            // Persist per-KU tab memory (FR-503) & trigger MindMap viewed advancement (#3 / #8)
            session.progress.update(|opt| {
                if let Some(p) = opt {
                    if let Some(rec) = p.ku_states.get_mut(&kid) {
                        rec.last_active_tab = tab;
                    }
                }
            });
            let mut ev = session.make_event(GameplayEventType::PopupTabChanged);
            ev.ku_id = Some(kid.clone());
            ev.tab = Some(tab);
            session.queue_event(ev, 0);

            if tab == PopupTab::Mindmap {
                let mut mv = session.make_event(GameplayEventType::MindmapViewed);
                mv.ku_id = Some(kid);
                session.queue_event(mv, 0);
            }
            let api = auth.api_client();
            spawn_local(async move {
                session.flush_sync(&api, None, None).await;
            });
        }
    };

    view! {
        // Outer closure reads ONLY `session.active_popup.get()` so progress/XP updates,
        // tab switches, and quiz-pass unlocks NEVER destroy or remount `<QuizTabView>`!
        {move || {
            let active = session.active_popup.get()?;
            let _popup_id = active.id;
            let source = active.source.clone();

            let icon_layer = match &source {
                PopupSource::Ku { icon, .. } => *icon,
                PopupSource::RegionMicroCard { .. } => TextureLayer::ChapterStone,
                PopupSource::QuizChest { .. } => TextureLayer::QuizChest,
                PopupSource::AdvancementInsight { .. } => TextureLayer::Gold,
            };
            let ku_id_opt = match &source {
                PopupSource::Ku { ku_id, .. } => Some(ku_id.clone()),
                _ => None,
            };
            let is_ku_source = matches!(source, PopupSource::Ku { .. });
            let is_quiz_chest = matches!(source, PopupSource::QuizChest { .. });

            let source_for_title = source.clone();
            let title_sig = Signal::derive(move || match &source_for_title {
                PopupSource::Ku { ku_id, .. } => session
                    .kus
                    .get()
                    .get(ku_id)
                    .map(|k| k.title.clone())
                    .unwrap_or_else(|| "Deciphering PDF Knowledge…".to_string()),
                PopupSource::RegionMicroCard { region_name, .. } => {
                    format!("Chapter Overview · {region_name}")
                }
                PopupSource::QuizChest { region_name, .. } => {
                    format!("Quiz Chest · {region_name}")
                }
                PopupSource::AdvancementInsight { toast, .. } => {
                    format!("★ {}", toast.name)
                }
            });

            let kid_mm_check = ku_id_opt.clone();
            let show_mindmap_sig = Signal::derive(move || {
                let Some(ref kid) = kid_mm_check else {
                    return false;
                };
                let mm_avail = session
                    .kus
                    .get()
                    .get(kid)
                    .map(|k| k.mindmap_available)
                    .unwrap_or(false);
                let skipped = matches!(
                    session.mindmaps.get().get(kid),
                    Some(MindMapPayload::Skipped { .. })
                );
                mm_avail && !skipped
            });

            let kid_quiz_check = ku_id_opt.clone();
            let show_quiz_sig = Signal::derive(move || {
                if is_quiz_chest {
                    return true;
                }
                let Some(ref kid) = kid_quiz_check else {
                    return false;
                };
                session
                    .kus
                    .get()
                    .get(kid)
                    .map(|k| !k.quiz_ids.is_empty())
                    .unwrap_or(true)
            });

            let kid_tab_learn = ku_id_opt.clone();
            let kid_tab_map = ku_id_opt.clone();
            let kid_tab_quiz = ku_id_opt.clone();
            let kid_got = ku_id_opt.clone();
            let kid_got_label = ku_id_opt.clone();
            let kid_simp = ku_id_opt.clone();
            let kid_take = ku_id_opt.clone();

            // Pre-compute the stable quiz_id ONCE per popup open so `<QuizTabView>` stays mounted!
            let stable_quiz_id: Option<String> = match &source {
                PopupSource::QuizChest { region_id, .. } => {
                    let wid = session.world_id.get_untracked();
                    Some(format!("chest_{wid}__{region_id}"))
                }
                PopupSource::Ku { ku_id, .. } => Some(format!("kuquiz_{ku_id}")),
                _ => None,
            };

            let source_for_learn = source.clone();
            let kid_for_mm = ku_id_opt.clone();

            Some(view! {
                <div
                    class="mc-scrim"
                    role="dialog"
                    aria-modal="true"
                    aria-labelledby="emc-popup-title"
                    data-testid="knowledge-popup"
                    node_ref=modal_ref
                    on:mousedown=move |ev: web_sys::MouseEvent| {
                        if let Some(el) = modal_ref.get() {
                            if ev.target().map(|t| t == *el.as_ref()).unwrap_or(false) {
                                do_close.run(());
                            }
                        }
                    }
                    on:keydown=move |ev: web_sys::KeyboardEvent| {
                        let key = ev.key();
                        if key == "Escape" || ((key == "e" || key == "E") && !is_text_input_focused()) {
                            ev.prevent_default();
                            ev.stop_propagation();
                            do_close.run(());
                        } else if let Some(el) = modal_ref.get() {
                            trap_tab_in_container(&ev, el.as_ref());
                        }
                    }
                >
                    <div class="mc-popup mc-modal-pop">
                        <McDirtHeader
                            title=title_sig
                            title_id="emc-popup-title"
                            icon=icon_layer
                            bob_icon=true
                            on_close=do_close
                            close_locked=Signal::derive(move || session.is_active_popup_locked())
                        />

                        {move || {
                            (lock_warning.get() && session.is_active_popup_locked()).then(|| view! {
                                <div style="padding:8px 12px;background:var(--gold);color:#1B1922;font-weight:700;font-size:14px;border-bottom:2px solid #000;">
                                    "🔒 Answer all quiz questions correctly to unlock & close this popup!"
                                </div>
                            })
                        }}

                        // Inventory Tabs Row (PRD §10.4)
                        <div class="mc-tabs" role="tablist" aria-label="Knowledge popup tabs">
                            {(!is_quiz_chest).then(|| {
                                let k = kid_tab_learn.clone();
                                view! {
                                    <button
                                        type="button"
                                        class="mc-tab"
                                        role="tab"
                                        data-testid="tab-learn"
                                        aria-selected=move || {
                                            let t = session.active_popup_tab.get();
                                            if t == PopupTab::Learn || t == PopupTab::Overview { "true" } else { "false" }
                                        }
                                        on:click=move |_| switch_tab(k.clone(), PopupTab::Learn)
                                    >"📖 Learn"</button>
                                }
                            })}

                            // FR-602/603: Mind Map tab is COMPLETELY OMITTED from DOM when unavailable!
                            {move || {
                                show_mindmap_sig.get().then(|| {
                                    let k = kid_tab_map.clone();
                                    view! {
                                        <button
                                            type="button"
                                            class="mc-tab"
                                            role="tab"
                                            data-testid="tab-mindmap"
                                            aria-selected=move || if session.active_popup_tab.get() == PopupTab::Mindmap { "true" } else { "false" }
                                            on:click=move |_| switch_tab(k.clone(), PopupTab::Mindmap)
                                        >"🗺 Mind Map"</button>
                                    }
                                })
                            }}

                            {move || {
                                show_quiz_sig.get().then(|| {
                                    let k = kid_tab_quiz.clone();
                                    view! {
                                        <button
                                            type="button"
                                            class="mc-tab"
                                            role="tab"
                                            data-testid="tab-quiz"
                                            aria-selected=move || if session.active_popup_tab.get() == PopupTab::Quiz { "true" } else { "false" }
                                            on:click=move |_| switch_tab(k.clone(), PopupTab::Quiz)
                                        >"❓ Quiz"</button>
                                    }
                                })
                            }}
                        </div>

                        // Body: each panel toggles visibility without destroying `<QuizTabView>`!
                        <div class="mc-popup__body">
                            // 1. Learn / Non-quiz panel
                            {(!is_quiz_chest).then(|| {
                                let src = source_for_learn.clone();
                                view! {
                                    <div style=move || {
                                        let t = session.active_popup_tab.get();
                                        if t == PopupTab::Learn || t == PopupTab::Overview {
                                            "display:block;"
                                        } else {
                                            "display:none;"
                                        }
                                    }>
                                        {move || match src.clone() {
                                            PopupSource::RegionMicroCard { region_name, block_type, signpost_line, .. } => {
                                                let chip_text = format!("FIRST {} BREAK · +10 XP", block_type.replace('_', " ").to_uppercase());
                                                let welcome_text = format!("Welcome to {region_name}! {signpost_line}");
                                                view! {
                                                    <div>
                                                        <McChip tone="xp">{chip_text}</McChip>
                                                        <p class="mc-popup__learn-text" style="margin-top:12px;">
                                                            {welcome_text}
                                                        </p>
                                                        <McSign title="🧭 Explorer Tip">
                                                            "Look for glowing Knowledge Ores and Insight Crystals in this biome to learn every concept in this chapter."
                                                        </McSign>
                                                        <div class="mc-popup__disclosure">{AI_DISCLOSURE_TEXT}</div>
                                                    </div>
                                                }.into_any()
                                            }
                                            PopupSource::AdvancementInsight { toast, linked_ku_id } => {
                                                let linked = linked_ku_id;
                                                let xp = toast.xp;
                                                let name = toast.name;
                                                let insight = toast.insight_text;
                                                view! {
                                                    <div>
                                                        <McChip tone="gold">{format!("ADVANCEMENT INSIGHT · +{xp} XP")}</McChip>
                                                        <div style="margin-top:12px;">
                                                            <McSign title=format!("★ {name}")>
                                                                {insight}
                                                            </McSign>
                                                        </div>
                                                        {linked.map(|kid| {
                                                            view! {
                                                                <div style="margin-top:12px;">
                                                                    <McButton
                                                                        variant=McButtonVariant::Amethyst
                                                                        on_click=Callback::new(move |_| {
                                                                            session.open_ku_popup(kid.clone(), TextureLayer::KnowledgeOre, None, None);
                                                                        })
                                                                    >
                                                                        "Open Related Concept →"
                                                                    </McButton>
                                                                </div>
                                                            }
                                                        })}
                                                        <div class="mc-popup__disclosure">{AI_DISCLOSURE_TEXT}</div>
                                                    </div>
                                                }.into_any()
                                            }
                                            PopupSource::Ku { ku_id, insight_banner, .. } => {
                                                let ku_opt = session.kus.get().get(&ku_id).cloned();
                                                let cur_level = session.active_popup_level.get();
                                                if let Some(ku) = ku_opt {
                                                    render_learn_tab(
                                                        ku,
                                                        cur_level,
                                                        insight_banner,
                                                        session,
                                                        #[cfg(feature = "p1-librarian")]
                                                        auth,
                                                        #[cfg(feature = "p1-librarian")]
                                                        librarian_q,
                                                        #[cfg(feature = "p1-librarian")]
                                                        librarian_ans,
                                                    )
                                                } else {
                                                    view! {
                                                        <div class="mc-glyph-skeleton" aria-busy="true" data-testid="glyph-skeleton">
                                                            <div class="mc-glyph-bar">"◈ ❖ ⟐ ⬡ ◈ ❖"</div>
                                                            <div class="mc-glyph-bar" style="width:88%;">"⟐ ⬡ ◈ ❖ ⟐"</div>
                                                            <div class="mc-glyph-bar" style="width:72%;">"❖ ◈ ⬡ ⟐"</div>
                                                        </div>
                                                    }.into_any()
                                                }
                                            }
                                            PopupSource::QuizChest { .. } => view! { <div /> }.into_any(),
                                        }}
                                    </div>
                                }
                            })}

                            // 2. Mind Map panel (only rendered when available & selected)
                            {kid_for_mm.map(|kid| {
                                view! {
                                    <div style=move || {
                                        if session.active_popup_tab.get() == PopupTab::Mindmap && show_mindmap_sig.get() {
                                            "display:block;"
                                        } else {
                                            "display:none;"
                                        }
                                    }>
                                        {move || {
                                            if session.active_popup_tab.get() != PopupTab::Mindmap || !show_mindmap_sig.get() {
                                                return view! { <div /> }.into_any();
                                            }
                                            let mm_opt = session.mindmaps.get().get(&kid).cloned();
                                            if loading_mm.get() {
                                                view! {
                                                    <div class="mc-glyph-skeleton" aria-busy="true">
                                                        <div class="mc-glyph-bar">"❖ ⟐ ◈ ⬡ ❖"</div>
                                                        <div class="mc-glyph-bar">"⬡ ◈ ❖ ⟐"</div>
                                                    </div>
                                                }.into_any()
                                            } else if let Some(mm) = mm_opt {
                                                view! {
                                                    <MindMapView
                                                        payload=mm
                                                        on_open_ku=Callback::new(move |target_ku| {
                                                            session.open_ku_popup(target_ku, TextureLayer::KnowledgeOre, None, None);
                                                        })
                                                        on_open_atlas=Callback::new(move |()| {
                                                            if let Some(cb) = on_open_atlas {
                                                                cb.run(());
                                                            }
                                                        })
                                                    />
                                                }.into_any()
                                            } else {
                                                view! {
                                                    <div class="mc-glyph-skeleton" aria-busy="true">
                                                        <div class="mc-glyph-bar">"◈ ❖ ⟐ ⬡ ◈"</div>
                                                    </div>
                                                }.into_any()
                                            }
                                        }}
                                    </div>
                                }
                            })}

                            // 3. Persistent Quiz Panel — NEVER unmounts on answer submission or progress updates!
                            {stable_quiz_id.map(|qid| {
                                view! {
                                    <div style=move || {
                                        if is_quiz_chest || session.active_popup_tab.get() == PopupTab::Quiz {
                                            "display:block;"
                                        } else {
                                            "display:none;"
                                        }
                                    }>
                                        <QuizTabView
                                            quiz_id=qid
                                            on_all_correct=Callback::new(move |()| {
                                                lock_warning.set(false);
                                                session.mark_active_popup_quiz_passed();
                                            })
                                            on_error_unlock=Callback::new(move |()| {
                                                session.mark_active_popup_quiz_passed();
                                            })
                                            on_finish=do_close
                                        />
                                    </div>
                                }
                            })}
                        </div>

                        // Footer Action Buttons (PRD §10.4)
                        {is_ku_source.then(|| {
                            let k_got = kid_got.clone();
                            let k_got_lbl = kid_got_label.clone();
                            let k_simp = kid_simp.clone();
                            let k_take = kid_take.clone();
                            view! {
                                <div class="mc-popup__footer">
                                    <McButton
                                        variant=McButtonVariant::Xp
                                        id="popup-got-it"
                                        on_click=Callback::new(move |_| {
                                            if let Some(kid) = k_got.clone() {
                                                let pay = session.mark_ku_optimistic_learned(&kid);
                                                if pay > 0 {
                                                    session.play_cue(&SoundCue::QuizCorrect);
                                                }
                                                let mut ev = session.make_event(GameplayEventType::GotItClicked);
                                                ev.ku_id = Some(kid);
                                                session.queue_event(ev, 0);
                                                let api = auth.api_client();
                                                spawn_local(async move {
                                                    session.flush_sync(&api, None, None).await;
                                                });
                                            }
                                            if !session.can_close_active_popup() {
                                                session.active_popup_tab.set(PopupTab::Quiz);
                                            } else {
                                                do_close.run(());
                                            }
                                        })
                                    >
                                        {move || {
                                            let locked = session.is_active_popup_locked();
                                            let already_learned = k_got_lbl
                                                .as_ref()
                                                .and_then(|id| {
                                                    session.progress.get().and_then(|p| {
                                                        p.ku_states.get(id).map(|r| r.state.is_learned_or_mastered())
                                                    })
                                                })
                                                .unwrap_or(false);
                                            if locked {
                                                "Got it! → Answer Quiz"
                                            } else if already_learned {
                                                "✓ Learned — Close"
                                            } else {
                                                "Got it! +25 XP"
                                            }
                                        }}
                                    </McButton>

                                    <McButton
                                        variant=McButtonVariant::Stone
                                        id="popup-explain-simpler"
                                        disabled=Signal::derive(move || simplifying.get())
                                        on_click=Callback::new(move |_| {
                                            let cur_level = session.active_popup_level.get_untracked();
                                            if cur_level == ReadingLevel::Eli5 {
                                                session.active_popup_level.set(ReadingLevel::Grade8);
                                                session.active_popup_tab.set(PopupTab::Learn);
                                                return;
                                            }
                                            let Some(kid) = k_simp.clone() else { return; };
                                            let next_lvl = cur_level.next_simpler();
                                            let cached_text = session
                                                .kus
                                                .get_untracked()
                                                .get(&kid)
                                                .and_then(|k| k.levels.get(next_lvl).map(str::to_string));
                                            if cached_text.is_some() {
                                                session.active_popup_level.set(next_lvl);
                                                session.active_popup_tab.set(PopupTab::Learn);
                                                session.play_cue(&SoundCue::PopupOpen);
                                                return;
                                            }
                                            simplifying.set(true);
                                            let wid = session.world_id.get_untracked();
                                            spawn_local(async move {
                                                let api = auth.api_client();
                                                let req = SimplifyRequest {
                                                    world_id: Some(wid),
                                                    from_level: Some(cur_level),
                                                };
                                                if let Ok(resp) = api.simplify_ku(&kid, &req).await {
                                                    session.kus.update(|m| {
                                                        if let Some(k) = m.get_mut(&kid) {
                                                            k.levels.set(resp.level, resp.text.clone());
                                                        }
                                                    });
                                                    session.active_popup_level.set(resp.level);
                                                    session.active_popup_tab.set(PopupTab::Learn);
                                                    if !resp.new_advancements.is_empty() {
                                                        session.enqueue_advancements(resp.new_advancements);
                                                    }
                                                    session.play_cue(&SoundCue::PopupOpen);
                                                }
                                                simplifying.set(false);
                                            });
                                        })
                                    >
                                        {move || {
                                            let cur_level = session.active_popup_level.get();
                                            if simplifying.get() {
                                                "Simplifying…"
                                            } else if cur_level == ReadingLevel::Eli5 {
                                                "↺ Grade 8"
                                            } else if cur_level == ReadingLevel::Grade5 {
                                                "Like I'm 5"
                                            } else {
                                                "Explain Simpler"
                                            }
                                        }}
                                    </McButton>

                                    {move || {
                                        show_quiz_sig.get().then(|| {
                                            let kt = k_take.clone();
                                            view! {
                                                <McButton
                                                    variant=McButtonVariant::Gold
                                                    id="popup-take-quiz"
                                                    on_click=Callback::new(move |_| switch_tab(kt.clone(), PopupTab::Quiz))
                                                >
                                                    "Take Quiz"
                                                </McButton>
                                            }
                                        })
                                    }}
                                </div>
                            }
                        })}
                    </div>
                </div>
            })
        }}
    }
}

fn render_learn_tab(
    ku: KnowledgeUnitDto,
    level: ReadingLevel,
    insight_banner: Option<String>,
    session: WorldSessionStore,
    #[cfg(feature = "p1-librarian")] auth: AuthStore,
    #[cfg(feature = "p1-librarian")] librarian_q: RwSignal<String>,
    #[cfg(feature = "p1-librarian")] librarian_ans: RwSignal<
        Option<emc_core::AskLibrarianResponse>,
    >,
) -> AnyView {
    let body_text = ku
        .levels
        .get(level)
        .unwrap_or(&ku.levels.grade_8)
        .to_string();
    let is_rtl = crate::ui::primitives::is_rtl_text(&body_text)
        || crate::ui::primitives::is_rtl_text(&ku.title);
    let lvl_label = match (level, is_rtl) {
        (ReadingLevel::Grade8, true) => "شرح واضح · أساسي",
        (ReadingLevel::Grade5, true) => "شرح مبسّط",
        (ReadingLevel::Eli5, true) => "شرح سهل جداً",
        (ReadingLevel::Grade8, false) => "GRADE 8 · DEFAULT",
        (ReadingLevel::Grade5, false) => "GRADE 5 · SIMPLER",
        (ReadingLevel::Eli5, false) => "LIKE I'M 5",
    };
    let page_label = if is_rtl {
        if ku.page_span[0] == ku.page_span[1] {
            format!("📄 من صفحة {} في ملف PDF", ku.page_span[0])
        } else {
            format!(
                "📄 من الصفحات {}–{} في ملف PDF",
                ku.page_span[0], ku.page_span[1]
            )
        }
    } else if ku.page_span[0] == ku.page_span[1] {
        format!("📄 Based on page {} of your PDF", ku.page_span[0])
    } else {
        format!(
            "📄 Based on pages {}–{} of your PDF",
            ku.page_span[0], ku.page_span[1]
        )
    };
    let low_conf = ku.confidence < 0.65;
    let target_ku = ku.connection_target_ku_id.clone();
    let analogy_title = if is_rtl {
        "💡 تخيّل الأمر مثل…"
    } else {
        "💡 Think of it like…"
    };
    let example_prefix = if is_rtl { "مثال: " } else { "Example: " };

    #[cfg(feature = "p1-tts")]
    let tts_text = format!(
        "{}. Think of it like: {}. Example: {}",
        body_text, ku.analogy, ku.example
    );

    #[cfg(feature = "p1-librarian")]
    let ku_id_lib = ku.id.clone();

    view! {
        <div
            data-testid="learn-tab-body"
            dir=if is_rtl { "rtl" } else { "ltr" }
            class=if is_rtl { "mc-tab-pane-in mc-rtl" } else { "mc-tab-pane-in" }
        >
            <div style="display:flex;flex-wrap:wrap;gap:6px;align-items:center;margin-bottom:10px;">
                <McChip tone="xp">{lvl_label}</McChip>
                {low_conf.then(|| view! {
                    <McChip tone="gold">"⚠ Cautious reading — verify with your source"</McChip>
                })}
                {#[cfg(feature = "p1-tts")]
                {
                    let speech = tts_text.clone();
                    view! {
                        <McButton on_click=Callback::new(move |_| speak_tts(&speech))>
                            "🔊 Read Aloud"
                        </McButton>
                    }
                }}
            </div>

            {insight_banner.map(|ins| {
                view! {
                    <div style="margin-bottom:10px;">
                        <McSign title="★ Advancement Insight">{ins}</McSign>
                    </div>
                }
            })}

            <p class="mc-popup__learn-text" data-testid="learn-body-text">{body_text}</p>

            <McSign title=analogy_title>
                {ku.analogy.clone()}
            </McSign>

            <div class="mc-popup__example">
                <strong>{example_prefix}</strong>
                {ku.example.clone()}
            </div>

            <div style="display:flex;flex-wrap:wrap;align-items:center;gap:8px;margin-top:8px;">
                <McChip>{page_label}</McChip>
            </div>

            <div class="mc-popup__hook">
                <span>"🧭 " {ku.connection_hook.clone()}</span>
                {target_ku.map(|tid| {
                    view! {
                        <div style="margin-left:auto;">
                            <McButton
                                variant=McButtonVariant::Amethyst
                                on_click=Callback::new(move |_| {
                                    let _ = session.set_waypoint_to_ku(&tid);
                                    session.play_cue(&SoundCue::OreReveal);
                                })
                            >
                                "Set Waypoint"
                            </McButton>
                        </div>
                    }
                })}
            </div>

            {#[cfg(feature = "p1-librarian")]
            {
                let kid = ku_id_lib.clone();
                view! {
                    <div style="margin-top:12px;padding:10px;background:rgba(0,0,0,0.08);box-shadow:0 0 0 2px #000;">
                        <div style="font-weight:700;margin-bottom:6px;">"📚 Ask the Librarian (P1)"</div>
                        <div style="display:flex;gap:6px;">
                            <input
                                type="text"
                                class="mc-input"
                                placeholder="Ask a question grounded in this PDF…"
                                prop:value=move || librarian_q.get()
                                on:input=move |ev| librarian_q.set(event_target_value(&ev))
                            />
                            <McButton
                                variant=McButtonVariant::Amethyst
                                on_click=Callback::new(move |_| {
                                    let q = librarian_q.get_untracked();
                                    if q.trim().is_empty() {
                                        return;
                                    }
                                    let kid2 = kid.clone();
                                    spawn_local(async move {
                                        let api = auth.api_client();
                                        if let Ok(resp) = api.ask_librarian(&kid2, q).await {
                                            librarian_ans.set(Some(resp));
                                        }
                                    });
                                })
                            >
                                "Ask"
                            </McButton>
                        </div>
                        {move || librarian_ans.get().map(|ans| view! {
                            <div style="margin-top:8px;">
                                <McSign title=if ans.refused { "Librarian" } else { "Librarian (Grounded)" }>
                                    {ans.answer}
                                </McSign>
                            </div>
                        })}
                    </div>
                }
            }}

            <div class="mc-popup__disclosure">{ku.ai_disclosure}</div>
        </div>
    }
    .into_any()
}

#[cfg(feature = "p1-tts")]
fn speak_tts(text: &str) {
    #[cfg(target_arch = "wasm32")]
    if let Some(synth) = web_sys::window().and_then(|w| w.speech_synthesis().ok()) {
        synth.cancel();
        if let Ok(utt) = web_sys::SpeechSynthesisUtterance::new_with_text(text) {
            synth.speak(&utt);
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        let _ = text;
    }
}

#[cfg(feature = "p1-tts")]
fn cancel_tts() {
    #[cfg(target_arch = "wasm32")]
    if let Some(synth) = web_sys::window().and_then(|w| w.speech_synthesis().ok()) {
        synth.cancel();
    }
}
