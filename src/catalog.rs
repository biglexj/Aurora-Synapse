//! Catálogo del ecosistema, clasificador de intenciones y despacho en escritorio.

use crate::{mcp, platform};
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

/// Catálogo completo de aplicaciones del ecosistema.
pub fn app_catalog() -> Vec<AppTarget> {
    vec![
        AppTarget {
            id: "gallerydl".into(),
            name: "Gallery-DL GUI".into(),
            category: "Multimedia".into(),
            description: "Todo tu arte favorito, a un clic.".into(),
            icon_path: "assets/icons/gallery-dl-gui/icon.webp".into(),
            icon_emoji: Some("🖼️".into()),
            accent_color: "#38bdf8".into(),
            uri_scheme: "gallerydl://download?url=".into(),
            web_url: Some("https://www.biglexj.com/apps/gallerydl".into()),
            port: 18274,
            supported_domains: vec![
                "deviantart.com".into(),
                "pixiv.net".into(),
                "artstation.com".into(),
                "danbooru.donmai.us".into(),
                "gelbooru.com".into(),
                "safebooru.org".into(),
                "e-hentai.org".into(),
                "pinterest.com".into(),
                "imgur.com".into(),
            ],
            is_web_app: false,
            status: "ACTUALIZADA".into(),
            platforms: vec!["windows".into(), "linux".into()],
            package_name: None,
        },
        AppTarget {
            id: "luna".into(),
            name: "Luna Fetch".into(),
            category: "Multimedia".into(),
            description: "Descarga en un instante, en máxima calidad.".into(),
            icon_path: "assets/icons/luna-fetch/icon.webp".into(),
            icon_emoji: Some("🌙".into()),
            accent_color: "#818cf8".into(),
            uri_scheme: "luna://download?url=".into(),
            web_url: Some("https://www.biglexj.com/apps/luna-fetch".into()),
            port: 49288,
            supported_domains: vec![
                "youtube.com".into(),
                "youtu.be".into(),
                "tiktok.com".into(),
                "instagram.com".into(),
                "twitter.com".into(),
                "x.com".into(),
                "soundcloud.com".into(),
                "bilibili.com".into(),
                "twitch.tv".into(),
            ],
            is_web_app: false,
            status: "ACTUALIZADA".into(),
            platforms: vec!["windows".into(), "linux".into(), "android".into()],
            package_name: Some("com.biglexj.lunafetch".into()),
        },
        AppTarget {
            id: "prisma".into(),
            name: "Prisma".into(),
            category: "Multimedia".into(),
            description: "Tus fotos, vídeos y audios, con la máxima calidad y control total.".into(),
            icon_path: "assets/icons/prisma/icon.webp".into(),
            icon_emoji: Some("✨".into()),
            accent_color: "#60a5fa".into(),
            uri_scheme: "prisma://open?path=".into(),
            web_url: Some("https://www.biglexj.com/apps/prisma".into()),
            port: 49290,
            supported_domains: vec![
                ".mp4".into(),
                ".mkv".into(),
                ".mp3".into(),
                ".flac".into(),
                ".wav".into(),
                ".ogg".into(),
                ".webm".into(),
            ],
            is_web_app: false,
            status: "NUEVA".into(),
            platforms: vec!["windows".into(), "linux".into(), "macos".into()],
            package_name: None,
        },
        AppTarget {
            id: "prisma-upscaler".into(),
            name: "Prisma Upscaler".into(),
            category: "Multimedia".into(),
            description: "Cada imagen, en alta resolución.".into(),
            icon_path: "assets/icons/prisma-upscaler/icon.webp".into(),
            icon_emoji: Some("🔍".into()),
            accent_color: "#22d3ee".into(),
            uri_scheme: "prisma-upscaler://upscale?path=".into(),
            web_url: Some("https://github.com/biglexj/Prisma-Upscaler".into()),
            port: 8085,
            supported_domains: vec![
                ".png".into(),
                ".jpg".into(),
                ".jpeg".into(),
                ".webp".into(),
            ],
            is_web_app: false,
            status: "ACTUALIZADA".into(),
            platforms: vec!["windows".into(), "linux".into()],
            package_name: None,
        },
        AppTarget {
            id: "elytesia".into(),
            name: "Ely-Tesia".into(),
            category: "Multimedia".into(),
            description: "Tus melodías, a la vista y al tacto.".into(),
            icon_path: "assets/icons/ely-tesia/icon.webp".into(),
            icon_emoji: Some("🎹".into()),
            accent_color: "#f472b6".into(),
            uri_scheme: "elytesia://play?file=".into(),
            web_url: Some("https://www.biglexj.com/apps/ely-tesia".into()),
            port: 49291,
            supported_domains: vec![
                ".mid".into(),
                ".midi".into(),
                ".kar".into(),
                ".elytheme.json".into(),
            ],
            is_web_app: false,
            status: "ACTUALIZADA".into(),
            platforms: vec!["windows".into(), "android".into()],
            package_name: Some("com.biglexj.elytesia".into()),
        },
        AppTarget {
            id: "wintts".into(),
            name: "WinTTS".into(),
            category: "IA".into(),
            description: "Tu texto, narrado en tu pantalla.".into(),
            icon_path: "assets/icons/wintts/icon.webp".into(),
            icon_emoji: Some("🗣️".into()),
            accent_color: "#34d399".into(),
            uri_scheme: "wintts://speak?text=".into(),
            web_url: Some("https://www.biglexj.com/apps/wintts".into()),
            port: 49285,
            supported_domains: vec![".txt".into(), ".md".into(), ".epub".into()],
            is_web_app: false,
            status: "ACTUALIZADA".into(),
            platforms: vec!["windows".into()],
            package_name: None,
        },
        AppTarget {
            id: "lyraflow".into(),
            name: "LyraFlow".into(),
            category: "IA".into(),
            description: "Habla. Ya está escrito.".into(),
            icon_path: "assets/icons/lyraflow/icon.webp".into(),
            icon_emoji: Some("🎙️".into()),
            accent_color: "#fbbf24".into(),
            uri_scheme: "lyraflow://listen".into(),
            web_url: Some("https://www.biglexj.com/apps/lyraflow".into()),
            port: 49292,
            supported_domains: vec![".m4a".into()],
            is_web_app: false,
            status: "ACTUALIZADA".into(),
            platforms: vec!["windows".into()],
            package_name: None,
        },
        AppTarget {
            id: "davinciflow".into(),
            name: "DaVinci Flow".into(),
            category: "Multimedia".into(),
            description: "Tus subtítulos, solos en la línea de tiempo.".into(),
            icon_path: "assets/icons/davinci-flow/icon.webp".into(),
            icon_emoji: Some("🎬".into()),
            accent_color: "#a78bfa".into(),
            uri_scheme: "davinciflow://timeline".into(),
            web_url: Some("https://www.biglexj.com/apps/davinciflow".into()),
            port: 49288,
            supported_domains: vec![".drp".into()],
            is_web_app: false,
            status: "EXPERIMENTAL".into(),
            platforms: vec!["windows".into(), "macos".into()],
            package_name: None,
        },
        AppTarget {
            id: "davinci-exportador".into(),
            name: "DaVinci Exportador".into(),
            category: "Multimedia".into(),
            description: "Tus títulos de Fusion, listos para instalar.".into(),
            icon_path: "assets/icons/davinci-exportador/icon.webp".into(),
            icon_emoji: Some("📦".into()),
            accent_color: "#00c9b9".into(),
            uri_scheme: "davinciexport://".into(),
            web_url: Some("https://github.com/biglexj/DaVinci-Exportador".into()),
            port: 0,
            supported_domains: vec![".drfx".into(), ".setting".into()],
            is_web_app: false,
            status: "EXPERIMENTAL".into(),
            platforms: vec!["windows".into()],
            package_name: None,
        },
        AppTarget {
            id: "mouzi".into(),
            name: "MouziFlow".into(),
            category: "Utilidades".into(),
            description: "Tus archivos, siempre en su sitio.".into(),
            icon_path: "assets/icons/mouziflow/icon.webp".into(),
            icon_emoji: Some("🗂️".into()),
            accent_color: "#a855f7".into(),
            uri_scheme: "mouzi://organize".into(),
            web_url: Some("https://www.biglexj.com/apps/mouziflow".into()),
            port: 49293,
            supported_domains: vec![],
            is_web_app: false,
            status: "EXPERIMENTAL".into(),
            platforms: vec!["windows".into()],
            package_name: None,
        },
        AppTarget {
            id: "ely-intelligence".into(),
            name: "Ely Intelligence".into(),
            category: "IA".into(),
            description: "Háblale. Él entiende.".into(),
            icon_path: "assets/icons/ely-intelligence/icon.webp".into(),
            icon_emoji: Some("🤖".into()),
            accent_color: "#10b981".into(),
            uri_scheme: "ely://".into(),
            web_url: Some("https://www.biglexj.com/desarrollo".into()),
            port: 7090,
            supported_domains: vec![],
            is_web_app: false,
            status: "INTERNO".into(),
            platforms: vec!["windows".into(), "linux".into(), "macos".into()],
            package_name: None,
        },
        AppTarget {
            id: "nubix".into(),
            name: "Nubix".into(),
            category: "Utilidades".into(),
            description: "Compara con Drive y sube solo lo que has revisado.".into(),
            icon_path: "assets/icons/nubix/icon.webp".into(),
            icon_emoji: Some("☁️".into()),
            accent_color: "#f59e0b".into(),
            uri_scheme: "nubix://sync".into(),
            web_url: Some("https://www.biglexj.com/desarrollo".into()),
            port: 0,
            supported_domains: vec![],
            is_web_app: false,
            status: "PROXIMAMENTE".into(),
            platforms: vec!["windows".into()],
            package_name: None,
        },
        AppTarget {
            id: "lienzo".into(),
            name: "Super Galería".into(),
            category: "Multimedia".into(),
            description: "Visor, editor y reproductor multimedia todo en uno para Android.".into(),
            icon_path: "assets/icons/lienzo-gallery/icon.webp".into(),
            icon_emoji: Some("🌄".into()),
            accent_color: "#2dd4bf".into(),
            uri_scheme: "supergallery://open".into(),
            web_url: Some("https://www.biglexj.com/apps/lienzo".into()),
            port: 49288,
            supported_domains: vec![],
            is_web_app: false,
            status: "ACTUALIZADA".into(),
            platforms: vec!["android".into()],
            package_name: Some("com.biglexj.lienzo".into()),
        },
        AppTarget {
            id: "pixistore".into(),
            name: "Pixi Store".into(),
            category: "Web".into(),
            description: "Tienda comunitaria oficial para temas interactivos, presets, visuales y extensiones.".into(),
            icon_path: "assets/icons/pixi-store/icon.webp".into(),
            icon_emoji: Some("🛍️".into()),
            accent_color: "#f59e0b".into(),
            uri_scheme: "https://pixi.qzz.io/".into(),
            web_url: Some("https://pixi.qzz.io/".into()),
            port: 443,
            supported_domains: vec!["pixi.qzz.io".into()],
            is_web_app: true,
            status: "BETA".into(),
            platforms: vec![
                "web".into(),
                "windows".into(),
                "android".into(),
                "linux".into(),
                "macos".into(),
            ],
            package_name: None,
        },
        AppTarget {
            id: "aurora-web".into(),
            name: "Aurora".into(),
            category: "Web".into(),
            description: "Sitio web del ecosistema: contenido multimedia, música, comunidad y herramientas de creación.".into(),
            icon_path: "assets/icons/aurora/icon.webp".into(),
            icon_emoji: Some("🌌".into()),
            accent_color: "#6366f1".into(),
            uri_scheme: "https://www.biglexj.com/".into(),
            web_url: Some("https://www.biglexj.com/".into()),
            port: 443,
            supported_domains: vec!["biglexj.com".into()],
            is_web_app: true,
            status: "ACTUALIZADA".into(),
            platforms: vec![
                "web".into(),
                "windows".into(),
                "android".into(),
                "linux".into(),
                "macos".into(),
            ],
            package_name: None,
        },
        AppTarget {
            id: "aurora-codex-provider".into(),
            name: "Aurora Codex Provider".into(),
            category: "Desarrollo".into(),
            description: "Proveedor personal de imágenes para Aurora basado en Codex CLI, sin claves de API externas.".into(),
            icon_path: "".into(),
            icon_emoji: Some("🖌️".into()),
            accent_color: "#3b82f6".into(),
            uri_scheme: "http://127.0.0.1:54799/".into(),
            web_url: Some("http://127.0.0.1:54799/".into()),
            port: 54799,
            supported_domains: vec![],
            is_web_app: true,
            status: "ACTUALIZADA".into(),
            platforms: vec!["windows".into(), "linux".into()],
            package_name: None,
        },
        AppTarget {
            id: "aurora-gemini-provider".into(),
            name: "Aurora Gemini Provider".into(),
            category: "Desarrollo".into(),
            description: "Proveedor de imágenes para Aurora impulsado por Gemini / Antigravity CLI, sin claves externas.".into(),
            icon_path: "".into(),
            icon_emoji: Some("🖌️".into()),
            accent_color: "#8b5cf6".into(),
            uri_scheme: "http://127.0.0.1:54800/".into(),
            web_url: Some("http://127.0.0.1:54800/".into()),
            port: 54800,
            supported_domains: vec![],
            is_web_app: true,
            status: "ACTUALIZADA".into(),
            platforms: vec!["windows".into(), "linux".into()],
            package_name: None,
        },
        AppTarget {
            id: "elychat".into(),
            name: "Ely Chat".into(),
            category: "IA".into(),
            description: "Asistente inteligente conversacional y portal oficial en biglexj.com/ely-chat.".into(),
            icon_path: "assets/icons/ely-intelligence/icon.webp".into(),
            icon_emoji: Some("🤖".into()),
            accent_color: "#10b981".into(),
            uri_scheme: "https://www.biglexj.com/ely-chat".into(),
            web_url: Some("https://www.biglexj.com/ely-chat".into()),
            port: 443,
            supported_domains: vec![],
            is_web_app: true,
            status: "ACTUALIZADA".into(),
            platforms: vec![
                "web".into(),
                "windows".into(),
                "android".into(),
                "linux".into(),
                "macos".into(),
            ],
            package_name: None,
        },
        AppTarget {
            id: "twitter-ui".into(),
            name: "Tweet UI Clone".into(),
            category: "Desarrollo".into(),
            description: "Crea capturas realistas de publicaciones con IA, personalización de autor y descarga PNG.".into(),
            icon_path: "".into(),
            icon_emoji: Some("🐦".into()),
            accent_color: "#38bdf8".into(),
            uri_scheme: "https://www.biglexj.com/desarrollo/clone-twitter-ui".into(),
            web_url: Some("https://www.biglexj.com/desarrollo/clone-twitter-ui".into()),
            port: 443,
            supported_domains: vec![],
            is_web_app: true,
            status: "ACTUALIZADA".into(),
            platforms: vec![
                "web".into(),
                "windows".into(),
                "android".into(),
                "linux".into(),
                "macos".into(),
            ],
            package_name: None,
        },
        AppTarget {
            id: "colors-tailwind".into(),
            name: "Color Gen".into(),
            category: "Desarrollo".into(),
            description: "Generador interactivo de paletas tonales, sombras y degradados para TailwindCSS.".into(),
            icon_path: "".into(),
            icon_emoji: Some("🎨".into()),
            accent_color: "#ec4899".into(),
            uri_scheme: "https://www.biglexj.com/desarrollo/colors-tailwind".into(),
            web_url: Some("https://www.biglexj.com/desarrollo/colors-tailwind".into()),
            port: 443,
            supported_domains: vec![],
            is_web_app: true,
            status: "ACTUALIZADA".into(),
            platforms: vec![
                "web".into(),
                "windows".into(),
                "android".into(),
                "linux".into(),
                "macos".into(),
            ],
            package_name: None,
        },
        AppTarget {
            id: "aduana-calc".into(),
            name: "Calc. Aduana".into(),
            category: "Desarrollo".into(),
            description: "Calculadora rápida de aranceles, tasas e impuestos aduaneros para importaciones.".into(),
            icon_path: "".into(),
            icon_emoji: Some("🧮".into()),
            accent_color: "#818cf8".into(),
            uri_scheme: "https://www.biglexj.com/desarrollo/aduana-calculator".into(),
            web_url: Some("https://www.biglexj.com/desarrollo/aduana-calculator".into()),
            port: 443,
            supported_domains: vec![],
            is_web_app: true,
            status: "DISPONIBLE".into(),
            platforms: vec![
                "web".into(),
                "windows".into(),
                "android".into(),
                "linux".into(),
                "macos".into(),
            ],
            package_name: None,
        },
        AppTarget {
            id: "panel-creador".into(),
            name: "Panel de Creador".into(),
            category: "Web".into(),
            description: "Suite administrativa oficial, analíticas de creador y gestión de contenido de Aurora.".into(),
            icon_path: "".into(),
            icon_emoji: Some("🎛️".into()),
            accent_color: "#06b6d4".into(),
            uri_scheme: "https://www.biglexj.com/panel-creador".into(),
            web_url: Some("https://www.biglexj.com/panel-creador".into()),
            port: 443,
            supported_domains: vec![],
            is_web_app: true,
            status: "ACTUALIZADA".into(),
            platforms: vec![
                "web".into(),
                "windows".into(),
                "android".into(),
                "linux".into(),
                "macos".into(),
            ],
            package_name: None,
        },
        AppTarget {
            id: "chat-global".into(),
            name: "Chat Global".into(),
            category: "Web".into(),
            description: "Sala comunitaria de chat en tiempo real del ecosistema biglexj.com.".into(),
            icon_path: "".into(),
            icon_emoji: Some("💬".into()),
            accent_color: "#10b981".into(),
            uri_scheme: "https://www.biglexj.com/chat".into(),
            web_url: Some("https://www.biglexj.com/chat".into()),
            port: 443,
            supported_domains: vec![],
            is_web_app: true,
            status: "DISPONIBLE".into(),
            platforms: vec![
                "web".into(),
                "windows".into(),
                "android".into(),
                "linux".into(),
                "macos".into(),
            ],
            package_name: None,
        },
        AppTarget {
            id: "wallpapers".into(),
            name: "Wallpapers".into(),
            category: "Web".into(),
            description: "Galería oficial de fondos de pantalla en alta resolución y contenido visual.".into(),
            icon_path: "".into(),
            icon_emoji: Some("🖼️".into()),
            accent_color: "#f59e0b".into(),
            uri_scheme: "https://www.biglexj.com/wallpapers".into(),
            web_url: Some("https://www.biglexj.com/wallpapers".into()),
            port: 443,
            supported_domains: vec![],
            is_web_app: true,
            status: "ACTUALIZADA".into(),
            platforms: vec![
                "web".into(),
                "windows".into(),
                "android".into(),
                "linux".into(),
                "macos".into(),
            ],
            package_name: None,
        },
        AppTarget {
            id: "feedback".into(),
            name: "Buzón Feedback".into(),
            category: "Web".into(),
            description: "Envía sugerencias, ideas de nuevas funciones o reportes directos al creador.".into(),
            icon_path: "".into(),
            icon_emoji: Some("📬".into()),
            accent_color: "#34d399".into(),
            uri_scheme: "https://www.biglexj.com/feedback".into(),
            web_url: Some("https://www.biglexj.com/feedback".into()),
            port: 443,
            supported_domains: vec![],
            is_web_app: true,
            status: "DISPONIBLE".into(),
            platforms: vec![
                "web".into(),
                "windows".into(),
                "android".into(),
                "linux".into(),
                "macos".into(),
            ],
            package_name: None,
        },
        AppTarget {
            id: "musica".into(),
            name: "Explorar Música".into(),
            category: "Web".into(),
            description: "Catálogo musical, pistas originales y discografía del creador en Biglex J.".into(),
            icon_path: "".into(),
            icon_emoji: Some("🎵".into()),
            accent_color: "#ec4899".into(),
            uri_scheme: "https://www.biglexj.com/musica".into(),
            web_url: Some("https://www.biglexj.com/musica".into()),
            port: 443,
            supported_domains: vec![],
            is_web_app: true,
            status: "DISPONIBLE".into(),
            platforms: vec![
                "web".into(),
                "windows".into(),
                "android".into(),
                "linux".into(),
                "macos".into(),
            ],
            package_name: None,
        },
        AppTarget {
            id: "instrumentales".into(),
            name: "Instrumentales".into(),
            category: "Web".into(),
            description: "Pistas instrumentales de alta calidad para producción y karaoke.".into(),
            icon_path: "".into(),
            icon_emoji: Some("🎹".into()),
            accent_color: "#8b5cf6".into(),
            uri_scheme: "https://www.biglexj.com/instrumentales".into(),
            web_url: Some("https://www.biglexj.com/instrumentales".into()),
            port: 443,
            supported_domains: vec![],
            is_web_app: true,
            status: "DISPONIBLE".into(),
            platforms: vec![
                "web".into(),
                "windows".into(),
                "android".into(),
                "linux".into(),
                "macos".into(),
            ],
            package_name: None,
        },
        AppTarget {
            id: "karaoke".into(),
            name: "Karaokes".into(),
            category: "Web".into(),
            description: "Plataforma de letras sincronizadas y pistas karaoke interactivas.".into(),
            icon_path: "".into(),
            icon_emoji: Some("🎤".into()),
            accent_color: "#f43f5e".into(),
            uri_scheme: "https://www.biglexj.com/karaoke".into(),
            web_url: Some("https://www.biglexj.com/karaoke".into()),
            port: 443,
            supported_domains: vec![],
            is_web_app: true,
            status: "DISPONIBLE".into(),
            platforms: vec![
                "web".into(),
                "windows".into(),
                "android".into(),
                "linux".into(),
                "macos".into(),
            ],
            package_name: None,
        },
        AppTarget {
            id: "noticias".into(),
            name: "Noticias & Blog".into(),
            category: "Web".into(),
            description: "Artículos técnicos, bitácoras de desarrollo y anuncios del ecosistema.".into(),
            icon_path: "".into(),
            icon_emoji: Some("📰".into()),
            accent_color: "#0ea5e9".into(),
            uri_scheme: "https://www.biglexj.com/noticias".into(),
            web_url: Some("https://www.biglexj.com/noticias".into()),
            port: 443,
            supported_domains: vec![],
            is_web_app: true,
            status: "DISPONIBLE".into(),
            platforms: vec![
                "web".into(),
                "windows".into(),
                "android".into(),
                "linux".into(),
                "macos".into(),
            ],
            package_name: None,
        },
        AppTarget {
            id: "live".into(),
            name: "En Vivo".into(),
            category: "Web".into(),
            description: "Transmisiones oficiales en directo, sesiones interactivas y stream de VTuber.".into(),
            icon_path: "".into(),
            icon_emoji: Some("🔴".into()),
            accent_color: "#ef4444".into(),
            uri_scheme: "https://www.biglexj.com/live".into(),
            web_url: Some("https://www.biglexj.com/live".into()),
            port: 443,
            supported_domains: vec![],
            is_web_app: true,
            status: "DISPONIBLE".into(),
            platforms: vec![
                "web".into(),
                "windows".into(),
                "android".into(),
                "linux".into(),
                "macos".into(),
            ],
            package_name: None,
        },
    ]
}

