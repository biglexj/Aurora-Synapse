//! Biblioteca compartida de Synapse (catálogo, clasificador, puente MCP y pares LAN).

pub mod catalog;
pub mod config;
pub mod mcp;
pub mod peer;
pub mod platform;
pub mod theme;
pub mod updater;

pub use catalog::{app_catalog, classify_intent_impl};
