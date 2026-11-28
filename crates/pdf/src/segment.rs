//! Stage 3 cleaner, section segmenter, and Coverage Report builder (`FR-105`, `§7.2`, `ADR-002`).
use crate::extract::ExtractedDocument;
use emc_core::schemas::{CoverageExclusion, CoverageReport, ExclusionReason};
use serde::{Deserialize, Serialize};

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
                if line.is_empty() || is_running_header_or_footer(line) {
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
            let split_secs = split_unheaded_document_into_sections(extracted);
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
                if line.is_empty() || is_running_header_or_footer(line) {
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
        let needs_granular_split = (sub_count <= 1 && extracted.total_words >= 150)
            || (sub_count <= 3 && non_empty_pages >= 6 && non_empty_pages >= sub_count * 3);
        if needs_granular_split {
            let split_secs = split_unheaded_document_into_sections(extracted);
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
    let cleaned_text = lines.join(" ");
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
    sections.push(DocumentSection {
        id: format!("sec_{chapter}_{idx}"),
        chapter_ref: format!("ch_{chapter}"),
        heading_ref: format!("h_{chapter}_{idx}"),
        heading_title: heading_title.to_string(),
        page_start,
        page_end,
        word_count,
        is_substantive,
        exclusion_reason,
        cleaned_text,
        whitelisted_terms: wl,
        chapter_title: format!("Chapter {chapter}"),
        is_narrative_linear: lower_title.contains("narrative"),
    });
}

fn is_running_header_or_footer(line: &str) -> bool {
    let lower = line.to_ascii_lowercase();
    lower.starts_with("page ") && lower.len() < 16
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
    matches!(rest[digits.len()..].chars().next(), Some(':' | '.'))
}

fn parse_chapter_heading(line: &str) -> Option<String> {
    if let Some(rest) = line.strip_prefix("# ") {
        return Some(rest.trim().to_string());
    }
    if numbered_heading(line, "Chapter ") || numbered_heading(line, "CHAPTER ") {
        return Some(line.trim().to_string());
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
    if numbered_heading(line, "Section ") || numbered_heading(line, "SECTION ") {
        return Some((false, line.trim().to_string()));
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
    let cleaned_text = lines.join(" ");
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
        heading_title,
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

/// Splits a document into granular page-window sections so EVERY 1, 2, or 3 pages
/// produces its own dedicated Knowledge Unit and quiz:
/// - 1..=6 pages  -> every 1 page (1 quiz per page)
/// - 7..=18 pages -> every 2 pages (5..=9 quizzes)
/// - 19+ pages    -> every 2..=3 pages (up to 16 quizzes)
/// - Dense 1..=2 page PDFs -> 3..=4 balanced sentence-boundary chunks
fn split_unheaded_document_into_sections(extracted: &ExtractedDocument) -> Vec<DocumentSection> {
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
                        .filter(|l| !l.is_empty() && !is_running_header_or_footer(l))
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .filter(|s| !s.is_empty())
                .collect::<Vec<_>>()
                .join(" ");
            let wc = text
                .split_whitespace()
                .filter(|w| w.chars().any(char::is_alphanumeric))
                .count();
            if wc >= 25 {
                raw_chunks.push((p_start, p_end, text));
            } else if let Some(prev) = raw_chunks.last_mut() {
                prev.1 = p_end;
                prev.2.push(' ');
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
                    .filter(|l| !l.is_empty() && !is_running_header_or_footer(l))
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
        let heading_title = if page_start == page_end {
            format!("Part {} (Page {})", idx + 1, page_start)
        } else {
            format!("Part {} (Pages {}–{})", idx + 1, page_start, page_end)
        };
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
