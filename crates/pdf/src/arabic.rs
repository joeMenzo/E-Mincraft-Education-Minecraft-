//! Pure-Rust Arabic Unicode normalization & visual-order restoration for PDF extraction.
//!
//! Many Arabic PDFs encode glyphs using Unicode Arabic Presentation Forms-A/B
//! (`U+FB50..=U+FDFF`, `U+FE70..=U+FEFF`), often in visual left-to-right order when
//! extracted directly by `lopdf` (especially in WebAssembly where `pdftotext` is unavailable).
//! Leaving presentation forms unnormalized causes disconnected, backwards, or glitched
//! Arabic letters in browsers. This module restores logical order when visual presentation
//! forms are detected and normalizes all presentation forms (including Lam-Alef ligatures)
//! back to canonical standard Arabic Unicode (`U+0621..=U+064A`) so the browser's shaping
//! engine renders smooth, connected right-to-left Arabic text.

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FormKind {
    Isolated,
    Final,
    Initial,
    Medial,
}

fn is_arabic_pres_form(ch: char) -> bool {
    matches!(ch, '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFF}')
}

fn is_arabic_char(ch: char) -> bool {
    matches!(
        ch,
        '\u{0600}'..='\u{06FF}'
            | '\u{0750}'..='\u{077F}'
            | '\u{08A0}'..='\u{08FF}'
            | '\u{FB50}'..='\u{FDFF}'
            | '\u{FE70}'..='\u{FEFF}'
    )
}