/// Clasificador de intenciones determinista compartido entre UI y puente MCP.
pub fn classify_intent_impl(input: &str) -> ClassificationResult {
    let lower = input.to_lowercase();
    let trimmed = lower.trim();

    if trimmed.contains("deviantart.com")
        || trimmed.contains("pixiv.net")
        || trimmed.contains("artstation.com")
        || trimmed.contains("danbooru")
        || trimmed.contains("gelbooru")
        || trimmed.contains("safebooru")
        || trimmed.contains("e-hentai.org")
        || trimmed.contains("pinterest.com")
        || trimmed.contains("imgur.com")
    {
        return ClassificationResult {
            recommended_app_id: "gallerydl".into(),
            reason: "Galería de ilustraciones detectada (DeviantArt / Pixiv / Board)".into(),
            detected_type: "gallery".into(),
        };
    }

    if trimmed.contains("youtube.com")
        || trimmed.contains("youtu.be")
        || trimmed.contains("tiktok.com")
        || trimmed.contains("instagram.com")
        || trimmed.contains("twitter.com")
        || trimmed.contains("x.com")
        || trimmed.contains("soundcloud.com")
        || trimmed.contains("twitch.tv")
        || trimmed.contains("bilibili.com")
    {
        return ClassificationResult {
            recommended_app_id: "luna".into(),
            reason: "Video / Audio Streaming detectado (YouTube / TikTok / Redes)".into(),
            detected_type: "stream_video".into(),
        };
    }

    if trimmed.ends_with(".mid")
        || trimmed.ends_with(".midi")
        || trimmed.ends_with(".kar")
        || trimmed.ends_with(".elytheme.json")
    {
        return ClassificationResult {
            recommended_app_id: "elytesia".into(),
            reason: "Archivo de partitura MIDI o tema interactivo".into(),
            detected_type: "midi".into(),
        };
    }

    if trimmed.ends_with(".m4a") {
        return ClassificationResult {
            recommended_app_id: "lyraflow".into(),
            reason: "Nota de voz para transcripción y subtitulación con IA".into(),
            detected_type: "voice_note".into(),
        };
    }

    if trimmed.ends_with(".drfx") || trimmed.ends_with(".setting") {
        return ClassificationResult {
            recommended_app_id: "davinci-exportador".into(),
            reason: "Plantilla o macro de Fusion para DaVinci Resolve".into(),
            detected_type: "fusion_template".into(),
        };
    }
    if trimmed.ends_with(".drp") {
        return ClassificationResult {
            recommended_app_id: "davinciflow".into(),
            reason: "Proyecto de DaVinci Resolve".into(),
            detected_type: "resolve_project".into(),
        };
    }

    if trimmed.ends_with(".mp4")
        || trimmed.ends_with(".mkv")
        || trimmed.ends_with(".mp3")
        || trimmed.ends_with(".flac")
        || trimmed.ends_with(".wav")
        || trimmed.ends_with(".ogg")
        || trimmed.ends_with(".webm")
        || trimmed.ends_with(".avi")
    {
        return ClassificationResult {
            recommended_app_id: "prisma".into(),
            reason: "Archivo multimedia de video / música local".into(),
            detected_type: "media_file".into(),
        };
    }

    if trimmed.contains("pixi.qzz.io") {
        return ClassificationResult {
            recommended_app_id: "pixistore".into(),
            reason: "Portal oficial Pixi Store para temas interactivos y presets".into(),
            detected_type: "store".into(),
        };
    }

    if (trimmed.contains("escala")
        || trimmed.contains("escalad")
        || trimmed.contains("upscal")
        || trimmed.contains("super-resolucion")
        || trimmed.contains("superresolucion")
        || trimmed.contains("realesrgan"))
        && (trimmed.ends_with(".png")
            || trimmed.ends_with(".jpg")
            || trimmed.ends_with(".jpeg")
            || trimmed.ends_with(".webp"))
    {
        return ClassificationResult {
            recommended_app_id: "prisma-upscaler".into(),
            reason: "Super-resolución de imagen detectada (2x, 4x, modelo neuronal)".into(),
            detected_type: "image_upscale".into(),
        };
    }

    if trimmed.starts_with("http://") || trimmed.starts_with("https://") {
        ClassificationResult {
            recommended_app_id: "gallerydl".into(),
            reason: "Enlace web genérico (Selecciona la app receptora)".into(),
            detected_type: "generic_url".into(),
        }
    } else {
        ClassificationResult {
            recommended_app_id: "wintts".into(),
            reason: "Texto plano para sintetizar a voz o dictado".into(),
            detected_type: "text".into(),
        }
    }
}

