//! Knowledge Guardian Shrine UI (`PRD §8.5`, `FR-805`, `DoD-15`).
//! Friendly stone golem portrait with glowing eyes, 10-question comprehensive quiz,
//! fail path -> teaches 2 weakest KUs (0 XP loss, unlimited retry),
//! pass path (>=80%) -> fireworks + gold world border + "World Mastered" certificate export!

use crate::state::{AuthStore, WorldSessionStore};
use crate::ui::focus::{focus_first_in_container, trap_tab_in_container};
use crate::ui::primitives::{
    BlockIcon, McButton, McButtonVariant, McChip, McDirtHeader, McSign, McSilverPanel,
};
use emc_core::{
    ExportKind, GuardianRequest, GuardianResponse, QuizAnswer, QuizItemDto, AI_DISCLOSURE_TEXT,
};
use emc_engine::{SoundCue, TextureLayer};
use leptos::prelude::*;
use uuid::Uuid;
use wasm_bindgen_futures::spawn_local;

#[component]
pub fn GuardianModal(#[prop(into)] on_victory_fireworks: Callback<()>) -> impl IntoView {
    let auth = expect_context::<AuthStore>();
    let session = expect_context::<WorldSessionStore>();
    let modal_ref = NodeRef::<leptos::html::Div>::new();

    let loading = RwSignal::new(false);
    let error_msg = RwSignal::new(Option::<String>::None);
    let nonce = RwSignal::new(Option::<Uuid>::None);
    let items = RwSignal::new(Vec::<QuizItemDto>::new());
    let answers = RwSignal::new(Vec::<Option<usize>>::new());
    let cur_idx = RwSignal::new(0usize);
    let result = RwSignal::new(Option::<GuardianResponse>::None);
    let cert_url = RwSignal::new(Option::<String>::None);

    Effect::new(move |_| {
        if session.guardian_open.get() {
            if let Some(el) = modal_ref.get() {
                focus_first_in_container(el.as_ref());
            }
        }
    });

    let close = Callback::new(move |()| {
        session.guardian_open.set(false);
    });

    let start_challenge = Callback::new(move |_| {
        loading.set(true);
        error_msg.set(None);
        result.set(None);
        cert_url.set(None);
        let wid = session.world_id.get_untracked();
        spawn_local(async move {
            let api = auth.api_client();
            match api.post_guardian(&wid, &GuardianRequest::Start).await {
                Ok(resp) => {
                    let qs = resp.items.unwrap_or_default();
                    let n = qs.len();
                    nonce.set(resp.attempt_nonce);
                    items.set(qs);
                    answers.set(vec![None; n]);
                    cur_idx.set(0);
                    loading.set(false);
                }
                Err(err) => {
                    error_msg.set(Some(err.to_sign_envelope().error.sign_body));
                    loading.set(false);
                }
            }
        });
    });

    let submit_challenge = Callback::new(move |_| {
        let Some(att_nonce) = nonce.get_untracked() else {
            return;
        };
        let qs = items.get_untracked();
        let ans_vec = answers.get_untracked();
        let payload_answers: Vec<QuizAnswer> = qs
            .iter()
            .enumerate()
            .map(|(i, q)| QuizAnswer {
                item_id: q.id.clone(),
                selected_index: ans_vec.get(i).copied().flatten().unwrap_or(0),
            })
            .collect();
        loading.set(true);
        let wid = session.world_id.get_untracked();
        spawn_local(async move {
            let api = auth.api_client();
            match api
                .post_guardian(
                    &wid,
                    &GuardianRequest::Submit {
                        attempt_nonce: att_nonce,
                        answers: payload_answers,
                    },
                )
                .await
            {
                Ok(resp) => {
                    if resp.status == "passed" {
                        session.play_cue(&SoundCue::GuardianFireworks);
                        on_victory_fireworks.run(());
                        session.progress.update(|opt| {
                            if let Some(p) = opt {
                                p.guardian_passed = true;
                            }
                        });
                        if let Ok(exp) = api.export_world(&wid, ExportKind::Certificate).await {
                            cert_url.set(Some(exp.url));
                        }
                    } else {
                        session.play_cue(&SoundCue::QuizWrong);
                    }
                    if !resp.new_advancements.is_empty() {
                        session.enqueue_advancements(resp.new_advancements.clone());
                    }
                    result.set(Some(resp));
                    loading.set(false);
                }
                Err(err) => {
                    error_msg.set(Some(err.to_sign_envelope().error.sign_body));
                    loading.set(false);
                }
            }
        });
    });

    view! {
        {move || {
            if !session.guardian_open.get() {
                return None;
            }
            let prog = session.progress.get();
            let has_diamond = prog
                .as_ref()
                .map(|p| emc_core::tiers::can_challenge_guardian(p.tool_tier))
                .unwrap_or(false);
            let mastered = prog.as_ref().map(|p| p.kus_mastered_count).unwrap_or(0);
            let total_kus = session.kus.get().len().max(1);
            let required = 30usize.min(total_kus);

            Some(view! {
                <div
                    class="mc-scrim"
                    role="dialog"
                    aria-modal="true"
                    aria-labelledby="emc-guardian-title"
                    data-testid="guardian-modal"
                    node_ref=modal_ref
                    on:keydown=move |ev: web_sys::KeyboardEvent| {
                        if ev.key() == "Escape" {
                            ev.prevent_default();
                            ev.stop_propagation();
                            close.run(());
                        } else if let Some(el) = modal_ref.get() {
                            trap_tab_in_container(&ev, el.as_ref());
                        }
                    }
                >
                    <McSilverPanel style="width:min(680px,94vw);max-height:88vh;display:flex;flex-direction:column;">
                        <McDirtHeader
                            title=Signal::derive(|| "The Knowledge Guardian".to_string())
                            title_id="emc-guardian-title"
                            icon=TextureLayer::GuardianShrine
                            bob_icon=true
                            on_close=close
                        />

                        <div class="mc-popup__body">
                            // Friendly Stone Golem Portrait Header (§8.5)
                            <div style="display:flex;align-items:center;gap:14px;padding:12px;background:var(--deepslate);color:#FFFFFF;box-shadow:0 0 0 2px #000;margin-bottom:14px;">
                                <BlockIcon layer=TextureLayer::GuardianShrine size_px=56 bob=true />
                                <div>
                                    <div class="mc-px" style="color:var(--gold);">"FRIENDLY SHRINE GUARDIAN"</div>
                                    <div style="font-size:14px;color:var(--text-muted-on-dark);">
                                        "Pass 8/10 questions spanning your whole PDF to earn World Mastered, gold borders, fireworks, and your certificate!"
                                    </div>
                                </div>
                            </div>

                            {move || {
                                if let Some(err) = error_msg.get() {
                                    return view! {
                                        <McSign title="Guardian Notice" error=true>{err}</McSign>
                                    }.into_any();
                                }
                                if loading.get() {
                                    return view! {
                                        <div class="mc-glyph-skeleton">
                                            <div class="mc-glyph-bar">"◈ ❖ ⟐ ⬡ ◈"</div>
                                        </div>
                                    }.into_any();
                                }
                                if let Some(res) = result.get() {
                                    if res.status == "passed" {
                                        let score = res.correct_count.unwrap_or(10);
                                        return view! {
                                            <div style="display:flex;flex-direction:column;gap:12px;" data-testid="guardian-passed">
                                                <McSign title=format!("🎆 WORLD MASTERED! ({score}/10 · +250 XP)")>
                                                    "The Guardian bows in respect! Fireworks light the sky and your world border now shines in Gold."
                                                </McSign>
                                                {move || cert_url.get().map(|url| view! {
                                                    <a
                                                        href=url
                                                        target="_blank"
                                                        download="e-minecraft-certificate.png"
                                                        class="mc-btn mc-btn--gold mc-btn--wide"
                                                        data-testid="guardian-cert-download"
                                                    >
                                                        "⬇ Download World Mastered Certificate"
                                                    </a>
                                                })}
                                                <div class="mc-popup__disclosure">{AI_DISCLOSURE_TEXT}</div>
                                            </div>
                                        }.into_any();
                                    } else {
                                        let score = res.correct_count.unwrap_or(0);
                                        let weak_ids = res.remediation_ku_ids.unwrap_or_default();
                                        return view! {
                                            <div style="display:flex;flex-direction:column;gap:12px;" data-testid="guardian-failed">
                                                <McSign title=format!("Not Yet ({score}/10) — Zero XP Lost!")>
                                                    "The Guardian wants you to succeed! Study these 2 weakest concepts below, then retry as many times as you like."
                                                </McSign>
                                                <div style="display:flex;flex-wrap:wrap;gap:8px;">
                                                    {weak_ids.into_iter().map(|kid| {
                                                        let label = session
                                                            .kus
                                                            .get_untracked()
                                                            .get(&kid)
                                                            .map(|k| k.title.clone())
                                                            .unwrap_or_else(|| kid.clone());
                                                        view! {
                                                            <McButton
                                                                variant=McButtonVariant::Amethyst
                                                                on_click=Callback::new(move |_| {
                                                                    session.guardian_open.set(false);
                                                                    session.open_ku_popup(kid.clone(), TextureLayer::KnowledgeOre, None, None);
                                                                })
                                                            >
                                                                {format!("📖 Review: {label}")}
                                                            </McButton>
                                                        }
                                                    }).collect::<Vec<_>>()}
                                                </div>
                                                <McButton variant=McButtonVariant::Gold on_click=start_challenge>
                                                    "↺ Retry Guardian Challenge"
                                                </McButton>
                                            </div>
                                        }.into_any();
                                    }
                                }

                                let qs = items.get();
                                if qs.is_empty() {
                                    return if !has_diamond {
                                        view! {
                                            <McSign title="Diamond Scholar's Pickaxe Required">
                                                {format!("Master {required} Knowledge Units ({mastered}/{required} so far) to forge the Diamond Pickaxe and challenge the Guardian!")}
                                            </McSign>
                                        }.into_any()
                                    } else {
                                        view! {
                                            <div style="display:flex;flex-direction:column;gap:12px;">
                                                <McChip tone="xp">"Diamond Scholar's Pickaxe Ready!"</McChip>
                                                <McButton
                                                    variant=McButtonVariant::Gold
                                                    wide=true
                                                    id="guardian-start-btn"
                                                    on_click=start_challenge
                                                >
                                                    "Begin 10-Question Guardian Trial"
                                                </McButton>
                                            </div>
                                        }.into_any()
                                    };
                                }

                                let i = cur_idx.get().min(qs.len() - 1);
                                let q = qs[i].clone();
                                let cur_ans = answers.get().get(i).copied().flatten();
                                let all_answered = answers.get().iter().all(|a| a.is_some());
                                let total_qs = qs.len();

                                view! {
                                    <div>
                                        <div style="display:flex;gap:8px;margin-bottom:10px;align-items:center;">
                                            <McChip tone="gold">{format!("TRIAL QUESTION {} OF {}", i + 1, total_qs)}</McChip>
                                        </div>
                                        <div class="mc-quiz-parchment">{q.question.clone()}</div>
                                        <div>
                                            {q.options.iter().enumerate().map(|(oi, opt)| {
                                                let letter = (b'A' + (oi as u8)) as char;
                                                let chosen = cur_ans == Some(oi);
                                                let cls = if chosen {
                                                    "mc-quiz-opt mc-quiz-opt--ok"
                                                } else {
                                                    "mc-quiz-opt"
                                                };
                                                let opt_txt = opt.clone();
                                                view! {
                                                    <button
                                                        type="button"
                                                        class=cls
                                                        on:click=move |_| {
                                                            answers.update(|v| {
                                                                if let Some(slot) = v.get_mut(i) {
                                                                    *slot = Some(oi);
                                                                }
                                                            });
                                                        }
                                                    >
                                                        <span>{format!("{letter}.")}</span>
                                                        <span>{opt_txt}</span>
                                                    </button>
                                                }
                                            }).collect::<Vec<_>>()}
                                        </div>
                                        <div style="display:flex;gap:8px;margin-top:12px;">
                                            <McButton
                                                disabled=Signal::derive(move || cur_idx.get() == 0)
                                                on_click=Callback::new(move |_| cur_idx.update(|x| *x = x.saturating_sub(1)))
                                            >"← Prev"</McButton>
                                            {if i + 1 < total_qs {
                                                view! {
                                                    <McButton
                                                        variant=McButtonVariant::Xp
                                                        on_click=Callback::new(move |_| cur_idx.update(|x| *x += 1))
                                                    >"Next →"</McButton>
                                                }.into_any()
                                            } else {
                                                view! {
                                                    <McButton
                                                        variant=McButtonVariant::Gold
                                                        disabled=Signal::derive(move || !all_answered)
                                                        on_click=submit_challenge
                                                    >"Submit 10 Answers ★"</McButton>
                                                }.into_any()
                                            }}
                                        </div>
                                    </div>
                                }.into_any()
                            }}
                        </div>
                    </McSilverPanel>
                </div>
            })
        }}
    }
}
