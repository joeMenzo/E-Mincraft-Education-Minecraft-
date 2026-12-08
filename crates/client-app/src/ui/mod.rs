//! E-Minecraft UI components implementing PRD §10 and ERP.html chrome grammar.

pub mod advancements;
pub mod brand;
pub mod codex;
pub mod flashcards;
pub mod focus;
pub mod gallery;
pub mod guardian;
pub mod hud;
pub mod inventory;
pub mod mindmap;
pub mod pages;
pub mod popup;
pub mod primitives;
pub mod quiz;
pub mod settings;
pub mod world_map;

pub use advancements::AdvancementTreeModal;
pub use brand::BrandLockup;
pub use codex::CodexModal;
pub use flashcards::{build_flashcards_for_ku, FlashCard, FlashCardsView};
pub use focus::{focus_first_in_container, trap_tab_in_container};
pub use gallery::DesignGalleryPage;
pub use guardian::GuardianModal;
pub use hud::WorldHud;
pub use inventory::InventoryModal;
pub use mindmap::{build_mindmap_svg, compute_radial_layout, MindMapView};
pub use pages::{
    AccountPage, BuildingWorldPage, LandingPage, PricingPage, WorldLibraryPage, WorldPage,
};
pub use popup::KnowledgePopupModal;
pub use primitives::{
    BlockIcon, McButton, McButtonVariant, McChip, McDirtHeader, McIconButton, McPanel,
    McProgressBar, McProgressVariant, McSign, McSilverPanel, McToastFrame, McTooltip, PickaxeIcon,
};
pub use quiz::QuizTabView;
pub use settings::PauseSettingsModal;
pub use world_map::{CoverageBoardModal, WorldMapModal};