fn is_local_machine(device: &mcp::devices::Device) -> bool {
    if device.address == "127.0.0.1" || device.address == "localhost" || device.address == "::1" {
        return true;
    }
    if let Ok(comp) = std::env::var("COMPUTERNAME") {
        if !comp.trim().is_empty() && device.device_name.eq_ignore_ascii_case(comp.trim()) {
            return true;
        }
    }
    if let Ok(hostname) = std::env::var("HOSTNAME") {
        if !hostname.trim().is_empty() && device.device_name.eq_ignore_ascii_case(hostname.trim()) {
            return true;
        }
    }
    if let Ok(socket) = std::net::UdpSocket::bind("0.0.0.0:0") {
        for target in ["1.1.1.1:80", "8.8.8.8:80", "192.168.1.1:80", "10.0.0.1:80"] {
            if socket.connect(target).is_ok() {
                if let Ok(addr) = socket.local_addr() {
                    if addr.ip().to_string() == device.address {
                        return true;
                    }
                }
                break;
            }
        }
    }
    false
}

pub fn get_paired_devices() -> Vec<DeviceNode> {
    let mut devices = vec![DeviceNode {
        id: "local_pc".into(),
        name: "Este equipo".into(),
        device_type: "desktop".into(),
        ip: "127.0.0.1".into(),
        is_local: true,
        os: "windows".into(),
    }];

    for device in mcp::devices::list() {
        if is_local_machine(&device) {
            continue;
        }

        devices.push(DeviceNode {
            id: device.device_id,
            name: format!("{} ({})", device.device_name, device.target_app),
            device_type: device.device_type,
            ip: device.address,
            is_local: false,
            os: device.os.to_lowercase(),
        });
    }

    devices
}

