//! Biblioteca compartida de Synapse (catálogo, clasificador, puente MCP, pares LAN, plataforma e interfaz GPUI).

pub mod features;
pub mod platform;
pub mod ui;

pub use features::catalog::{app_catalog, classify_intent_impl};
