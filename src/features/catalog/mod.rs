//! Catálogo del ecosistema, clasificador de intenciones y despacho en escritorio.

mod apps;
mod classifier;
mod dispatch;

pub use apps::app_catalog;
pub use classifier::classify_intent_impl;
pub use dispatch::{dispatch_content, dispatch_locally_desktop, get_paired_devices};

use crate::features::mcp;
use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct AppTarget {
    pub id: String,
    pub name: String,
    pub category: String,
    pub description: String,
    pub icon_path: String,
    pub icon_emoji: Option<String>,
    pub accent_color: String,
    pub uri_scheme: String,
    pub web_url: Option<String>,
    pub port: u16,
    pub supported_domains: Vec<String>,
    pub is_web_app: bool,
    pub status: String,
    pub platforms: Vec<String>,
    pub package_name: Option<String>,
    pub version: Option<String>,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct DeviceNode {
    pub id: String,
    pub name: String,
    pub device_type: String,
    pub ip: String,
    pub is_local: bool,
    pub os: String,
}

#[derive(Debug, Serialize, Deserialize, Clone, PartialEq, Eq)]
pub struct ClassificationResult {
    pub recommended_app_id: String,
    pub reason: String,
    pub detected_type: String,
}

#[derive(Debug, Clone)]
pub struct AppConnection {
    pub connected: bool,
    pub mcp_tools: bool,
    pub tool_count: usize,
    pub detail: Option<String>,
}

impl AppConnection {
    pub fn describe(&self) -> String {
        if self.mcp_tools {
            let tools = if self.tool_count == 1 {
                "1 herramienta".to_string()
            } else {
                format!("{} herramientas", self.tool_count)
            };
            format!("Conectada ahora mismo. El puente MCP publica {tools} para esta aplicación.")
        } else {
            "Conectada ahora mismo con Synapse. El puente todavía no publica herramientas MCP para esta aplicación.".to_string()
        }
    }
}

pub fn bridge_app_id(catalog_id: &str) -> Option<&'static str> {
    match catalog_id {
        "lienzo" => Some("super_gallery"),
        "luna" => Some("luna_fetch"),
        "prisma" => Some("prisma"),
        "prisma-upscaler" => Some("prisma_upscaler"),
        "gallerydl" => Some("gallery_dl"),
        "davinci-flow" | "davinciflow" => Some("davinci_flow"),
        _ => None,
    }
}

pub fn read_app_connections(
    status: &mcp::status::McpServerStatus,
) -> std::collections::HashMap<String, AppConnection> {
    let mut connections = std::collections::HashMap::new();
    for catalog_id in [
        "lienzo",
        "luna",
        "prisma",
        "prisma-upscaler",
        "gallerydl",
        "davinciflow",
    ] {
        let Some(bridge_id) = bridge_app_id(catalog_id) else {
            continue;
        };
        let Some(app) = status.apps.iter().find(|candidate| candidate.id == bridge_id) else {
            continue;
        };
        let tool_count = status
            .tools
            .iter()
            .filter(|tool| tool.app_id == bridge_id)
            .count();
        connections.insert(
            catalog_id.to_string(),
            AppConnection {
                connected: app.availability.as_deref() == Some("available"),
                mcp_tools: tool_count > 0,
                tool_count,
                detail: app.detail.clone(),
            },
        );
    }
    connections
}

pub fn is_upcoming_status(status: &str) -> bool {
    matches!(status, "PROXIMAMENTE" | "INTERNO")
}