/// Maps an Arabic Presentation Form-B/A glyph to its canonical standard Arabic string
/// (1 char for normal letters, 2 chars for Lam-Alef ligatures) plus its contextual form.
fn map_presentation_form(ch: char) -> Option<(&'static str, FormKind)> {
    use FormKind::*;
    match ch {
        // Hamza & Alef variants
        '\u{FE80}' => Some(("\u{0621}", Isolated)), // ء
        '\u{FE81}' => Some(("\u{0622}", Isolated)), // آ
        '\u{FE82}' => Some(("\u{0622}", Final)),
        '\u{FE83}' => Some(("\u{0623}", Isolated)), // أ
        '\u{FE84}' => Some(("\u{0623}", Final)),
        '\u{FE85}' => Some(("\u{0624}", Isolated)), // ؤ
        '\u{FE86}' => Some(("\u{0624}", Final)),
        '\u{FE87}' => Some(("\u{0625}", Isolated)), // إ
        '\u{FE88}' => Some(("\u{0625}", Final)),
        '\u{FE89}' => Some(("\u{0626}", Isolated)), // ئ
        '\u{FE8A}' => Some(("\u{0626}", Final)),
        '\u{FE8B}' => Some(("\u{0626}", Initial)),
        '\u{FE8C}' => Some(("\u{0626}", Medial)),
        '\u{FE8D}' => Some(("\u{0627}", Isolated)), // ا
        '\u{FE8E}' => Some(("\u{0627}", Final)),
        // Beh -> Yeh
        '\u{FE8F}' => Some(("\u{0628}", Isolated)), // ب
        '\u{FE90}' => Some(("\u{0628}", Final)),
        '\u{FE91}' => Some(("\u{0628}", Initial)),
        '\u{FE92}' => Some(("\u{0628}", Medial)),
        '\u{FE93}' => Some(("\u{0629}", Isolated)), // ة
        '\u{FE94}' => Some(("\u{0629}", Final)),
        '\u{FE95}' => Some(("\u{062A}", Isolated)), // ت
        '\u{FE96}' => Some(("\u{062A}", Final)),
        '\u{FE97}' => Some(("\u{062A}", Initial)),
        '\u{FE98}' => Some(("\u{062A}", Medial)),
        '\u{FE99}' => Some(("\u{062B}", Isolated)), // ث
        '\u{FE9A}' => Some(("\u{062B}", Final)),
        '\u{FE9B}' => Some(("\u{062B}", Initial)),
        '\u{FE9C}' => Some(("\u{062B}", Medial)),
        '\u{FE9D}' => Some(("\u{062C}", Isolated)), // ج
        '\u{FE9E}' => Some(("\u{062C}", Final)),
        '\u{FE9F}' => Some(("\u{062C}", Initial)),
        '\u{FEA0}' => Some(("\u{062C}", Medial)),
        '\u{FEA1}' => Some(("\u{062D}", Isolated)), // ح
        '\u{FEA2}' => Some(("\u{062D}", Final)),
        '\u{FEA3}' => Some(("\u{062D}", Initial)),
        '\u{FEA4}' => Some(("\u{062D}", Medial)),
        '\u{FEA5}' => Some(("\u{062E}", Isolated)), // خ
        '\u{FEA6}' => Some(("\u{062E}", Final)),
        '\u{FEA7}' => Some(("\u{062E}", Initial)),
        '\u{FEA8}' => Some(("\u{062E}", Medial)),
        '\u{FEA9}' => Some(("\u{062F}", Isolated)), // د
        '\u{FEAA}' => Some(("\u{062F}", Final)),
        '\u{FEAB}' => Some(("\u{0630}", Isolated)), // ذ
        '\u{FEAC}' => Some(("\u{0630}", Final)),
        '\u{FEAD}' => Some(("\u{0631}", Isolated)), // ر
        '\u{FEAE}' => Some(("\u{0631}", Final)),
        '\u{FEAF}' => Some(("\u{0632}", Isolated)), // ز
        '\u{FEB0}' => Some(("\u{0632}", Final)),
        '\u{FEB1}' => Some(("\u{0633}", Isolated)), // س
        '\u{FEB2}' => Some(("\u{0633}", Final)),
        '\u{FEB3}' => Some(("\u{0633}", Initial)),
        '\u{FEB4}' => Some(("\u{0633}", Medial)),
        '\u{FEB5}' => Some(("\u{0634}", Isolated)), // ش
        '\u{FEB6}' => Some(("\u{0634}", Final)),
        '\u{FEB7}' => Some(("\u{0634}", Initial)),
        '\u{FEB8}' => Some(("\u{0634}", Medial)),
        '\u{FEB9}' => Some(("\u{0635}", Isolated)), // ص
        '\u{FEBA}' => Some(("\u{0635}", Final)),
        '\u{FEBB}' => Some(("\u{0635}", Initial)),
        '\u{FEBC}' => Some(("\u{0635}", Medial)),
        '\u{FEBD}' => Some(("\u{0636}", Isolated)), // ض
        '\u{FEBE}' => Some(("\u{0636}", Final)),
        '\u{FEBF}' => Some(("\u{0636}", Initial)),
        '\u{FEC0}' => Some(("\u{0636}", Medial)),
        '\u{FEC1}' => Some(("\u{0637}", Isolated)), // ط
        '\u{FEC2}' => Some(("\u{0637}", Final)),
        '\u{FEC3}' => Some(("\u{0637}", Initial)),
        '\u{FEC4}' => Some(("\u{0637}", Medial)),
        '\u{FEC5}' => Some(("\u{0638}", Isolated)), // ظ
        '\u{FEC6}' => Some(("\u{0638}", Final)),
        '\u{FEC7}' => Some(("\u{0638}", Initial)),
        '\u{FEC8}' => Some(("\u{0638}", Medial)),
        '\u{FEC9}' => Some(("\u{0639}", Isolated)), // ع
        '\u{FECA}' => Some(("\u{0639}", Final)),
        '\u{FECB}' => Some(("\u{0639}", Initial)),
        '\u{FECC}' => Some(("\u{0639}", Medial)),
        '\u{FECD}' => Some(("\u{063A}", Isolated)), // غ
        '\u{FECE}' => Some(("\u{063A}", Final)),
        '\u{FECF}' => Some(("\u{063A}", Initial)),
        '\u{FED0}' => Some(("\u{063A}", Medial)),
        '\u{FED1}' => Some(("\u{0641}", Isolated)), // ف
        '\u{FED2}' => Some(("\u{0641}", Final)),
        '\u{FED3}' => Some(("\u{0641}", Initial)),
        '\u{FED4}' => Some(("\u{0641}", Medial)),
        '\u{FED5}' => Some(("\u{0642}", Isolated)), // ق
        '\u{FED6}' => Some(("\u{0642}", Final)),
        '\u{FED7}' => Some(("\u{0642}", Initial)),
        '\u{FED8}' => Some(("\u{0642}", Medial)),
        '\u{FED9}' => Some(("\u{0643}", Isolated)), // ك
        '\u{FEDA}' => Some(("\u{0643}", Final)),
        '\u{FEDB}' => Some(("\u{0643}", Initial)),
        '\u{FEDC}' => Some(("\u{0643}", Medial)),
        '\u{FEDD}' => Some(("\u{0644}", Isolated)), // ل
        '\u{FEDE}' => Some(("\u{0644}", Final)),
        '\u{FEDF}' => Some(("\u{0644}", Initial)),
        '\u{FEE0}' => Some(("\u{0644}", Medial)),
        '\u{FEE1}' => Some(("\u{0645}", Isolated)), // م
        '\u{FEE2}' => Some(("\u{0645}", Final)),
        '\u{FEE3}' => Some(("\u{0645}", Initial)),
        '\u{FEE4}' => Some(("\u{0645}", Medial)),
        '\u{FEE5}' => Some(("\u{0646}", Isolated)), // ن
        '\u{FEE6}' => Some(("\u{0646}", Final)),
        '\u{FEE7}' => Some(("\u{0646}", Initial)),
        '\u{FEE8}' => Some(("\u{0646}", Medial)),
        '\u{FEE9}' => Some(("\u{0647}", Isolated)), // ه
        '\u{FEEA}' => Some(("\u{0647}", Final)),
        '\u{FEEB}' => Some(("\u{0647}", Initial)),
        '\u{FEEC}' => Some(("\u{0647}", Medial)),
        '\u{FEED}' => Some(("\u{0648}", Isolated)), // و
        '\u{FEEE}' => Some(("\u{0648}", Final)),
        '\u{FEEF}' => Some(("\u{0649}", Isolated)), // ى
        '\u{FEF0}' => Some(("\u{0649}", Final)),
        '\u{FEF1}' => Some(("\u{064A}", Isolated)), // ي
        '\u{FEF2}' => Some(("\u{064A}", Final)),
        '\u{FEF3}' => Some(("\u{064A}", Initial)),
        '\u{FEF4}' => Some(("\u{064A}", Medial)),
        // Lam-Alef ligatures
        '\u{FEF5}' => Some(("\u{0644}\u{0622}", Isolated)), // لآ
        '\u{FEF6}' => Some(("\u{0644}\u{0622}", Final)),
        '\u{FEF7}' => Some(("\u{0644}\u{0623}", Isolated)), // لأ
        '\u{FEF8}' => Some(("\u{0644}\u{0623}", Final)),
        '\u{FEF9}' => Some(("\u{0644}\u{0625}", Isolated)), // لإ
        '\u{FEFA}' => Some(("\u{0644}\u{0625}", Final)),
        '\u{FEFB}' => Some(("\u{0644}\u{0627}", Isolated)), // لا
        '\u{FEFC}' => Some(("\u{0644}\u{0627}", Final)),
        // Common Arabic Presentation Forms-A (Alef Wasla, Farsi Yeh, Allah ligature, etc.)
        '\u{FB50}' | '\u{FB51}' => Some(("\u{0671}", Isolated)),
        '\u{FBFC}' => Some(("\u{064A}", Isolated)),
        '\u{FBFD}' => Some(("\u{064A}", Final)),
        '\u{FBFE}' => Some(("\u{064A}", Initial)),
        '\u{FBFF}' => Some(("\u{064A}", Medial)),
        '\u{FDF2}' => Some(("\u{0627}\u{0644}\u{0644}\u{0647}", Isolated)), // الله
        // Spacing diacritic presentation forms -> combining marks
        '\u{FE70}' | '\u{FE71}' => Some(("\u{064B}", Isolated)),
        '\u{FE72}' => Some(("\u{064C}", Isolated)),
        '\u{FE74}' => Some(("\u{064D}", Isolated)),
        '\u{FE76}' | '\u{FE77}' => Some(("\u{064E}", Isolated)),
        '\u{FE78}' | '\u{FE79}' => Some(("\u{064F}", Isolated)),
        '\u{FE7A}' | '\u{FE7B}' => Some(("\u{0650}", Isolated)),
        '\u{FE7C}' | '\u{FE7D}' => Some(("\u{0651}", Isolated)),
        '\u{FE7E}' | '\u{FE7F}' => Some(("\u{0652}", Isolated)),
        _ => None,
    }
}

