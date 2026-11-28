//! Quiz UI component (`PRD §10.4`, `FR-801`, `FR-802`, `FR-804`).
//! Supports multi-question KU quizzes (`kuquiz_<ku_id>`) and regional Quiz Chests (`chest_<wid>__<rid>`).
//! Fetches a fresh single-use `attempt_nonce` per question step so multi-question quizzes and retries
//! work seamlessly without nonce-collision errors, and signals `on_all_correct` once every question is
//! answered correctly so the popup can unlock!

use crate::state::{AuthStore, WorldSessionStore};
use crate::ui::primitives::{
    is_rtl_text, McButton, McButtonVariant, McChip, McProgressBar, McProgressVariant, McSign,
};
use emc_core::{QuizAnswer, QuizAttemptRequest, QuizItemDto, QuizItemResult, AI_DISCLOSURE_TEXT};
use emc_engine::SoundCue;
use leptos::prelude::*;
use uuid::Uuid;
use wasm_bindgen_futures::spawn_local;

#[component]
pub fn QuizTabView(
    quiz_id: String,
    #[prop(into, optional)] on_finish: Option<Callback<()>>,
    #[prop(into, optional)] on_all_correct: Option<Callback<()>>,
    #[prop(into, optional)] on_error_unlock: Option<Callback<()>>,
) -> impl IntoView {
    let auth = expect_context::<AuthStore>();
    let session = expect_context::<WorldSessionStore>();

    let all_items = RwSignal::new(Vec::<QuizItemDto>::new());
    let current_item = RwSignal::new(Option::<QuizItemDto>::None);
    let current_nonce = RwSignal::new(Option::<Uuid>::None);
    let loading = RwSignal::new(true);
    let error_msg = RwSignal::new(Option::<String>::None);
    let q_index = RwSignal::new(0usize);
    let solved_count = RwSignal::new(0usize);
    let all_passed = RwSignal::new(false);
    let selected_opt = RwSignal::new(Option::<usize>::None);
    let graded = RwSignal::new(Option::<QuizItemResult>::None);
    let submitting = RwSignal::new(false);
    let last_xp = RwSignal::new(0u32);

    // Fetch a single item by its ID to obtain a fresh shuffled option order + single-use nonce
    let fetch_single_step = move |item_id: String, step_idx: usize| {
        loading.set(true);
        error_msg.set(None);
        selected_opt.set(None);
        graded.set(None);
        q_index.set(step_idx);
        spawn_local(async move {
            let api = auth.api_client();
            match api.get_quiz(&item_id).await {
                Ok(resp) => {
                    current_nonce.set(Some(resp.attempt_nonce));
                    current_item.set(resp.items.into_iter().next());
                    loading.set(false);
                }
                Err(err) => {
                    error_msg.set(Some(err.to_sign_envelope().error.sign_body));
                    loading.set(false);
                    if let Some(cb) = on_error_unlock {
                        cb.run(());
                    }
                }
            }
        });
    };

    // Initial load of the entire multi-question quiz (`kuquiz_*` or `chest_*`)
    let quiz_id_for_load = quiz_id.clone();
    let load_initial_quiz = move || {
        let qid = quiz_id_for_load.clone();
        loading.set(true);
        error_msg.set(None);
        selected_opt.set(None);
        graded.set(None);
        q_index.set(0);
        solved_count.set(0);
        all_passed.set(false);
        spawn_local(async move {
            let api = auth.api_client();
            match api.get_quiz(&qid).await {
                Ok(resp) => {
                    if resp.items.is_empty() {
                        loading.set(false);
                        if let Some(cb) = on_error_unlock {
                            cb.run(());
                        }
                        return;
                    }
                    let first = resp.items[0].clone();
                    current_nonce.set(Some(resp.attempt_nonce));
                    current_item.set(Some(first));
                    all_items.set(resp.items);
                    loading.set(false);
                }
                Err(err) => {
                    error_msg.set(Some(err.to_sign_envelope().error.sign_body));
                    loading.set(false);
                    if let Some(cb) = on_error_unlock {
                        cb.run(());
                    }
                }
            }
        });
    };

    let load_on_mount = load_initial_quiz.clone();
    Effect::new(move |_| {
        load_on_mount();
    });

    let submit_answer = move |opt_idx: usize| {
        if submitting.get_untracked() || graded.get_untracked().is_some() {
            return;
        }
        let Some(item) = current_item.get_untracked() else {
            return;
        };
        let Some(nonce) = current_nonce.get_untracked() else {
            return;
        };
        selected_opt.set(Some(opt_idx));
        submitting.set(true);

        let item_id = item.id.clone();
        let world_id = session.world_id.get_untracked();
        let total = all_items.get_untracked().len().max(1);
        let idx = q_index.get_untracked();

        spawn_local(async move {
            let api = auth.api_client();
            let req = QuizAttemptRequest {
                world_id,
                attempt_nonce: nonce,
                answers: vec![QuizAnswer {
                    item_id: item_id.clone(),
                    selected_index: opt_idx,
                }],
            };
            match api.submit_quiz(&item_id, &req).await {
                Ok(resp) => {
                    if let Some(res) = resp.results.into_iter().next() {
                        if res.correct {
                            session.play_cue(&SoundCue::QuizCorrect);
                            last_xp.set(resp.xp_awarded);
                            if resp.xp_awarded > 0 {
                                session
                                    .xp_flash_text
                                    .set(Some(format!("+{} XP", resp.xp_awarded)));
                            }
                            let new_solved = (idx + 1).min(total);
                            solved_count.set(new_solved);
                            if new_solved >= total {
                                all_passed.set(true);
                                if let Some(cb) = on_all_correct {
                                    cb.run(());
                                }
                            }
                        } else {
                            session.play_cue(&SoundCue::QuizWrong);
                            last_xp.set(0);
                        }
                        graded.set(Some(res));
                    }
                    session.reconcile_progress(resp.progress, resp.new_advancements);
                    submitting.set(false);
                }
                Err(err) => {
                    error_msg.set(Some(err.to_sign_envelope().error.sign_body));
                    submitting.set(false);
                }
            }
        });
    };

    view! {
        <div data-testid="quiz-tab-view">
            {move || {
                if loading.get() {
                    return view! {
                        <div class="mc-glyph-skeleton" aria-busy="true">
                            <div class="mc-glyph-bar">"◈ ❖ ⟐ ⬡ ◈"</div>
                            <div class="mc-glyph-bar" style="width:75%;">"⟐ ◈ ⬡ ❖"</div>
                        </div>
                    }
                    .into_any();
                }
                if let Some(err) = error_msg.get() {
                    let retry_all = load_initial_quiz.clone();
                    return view! {
                        <McSign title="Quiz Scroll Notice" error=true>
                            <p style="margin:0 0 10px;">{err}</p>
                            <McButton on_click=Callback::new(move |_| retry_all())>"Reload Quiz"</McButton>
                        </McSign>
                    }
                    .into_any();
                }
                let items_vec = all_items.get();
                let total = items_vec.len();
                let idx = q_index.get();
                let Some(item) = current_item.get() else {
                    return view! { <p>"No quiz questions available for this concept yet."</p> }.into_any();
                };
                let res_opt = graded.get();
                let sel_opt = selected_opt.get();
                let solved = solved_count.get();
                let passed_all = all_passed.get();
                let cur_item_id = item.id.clone();
                let next_item_id = items_vec.get(idx + 1).map(|it| it.id.clone());
                let is_rtl = is_rtl_text(&item.question)
                    || item.options.first().map(|o| is_rtl_text(o)).unwrap_or(false);
                let quiz_pct = if total > 0 {
                    ((solved as f32) / (total as f32)) * 100.0
                } else {
                    0.0
                };
                let q_chip = if is_rtl {
                    format!("السؤال {} من {}", idx + 1, total)
                } else {
                    format!("QUESTION {} OF {}", idx + 1, total)
                };
                let p_chip = if is_rtl {
                    format!("نجحت في {solved}/{total} · الخطأ لا يخصم XP")
                } else {
                    format!("PASSED {solved}/{total} · WRONG NEVER DEDUCTS XP")
                };
                let ar_letters = ["أ", "ب", "ج", "د"];

                view! {
                    <div
                        dir=if is_rtl { "rtl" } else { "ltr" }
                        class=if is_rtl { "mc-tab-pane-in mc-rtl" } else { "mc-tab-pane-in" }
                    >
                        <div style="display:flex;flex-wrap:wrap;gap:8px;align-items:center;margin-bottom:8px;">
                            <McChip tone="xp">{q_chip}</McChip>
                            <McChip tone="gold">{p_chip}</McChip>
                        </div>

                        <div style="margin-bottom:12px;">
                            <McProgressBar
                                pct=Signal::derive(move || quiz_pct)
                                variant=McProgressVariant::Xp
                                label=Signal::derive(move || format!("{solved}/{total}"))
                            />
                        </div>

                        <div class="mc-quiz-parchment">{item.question.clone()}</div>

                        <div>
                            {item.options.iter().enumerate().map(|(i, opt)| {
                                let letter = if is_rtl {
                                    ar_letters.get(i).copied().unwrap_or("•").to_string()
                                } else {
                                    ((b'A' + (i as u8)) as char).to_string()
                                };
                                let text = opt.clone();
                                let res_for_btn = res_opt.clone();
                                let mut cls = String::from("mc-quiz-opt");
                                if let Some(ref res) = res_for_btn {
                                    if i == res.correct_index {
                                        cls.push_str(" mc-quiz-opt--ok");
                                        if sel_opt == Some(i) {
                                            cls.push_str(" mc-flash-ok");
                                        }
                                    } else if sel_opt == Some(i) {
                                        cls.push_str(" mc-quiz-opt--no mc-shake");
                                    }
                                }
                                let exp_text = res_for_btn
                                    .as_ref()
                                    .and_then(|r| {
                                        if sel_opt == Some(i) || i == r.correct_index {
                                            r.explanations.get(i).cloned()
                                        } else {
                                            None
                                        }
                                    });
                                let submit = submit_answer;

                                view! {
                                    <div>
                                        <button
                                            type="button"
                                            class=cls
                                            data-testid=format!("quiz-opt-{i}")
                                            disabled=move || submitting.get() || graded.get().is_some()
                                            on:click=move |_| submit(i)
                                        >
                                            <span>{format!("{letter}.")}</span>
                                            <span>{text}</span>
                                        </button>
                                        {exp_text.map(|exp| {
                                            let is_corr = res_for_btn.as_ref().map(|r| r.correct_index == i).unwrap_or(false);
                                            view! {
                                                <div class="mc-quiz-exp">
                                                    <strong>{if is_corr { "✓ " } else { "✕ " }}</strong>
                                                    {exp}
                                                </div>
                                            }
                                        })}
                                    </div>
                                }
                            }).collect::<Vec<_>>()}
                        </div>

                        {res_opt.map(|res| {
                            let xp_gained = last_xp.get();
                            let retry_id = cur_item_id.clone();
                            let next_id_opt = next_item_id.clone();
                            view! {
                                <div style="margin-top:10px;display:flex;flex-direction:column;gap:10px;">
                                    {if res.correct {
                                        let title_msg = if is_rtl {
                                            if xp_gained > 0 {
                                                format!("✓ إجابة صحيحة! +{xp_gained} XP")
                                            } else {
                                                "✓ إجابة صحيحة!".to_string()
                                            }
                                        } else if xp_gained > 0 {
                                            format!("✓ Correct! +{xp_gained} XP")
                                        } else {
                                            "✓ Correct!".to_string()
                                        };
                                        let finished_pdf = passed_all && session.is_entire_pdf_completed();
                                        view! {
                                            <McSign title=title_msg>
                                                {if is_rtl {
                                                    if finished_pdf {
                                                        "أنهيت ملف PDF بالكامل وأجبت على جميع الاختبارات! اضغط بالأسفل للإنهاء."
                                                    } else if passed_all {
                                                        "أحسنت! أجبت على جميع أسئلة هذا القسم بشكل صحيح. يمكنك الآن إغلاق النافذة ومتابعة الاستكشاف."
                                                    } else {
                                                        "ممتاز! انتقل إلى السؤال التالي من ملف PDF."
                                                    }
                                                } else if finished_pdf {
                                                    "You finished your entire PDF and passed every quiz! Click below to exit the world."
                                                } else if passed_all {
                                                    "All quiz questions answered correctly! Close this popup to keep exploring new concepts."
                                                } else {
                                                    "Great job! Continue to the next question from your PDF."
                                                }}
                                            </McSign>
                                        }.into_any()
                                    } else {
                                        let wrong_title = if is_rtl {
                                            "💡 ليست دقيقة تماماً — حاول مرة أخرى (بدون خصم XP)"
                                        } else {
                                            "💡 Not Quite — Try Again (0 XP Lost)"
                                        };
                                        let wrong_body = if is_rtl {
                                            "اقرأ التوضيح أعلاه ثم اضغط على «حاول مرة أخرى» لتجيب بشكل صحيح وتتابع."
                                        } else {
                                            "Check the explanation above and click Try Again to get this question right and continue."
                                        };
                                        view! {
                                            <McSign title=wrong_title>
                                                {wrong_body}
                                            </McSign>
                                        }.into_any()
                                    }}

                                    <div style="display:flex;flex-wrap:wrap;gap:8px;">
                                        {if res.correct {
                                            if let Some(nid) = next_id_opt {
                                                let next_lbl = if is_rtl { "السؤال التالي ←" } else { "Next Question →" };
                                                view! {
                                                    <McButton
                                                        variant=McButtonVariant::Xp
                                                        on_click=Callback::new(move |_| {
                                                            fetch_single_step(nid.clone(), idx + 1);
                                                        })
                                                    >
                                                        {next_lbl}
                                                    </McButton>
                                                }.into_any()
                                            } else {
                                                let btn_lbl = if session.is_entire_pdf_completed() {
                                                    if is_rtl { "🏆 إنهاء الملف والخروج من العالم" } else { "🏆 Finish PDF & Exit World" }
                                                } else if is_rtl {
                                                    "✓ إغلاق ومتابعة الاستكشاف"
                                                } else {
                                                    "✓ All Correct — Close & Continue"
                                                };
                                                view! {
                                                    <McButton
                                                        variant=McButtonVariant::Xp
                                                        on_click=Callback::new(move |_| {
                                                            if let Some(cb) = on_finish {
                                                                cb.run(());
                                                            }
                                                        })
                                                    >
                                                        {btn_lbl}
                                                    </McButton>
                                                }.into_any()
                                            }
                                        } else {
                                            let retry_lbl = if is_rtl { "↺ حاول مرة أخرى" } else { "↺ Try Again" };
                                            view! {
                                                <McButton
                                                    variant=McButtonVariant::Gold
                                                    on_click=Callback::new(move |_| {
                                                        fetch_single_step(retry_id.clone(), idx);
                                                    })
                                                >
                                                    {retry_lbl}
                                                </McButton>
                                            }.into_any()
                                        }}
                                    </div>
                                </div>
                            }
                        })}

                        <div class="mc-popup__disclosure" style="margin-top:12px;">
                            {AI_DISCLOSURE_TEXT}
                        </div>
                    </div>
                }
                .into_any()
            }}
        </div>
    }
}
