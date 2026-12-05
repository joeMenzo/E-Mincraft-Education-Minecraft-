//! Interactive Flash Cards Study Deck (`FlashCardsView`).
//! Replaces the Mind Map tab inside Knowledge Popups with active-recall flash cards
//! built directly from each Knowledge Unit's verified PDF explanations, analogies, examples, and claims.

use crate::ui::primitives::{
    contains_arabic, is_rtl_text, McButton, McButtonVariant, McChip, McProgressBar,
    McProgressVariant, McSign,
};
use emc_core::{KnowledgeUnitDto, AI_DISCLOSURE_TEXT};
use emc_engine::{play_global_sound, SoundCue};
use leptos::prelude::*;
use std::collections::HashSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FlashCard {
    pub id: String,
    pub category: String,
    pub front: String,
    pub back: String,
    pub page_label: String,
}

/// Builds a grounded, active-recall Flash Cards deck from a Knowledge Unit.
pub fn build_flashcards_for_ku(ku: &KnowledgeUnitDto) -> Vec<FlashCard> {
    let is_ar = is_rtl_text(&ku.levels.grade_8)
        || is_rtl_text(&ku.title)
        || contains_arabic(&ku.levels.grade_8);

    let page_label = if is_ar {
        if ku.page_span[0] == ku.page_span[1] {
            format!("صفحة {}", ku.page_span[0])
        } else {
            format!("الصفحات {}–{}", ku.page_span[0], ku.page_span[1])
        }
    } else if ku.page_span[0] == ku.page_span[1] {
        format!("Page {}", ku.page_span[0])
    } else {
        format!("Pages {}–{}", ku.page_span[0], ku.page_span[1])
    };

    let mut cards = Vec::new();

    // 1. Core Concept Card
    if !ku.levels.grade_8.trim().is_empty() {
        cards.push(FlashCard {
            id: format!("{}_core", ku.id),
            category: if is_ar {
                "المفهوم الرئيسي".to_string()
            } else {
                "CORE CONCEPT".to_string()
            },
            front: if is_ar {
                format!("ما الفكرة الأساسية وراء: {}؟", ku.title)
            } else {
                format!("What is the core idea behind {}?", ku.title)
            },
            back: ku.levels.grade_8.trim().to_string(),
            page_label: page_label.clone(),
        });
    }

    // 2. Analogy Card
    if !ku.analogy.trim().is_empty() {
        cards.push(FlashCard {
            id: format!("{}_analogy", ku.id),
            category: if is_ar {
                "تشبيه يومي".to_string()
            } else {
                "ANALOGY".to_string()
            },
            front: if is_ar {
                format!("كيف يمكنك تشبيه «{}» بمثال من الحياة اليومية؟", ku.title)
            } else {
                format!(
                    "How can you explain {} using an everyday analogy?",
                    ku.title
                )
            },
            back: ku.analogy.trim().to_string(),
            page_label: page_label.clone(),
        });
    }

    // 3. Real-World Example Card
    if !ku.example.trim().is_empty() {
        cards.push(FlashCard {
            id: format!("{}_example", ku.id),
            category: if is_ar {
                "مثال عملي".to_string()
            } else {
                "REAL-WORLD EXAMPLE".to_string()
            },
            front: if is_ar {
                format!("اذكر مثالاً ملموساً يوضح «{}»:", ku.title)
            } else {
                format!("Give a concrete example that demonstrates {}:", ku.title)
            },
            back: ku.example.trim().to_string(),
            page_label: page_label.clone(),
        });
    }

    // 4. Verified Key Takeaway Cards
    for (idx, claim) in ku.claims.iter().take(4).enumerate() {
        let text = claim.text.trim();
        if text.is_empty() {
            continue;
        }
        let claim_pages = if is_ar {
            if claim.page_span[0] == claim.page_span[1] {
                format!("صفحة {}", claim.page_span[0])
            } else {
                format!("الصفحات {}–{}", claim.page_span[0], claim.page_span[1])
            }
        } else if claim.page_span[0] == claim.page_span[1] {
            format!("Page {}", claim.page_span[0])
        } else {
            format!("Pages {}–{}", claim.page_span[0], claim.page_span[1])
        };

        let prompt = build_recall_prompt(&ku.title, text, idx + 1, is_ar);
        cards.push(FlashCard {
            id: format!("{}_claim_{}", ku.id, idx + 1),
            category: if is_ar {
                format!("نقطة رئيسية #{}", idx + 1)
            } else {
                format!("KEY TAKEAWAY #{}", idx + 1)
            },
            front: prompt,
            back: text.to_string(),
            page_label: claim_pages,
        });
    }

    // 5. Quick ELI5 Recap Card if present
    if let Some(eli5) = ku
        .levels
        .eli5
        .as_deref()
        .or(ku.levels.grade_5.as_deref())
        .map(str::trim)
        .filter(|s| !s.is_empty() && *s != ku.levels.grade_8.trim())
    {
        cards.push(FlashCard {
            id: format!("{}_recap", ku.id),
            category: if is_ar {
                "ملخص سريع".to_string()
            } else {
                "QUICK RECAP".to_string()
            },
            front: if is_ar {
                format!("لخّص «{}» في جملة واحدة بسيطة:", ku.title)
            } else {
                format!("Summarize {} in simple, everyday language:", ku.title)
            },
            back: eli5.to_string(),
            page_label,
        });
    }

    cards
}

