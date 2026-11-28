//! Language detection via `whatlang` (`FR-106`, `NFR-12`).
use serde::{Deserialize, Serialize};
use whatlang::Lang;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct LanguageDetection {
    pub iso_code: String,
    /// Server-facing alias of `iso_code`.
    pub language_code: String,
    pub confidence: f64,
    pub requires_confirmation: bool,
}

pub fn detect_document_language(
    text: &str,
    allow_arabic_p1: bool,
    force_english_teach: bool,
) -> LanguageDetection {
    if let Some(info) = whatlang::detect(text) {
        let iso_code = match info.lang() {
            Lang::Eng => "en",
            Lang::Ara => "ar",
            Lang::Spa => "es",
            Lang::Fra => "fr",
            Lang::Deu => "de",
            _ => info.lang().code(),
        };
        let confidence = info.confidence();
        let supported = iso_code == "en" || (allow_arabic_p1 && iso_code == "ar");
        let requires_confirmation = !supported && confidence >= 0.75 && !force_english_teach;
        LanguageDetection {
            iso_code: iso_code.to_string(),
            language_code: iso_code.to_string(),
            confidence,
            requires_confirmation,
        }
    } else {
        LanguageDetection {
            iso_code: "en".to_string(),
            language_code: "en".to_string(),
            confidence: 1.0,
            requires_confirmation: false,
        }
    }
}
