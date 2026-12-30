//! Adaptadores del sistema operativo, persistencia local e infraestructura de ventana.

pub mod config;
pub mod modal_backdrop;
#[allow(clippy::module_inception)]
pub mod platform;
pub mod prelogin_service;

pub use platform::*;