/// Despacha localmente en escritorio (abre URL/URI o reintenta vía endpoint local `/synapse`).
pub async fn dispatch_locally_desktop(
    target_app: &AppTarget,
    content: &str,
) -> Result<String, String> {
    if target_app.is_web_app {
        let url = target_app
            .web_url
            .as_deref()
            .unwrap_or(&target_app.uri_scheme);
        platform::open_url_or_uri(url)
            .map_err(|e| format!("Error al abrir portal web: {e}"))?;
        return Ok(format!(
            "Orden entregada al navegador para {} ({url})",
            target_app.name
        ));
    }

    let uri = if target_app.uri_scheme.ends_with('=') {
        if content.trim().is_empty() {
            if let Some(base) = target_app.uri_scheme.split('?').next() {
                base.to_string()
            } else {
                target_app.uri_scheme.clone()
            }
        } else {
            format!("{}{}", target_app.uri_scheme, urlencoding::encode(content))
        }
    } else {
        target_app.uri_scheme.clone()
    };

    match platform::open_url_or_uri(&uri) {
        Ok(()) => Ok(format!("Orden entregada a {} ({uri})", target_app.name)),
        Err(err) => {
            if target_app.port == 0 {
                return Err(format!(
                    "No se pudo abrir {}. Asegúrate de tener la app instalada ({err})",
                    target_app.name
                ));
            }
            let client = reqwest::Client::new();
            let endpoint = format!("http://127.0.0.1:{}/synapse", target_app.port);
            let payload = serde_json::json!({
                "action": if content.trim().is_empty() { "focus" } else { "download" },
                "url": content,
                "timestamp": 20260910
            });

            match client.post(&endpoint).json(&payload).send().await {
                Ok(resp) if resp.status().is_success() => Ok(format!(
                    "Orden entregada a {} por su endpoint local ({endpoint})",
                    target_app.name
                )),
                _ => Err(format!(
                    "No se pudo abrir {}. Asegúrate de tener la app instalada ({err})",
                    target_app.name
                )),
            }
        }
    }
}

