use rand_chacha::ChaCha20Rng;
use rand_core::SeedableRng;

pub const DEFAULT_PIPELINE_VERSION: &str = "1.0.0";

pub fn derive_seed_u32(pdf_bytes: &[u8], pipeline_version: &str) -> u32 {
    WorldSeed::derive(pdf_bytes, pipeline_version).seed_u32
}

pub fn format_seed_lower(seed_u32: u32) -> String {
    format!("{seed_u32:08x}")
}

/// Derived deterministic seed per ADR-005 & FR-303.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct WorldSeed {
    pub seed_u32: u32,
}

impl WorldSeed {
    /// Derives `blake3(pdf_bytes || "::emc-pipeline::" || pipeline_version)` and takes the first 4 big-endian bytes.
    pub fn derive(pdf_bytes: &[u8], pipeline_version: &str) -> Self {
        let mut hasher = blake3::Hasher::new();
        hasher.update(pdf_bytes);
        hasher.update(b"::emc-pipeline::");
        hasher.update(pipeline_version.as_bytes());
        let hash = hasher.finalize();
        let bytes = hash.as_bytes();
        let seed_u32 = u32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]);
        Self { seed_u32 }
    }

    pub fn from_u32(seed_u32: u32) -> Self {
        Self { seed_u32 }
    }

    pub fn from_hex(hex_str: &str) -> Option<Self> {
        if hex_str.len() != 8 {
            return None;
        }
        u32::from_str_radix(hex_str, 16)
            .ok()
            .map(|seed_u32| Self { seed_u32 })
    }

    /// Lowercase 8-hex string stored in `WorldManifest.seed` (`"9f27c0de"`).
    pub fn to_manifest_hex(self) -> String {
        format!("{:08x}", self.seed_u32)
    }

    /// Uppercase 8-hex string displayed in UI & `WorldManifest.seed_display` (`"9F27C0DE"`).
    pub fn to_display_hex(self) -> String {
        format!("{:08X}", self.seed_u32)
    }

    /// Portable `ChaCha20Rng` stream for curriculum layout & terrain (never affected by decoration re-rolls).
    pub fn curriculum_rng(self) -> ChaCha20Rng {
        let key = blake3::derive_key("emc-curriculum-v1", &self.seed_u32.to_be_bytes());
        ChaCha20Rng::from_seed(key)
    }

    /// Portable `ChaCha20Rng` stream for non-curriculum decoration (trees, flowers, lanterns).
    pub fn decoration_rng(self, decoration_nonce: u32) -> ChaCha20Rng {
        let mut material = [0u8; 8];
        material[0..4].copy_from_slice(&self.seed_u32.to_be_bytes());
        material[4..8].copy_from_slice(&decoration_nonce.to_be_bytes());
        let key = blake3::derive_key("emc-decoration-v1", &material);
        ChaCha20Rng::from_seed(key)
    }
}
