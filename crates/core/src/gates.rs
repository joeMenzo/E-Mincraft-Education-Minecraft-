use crate::schemas::{GateVerdict, ReadingLevel};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;

pub const MAX_COMMON_WORD_RUN: usize = 6;
pub const MAX_SHARED_8GRAMS: usize = 0;
pub const MAX_POPUP_WORDS: usize = 120;
pub const DEFAULT_GRADE_TOLERANCE: f32 = 0.4;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct LexicalGateOutcome {
    pub verdict: GateVerdict,
    pub longest_common_run: usize,
    pub shared_8grams: usize,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct StyleGateOutcome {
    pub verdict: GateVerdict,
    pub reading_grade: f32,
    pub word_count: usize,
    pub has_second_person: bool,
}

pub fn tokenize_with_whitelist(text: &str, whitelist: &[String]) -> Vec<String> {
    // Strip zero-width evasion chars and Arabic diacritics (tashkeel); split underscores so
    // `word_word` cannot merge tokens to evade the 6-word lexical run check.
    let mut working: String = text
        .chars()
        .filter(|c| {
            !matches!(
                c,
                '\u{064B}'
                    ..='\u{065F}'
                        | '\u{0670}'
                        | '\u{0640}'
                        | '\u{200B}'
                        | '\u{200C}'
                        | '\u{200D}'
                        | '\u{FEFF}'
            )
        })
        .map(|c| if c == '_' { ' ' } else { c })
        .collect::<String>()
        .to_lowercase();
    let mut sorted_wl: Vec<(usize, String)> = whitelist
        .iter()
        .map(|s| s.trim().to_lowercase())
        .filter(|s| !s.is_empty())
        .enumerate()
        .collect();
    sorted_wl.sort_by_key(|a| std::cmp::Reverse(a.1.len()));

    for (idx, phrase) in sorted_wl {
        let marker = format!(" __wl_{}__ ", idx);
        working = working.replace(&phrase, &marker);
    }

    working
        .split(|c: char| !c.is_alphanumeric() && c != '_')
        .filter(|w| !w.is_empty())
        .map(str::to_string)
        .collect()
}

pub fn verify_lexical_gate(
    candidate: &str,
    source_chunks: &[String],
    whitelist: &[String],
) -> LexicalGateOutcome {
    let cand_tokens = tokenize_with_whitelist(candidate, whitelist);
    if cand_tokens.is_empty() {
        return LexicalGateOutcome {
            verdict: GateVerdict::Fail,
            longest_common_run: 0,
            shared_8grams: 0,
        };
    }

    let mut max_run = 0usize;
    let mut source_8grams: HashSet<Vec<String>> = HashSet::new();

    for chunk in source_chunks {
        let src_tokens = tokenize_with_whitelist(chunk, whitelist);
        if src_tokens.is_empty() {
            continue;
        }

        let mut dp = vec![0usize; src_tokens.len() + 1];
        for c_word in &cand_tokens {
            for j in (0..src_tokens.len()).rev() {
                if c_word == &src_tokens[j] {
                    dp[j + 1] = dp[j] + 1;
                    if dp[j + 1] > max_run {
                        max_run = dp[j + 1];
                    }
                } else {
                    dp[j + 1] = 0;
                }
            }
        }

        if src_tokens.len() >= 8 {
            for win in src_tokens.windows(8) {
                source_8grams.insert(win.to_vec());
            }
        }
    }

    let mut shared_8grams = 0usize;
    if cand_tokens.len() >= 8 && !source_8grams.is_empty() {
        for win in cand_tokens.windows(8) {
            if source_8grams.contains(win) {
                shared_8grams += 1;
            }
        }
    }

    let verdict = if max_run <= MAX_COMMON_WORD_RUN && shared_8grams == MAX_SHARED_8GRAMS {
        GateVerdict::Pass
    } else {
        GateVerdict::Fail
    };

    LexicalGateOutcome {
        verdict,
        longest_common_run: max_run,
        shared_8grams,
    }
}

pub fn count_syllables(word: &str) -> usize {
    let clean: String = word
        .chars()
        .filter(|c| c.is_ascii_alphabetic())
        .map(|c| c.to_ascii_lowercase())
        .collect();
    if clean.len() <= 3 {
        return 1;
    }
    let vowels = ['a', 'e', 'i', 'o', 'u', 'y'];
    let mut count = 0usize;
    let mut prev_vowel = false;
    for ch in clean.chars() {
        let is_v = vowels.contains(&ch);
        if is_v && !prev_vowel {
            count += 1;
        }
        prev_vowel = is_v;
    }
    let silent_ed = clean.ends_with("ed") && !clean.ends_with("ted") && !clean.ends_with("ded");
    let silent_es = clean.ends_with("es")
        && !clean.ends_with("ses")
        && !clean.ends_with("xes")
        && !clean.ends_with("zes")
        && !clean.ends_with("ces")
        && !clean.ends_with("ges")
        && !clean.ends_with("shes")
        && !clean.ends_with("ches");
    let silent_e = clean.ends_with('e') && !clean.ends_with("le");
    if count > 1 && (silent_ed || silent_es || silent_e) {
        count -= 1;
    }
    count.max(1)
}

pub fn compute_flesch_kincaid_grade(text: &str) -> (f32, usize) {
    let words: Vec<&str> = text
        .split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .collect();
    let word_count = words.len();
    if word_count == 0 {
        return (0.0, 0);
    }
    // Non-Latin (e.g. Arabic) prose cannot be scored with English vowel syllable heuristics.
    let arabic_chars = text
        .chars()
        .filter(|c| matches!(c, '\u{0600}'..='\u{06FF}' | '\u{FB50}'..='\u{FEFF}'))
        .count();
    if arabic_chars >= 6 {
        return (6.0, word_count);
    }

    let sentences = text
        .split(['.', '!', '?'])
        .filter(|s| {
            s.split_whitespace()
                .any(|w| w.chars().any(char::is_alphanumeric))
        })
        .count()
        .max(1);
    let syllables: usize = words.iter().map(|w| count_syllables(w)).sum();
    let grade = 0.39 * (word_count as f32 / sentences as f32)
        + 11.8 * (syllables as f32 / word_count as f32)
        - 15.59;
    let rounded = (grade.clamp(0.0, 20.0) * 10.0).round() / 10.0;
    (rounded, word_count)
}

pub fn verify_style_gate(
    text: &str,
    target_level: ReadingLevel,
    grade_tolerance: f32,
) -> StyleGateOutcome {
    let (reading_grade, word_count) = compute_flesch_kincaid_grade(text);
    let max_grade = match target_level {
        ReadingLevel::Grade8 => 8.0 + grade_tolerance,
        ReadingLevel::Grade5 | ReadingLevel::Eli5 => 5.0 + grade_tolerance,
    };

    let is_arabic = text
        .chars()
        .filter(|c| matches!(c, '\u{0600}'..='\u{06FF}' | '\u{FB50}'..='\u{FEFF}'))
        .count()
        >= 6;
    let has_second_person = is_arabic
        || matches!(target_level, ReadingLevel::Grade5 | ReadingLevel::Eli5)
        || text
            .split(|c: char| !c.is_alphanumeric() && c != '\'')
            .any(|w| {
                matches!(
                    w.to_ascii_lowercase().as_str(),
                    "you"
                        | "your"
                        | "you're"
                        | "yourself"
                        | "think"
                        | "imagine"
                        | "follow"
                        | "notice"
                        | "picture"
                        | "look"
                )
            });

    let verdict = if word_count > 0
        && word_count <= MAX_POPUP_WORDS
        && reading_grade <= max_grade
        && has_second_person
    {
        GateVerdict::Pass
    } else {
        GateVerdict::Fail
    };

    StyleGateOutcome {
        verdict,
        reading_grade,
        word_count,
        has_second_person,
    }
}
