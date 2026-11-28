//! Pure-Rust gameplay state machines: FR-402 reveal rule & §13 input teardown.

pub mod input;
pub mod reveal;

pub use input::{on_popup_close, on_popup_open, KeyAction, KeymapConfig};
pub use reveal::{evaluate_block_break_reveal, BreakRevealAction};
