//! Advancements Tree Modal (`Tab` key, `PRD §10.5`, `§9.3`, `FR-702–703`).
//! Renders all 22 launch advancements with Task/Goal/Challenge frames, locked grayscale + purple hints,
//! progress counters, and click-to-open grounded Insight Popup.

use crate::state::WorldSessionStore;
use crate::ui::focus::{focus_first_in_container, trap_tab_in_container};
use crate::ui::primitives::{BlockIcon, McChip, McDirtHeader, McPanel, McTooltip};
use emc_core::{
    AdvancementDto, AdvancementFrame, AdvancementToast, ADVANCEMENT_CATALOG, AI_DISCLOSURE_TEXT,
};
use emc_engine::{play_global_sound, SoundCue, TextureLayer};
use leptos::prelude::*;

#[component]
pub fn AdvancementTreeModal() -> impl IntoView {
    let session = expect_context::<WorldSessionStore>();
    let modal_ref = NodeRef::<leptos::html::Div>::new();
    let hovered_locked = RwSignal::new(Option::<(String, String)>::None);

    Effect::new(move |_| {
        if session.adv_tree_open.get() {
            if let Some(el) = modal_ref.get() {
                focus_first_in_container(el.as_ref());
            }
        }
    });

    let close = Callback::new(move |()| {
        session.adv_tree_open.set(false);
    });

    view! {
        {move || {
            if !session.adv_tree_open.get() {
                return None;
            }
            let server_list = session.advancements.get();
            let list: Vec<AdvancementDto> = if server_list.len() == 22 {
                server_list
            } else {
                ADVANCEMENT_CATALOG
                    .iter()
                    .map(|spec| AdvancementDto {
                        id: spec.id,
                        slug: spec.slug.to_string(),
                        name: spec.name.to_string(),
                        frame: spec.frame,
                        xp: spec.xp,
                        earned: false,
                        earned_at: None,
                        insight_text: None,
                        insight_ku_ref: None,
                        ai_disclosure: AI_DISCLOSURE_TEXT.to_string(),
                    })
                    .collect()
            };

            let earned_count = list.iter().filter(|a| a.earned).count();
            let prog = session.progress.get();
            let learned_kus = prog.as_ref().map(|p| p.kus_learned_count).unwrap_or(0);
            let total_kus = session.kus.get().len();
            let maps_viewed = prog.as_ref().map(|p| p.mindmaps_viewed_count).unwrap_or(0);
            let unlocked_regions = prog.as_ref().map(|p| p.unlocked_regions.len()).unwrap_or(1);
            let total_regions = session.manifest.get().map(|m| m.regions.len()).unwrap_or(1);

            Some(view! {
                <div
                    class="mc-scrim"
                    role="dialog"
                    aria-modal="true"
                    aria-labelledby="emc-adv-title"
                    data-testid="advancement-tree-modal"
                    node_ref=modal_ref
                    on:keydown=move |ev: web_sys::KeyboardEvent| {
                        if ev.key() == "Escape" || ev.key() == "Tab" {
                            if ev.key() == "Escape" {
                                ev.prevent_default();
                                ev.stop_propagation();
                                close.run(());
                            } else if let Some(el) = modal_ref.get() {
                                trap_tab_in_container(&ev, el.as_ref());
                            }
                        }
                    }
                >
                    <div class="mc-panel--dark mc-modal-pop" style="width:min(960px,94vw);max-height:88vh;display:flex;flex-direction:column;">
                        <McDirtHeader
                            title=Signal::derive(move || format!("Advancements ({earned_count}/22)"))
                            title_id="emc-adv-title"
                            icon=TextureLayer::Gold
                            bob_icon=false
                            on_close=close
                        />

                        // Progress Counters Bar (§10.5)
                        <div style="display:flex;flex-wrap:wrap;gap:8px;padding:10px 14px;background:var(--bg2);border-bottom:2px solid #000;">
                            <McChip tone="xp">{format!("Knowledge Ores {learned_kus}/{total_kus}")}</McChip>
                            <McChip>{format!("Flash Cards {maps_viewed}")}</McChip>
                            <McChip tone="amethyst">{format!("Regions {unlocked_regions}/{total_regions}")}</McChip>
                            <McChip tone="gold">{format!("Advancements {earned_count}/22")}</McChip>
                        </div>

                        // 22-Node Tree Grid
                        <div style="flex:1;overflow-y:auto;padding:16px;">
                            <div style="display:grid;grid-template-columns:repeat(auto-fill,minmax(168px,1fr));gap:12px;">
                                {list.into_iter().map(|adv| {
                                    let frame_cls = match adv.frame {
                                        AdvancementFrame::Task => "mc-adv-node",
                                        AdvancementFrame::Goal => "mc-adv-node mc-adv-node--goal",
                                        AdvancementFrame::Challenge => "mc-adv-node mc-adv-node--challenge",
                                    };
                                    let full_cls = if adv.earned {
                                        frame_cls.to_string()
                                    } else {
                                        format!("{frame_cls} mc-adv-node--locked")
                                    };
                                    let icon = match adv.id {
                                        1 | 16 => TextureLayer::GrassSide,
                                        2 => TextureLayer::KnowledgeOre,
                                        3 | 7 => TextureLayer::QuizChest,
                                        4 | 13 => TextureLayer::LoreBookshelf,
                                        8 => TextureLayer::Amethyst,
                                        9 => TextureLayer::RuneDoor,
                                        10 => TextureLayer::InsightCrystal,
                                        11 => TextureLayer::ChapterStone,
                                        12 | 19 => TextureLayer::Deepslate,
                                        14 | 17 => TextureLayer::BeaconOfRecall,
                                        20 => TextureLayer::StoryCampfire,
                                        21 => TextureLayer::Diamond,
                                        _ => TextureLayer::Gold,
                                    };
                                    let hint = ADVANCEMENT_CATALOG
                                        .iter()
                                        .find(|s| s.id == adv.id)
                                        .map(|s| s.hint.to_string())
                                        .unwrap_or_else(|| "Keep exploring to unlock!".to_string());
                                    let name_h = adv.name.clone();
                                    let hint_h = hint.clone();
                                    let adv_click = adv.clone();

                                    view! {
                                        <button
                                            type="button"
                                            class=full_cls
                                            data-testid=format!("adv-node-{}", adv.id)
                                            on:mouseenter=move |_| {
                                                hovered_locked.set(Some((name_h.clone(), hint_h.clone())));
                                            }
                                            on:focus=move |_| {
                                                hovered_locked.set(Some((adv.name.clone(), hint.clone())));
                                            }
                                            on:click=move |_| {
                                                let _ = play_global_sound(&SoundCue::UiClick);
                                                if adv_click.earned {
                                                    let toast = AdvancementToast {
                                                        id: adv_click.id,
                                                        slug: adv_click.slug.clone(),
                                                        name: adv_click.name.clone(),
                                                        frame: adv_click.frame,
                                                        xp: adv_click.xp,
                                                        insight_text: adv_click.insight_text.clone().unwrap_or_else(|| {
                                                            format!("Earned '{}'! Every verified concept connects across your document.", adv_click.name)
                                                        }),
                                                        auto_open_modal: false,
                                                    };
                                                    session.open_advancement_insight(toast, adv_click.insight_ku_ref.clone());
                                                }
                                            }
                                        >
                                            <BlockIcon layer=icon size_px=34 />
                                            <div style="margin-top:6px;font-weight:700;font-size:14px;">
                                                {adv_click.name.clone()}
                                            </div>
                                            <div style="font-size:12px;color:var(--gold);">
                                                {format!("+{} XP · {:?}", adv_click.xp, adv_click.frame)}
                                            </div>
                                        </button>
                                    }
                                }).collect::<Vec<_>>()}
                            </div>
                        </div>

                        // Purple Hint Tooltip Footer for Locked/Hovered Advancements (§10.5)
                        <McPanel dark=true style="padding:10px 14px;border-top:2px solid #000;">
                            {move || match hovered_locked.get() {
                                Some((title, hint)) => view! {
                                    <McTooltip title=title>{hint}</McTooltip>
                                }.into_any(),
                                None => view! {
                                    <div style="color:var(--text-muted-on-dark);">
                                        "Hover or focus any node for unlock hints. Click any earned advancement to read its grounded Insight."
                                    </div>
                                }.into_any(),
                            }}
                        </McPanel>
                    </div>
                </div>
            })
        }}
    }
}