pub async fn dispatch_content(
    app_id: &str,
    content: &str,
    target_device_id: Option<&str>,
) -> Result<String, String> {
    let apps = app_catalog();
    let target_app = apps
        .into_iter()
        .find(|a| a.id == app_id)
        .ok_or_else(|| "Aplicación no encontrada".to_string())?;

    if is_upcoming_status(&target_app.status) {
        return Err(if target_app.status == "INTERNO" {
            format!(
                "{} está en desarrollo interno y todavía no es pública.",
                target_app.name
            )
        } else {
            format!(
                "{} estará disponible próximamente en el ecosistema.",
                target_app.name
            )
        });
    }

    let dev_id = target_device_id.unwrap_or("local_pc");
    if dev_id == "local_pc" {
        return dispatch_locally_desktop(&target_app, content).await;
    }

    if target_app.id != "lienzo" {
        return Err(format!(
            "«{}» no admite órdenes remotas desde el PC: Android no permite abrir apps de otro dispositivo y no existe un contrato de apertura. Ábrela en el teléfono.",
            target_app.name
        ));
    }

    let device = mcp::devices::find(dev_id).ok_or_else(|| {
        format!("El destino {dev_id} ya no está anunciado en la red local; el descubrimiento se actualiza cada minuto")
    })?;
    if device.target_app != "supergallery" {
        return Err(format!(
            "El dispositivo elegido ({}) no es Super Galería; no se envió nada",
            device.device_name
        ));
    }

    let configured = mcp::gallery::configured_url().ok_or_else(|| {
        "Super Galería no está conectada desde este PC. Conéctala con su código temporal en Ajustes → Conexiones.".to_string()
    })?;
    let configured = mcp::gallery::validate_url(&configured)?;
    if configured.host_str() != Some(device.address.as_str()) {
        return Err(format!(
            "El dispositivo elegido ({}) no coincide con la Super Galería conectada ({}). Elige el destino correcto o vuelve a conectarla.",
            device.device_name,
            configured.host_str().unwrap_or("desconocido")
        ));
    }

    let path = std::path::Path::new(content.trim());
    if content.trim().is_empty() || !path.is_absolute() {
        return Err(
            "Android no permite abrir una app del teléfono desde el PC. Para enviar algo a Super Galería, elige un archivo con ruta absoluta.".into(),
        );
    }

    let result = mcp::gallery::send(content).await?;
    Ok(format!(
        "Archivo recibido por Super Galería ({} bytes, SHA-256 {}). La apertura remota de la app no es una operación soportada por Android.",
        result["bytes"], result["sha256"]
    ))
}
