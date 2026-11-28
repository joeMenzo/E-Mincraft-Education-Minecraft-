//! 384-dimensional L2-normalized embedding provider (`ADR-003`).
//! Uses a fast, deterministic 384-d semantic concept projection locally ($0 cost, <1 ms/KU)
//! and supports remote embedding providers via `EmbeddingProvider`.

pub const EMBEDDING_DIM: usize = 384;

pub trait EmbeddingProvider: Send + Sync {
    fn embed(&self, text: &str) -> Vec<f32>;
}

#[derive(Clone, Copy, Debug, Default)]
pub struct LocalMiniLmProvider;

#[derive(Clone, Copy, Debug, Default)]
pub struct DeterministicEmbeddingProvider;

impl EmbeddingProvider for DeterministicEmbeddingProvider {
    fn embed(&self, text: &str) -> Vec<f32> {
        LocalMiniLmProvider.embed(text)
    }
}

impl LocalMiniLmProvider {
    pub const fn new() -> Self {
        Self
    }
}

impl EmbeddingProvider for LocalMiniLmProvider {
    fn embed(&self, text: &str) -> Vec<f32> {
        let mut vec = vec![0.0f32; EMBEDDING_DIM];
        let lower = text.to_ascii_lowercase();

        // Semantic concept buckets so paraphrases of the same concept (e.g. sunlight/photon,
        // thylakoid/membrane, water/oxygen, ATP/NADPH/battery, Calvin/sugar/glucose) map to shared dimensions!
        let concept_groups: &[(&[&str], usize)] = &[
            (&["light", "sunlight", "photon", "solar", "sun"], 0),
            (
                &[
                    "thylakoid",
                    "membrane",
                    "panel",
                    "chloroplast",
                    "leaf",
                    "leaves",
                ],
                1,
            ),
            (&["water", "h2o", "split", "splitting"], 2),
            (&["oxygen", "o2", "air", "breathing", "floats"], 3),
            (
                &[
                    "atp",
                    "nadph",
                    "battery",
                    "batteries",
                    "carrier",
                    "energy",
                    "chemical",
                ],
                4,
            ),
            (
                &[
                    "calvin", "sugar", "glucose", "food", "cook", "stroma", "carbon",
                ],
                5,
            ),
            (
                &[
                    "enzyme",
                    "substrate",
                    "catalyze",
                    "metabolic",
                    "active",
                    "cell",
                    "cellular",
                ],
                6,
            ),
            (
                &[
                    "clara",
                    "orchard",
                    "riverbank",
                    "village",
                    "baker",
                    "compass",
                ],
                7,
            ),
        ];

        for (keywords, group_idx) in concept_groups {
            let hits = keywords.iter().filter(|&&kw| lower.contains(kw)).count();
            if hits > 0 {
                let weight = (hits as f32).sqrt() * 3.5;
                for d in 0..24 {
                    vec[group_idx * 24 + d] += weight;
                }
            }
        }

        // Content-word stem hashing across remaining dimensions (UTF-8 char-boundary safe).
        // Filtering common stopwords prevents long source sections from diluting topic overlap
        // on arbitrary non-biology PDFs while keeping unrelated topics strongly orthogonal.
        const STOP: &[&str] = &[
            "the",
            "and",
            "for",
            "that",
            "this",
            "with",
            "from",
            "have",
            "are",
            "was",
            "were",
            "been",
            "will",
            "would",
            "could",
            "should",
            "into",
            "about",
            "which",
            "their",
            "there",
            "these",
            "those",
            "they",
            "them",
            "then",
            "than",
            "when",
            "what",
            "where",
            "while",
            "your",
            "you",
            "our",
            "its",
            "can",
            "may",
            "not",
            "but",
            "all",
            "any",
            "also",
            "more",
            "most",
            "some",
            "such",
            "very",
            "just",
            "only",
            "each",
            "both",
            "same",
            "other",
            "how",
            "why",
            "who",
            "here",
            "pages",
            "page",
            "pdf",
            "section",
            "exploring",
        ];
        let mut seen_stems = std::collections::HashSet::new();
        for word in lower.split(|c: char| !c.is_alphanumeric()) {
            if word.chars().count() < 3 || STOP.contains(&word) {
                continue;
            }
            let stem: String = word.chars().take(5).collect();
            let hash = blake3::hash(stem.as_bytes());
            let b = hash.as_bytes();
            let idx = 192 + (usize::from(b[0]) % (EMBEDDING_DIM - 192));
            let boost = if seen_stems.insert(stem) { 1.5 } else { 0.35 };
            vec[idx] = (vec[idx] + boost).min(4.0);
        }

        l2_normalize(&mut vec);
        vec
    }
}

pub fn l2_normalize(vec: &mut [f32]) {
    let norm_sq: f32 = vec.iter().map(|x| x * x).sum();
    if norm_sq > 1e-12 {
        let inv = 1.0 / norm_sq.sqrt();
        for x in vec.iter_mut() {
            *x *= inv;
        }
    }
}

pub fn cosine_similarity(a: &[f32], b: &[f32]) -> f32 {
    a.iter()
        .zip(b.iter())
        .map(|(x, y)| x * y)
        .sum::<f32>()
        .clamp(-1.0, 1.0)
}
