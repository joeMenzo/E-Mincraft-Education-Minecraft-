//! Stage 3 cleaner, section segmenter, and Coverage Report builder (`FR-105`, `§7.2`, `ADR-002`).
use crate::extract::{ExtractedDocument, ExtractedPage};
use emc_core::schemas::{CoverageExclusion, CoverageReport, ExclusionReason};
use serde::{Deserialize, Serialize};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct DocumentSection {
    pub id: String,
    pub chapter_ref: String,
    pub heading_ref: String,
    pub heading_title: String,
    pub page_start: u32,
    pub page_end: u32,
    pub word_count: usize,
    pub is_substantive: bool,
    pub exclusion_reason: Option<ExclusionReason>,
    pub cleaned_text: String,
    pub whitelisted_terms: Vec<String>,
    #[serde(default)]
    pub chapter_title: String,
    #[serde(default)]
    pub is_narrative_linear: bool,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct SegmentedDocument {
    pub title: String,
    pub mini_world: bool,
    pub total_words: usize,
    pub pages_total: u32,
    pub page_count: u32,
    pub sections: Vec<DocumentSection>,
    pub coverage_report: CoverageReport,
}

pub fn segment_document(extracted: &ExtractedDocument) -> SegmentedDocument {
    // Pre-clean pages: repair lopdf font-encoded bullet glyphs (`001`), strip repeating whole
    // header/footer lines first, and then strip any remaining glued leading/trailing word runs.
    let (cleaned_pages, repeating_lines) = sanitize_extracted_pages(&extracted.pages);
    let doc_title = pick_clean_document_title(&extracted.title, &cleaned_pages, &repeating_lines);
    let cleaned_extracted = ExtractedDocument {
        title: doc_title.clone(),
        pages: cleaned_pages,
        total_words: extracted.total_words,
        mini_world: extracted.mini_world,
    };
    let extracted = &cleaned_extracted;

    let mut sections: Vec<DocumentSection> = Vec::new();
    let mut exclusions: Vec<CoverageExclusion> = Vec::new();

    if extracted.mini_world {
        // Mini Worlds are exempt from the 40-word rule, but an explicitly
        // chaptered short document still has one substantive section per
        // chapter (e.g. the two-page `# Chapter 1` / `# Chapter 2` build test).
        let mut current_title: Option<String> = None;
        let mut current_lines: Vec<String> = Vec::new();
        let mut current_start = 1u32;
        let mut current_end = 1u32;

        for page in &extracted.pages {
            for raw_line in page.text.lines() {
                let line = raw_line.trim();
                if line.is_empty() || is_running_header_or_footer(line, &repeating_lines) {
                    continue;
                }
                if let Some(title) = parse_chapter_heading(line) {
                    if current_title.is_some() || !current_lines.is_empty() {
                        flush_mini_section(
                            &mut sections,
                            current_title
                                .take()
                                .unwrap_or_else(|| extracted.title.clone()),
                            current_start,
                            current_end,
                            &current_lines,
                        );
                        current_lines.clear();
                    }
                    current_title = Some(title);
                    current_start = page.page_number;
                    current_end = page.page_number;
                } else {
                    if current_lines.is_empty() {
                        current_start = page.page_number;
                    }
                    current_end = page.page_number;
                    current_lines.push(line.to_string());
                }
            }
        }
        if current_title.is_some() || !current_lines.is_empty() {
            flush_mini_section(
                &mut sections,
                current_title
                    .take()
                    .unwrap_or_else(|| extracted.title.clone()),
                current_start,
                current_end,
                &current_lines,
            );
        }

        if sections.is_empty() {
            let combined_text: String = extracted
                .pages
                .iter()
                .map(|p| p.text.trim())
                .filter(|t| !t.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
            let page_end = extracted.pages.last().map_or(1, |p| p.page_number);
            flush_mini_section(
                &mut sections,
                extracted.title.clone(),
                1,
                page_end,
                &combined_text
                    .lines()
                    .map(str::to_string)
                    .collect::<Vec<_>>(),
            );
        }

        // Multi-page concise PDFs / slide decks (3+ pages, even < 200 words) still deserve 1 quiz per page!
        if sections.len() <= 1
            && extracted
                .pages
                .iter()
                .filter(|p| p.word_count >= 15)
                .count()
                >= 3
        {
            let split_secs = split_unheaded_document_into_sections(extracted, &repeating_lines);
            if split_secs.len() >= 2 {
                sections = split_secs;
            }
        }
    } else {
        let mut current_chapter = 1usize;
        let mut heading_in_chapter = 0usize;
        let mut current_heading_title = extracted.title.clone();
        let mut current_lines: Vec<String> = Vec::new();
        let mut current_start_page = 1u32;
        let mut current_end_page = 1u32;

        for page in &extracted.pages {
            if page.word_count == 0 {
                exclusions.push(CoverageExclusion {
                    page_span: [page.page_number, page.page_number],
                    heading: None,
                    reason: ExclusionReason::BlankPage,
                });
                continue;
            }

            for raw_line in page.text.lines() {
                let line = raw_line.trim();
                if line.is_empty() || is_running_header_or_footer(line, &repeating_lines) {
                    continue;
                }

                if let Some((is_new_chapter, heading_title)) = parse_heading_line(line) {
                    if !current_lines.is_empty() {
                        flush_section(
                            &mut sections,
                            &mut exclusions,
                            current_chapter,
                            &mut heading_in_chapter,
                            &current_heading_title,
                            current_start_page,
                            current_end_page,
                            &current_lines,
                        );
                        current_lines.clear();
                    }
                    if is_new_chapter && !sections.is_empty() {
                        current_chapter += 1;
                        heading_in_chapter = 0;
                    }
                    current_heading_title = heading_title;
                    current_start_page = page.page_number;
                    current_end_page = page.page_number;
                } else {
                    if current_lines.is_empty() {
                        current_start_page = page.page_number;
                    }
                    current_end_page = page.page_number;
                    current_lines.push(line.to_string());
                }
            }
        }

        if !current_lines.is_empty() {
            flush_section(
                &mut sections,
                &mut exclusions,
                current_chapter,
                &mut heading_in_chapter,
                &current_heading_title,
                current_start_page,
                current_end_page,
                &current_lines,
            );
        }

        // Ensure at least 1 substantive section exists if document had >= 30 words
        if !sections.iter().any(|s| s.is_substantive) {
            let all_text: String = extracted
                .pages
                .iter()
                .map(|p| p.text.as_str())
                .collect::<Vec<_>>()
                .join("\n");
            let wl = extract_whitelist_tokens(&all_text);
            sections.push(DocumentSection {
                id: "sec_1_1".to_string(),
                chapter_ref: "ch_1".to_string(),
                heading_ref: "h_1_1".to_string(),
                heading_title: extracted.title.clone(),
                page_start: 1,
                page_end: extracted.pages.len() as u32,
                word_count: extracted.total_words,
                is_substantive: true,
                exclusion_reason: None,
                cleaned_text: all_text,
                whitelisted_terms: wl,
                chapter_title: extracted.title.clone(),
                is_narrative_linear: false,
            });
        }

        // Real-world PDFs without `#` or `Chapter N:` markers (or with only 1-2 coarse headings
        // across many pages) collapse into too few quizzes. Split them so every 1-3 pages gets
        // its own dedicated Knowledge Unit and quiz!
        let sub_count = sections.iter().filter(|s| s.is_substantive).count();
        let non_empty_pages = extracted.pages.iter().filter(|p| p.word_count > 0).count();
        let max_section_span = sections
            .iter()
            .filter(|s| s.is_substantive)
            .map(|s| s.page_end.saturating_sub(s.page_start) + 1)
            .max()
            .unwrap_or(0);
        let needs_granular_split = (sub_count <= 1 && extracted.total_words >= 150)
            || (sub_count <= 3 && non_empty_pages >= 6 && non_empty_pages >= sub_count * 3)
            || (non_empty_pages >= 8 && max_section_span >= 5 && sub_count < 6);
        if needs_granular_split {
            let split_secs = split_unheaded_document_into_sections(extracted, &repeating_lines);
            if split_secs.len() > sub_count {
                sections.retain(|s| !s.is_substantive);
                sections.extend(split_secs);
            }
        }
    }

    let substantive_count = sections.iter().filter(|s| s.is_substantive).count() as u32;
    let pages_total = extracted.pages.len() as u32;
    let banner_text = format!(
        "Covers {substantive_count} / {substantive_count} sections (100% of {pages_total} pages)"
    );

    let coverage_report = CoverageReport {
        pages_total: Some(pages_total),
        sections_total: substantive_count,
        covered: substantive_count,
        exclusions,
        banner_text: Some(banner_text),
    };

    SegmentedDocument {
        title: extracted.title.clone(),
        mini_world: extracted.mini_world,
        total_words: extracted.total_words,
        pages_total,
        page_count: pages_total,
        sections,
        coverage_report,
    }
}

#[allow(clippy::too_many_arguments)]
fn flush_section(
    sections: &mut Vec<DocumentSection>,
    exclusions: &mut Vec<CoverageExclusion>,
    chapter: usize,
    heading_in_chapter: &mut usize,
    heading_title: &str,
    page_start: u32,
    page_end: u32,
    lines: &[String],
) {
    let cleaned_text = lines.join("\n");
    let word_count = cleaned_text
        .split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .count();
    let lower_title = heading_title.to_ascii_lowercase();

    let exclusion_reason = if lower_title.contains("table of contents") || lower_title == "contents"
    {
        Some(ExclusionReason::TableOfContents)
    } else if lower_title.contains("bibliography") || lower_title.contains("references") {
        Some(ExclusionReason::BibliographyOrReferences)
    } else if page_start == 1 && word_count < 40 {
        Some(ExclusionReason::CoverOrTitlePage)
    } else {
        None
    };

    let is_substantive = exclusion_reason.is_none() && word_count >= 40;
    if let Some(reason) = exclusion_reason {
        exclusions.push(CoverageExclusion {
            page_span: [page_start, page_end],
            heading: Some(heading_title.to_string()),
            reason,
        });
    }

    *heading_in_chapter += 1;
    let idx = *heading_in_chapter;
    let wl = extract_whitelist_tokens(&cleaned_text);
    let pretty = prettify_heading(heading_title);
    sections.push(DocumentSection {
        id: format!("sec_{chapter}_{idx}"),
        chapter_ref: format!("ch_{chapter}"),
        heading_ref: format!("h_{chapter}_{idx}"),
        heading_title: pretty.clone(),
        page_start,
        page_end,
        word_count,
        is_substantive,
        exclusion_reason,
        cleaned_text,
        whitelisted_terms: wl,
        chapter_title: if idx == 1 && !pretty.is_empty() {
            pretty
        } else {
            format!("Chapter {chapter}")
        },
        is_narrative_linear: lower_title.contains("narrative"),
    });
}

/// Repairs control characters, worksheet underscore blanks, and `lopdf` font-encoded bullet
/// artifacts (e.g. `Study 001 Plan 001 Write 001 Check` -> `Study • Plan • Write • Check`).
fn clean_pdf_line(raw: &str) -> String {
    let stripped: String = raw
        .chars()
        .map(|c| {
            if c == '\u{FFFD}' || (c.is_control() && c != '\t') {
                ' '
            } else {
                c
            }
        })
        .collect();
    // Replace runs of 4+ underscores (worksheet fill-in blanks) with a space
    let mut no_blanks = String::with_capacity(stripped.len());
    let mut underscore_run = 0usize;
    for ch in stripped.chars() {
        if ch == '_' {
            underscore_run += 1;
        } else {
            if underscore_run > 0 && underscore_run < 4 {
                for _ in 0..underscore_run {
                    no_blanks.push('_');
                }
            } else if underscore_run >= 4 {
                no_blanks.push(' ');
            }
            underscore_run = 0;
            no_blanks.push(ch);
        }
    }
    if underscore_run > 0 && underscore_run < 4 {
        for _ in 0..underscore_run {
            no_blanks.push('_');
        }
    }

    let tokens: Vec<&str> = no_blanks.split_whitespace().collect();
    if tokens.is_empty() {
        return String::new();
    }
    let zero_one_count = tokens.iter().filter(|&&t| t == "001").count();
    let mut out = Vec::with_capacity(tokens.len());
    for (i, &tok) in tokens.iter().enumerate() {
        if tok == "001" {
            let prev_alpha = i > 0 && tokens[i - 1].chars().any(char::is_alphabetic);
            let next_alpha = i + 1 < tokens.len() && tokens[i + 1].chars().any(char::is_alphabetic);
            if zero_one_count >= 2 || (prev_alpha && next_alpha) {
                out.push("•");
                continue;
            }
        }
        out.push(tok);
    }
    out.join(" ")
}

fn normalize_token_for_repeat(tok: &str) -> String {
    if tok.chars().all(|c| c.is_ascii_digit()) {
        return "#".to_string();
    }
    if matches!(tok, "•" | "·" | "|" | "—" | "–" | "-" | "001") {
        return "|".to_string();
    }
    tok.to_ascii_lowercase()
}

fn normalize_for_repeat_detection(line: &str) -> String {
    let cleaned = clean_pdf_line(line);
    cleaned
        .split_whitespace()
        .map(normalize_token_for_repeat)
        .collect::<Vec<_>>()
        .join(" ")
}

/// Cleans every page's lines, strips repeating whole header/footer lines first, and then strips
/// any remaining repeating glued prefix/suffix runs (when `lopdf` emits no newline between header
/// and body text).
fn sanitize_extracted_pages(pages: &[ExtractedPage]) -> (Vec<ExtractedPage>, HashSet<String>) {
    let mut cleaned: Vec<ExtractedPage> = pages
        .iter()
        .map(|p| {
            let lines: Vec<String> = p
                .text
                .lines()
                .map(clean_pdf_line)
                .filter(|l| !l.is_empty())
                .collect();
            let text = lines.join("\n");
            let word_count = text
                .split_whitespace()
                .filter(|w| w.chars().any(char::is_alphanumeric))
                .count();
            ExtractedPage {
                page_number: p.page_number,
                text,
                word_count,
                image_xobject_count: p.image_xobject_count,
                replacement_char_count: p.replacement_char_count,
            }
        })
        .collect();

    let repeating = detect_repeating_headers_and_footers(&cleaned);
    if !repeating.is_empty() {
        for page in &mut cleaned {
            let kept: Vec<&str> = page
                .text
                .lines()
                .map(str::trim)
                .filter(|l| !l.is_empty() && !is_running_header_or_footer(l, &repeating))
                .collect();
            let text = kept.join("\n");
            page.word_count = text
                .split_whitespace()
                .filter(|w| w.chars().any(char::is_alphanumeric))
                .count();
            page.text = text;
        }
    }

    if cleaned.len() >= 3 {
        strip_common_page_prefix(&mut cleaned);
        strip_common_page_suffix(&mut cleaned);
    }
    (cleaned, repeating)
}

/// Detects when >= 60% (and >= 3) pages start with the exact same normalized leading words
/// (e.g. a running page header + footer glued onto the top of every page by `lopdf`) and removes
/// that repeating prefix cleanly from each matching page.
fn strip_common_page_prefix(pages: &mut [ExtractedPage]) {
    let min_pages = ((pages.len() * 3) / 5).max(3);
    let page_tokens: Vec<Vec<String>> = pages
        .iter()
        .map(|p| {
            p.text
                .split_whitespace()
                .take(36)
                .map(normalize_token_for_repeat)
                .collect()
        })
        .collect();

    // Find the longest prefix length `len` (from 3..=28) shared by >= `min_pages` pages
    let mut best_prefix: Option<Vec<String>> = None;
    for len in (3..=28).rev() {
        let mut counts: HashMap<&[String], usize> = HashMap::new();
        for toks in &page_tokens {
            if toks.len() >= len {
                *counts.entry(&toks[..len]).or_insert(0) += 1;
            }
        }
        if let Some((pref, _)) = counts
            .into_iter()
            .filter(|(_, c)| *c >= min_pages)
            .max_by_key(|(_, c)| *c)
        {
            best_prefix = Some(pref.to_vec());
            break;
        }
    }

    let Some(mut prefix) = best_prefix else {
        return;
    };
    // Never strip past the first sentence boundary (`.` / `!` / `?`) so real body prose
    // is never mistaken for a running header even if several pages start similarly.
    if let Some(end_idx) = prefix
        .iter()
        .position(|t| t.ends_with('.') || t.ends_with('!') || t.ends_with('?'))
    {
        prefix.truncate(end_idx);
    }
    // Never eat a trailing section-number prefix like `01 |` (`# |`) when glued after a footer
    while prefix.len() >= 4
        && prefix.last().map(String::as_str) == Some("|")
        && prefix[prefix.len() - 2] == "#"
    {
        prefix.truncate(prefix.len() - 2);
    }
    if prefix.len() < 3 {
        return;
    }
    let strip_n = prefix.len();
    for page in pages.iter_mut() {
        let raw_head: Vec<&str> = page.text.split_whitespace().take(strip_n).collect();
        let norm: Vec<String> = raw_head
            .iter()
            .map(|t| normalize_token_for_repeat(t))
            .collect();
        if norm == prefix {
            let trimmed = drop_leading_words_preserving_newlines(&page.text, strip_n);
            page.word_count = trimmed
                .split_whitespace()
                .filter(|w| w.chars().any(char::is_alphanumeric))
                .count();
            page.text = trimmed;
        }
    }
}

fn strip_common_page_suffix(pages: &mut [ExtractedPage]) {
    let min_pages = ((pages.len() * 3) / 5).max(3);
    let page_tokens: Vec<Vec<String>> = pages
        .iter()
        .map(|p| {
            let all: Vec<String> = p
                .text
                .split_whitespace()
                .map(normalize_token_for_repeat)
                .collect();
            let start = all.len().saturating_sub(24);
            all[start..].to_vec()
        })
        .collect();

    let mut best_suffix: Option<Vec<String>> = None;
    for len in (3..=20).rev() {
        let mut counts: HashMap<&[String], usize> = HashMap::new();
        for toks in &page_tokens {
            if toks.len() >= len {
                *counts.entry(&toks[toks.len() - len..]).or_insert(0) += 1;
            }
        }
        if let Some((suf, _)) = counts
            .into_iter()
            .filter(|(_, c)| *c >= min_pages)
            .max_by_key(|(_, c)| *c)
        {
            best_suffix = Some(suf.to_vec());
            break;
        }
    }

    let Some(suffix) = best_suffix else {
        return;
    };
    // Never strip body prose sentences ending in punctuation (`.` / `!` / `?` / `؟`)
    if suffix
        .iter()
        .any(|t| t.ends_with('.') || t.ends_with('!') || t.ends_with('?') || t.ends_with('؟'))
    {
        return;
    }
    let strip_n = suffix.len();
    for page in pages.iter_mut() {
        let all: Vec<&str> = page.text.split_whitespace().collect();
        if all.len() <= strip_n + 5 {
            continue;
        }
        let tail: Vec<String> = all[all.len() - strip_n..]
            .iter()
            .map(|t| normalize_token_for_repeat(t))
            .collect();
        if tail == suffix {
            let trimmed = drop_trailing_words_preserving_newlines(&page.text, strip_n);
            page.word_count = trimmed
                .split_whitespace()
                .filter(|w| w.chars().any(char::is_alphanumeric))
                .count();
            page.text = trimmed;
        }
    }
}

fn drop_leading_words_preserving_newlines(text: &str, count: usize) -> String {
    let mut dropped = 0usize;
    let mut out_lines = Vec::new();
    for line in text.lines() {
        if dropped >= count {
            out_lines.push(line.trim().to_string());
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        if dropped + words.len() <= count {
            dropped += words.len();
        } else {
            let rem = &words[count - dropped..];
            dropped = count;
            if !rem.is_empty() {
                out_lines.push(rem.join(" "));
            }
        }
    }
    out_lines
        .into_iter()
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn drop_trailing_words_preserving_newlines(text: &str, count: usize) -> String {
    let mut to_drop = count;
    let mut rev_lines: Vec<String> = Vec::new();
    for line in text.lines().rev() {
        if to_drop == 0 {
            rev_lines.push(line.trim().to_string());
            continue;
        }
        let words: Vec<&str> = line.split_whitespace().collect();
        if words.len() <= to_drop {
            to_drop -= words.len();
        } else {
            let keep = &words[..words.len() - to_drop];
            to_drop = 0;
            if !keep.is_empty() {
                rev_lines.push(keep.join(" "));
            }
        }
    }
    rev_lines.reverse();
    rev_lines
        .into_iter()
        .filter(|l| !l.is_empty())
        .collect::<Vec<_>>()
        .join("\n")
}

fn detect_repeating_headers_and_footers(pages: &[ExtractedPage]) -> HashSet<String> {
    let mut repeating = HashSet::new();
    if pages.len() < 3 {
        return repeating;
    }
    let threshold = if pages.len() >= 4 { 3 } else { 2 };
    let mut counts: HashMap<String, usize> = HashMap::new();

    for page in pages {
        let non_empty: Vec<&str> = page
            .text
            .lines()
            .map(str::trim)
            .filter(|l| !l.is_empty())
            .collect();
        let mut seen_on_page = HashSet::new();
        let n = non_empty.len();
        for (i, line) in non_empty.iter().enumerate() {
            // Running headers/footers live in the top 2 or bottom 2 lines of a page,
            // never end with sentence punctuation, and are never structural headings.
            if !(i < 2 || i + 2 >= n) {
                continue;
            }
            if line.ends_with('.')
                || line.ends_with('!')
                || line.ends_with('?')
                || line.ends_with('؟')
                || parse_heading_line(line).is_some()
            {
                continue;
            }
            let norm = normalize_for_repeat_detection(line);
            if (4..=140).contains(&norm.len()) && seen_on_page.insert(norm.clone()) {
                *counts.entry(norm).or_insert(0) += 1;
            }
        }
    }

    for (norm, cnt) in counts {
        if cnt >= threshold {
            repeating.insert(norm);
        }
    }
    repeating
}

fn pick_clean_document_title(
    raw_title: &str,
    pages: &[ExtractedPage],
    repeating: &HashSet<String>,
) -> String {
    let norm_raw = normalize_for_repeat_detection(raw_title);
    let cleaned_raw = clean_pdf_line(raw_title);
    if cleaned_raw.len() >= 4
        && !repeating.contains(&norm_raw)
        && !is_running_header_or_footer(&cleaned_raw, repeating)
    {
        return prettify_heading(&cleaned_raw);
    }
    for page in pages.iter().take(2) {
        for line in page.text.lines() {
            let trimmed = line.trim();
            if trimmed.len() >= 4
                && trimmed.len() <= 80
                && !is_running_header_or_footer(trimmed, repeating)
                && !trimmed.to_ascii_lowercase().starts_with("name:")
            {
                return prettify_heading(trimmed);
            }
        }
    }
    if cleaned_raw.len() >= 4 {
        prettify_heading(&cleaned_raw)
    } else {
        "Study Expedition".to_string()
    }
}

fn is_running_header_or_footer(line: &str, repeating: &HashSet<String>) -> bool {
    let lower = line.to_ascii_lowercase();
    if lower.starts_with("page ") && lower.len() < 16 {
        return true;
    }
    if line
        .chars()
        .all(|c| c.is_ascii_digit() || c.is_whitespace())
    {
        return true;
    }
    if repeating.is_empty() {
        return false;
    }
    repeating.contains(&normalize_for_repeat_detection(line))
}

/// Only a *numbered* bare heading (`Chapter 5: ...`) is structural. Prose such
/// as "Chapter 1 through Chapter 6 overview ..." in a table of contents must
/// stay body text so the ToC exclusion is recorded correctly.
fn numbered_heading(line: &str, prefix: &str) -> bool {
    let Some(rest) = line.strip_prefix(prefix) else {
        return false;
    };
    let digits: String = rest.chars().take_while(|c| c.is_ascii_digit()).collect();
    if digits.is_empty() {
        return false;
    }
    matches!(
        rest[digits.len()..].trim_start().chars().next(),
        Some(':' | '.' | '|' | '–' | '—' | '-')
    )
}

/// Recognizes two-digit section banners like `01 | BRIDGES`, `02 | COMMUNICATION`,
/// `03 | HUNGER & FOOD SHORTAGE`, `04 | SEA CREATURES & MARINE ANIMALS`.
fn parse_two_digit_banner(line: &str) -> Option<String> {
    let trimmed = line.trim();
    if trimmed.len() < 6 || trimmed.len() > 80 || trimmed.ends_with('.') {
        return None;
    }
    let bytes = trimmed.as_bytes();
    if !(bytes[0].is_ascii_digit() && bytes[1].is_ascii_digit()) {
        return None;
    }
    let rest = trimmed[2..].trim_start();
    let after_sep = rest
        .strip_prefix('|')
        .or_else(|| rest.strip_prefix('–'))
        .or_else(|| rest.strip_prefix('—'))
        .or_else(|| rest.strip_prefix('-'))
        .or_else(|| rest.strip_prefix(':'))?
        .trim();
    if after_sep.len() < 3 || !after_sep.chars().any(char::is_alphabetic) {
        return None;
    }
    let wc = after_sep.split_whitespace().count();
    if wc > 9 {
        return None;
    }
    Some(format!(
        "{}: {}",
        &trimmed[..2],
        prettify_heading(after_sep)
    ))
}

fn prettify_heading(raw: &str) -> String {
    let trimmed = raw.trim().trim_start_matches('#').trim();
    if trimmed.is_empty() {
        return String::new();
    }
    let alpha_chars: Vec<char> = trimmed.chars().filter(|c| c.is_alphabetic()).collect();
    let upper_count = alpha_chars.iter().filter(|c| c.is_uppercase()).count();
    // Convert ALL-CAPS headings (like "HUNGER & FOOD SHORTAGE") into readable Title Case
    if alpha_chars.len() >= 4 && upper_count * 10 >= alpha_chars.len() * 8 {
        let small_words = [
            "a", "an", "and", "as", "at", "by", "for", "in", "of", "on", "or", "the", "to", "with",
        ];
        let keep_upper = [
            "USA", "UK", "UN", "WFP", "FAO", "DNA", "RNA", "ATP", "PDF", "AI", "IQ",
        ];
        let words: Vec<String> = trimmed
            .split_whitespace()
            .enumerate()
            .map(|(i, w)| {
                let bare = w.trim_matches(|c: char| !c.is_alphanumeric());
                if keep_upper.contains(&bare) {
                    return w.to_string();
                }
                let lower = w.to_ascii_lowercase();
                if i > 0 && small_words.contains(&lower.as_str()) {
                    return lower;
                }
                let mut chars = lower.chars();
                match chars.next() {
                    Some(first) => {
                        let mut out: String = first.to_uppercase().collect();
                        out.push_str(chars.as_str());
                        out
                    }
                    None => String::new(),
                }
            })
            .collect();
        return words.join(" ").chars().take(72).collect();
    }
    trimmed.chars().take(72).collect()
}

fn parse_chapter_heading(line: &str) -> Option<String> {
    if let Some(rest) = line.strip_prefix("# ") {
        return Some(rest.trim().to_string());
    }
    if numbered_heading(line, "Chapter ")
        || numbered_heading(line, "CHAPTER ")
        || numbered_heading(line, "Unit ")
        || numbered_heading(line, "UNIT ")
        || numbered_heading(line, "Module ")
        || numbered_heading(line, "MODULE ")
    {
        return Some(prettify_heading(line));
    }
    if let Some(banner) = parse_two_digit_banner(line) {
        return Some(banner);
    }
    None
}

fn parse_heading_line(line: &str) -> Option<(bool, String)> {
    if let Some(title) = parse_chapter_heading(line) {
        return Some((true, title));
    }
    if let Some(rest) = line.strip_prefix("## ") {
        return Some((false, rest.trim().to_string()));
    }
    if numbered_heading(line, "Section ")
        || numbered_heading(line, "SECTION ")
        || numbered_heading(line, "Lesson ")
        || numbered_heading(line, "LESSON ")
        || numbered_heading(line, "Topic ")
        || numbered_heading(line, "TOPIC ")
    {
        return Some((false, prettify_heading(line)));
    }
    None
}

/// Mini Worlds are always substantive (ADR-002), regardless of per-section
/// word count, so their explicitly headed chapters become teachable KUs.
fn flush_mini_section(
    sections: &mut Vec<DocumentSection>,
    heading_title: String,
    page_start: u32,
    page_end: u32,
    lines: &[String],
) {
    let cleaned_text = lines.join("\n");
    let word_count = cleaned_text
        .split_whitespace()
        .filter(|w| w.chars().any(char::is_alphanumeric))
        .count();
    let idx = sections.len() + 1;
    let wl = extract_whitelist_tokens(&cleaned_text);
    sections.push(DocumentSection {
        id: format!("sec_1_{idx}"),
        chapter_ref: format!("ch_{idx}"),
        heading_ref: format!("h_1_{idx}"),
        heading_title: prettify_heading(&heading_title),
        page_start,
        page_end,
        word_count,
        is_substantive: true,
        exclusion_reason: None,
        cleaned_text,
        whitelisted_terms: wl,
        chapter_title: "Chapter 1".to_string(),
        is_narrative_linear: false,
    });
}

fn extract_whitelist_tokens(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    for token in text.split_whitespace() {
        let trimmed = token.trim_matches(|c: char| !c.is_alphanumeric() && c != '+' && c != '=');
        if trimmed.len() >= 2
            && (trimmed
                .chars()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
                || trimmed.contains('=')
                || trimmed.contains('+'))
            && !out.contains(&trimmed.to_string())
        {
            out.push(trimmed.to_string());
        }
    }
    out
}

/// Picks a clean human-readable topic title from the leading lines of a page chunk instead of
/// falling back to a generic `"Part 1 (Pages 1–2)"` label whenever possible.
fn infer_chunk_title(text: &str, idx: usize, page_start: u32, page_end: u32) -> String {
    for line in text.lines().take(6) {
        let trimmed = line.trim();
        if trimmed.len() < 4 || trimmed.len() > 76 {
            continue;
        }
        if let Some(banner) = parse_two_digit_banner(trimmed) {
            return banner;
        }
        let lower = trimmed.to_ascii_lowercase();
        if lower.starts_with("name:")
            || lower.starts_with("class:")
            || lower.starts_with("page ")
            || lower.contains("http://")
            || lower.contains("https://")
        {
            continue;
        }
        let wc = trimmed.split_whitespace().count();
        if (1..=9).contains(&wc)
            && trimmed.chars().any(char::is_alphabetic)
            && !trimmed.ends_with('.')
            && !trimmed.ends_with(',')
        {
            return prettify_heading(trimmed);
        }
    }
    if page_start == page_end {
        format!("Part {} (Page {})", idx + 1, page_start)
    } else {
        format!("Part {} (Pages {}–{})", idx + 1, page_start, page_end)
    }
}

/// Splits a document into granular page-window sections so EVERY 1, 2, or 3 pages
/// produces its own dedicated Knowledge Unit and quiz:
/// - 1..=6 pages  -> every 1 page (1 quiz per page)
/// - 7..=18 pages -> every 2 pages (5..=9 quizzes)
/// - 19+ pages    -> every 2..=3 pages (up to 16 quizzes)
/// - Dense 1..=2 page PDFs -> 3..=4 balanced sentence-boundary chunks
fn split_unheaded_document_into_sections(
    extracted: &ExtractedDocument,
    repeating: &HashSet<String>,
) -> Vec<DocumentSection> {
    let non_empty_pages: Vec<&crate::extract::ExtractedPage> = extracted
        .pages
        .iter()
        .filter(|p| p.word_count > 0)
        .collect();
    if non_empty_pages.is_empty() {
        return Vec::new();
    }

    // Build `(page_start, page_end, text)` chunks
    let mut raw_chunks: Vec<(u32, u32, String)> = Vec::new();
    let num_pages = non_empty_pages.len();

    if num_pages >= 2 {
        // Choose pages-per-quiz cleanly: 1 page (<=6p), 2 pages (7..=18p), 2-3 pages (19+p, capped at 16 quizzes)
        let target = if num_pages <= 6 {
            num_pages
        } else if num_pages <= 18 {
            num_pages.div_ceil(2)
        } else {
            num_pages.div_ceil(3).clamp(9, 16)
        };
        let base_size = num_pages / target;
        let rem = num_pages % target;
        let mut idx = 0usize;
        for g in 0..target {
            let take = base_size + usize::from(g < rem);
            let slice = &non_empty_pages[idx..idx + take];
            idx += take;
            let p_start = slice.first().map(|p| p.page_number).unwrap_or(1);
            let p_end = slice.last().map(|p| p.page_number).unwrap_or(p_start);
            let text = slice
                .iter()
                .map(|p| {
                    p.text
                        .lines()
                        .map(str::trim)
                        .filter(|l| !l.is_empty() && !is_running_header_or_footer(l, repeating))
                        .collect::<Vec<_>>()
                        .join("\n")
                })
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join("\n\n");
            let wc = text
                .split_whitespace()
                .filter(|w| w.chars().any(char::is_alphanumeric))
                .count();
            if wc >= 25 {
                raw_chunks.push((p_start, p_end, text));
            } else if let Some(prev) = raw_chunks.last_mut() {
                prev.1 = p_end;
                prev.2.push('\n');
                prev.2.push_str(&text);
            }
        }
    }

    // Fallback for dense 1..=2 page PDFs: split cleanly along sentence boundaries into 3..=4 chunks
    if raw_chunks.len() < 2
        || (num_pages <= 2 && extracted.total_words >= 260 && raw_chunks.len() < 3)
    {
        raw_chunks.clear();
        let p_start = non_empty_pages.first().map(|p| p.page_number).unwrap_or(1);
        let p_end = non_empty_pages
            .last()
            .map(|p| p.page_number)
            .unwrap_or(p_start);
        let all_words_text: String = non_empty_pages
            .iter()
            .map(|p| {
                p.text
                    .lines()
                    .map(str::trim)
                    .filter(|l| !l.is_empty() && !is_running_header_or_footer(l, repeating))
                    .collect::<Vec<_>>()
                    .join(" ")
            })
            .collect::<Vec<_>>()
            .join(" ");

        let words: Vec<&str> = all_words_text.split_whitespace().collect();
        let target = (words.len() / 80).clamp(2, 4);
        let chunk_words = (words.len() / target).max(40);
        let mut start = 0usize;
        for c in 0..target {
            if start >= words.len() {
                break;
            }
            let mut end = if c + 1 == target {
                words.len()
            } else {
                (start + chunk_words).min(words.len())
            };
            // Snap forward up to 18 words to end on a sentence boundary (English or Arabic!)
            if end < words.len() {
                let limit = (end + 18).min(words.len());
                for (probe, word) in words.iter().enumerate().take(limit).skip(end) {
                    if word.ends_with('.')
                        || word.ends_with('!')
                        || word.ends_with('?')
                        || word.ends_with('؟')
                        || word.ends_with('؛')
                    {
                        end = probe + 1;
                        break;
                    }
                }
            }
            let slice_text = words[start..end].join(" ");
            let wc = slice_text
                .split_whitespace()
                .filter(|w| w.chars().any(char::is_alphanumeric))
                .count();
            if wc >= 30 {
                let frac_start =
                    p_start + (((p_end - p_start) as usize * start) / words.len().max(1)) as u32;
                let frac_end = p_start
                    + (((p_end - p_start) as usize * end.saturating_sub(1)) / words.len().max(1))
                        as u32;
                raw_chunks.push((frac_start, frac_end.max(frac_start), slice_text));
            } else if let Some(prev) = raw_chunks.last_mut() {
                prev.1 = p_end;
                prev.2.push(' ');
                prev.2.push_str(&slice_text);
            }
            start = end;
        }
    }

    let total = raw_chunks.len();
    // Group into chapters of up to 4 sections each so larger PDFs create multiple explorable biomes!
    let secs_per_chapter = if total <= 4 { total.max(1) } else { 4 };
    let mut out = Vec::with_capacity(total);
    for (idx, (page_start, page_end, cleaned_text)) in raw_chunks.into_iter().enumerate() {
        let chapter = (idx / secs_per_chapter) + 1;
        let heading_idx = (idx % secs_per_chapter) + 1;
        let word_count = cleaned_text
            .split_whitespace()
            .filter(|w| w.chars().any(char::is_alphanumeric))
            .count();
        let wl = extract_whitelist_tokens(&cleaned_text);
        let heading_title = infer_chunk_title(&cleaned_text, idx, page_start, page_end);
        out.push(DocumentSection {
            id: format!("sec_{chapter}_{heading_idx}"),
            chapter_ref: format!("ch_{chapter}"),
            heading_ref: format!("h_{chapter}_{heading_idx}"),
            heading_title,
            page_start,
            page_end,
            word_count,
            is_substantive: true,
            exclusion_reason: None,
            cleaned_text,
            whitelisted_terms: wl,
            chapter_title: format!("Chapter {chapter}"),
            is_narrative_linear: false,
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_strips_repeating_headers_footers_and_001_bullet_artifacts() {
        let topics = [
            (
                "01 | BRIDGES",
                "A bridge is a structure built to cross an obstacle such as a river, valley, road or railway. \
                 Beam bridges rest on supports called piers for short spans. Arch bridges push forces along a curve \
                 toward strong end supports. Suspension bridges hang decks from tall towers and huge main cables.",
            ),
            (
                "02 | COMMUNICATION",
                "Communication is the sharing of ideas, information and feelings between a sender and a receiver. \
                 Verbal communication uses spoken or written words in conversations, speeches, and letters. \
                 Non-verbal communication sends meaning through facial expressions, gestures, eye contact, posture, and tone.",
            ),
            (
                "03 | HUNGER & FOOD SHORTAGE",
                "Hunger is the uncomfortable physical feeling caused by not having enough food to stay healthy. \
                 Food insecurity means not having reliable access to enough safe, nutritious food for a healthy life. \
                 Major causes include poverty, conflict, droughts, floods, high food prices, and poor transport.",
            ),
            (
                "04 | SEA CREATURES & MARINE ANIMALS",
                "Marine animals live in oceans and seas across distinct biological groups with unique body features. \
                 Dolphins and whales are mammals that breathe air through blowholes. Sharks are fish with gills and \
                 cartilage skeletons, octopuses are clever molluscs with eight arms, and sea turtles are ocean reptiles.",
            ),
        ];

        let pages: Vec<ExtractedPage> = topics
            .iter()
            .enumerate()
            .map(|(i, (heading, body))| {
                let n = (i + 1) as u32;
                let text = format!(
                    "NEIS OBOUR | GRADE 7 ENGLISH ARTICLE WRITING STUDY GUIDE\n\
                     Study 001 Plan 001 Write 001 Check {n}\n\
                     {heading}\n\
                     {body}"
                );
                let wc = text.split_whitespace().count();
                ExtractedPage {
                    page_number: n,
                    text,
                    word_count: wc,
                    image_xobject_count: 0,
                    replacement_char_count: 0,
                }
            })
            .collect();

        let total_words: usize = pages.iter().map(|p| p.word_count).sum();
        let doc = ExtractedDocument {
            title: "NEIS OBOUR | GRADE 7 ENGLISH ARTICLE WRITING STUDY GUIDE".to_string(),
            pages,
            total_words,
            mini_world: false,
        };

        let seg = segment_document(&doc);
        assert!(
            !seg.title.contains("NEIS OBOUR"),
            "Repeating header must not become document title: {}",
            seg.title
        );
        let substantive: Vec<&DocumentSection> =
            seg.sections.iter().filter(|s| s.is_substantive).collect();
        assert_eq!(substantive.len(), 4, "Expected 4 real topic sections");
        assert_eq!(substantive[0].heading_title, "01: Bridges");
        assert_eq!(substantive[1].heading_title, "02: Communication");
        assert_eq!(substantive[2].heading_title, "03: Hunger & Food Shortage");
        assert_eq!(
            substantive[3].heading_title,
            "04: Sea Creatures & Marine Animals"
        );
        for sec in &substantive {
            assert!(
                !sec.cleaned_text.contains("NEIS OBOUR"),
                "Repeating running header must be stripped: {}",
                sec.cleaned_text
            );
            assert!(
                !sec.cleaned_text.contains("Study 001 Plan"),
                "Repeating footer with 001 glyph artifact must be stripped: {}",
                sec.cleaned_text
            );
        }
    }

    #[test]
    fn test_strips_glued_single_line_repeating_header_prefix() {
        let bodies = [
            "A bridge is a structure built to cross a river or valley and connect communities together. Beam and arch designs distribute weight safely onto strong supports.",
            "Communication is the sharing of ideas, information and feelings between a sender and a receiver. Verbal communication uses spoken or written words while non-verbal uses gestures.",
            "Food insecurity means not having reliable access to enough safe, nutritious food for a healthy life. Poverty, conflict, and droughts can disrupt farms and food deliveries.",
            "Marine animals live in oceans and seas. Dolphins and whales are air-breathing mammals, sharks are fish with gills, octopuses are molluscs, and sea turtles are reptiles.",
            "A five-paragraph article includes an introduction with a hook, three focused body paragraphs with examples, and an impersonal conclusion without first-person pronouns.",
        ];
        let pages: Vec<ExtractedPage> = bodies
            .iter()
            .enumerate()
            .map(|(i, body)| {
                let n = (i + 1) as u32;
                let text = format!(
                    "NEIS OBOUR | GRADE 7 ENGLISH ARTICLE WRITING STUDY GUIDE Study 001 Plan 001 Write 001 Check {n} {body}"
                );
                let wc = text.split_whitespace().count();
                ExtractedPage {
                    page_number: n,
                    text,
                    word_count: wc,
                    image_xobject_count: 0,
                    replacement_char_count: 0,
                }
            })
            .collect();

        let total_words: usize = pages.iter().map(|p| p.word_count).sum();
        let doc = ExtractedDocument {
            title: "NEIS OBOUR".to_string(),
            pages,
            total_words,
            mini_world: false,
        };

        let seg = segment_document(&doc);
        let substantive: Vec<&DocumentSection> =
            seg.sections.iter().filter(|s| s.is_substantive).collect();
        assert!(!substantive.is_empty());
        let combined: String = substantive
            .iter()
            .map(|s| s.cleaned_text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        assert!(
            !combined.contains("NEIS OBOUR"),
            "Glued repeating header prefix must be stripped: {combined}"
        );
        assert!(
            !combined.contains("Study • Plan"),
            "Glued repeating footer prefix must be stripped: {combined}"
        );
        assert!(combined.contains("Communication is the sharing"));
        assert!(combined.contains("Dolphins and whales are air-breathing mammals"));
    }
}
