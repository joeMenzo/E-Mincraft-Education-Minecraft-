use serde::{Deserialize, Serialize};
use std::fmt;

macro_rules! define_prefixed_id {
    ($name:ident, $prefix:literal) => {
        #[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
        #[serde(transparent)]
        pub struct $name(pub String);

        impl $name {
            pub const PREFIX: &'static str = $prefix;

            pub fn new(suffix: impl AsRef<str>) -> Self {
                let s = suffix.as_ref();
                if s.starts_with(Self::PREFIX) {
                    Self(s.to_string())
                } else {
                    Self(format!("{}{}", Self::PREFIX, s))
                }
            }

            pub fn as_str(&self) -> &str {
                &self.0
            }
        }

        impl fmt::Display for $name {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                f.write_str(&self.0)
            }
        }

        impl From<&str> for $name {
            fn from(s: &str) -> Self {
                Self::new(s)
            }
        }

        impl From<String> for $name {
            fn from(s: String) -> Self {
                Self::new(s)
            }
        }
    };
}

define_prefixed_id!(DocumentId, "doc_");
define_prefixed_id!(WorldId, "w_");
define_prefixed_id!(KuId, "ku_");
define_prefixed_id!(ConceptNodeId, "cn_");
define_prefixed_id!(QuizId, "qz_");
define_prefixed_id!(RegionId, "r");
define_prefixed_id!(ChapterId, "ch_");
define_prefixed_id!(HeadingId, "h_");