fn build_recall_prompt(title: &str, claim_text: &str, num: usize, is_ar: bool) -> String {
    let words: Vec<&str> = claim_text.split_whitespace().collect();
    let hint = if words.len() >= 6 {
        format!("{}…", words[..3].join(" "))
    } else {
        String::new()
    };
    if is_ar {
        if hint.is_empty() {
            format!("تذكّر الحقيقة الأساسية #{num} حول «{title}»:")
        } else {
            format!("أكمل وتذكّر النقطة #{num} حول «{title}»: «{hint}»")
        }
    } else if hint.is_empty() {
        format!("Recall key fact #{num} about {title}:")
    } else {
        format!("Complete & recall takeaway #{num} for {title}: \"{hint}\"")
    }
}

/// Interactive Flash Cards Deck UI rendered inside the Knowledge Popup.
#[component]
pub fn FlashCardsView(
    ku: KnowledgeUnitDto,
    #[prop(into, optional)] on_go_to_quiz: Option<Callback<()>>,
) -> impl IntoView {
    let initial_cards = build_flashcards_for_ku(&ku);
    let is_ar = is_rtl_text(&ku.levels.grade_8)
        || is_rtl_text(&ku.title)
        || contains_arabic(&ku.levels.grade_8);

    let deck = RwSignal::new(initial_cards);
    let index = RwSignal::new(0usize);
    let flipped = RwSignal::new(false);
    let mastered = RwSignal::new(HashSet::<String>::new());
    let shuffle_seed = RwSignal::new(1u64);

    let flip_card = move || {
        let _ = play_global_sound(&SoundCue::UiClick);
        flipped.update(|f| *f = !*f);
    };

    let go_prev = move || {
        let len = deck.get_untracked().len();
        if len == 0 {
            return;
        }
        let _ = play_global_sound(&SoundCue::UiClick);
        flipped.set(false);
        index.update(|i| *i = if *i == 0 { len - 1 } else { *i - 1 });
    };

    let go_next = move || {
        let len = deck.get_untracked().len();
        if len == 0 {
            return;
        }
        let _ = play_global_sound(&SoundCue::UiClick);
        flipped.set(false);
        index.update(|i| *i = (*i + 1) % len);
    };

    let shuffle_deck = move || {
        let _ = play_global_sound(&SoundCue::UiClick);
        let mut s = shuffle_seed
            .get_untracked()
            .wrapping_mul(6364136223846793005)
            .wrapping_add(1442695040888963407);
        shuffle_seed.set(s);
        deck.update(|cards| {
            let n = cards.len();
            if n > 1 {
                for i in (1..n).rev() {
                    s = s.wrapping_mul(6364136223846793005).wrapping_add(1);
                    let j = (s as usize) % (i + 1);
                    cards.swap(i, j);
                }
            }
        });
        index.set(0);
        flipped.set(false);
    };

    view! {
        <div
            data-testid="flashcards-deck"
            dir=if is_ar { "rtl" } else { "ltr" }
            lang=if is_ar { "ar" } else { "en" }
            class=if is_ar { "mc-tab-pane-in mc-rtl" } else { "mc-tab-pane-in" }
            style="display:flex;flex-direction:column;gap:12px;"
        >
            // Deck Progress Header
            {move || {
                let cards = deck.get();
                let total = cards.len().max(1);
                let cur = index.get().min(total - 1);
                let done_count = mastered.get().len().min(total);
                let pct = (done_count as f32 / total as f32) * 100.0;
                let progress_lbl = if is_ar {
                    format!("البطاقة {} من {} · أتقنت {}/{}", cur + 1, total, done_count, total)
                } else {
                    format!("Card {} of {} · {}/{} Mastered", cur + 1, total, done_count, total)
                };

                view! {
                    <div style="display:flex;flex-wrap:wrap;align-items:center;gap:8px;">
                        <McChip tone="amethyst">
                            {if is_ar { "🃏 بطاقات المراجعة" } else { "🃏 FLASH CARDS" }}
                        </McChip>
                        <div style="flex:1 1 200px;">
                            <McProgressBar
                                pct=Signal::derive(move || pct)
                                variant=McProgressVariant::Xp
                                label=Signal::derive(move || progress_lbl.clone())
                            />
                        </div>
                        <McButton
                            variant=McButtonVariant::Stone
                            on_click=Callback::new(move |_| shuffle_deck())
                        >
                            {if is_ar { "🔀 خلط" } else { "🔀 Shuffle" }}
                        </McButton>
                    </div>
                }
            }}

            // Active Interactive Flash Card
            {move || {
                let cards = deck.get();
                let Some(card) = cards.get(index.get()).or_else(|| cards.first()).cloned() else {
                    return view! {
                        <McSign title="Flash Cards">
                            "No study cards available for this section yet."
                        </McSign>
                    }.into_any();
                };
                let is_flipped = flipped.get();
                let card_id = card.id.clone();
                let card_id_done = card.id.clone();
                let card_id_again = card.id.clone();
                let is_mastered = mastered.get().contains(&card_id);
                let card_cls = if is_flipped {
                    "mc-flashcard mc-flashcard--back"
                } else {
                    "mc-flashcard mc-flashcard--front"
                };

                view! {
                    <div>
                        <button
                            type="button"
                            class=card_cls
                            data-testid="flashcard-surface"
                            aria-pressed=if is_flipped { "true" } else { "false" }
                            on:click=move |_| flip_card()
                        >
                            <div class="mc-flashcard__meta">
                                <McChip tone=if is_flipped { "xp" } else { "gold" }>
                                    {if is_flipped {
                                        if is_ar { "الإجابة" } else { "ANSWER" }
                                    } else {
                                        if is_ar { "السؤال / التلميح" } else { "PROMPT" }
                                    }}
                                </McChip>
                                <McChip>{card.category.clone()}</McChip>
                                <McChip>{format!("📄 {}", card.page_label)}</McChip>
                                {is_mastered.then(|| view! {
                                    <McChip tone="xp">{if is_ar { "✓ متقن" } else { "✓ GOT IT" }}</McChip>
                                })}
                            </div>

                            <div class="mc-flashcard__content">
                                {if is_flipped {
                                    card.back.clone()
                                } else {
                                    card.front.clone()
                                }}
                            </div>

                            <div class="mc-flashcard__hint">
                                {if is_flipped {
                                    if is_ar {
                                        "اضغط للعودة إلى وجه البطاقة"
                                    } else {
                                        "Click card to flip back to prompt"
                                    }
                                } else if is_ar {
                                    "فكّر في الإجابة ثم اضغط لقلب البطاقة ↻"
                                } else {
                                    "Recall the answer, then click to flip card ↻"
                                }}
                            </div>
                        </button>

                        // Controls Row
                        <div class="mc-flashcard-controls">
                            <McButton
                                variant=McButtonVariant::Stone
                                on_click=Callback::new(move |_| go_prev())
                            >
                                {if is_ar { "السابق ←" } else { "← Previous" }}
                            </McButton>

                            <McButton
                                variant=McButtonVariant::Amethyst
                                on_click=Callback::new(move |_| flip_card())
                            >
                                {if is_flipped {
                                    if is_ar { "↻ إظهار السؤال" } else { "↻ Show Prompt" }
                                } else if is_ar {
                                    "↻ قلب البطاقة"
                                } else {
                                    "↻ Flip Card"
                                }}
                            </McButton>

                            {if is_flipped {
                                view! {
                                    <>
                                        <McButton
                                            variant=McButtonVariant::Gold
                                            on_click=Callback::new(move |_| {
                                                let cid = card_id_again.clone();
                                                mastered.update(|m| { m.remove(&cid); });
                                                go_next();
                                            })
                                        >
                                            {if is_ar { "ما زلت أتعلّم" } else { "Still Learning" }}
                                        </McButton>
                                        <McButton
                                            variant=McButtonVariant::Xp
                                            on_click=Callback::new(move |_| {
                                                let cid = card_id_done.clone();
                                                let _ = play_global_sound(&SoundCue::QuizCorrect);
                                                mastered.update(|m| { m.insert(cid); });
                                                go_next();
                                            })
                                        >
                                            {if is_ar { "✓ فهمتها!" } else { "✓ Got It!" }}
                                        </McButton>
                                    </>
                                }.into_any()
                            } else {
                                view! {
                                    <McButton
                                        variant=McButtonVariant::Stone
                                        on_click=Callback::new(move |_| go_next())
                                    >
                                        {if is_ar { "→ التالي" } else { "Next →" }}
                                    </McButton>
                                }.into_any()
                            }}
                        </div>
                    </div>
                }.into_any()
            }}

            // Deck Mastery Celebration Banner
            {move || {
                let total = deck.get().len();
                let done = mastered.get().len();
                (total > 0 && done >= total).then(|| {
                    view! {
                        <McSign title=if is_ar { "أحسنت! أتقنت جميع بطاقات هذا المفهوم" } else { "Deck Mastered!" }>
                            <div style="display:flex;flex-wrap:wrap;align-items:center;gap:10px;">
                                <span>
                                    {if is_ar {
                                        "أنت جاهز الآن لاجتياز الاختبار وكسب نقاط الخبرة!"
                                    } else {
                                        "You reviewed every flash card for this concept. Ready for the Quiz?"
                                    }}
                                </span>
                                <McButton
                                    variant=McButtonVariant::Stone
                                    on_click=Callback::new(move |_| {
                                        mastered.set(HashSet::new());
                                        index.set(0);
                                        flipped.set(false);
                                    })
                                >
                                    {if is_ar { "↺ مراجعة مجدداً" } else { "↺ Review Again" }}
                                </McButton>
                                {on_go_to_quiz.map(|cb| view! {
                                    <McButton
                                        variant=McButtonVariant::Gold
                                        on_click=Callback::new(move |_| cb.run(()))
                                    >
                                        {if is_ar { "الانتقال إلى الاختبار ←" } else { "Continue to Quiz →" }}
                                    </McButton>
                                })}
                            </div>
                        </McSign>
                    }
                })
            }}

            <div class="mc-popup__disclosure">{AI_DISCLOSURE_TEXT}</div>
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use emc_core::{GateResultsDto, GateVerdict, KuLevels, VerifiedClaim};

    #[test]
    fn builds_grounded_flashcards_from_ku() {
        let ku = KnowledgeUnitDto {
            id: "ku_photo_1".into(),
            document_id: "doc_1".into(),
            node_id: "cn_1".into(),
            region_id: Some("r1".into()),
            title: "The Calvin Cycle".into(),
            page_span: [4, 6],
            confidence: 0.95,
            is_advanced: false,
            levels: KuLevels {
                grade_8: "The Calvin cycle uses ATP and NADPH to fix carbon dioxide into sugars."
                    .into(),
                grade_5: Some("Plants turn CO2 into sugar during the Calvin cycle.".into()),
                eli5: Some("Plants bake sunlight energy and air into plant food!".into()),
            },
            analogy: "Think of it like a baker turning flour into bread.".into(),
            example: "A leaf building glucose to grow new stems.".into(),
            connection_hook: "Explore ATP synthase next.".into(),
            connection_target_ku_id: None,
            claims: vec![VerifiedClaim {
                text: "Rubisco fixes atmospheric carbon dioxide in the stroma.".into(),
                page_span: [4, 5],
            }],
            mindmap_available: false,
            quiz_ids: vec!["qz_1".into()],
            gate_results: GateResultsDto {
                lexical: GateVerdict::Pass,
                meaning_sim: 0.9,
                faithfulness: GateVerdict::Pass,
                reading_grade: 7.5,
                used_template_fallback: false,
                qa_flagged: false,
            },
            ai_disclosure: AI_DISCLOSURE_TEXT.into(),
        };

        let cards = build_flashcards_for_ku(&ku);
        assert!(cards.len() >= 5);
        assert_eq!(cards[0].category, "CORE CONCEPT");
        assert!(cards[0].back.contains("Calvin cycle"));
        assert_eq!(cards[1].category, "ANALOGY");
        assert_eq!(cards[2].category, "REAL-WORLD EXAMPLE");
    }
}