/// Detects whether a line containing Arabic Presentation Forms was stored in visual LTR order
/// (final glyphs appearing before initial glyphs within tokens).
fn is_visual_ltr_presentation_line(line: &str) -> bool {
    let mut visual_votes = 0usize;
    let mut logical_votes = 0usize;

    for token in line.split_whitespace() {
        let forms: Vec<FormKind> = token
            .chars()
            .filter_map(|c| map_presentation_form(c).map(|(_, k)| k))
            .collect();
        if forms.len() < 2 {
            continue;
        }
        let first = forms[0];
        let last = forms[forms.len() - 1];
        if first == FormKind::Final || last == FormKind::Initial {
            visual_votes += 1;
        }
        if first == FormKind::Initial || last == FormKind::Final {
            logical_votes += 1;
        }
    }

    visual_votes > 0 && visual_votes > logical_votes
}

fn mirror_bracket(ch: char) -> char {
    match ch {
        '(' => ')',
        ')' => '(',
        '[' => ']',
        ']' => '[',
        '{' => '}',
        '}' => '{',
        '«' => '»',
        '»' => '«',
        _ => ch,
    }
}

/// Reverses a visual-LTR Arabic line back to logical RTL order while keeping embedded
/// ASCII/numeric runs (e.g., `2026`, `CO2`, `pH`) in their natural LTR direction.
fn reverse_visual_arabic_line(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut out = String::with_capacity(line.len());
    let mut i = chars.len();
    while i > 0 {
        i -= 1;
        let ch = chars[i];
        // Keep contiguous Latin/digit runs forward when reversing the line
        if ch.is_ascii_alphanumeric() {
            let end = i + 1;
            let mut start = i;
            while start > 0
                && (chars[start - 1].is_ascii_alphanumeric()
                    || matches!(chars[start - 1], '.' | '-' | '/' | ':' | '%' | '+'))
            {
                start -= 1;
            }
            for &c in &chars[start..end] {
                out.push(c);
            }
            i = start;
        } else {
            out.push(mirror_bracket(ch));
        }
    }
    out
}

