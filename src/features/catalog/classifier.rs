//! Clasificador determinista de intenciones por dominio y tipo de archivo.

use super::ClassificationResult;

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
