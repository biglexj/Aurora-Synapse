//! Capa visual nativa de Synapse en Rust + GPUI Kit.

pub mod actions;
pub mod app;
pub mod components;
pub mod modals;
pub mod screen_actions;
pub mod theme;

pub use components::{
    StatusTone, badge_chip, icon_btn, modal_shell, pill_chip, primary_btn, secondary_btn,
    section_card, status_banner,
};