/// Normalizes extracted PDF text so Arabic Presentation Forms and visual-order runs become
/// clean, standard canonical Arabic Unicode that shapes smoothly with connected letters.
pub fn normalize_arabic_extracted_text(input: &str) -> String {
    if !input.chars().any(is_arabic_char) {
        return input.to_string();
    }

    let mut lines_out = Vec::new();
    for raw_line in input.lines() {
        let has_pres = raw_line.chars().any(is_arabic_pres_form);
        let ordered = if has_pres && is_visual_ltr_presentation_line(raw_line) {
            reverse_visual_arabic_line(raw_line)
        } else {
            raw_line.to_string()
        };

        let mut normalized = String::with_capacity(ordered.len());
        for ch in ordered.chars() {
            // Strip stray BOM or invalid bidi override characters that break Arabic shaping
            if matches!(
                ch,
                '\u{FEFF}' | '\u{202A}'..='\u{202E}' | '\u{2066}'..='\u{2069}'
            ) {
                continue;
            }
            if let Some((canonical, _)) = map_presentation_form(ch) {
                normalized.push_str(canonical);
            } else {
                normalized.push(ch);
            }
        }
        lines_out.push(normalized);
    }

    lines_out.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_logical_presentation_forms_and_lam_alef() {
        // "السلام" in logical Presentation Forms + Lam-Alef ligature "لا"
        let pres = "\u{FE8D}\u{FEDF}\u{FEB4}\u{FEFC}\u{FEE1}";
        assert_eq!(normalize_arabic_extracted_text(pres), "السلام");
    }

    #[test]
    fn restores_visual_ltr_arabic_presentation_forms_to_logical_order() {
        // Visual LTR encoding of "العربية" -> final teh marbuta first, initial/isolated alef last:
        // ة (FE94) + ي (FEF4) + ب (FE91) + ر (FEAE) + ع (FECB) + ل (FEDE) + ا (FE8D)
        let visual = "\u{FE94}\u{FEF4}\u{FE91}\u{FEAE}\u{FECB}\u{FEDE}\u{FE8D}";
        assert_eq!(normalize_arabic_extracted_text(visual), "العربية");
    }

    #[test]
    fn preserves_already_canonical_arabic_unchanged() {
        let clean = "عملية البناء الضوئي تحوّل ضوء الشمس إلى طاقة كيميائية.";
        assert_eq!(normalize_arabic_extracted_text(clean), clean);
    }
}
