//! Carga automática de fotos recientes del teléfono para la sección Imágenes de Inicio.
//! Prioriza Super Galería (si está emparejada y accesible) y usa ADB (USB/Wi-Fi) como respaldo.

use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::Arc;

const THUMB_SIZE: u32 = 280;
const MAX_REMOTE_PREVIEW_BYTES: usize = 16 * 1024 * 1024;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PhonePhotoSource {
    SuperGallery,
    Adb,
}

impl PhonePhotoSource {
    pub fn label(self) -> &'static str {
        match self {
            PhonePhotoSource::SuperGallery => "Super Galería",
            PhonePhotoSource::Adb => "Teléfono · ADB",
        }
    }
}

#[derive(Clone)]
pub struct PhonePhotoItem {
    pub id: String,
    pub name: String,
    pub source: PhonePhotoSource,
    /// ID numérico (Super Galería) o ruta remota en el dispositivo (ADB).
    pub remote_ref: String,
    pub adb_serial: Option<String>,
    pub thumbnail: Arc<gpui_kit::RenderImage>,
}

#[derive(Default)]
pub struct PhonePhotosLoadResult {
    pub source: Option<PhonePhotoSource>,
    pub items: Vec<PhonePhotoItem>,
    pub note: Option<String>,
}

pub fn photos_save_dir() -> PathBuf {
    let home = std::env::var("USERPROFILE")
        .or_else(|_| std::env::var("HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| PathBuf::from("."));
    home.join("Pictures").join("Synapse")
}

fn thumb_cache_dir() -> PathBuf {
    let base = std::env::var("LOCALAPPDATA")
        .or_else(|_| std::env::var("XDG_CACHE_HOME"))
        .map(PathBuf::from)
        .unwrap_or_else(|_| std::env::temp_dir());
    base.join("biglexj").join("synapse").join("photo-cache")
}

fn cache_key(prefix: &str, seed: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(seed.as_bytes());
    let digest = format!("{:x}", hasher.finalize());
    format!("{prefix}_{}.jpg", &digest[..16])
}

pub fn sanitize_photo_filename(raw: &str, fallback_id: &str) -> String {
    let base = raw
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or("")
        .trim();
    let cleaned: String = base
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '_' | ' ') {
                c
            } else {
                '_'
            }
        })
        .collect::<String>()
        .trim_matches(['.', ' '])
        .to_string();
    if cleaned.is_empty() {
        format!("synapse_{fallback_id}.jpg")
    } else if !cleaned.contains('.') {
        format!("{cleaned}.jpg")
    } else {
        cleaned
    }
}

fn rgba_to_render_image(mut rgba: image::RgbaImage) -> Arc<gpui_kit::RenderImage> {
    // GPUI RenderImage espera orden de canales BGRA.
    for px in rgba.pixels_mut() {
        px.0.swap(0, 2);
        px.0[3] = 255;
    }
    Arc::new(gpui_kit::RenderImage::new(vec![image::Frame::new(rgba)]))
}

fn decode_cached_render_image(path: &Path) -> Option<Arc<gpui_kit::RenderImage>> {
    let bytes = std::fs::read(path).ok()?;
    let img = image::load_from_memory(&bytes).ok()?;
    Some(rgba_to_render_image(img.to_rgba8()))
}

fn build_and_cache_thumbnail(
    raw_bytes: &[u8],
    cache_path: &Path,
) -> Option<Arc<gpui_kit::RenderImage>> {
    let decoded = image::load_from_memory(raw_bytes).ok()?;
    let thumb = decoded.resize_to_fill(
        THUMB_SIZE,
        THUMB_SIZE,
        image::imageops::FilterType::Triangle,
    );
    if let Some(parent) = cache_path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let mut jpeg_out = Cursor::new(Vec::new());
    if image::DynamicImage::ImageRgb8(thumb.to_rgb8())
        .write_to(&mut jpeg_out, image::ImageFormat::Jpeg)
        .is_ok()
    {
        let _ = std::fs::write(cache_path, jpeg_out.into_inner());
    }
    Some(rgba_to_render_image(thumb.to_rgba8()))
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct GalleryEntry {
    id: String,
    name: String,
}

fn parse_gallery_entries(body: &Value, limit: usize) -> Vec<GalleryEntry> {
    let list = body["items"]
        .as_array()
        .or_else(|| body["media"].as_array())
        .or_else(|| body["data"].as_array())
        .or_else(|| body.as_array());
    let Some(arr) = list else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for item in arr {
        if out.len() >= limit {
            break;
        }
        let id = item["id"]
            .as_str()
            .map(str::to_string)
            .or_else(|| item["id"].as_u64().map(|v| v.to_string()))
            .or_else(|| item["media_id"].as_str().map(str::to_string))
            .or_else(|| item["media_id"].as_u64().map(|v| v.to_string()));
        let Some(id) = id.filter(|v| !v.is_empty()) else {
            continue;
        };
        let mime = item["mime_type"]
            .as_str()
            .or_else(|| item["mimeType"].as_str())
            .unwrap_or("");
        if !mime.is_empty() && !mime.starts_with("image/") {
            continue;
        }
        let name = item["name"]
            .as_str()
            .or_else(|| item["display_name"].as_str())
            .or_else(|| item["file_name"].as_str())
            .or_else(|| item["filename"].as_str())
            .or_else(|| item["title"].as_str())
            .map(str::to_string)
            .unwrap_or_else(|| format!("imagen_{id}.jpg"));
        out.push(GalleryEntry { id, name });
    }
    out
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct AdbPhotoEntry {
    mtime: u64,
    remote_path: String,
}

fn parse_adb_photo_listing(output: &str, limit: usize) -> Vec<AdbPhotoEntry> {
    let mut entries = Vec::new();
    for line in output.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            continue;
        }
        let Some((ts_str, path_raw)) = trimmed.split_once('|') else {
            continue;
        };
        let path = path_raw.trim();
        if !path.starts_with('/') {
            continue;
        }
        let file_name = path.rsplit('/').next().unwrap_or("");
        if file_name.is_empty() || file_name.starts_with('.') {
            continue;
        }
        let lower = file_name.to_ascii_lowercase();
        if !(lower.ends_with(".jpg")
            || lower.ends_with(".jpeg")
            || lower.ends_with(".png")
            || lower.ends_with(".webp"))
        {
            continue;
        }
        let mtime = ts_str.trim().parse::<u64>().unwrap_or(0);
        if entries.iter().any(|e: &AdbPhotoEntry| e.remote_path == path) {
            continue;
        }
        entries.push(AdbPhotoEntry {
            mtime,
            remote_path: path.to_string(),
        });
    }
    entries.sort_by(|a, b| b.mtime.cmp(&a.mtime));
    entries.truncate(limit);
    entries
}

fn adb_command(adb_path: &Path) -> std::process::Command {
    let mut cmd = std::process::Command::new(adb_path);
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x08000000); // CREATE_NO_WINDOW
    }
    cmd
}

fn load_adb_recent_photos(adb_path: &Path, serial: &str, limit: usize) -> PhonePhotosLoadResult {
    let shell_script = format!(
        "for d in /sdcard/DCIM/Camera /sdcard/Pictures/Screenshots /sdcard/DCIM/Screenshots /sdcard/Pictures /sdcard/Download; do \
         if [ -d \"$d\" ]; then \
           ls -1t \"$d\" 2>/dev/null | grep -v '^\\.' | grep -iE '\\.(jpe?g|png|webp)$' | head -n {limit} | while IFS= read -r f; do \
             stat -c '%Y|%n' \"$d/$f\" 2>/dev/null || echo \"0|$d/$f\"; \
           done; \
         fi; \
         done | sort -rn | head -n {limit}"
    );
    let out = match adb_command(adb_path)
        .args(["-s", serial, "shell", &shell_script])
        .output()
    {
        Ok(o) => o,
        Err(err) => {
            return PhonePhotosLoadResult {
                source: Some(PhonePhotoSource::Adb),
                items: Vec::new(),
                note: Some(format!("No se pudo consultar fotos vía ADB: {err}")),
            };
        }
    };
    if !out.status.success() {
        return PhonePhotosLoadResult {
            source: Some(PhonePhotoSource::Adb),
            items: Vec::new(),
            note: Some("ADB no devolvió el listado de imágenes del teléfono.".into()),
        };
    }

    let stdout = String::from_utf8_lossy(&out.stdout);
    let entries = parse_adb_photo_listing(&stdout, limit);
    if entries.is_empty() {
        return PhonePhotosLoadResult {
            source: Some(PhonePhotoSource::Adb),
            items: Vec::new(),
            note: Some("No se encontraron imágenes recientes en el teléfono.".into()),
        };
    }

    let cache_dir = thumb_cache_dir();
    let _ = std::fs::create_dir_all(&cache_dir);
    let tmp_dir = cache_dir.join("tmp");
    let _ = std::fs::create_dir_all(&tmp_dir);

    let mut items = Vec::new();
    for entry in entries {
        let key_seed = format!("{serial}|{}|{}", entry.remote_path, entry.mtime);
        let cache_file = cache_dir.join(cache_key("adb", &key_seed));
        let thumb = if cache_file.exists() {
            decode_cached_render_image(&cache_file)
        } else {
            let tmp_file = tmp_dir.join(format!(
                "pull_{}",
                cache_key("raw", &key_seed)
            ));
            let pull_ok = adb_command(adb_path)
                .args(["-s", serial, "pull", &entry.remote_path])
                .arg(&tmp_file)
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false);
            let rendered = if pull_ok {
                let bytes = std::fs::read(&tmp_file).ok();
                let _ = std::fs::remove_file(&tmp_file);
                bytes
                    .filter(|b| b.len() <= MAX_REMOTE_PREVIEW_BYTES)
                    .and_then(|b| build_and_cache_thumbnail(&b, &cache_file))
            } else {
                let _ = std::fs::remove_file(&tmp_file);
                None
            };
            rendered
        };

        if let Some(thumbnail) = thumb {
            let name = entry
                .remote_path
                .rsplit('/')
                .next()
                .unwrap_or("imagen.jpg")
                .to_string();
            items.push(PhonePhotoItem {
                id: format!("adb:{}", entry.remote_path),
                name,
                source: PhonePhotoSource::Adb,
                remote_ref: entry.remote_path,
                adb_serial: Some(serial.to_string()),
                thumbnail,
            });
        }
    }

    PhonePhotosLoadResult {
        source: Some(PhonePhotoSource::Adb),
        items,
        note: None,
    }
}

pub async fn load_recent_phone_photos(
    adb_path: Option<PathBuf>,
    adb_serial: Option<String>,
    limit: usize,
) -> PhonePhotosLoadResult {
    // 1. Intentar Super Galería primero si está configurada y responde.
    if crate::features::mcp::gallery::configured_url().is_some() {
        if let Ok(body) =
            crate::features::mcp::gallery::list(&json!({"media_type": "image", "limit": limit}))
                .await
        {
            let entries = parse_gallery_entries(&body, limit);
            if !entries.is_empty() {
                let cache_dir = thumb_cache_dir();
                let _ = std::fs::create_dir_all(&cache_dir);
                let mut items = Vec::new();
                for entry in entries {
                    let cache_file = cache_dir.join(cache_key("sg", &entry.id));
                    let thumb = if cache_file.exists() {
                        decode_cached_render_image(&cache_file)
                    } else if let Ok(bytes) =
                        crate::features::mcp::gallery::fetch_media_bytes(
                            &entry.id,
                            MAX_REMOTE_PREVIEW_BYTES,
                        )
                        .await
                    {
                        build_and_cache_thumbnail(&bytes, &cache_file)
                    } else {
                        None
                    };
                    if let Some(thumbnail) = thumb {
                        items.push(PhonePhotoItem {
                            id: format!("sg:{}", entry.id),
                            name: entry.name,
                            source: PhonePhotoSource::SuperGallery,
                            remote_ref: entry.id,
                            adb_serial: None,
                            thumbnail,
                        });
                    }
                }
                if !items.is_empty() {
                    return PhonePhotosLoadResult {
                        source: Some(PhonePhotoSource::SuperGallery),
                        items,
                        note: None,
                    };
                }
            } else if adb_path.is_none() || adb_serial.is_none() {
                return PhonePhotosLoadResult {
                    source: Some(PhonePhotoSource::SuperGallery),
                    items: Vec::new(),
                    note: Some("Super Galería no devolvió imágenes recientes.".into()),
                };
            }
        }
    }

    // 2. Respaldo automático: fotos recientes del teléfono conectado por ADB (USB/Wi-Fi).
    if let (Some(adb), Some(serial)) = (adb_path, adb_serial) {
        return tokio::task::spawn_blocking(move || load_adb_recent_photos(&adb, &serial, limit))
            .await
            .unwrap_or_default();
    }

    PhonePhotosLoadResult {
        source: None,
        items: Vec::new(),
        note: None,
    }
}

pub async fn materialize_and_open_photo(
    item: PhonePhotoItem,
    adb_path: Option<PathBuf>,
) -> Result<PathBuf, String> {
    let dir = photos_save_dir();
    std::fs::create_dir_all(&dir)
        .map_err(|e| format!("No se pudo crear la carpeta de imágenes: {e}"))?;
    let safe_name = sanitize_photo_filename(&item.name, &item.remote_ref);
    let dest = dir.join(&safe_name);
    let dest_str = dest.to_string_lossy().to_string();

    if !dest.exists() {
        match item.source {
            PhonePhotoSource::SuperGallery => {
                crate::features::mcp::gallery::download(&item.remote_ref, &dest_str).await?;
            }
            PhonePhotoSource::Adb => {
                let adb = adb_path
                    .ok_or_else(|| "ADB no está disponible para descargar la imagen.".to_string())?;
                let serial = item
                    .adb_serial
                    .clone()
                    .ok_or_else(|| "No hay dispositivo ADB asociado a esta imagen.".to_string())?;
                let remote = item.remote_ref.clone();
                let dest_clone = dest.clone();
                let ok = tokio::task::spawn_blocking(move || {
                    adb_command(&adb)
                        .args(["-s", &serial, "pull", &remote])
                        .arg(&dest_clone)
                        .output()
                        .map(|o| o.status.success())
                        .unwrap_or(false)
                })
                .await
                .map_err(|e| format!("Error al descargar imagen por ADB: {e}"))?;
                if !ok || !dest.exists() {
                    return Err("No se pudo copiar la imagen desde el teléfono vía ADB.".into());
                }
            }
        }
    }

    crate::platform::open_url_or_uri(&dest_str)?;
    Ok(dest)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_adb_photo_listing_newest_first_and_skips_hidden() {
        let sample = "\
1700000010|/sdcard/DCIM/Camera/IMG_001.jpg
1700000090|/sdcard/Pictures/Screenshots/Screenshot 2026-12-29.png
1700000100|/sdcard/DCIM/Camera/.trashed-1700-IMG_old.jpg
1700000050|/sdcard/DCIM/Camera/video.mp4
1700000090|/sdcard/Pictures/Screenshots/Screenshot 2026-12-29.png
";
        let list = parse_adb_photo_listing(sample, 12);
        assert_eq!(list.len(), 2);
        assert_eq!(
            list[0].remote_path,
            "/sdcard/Pictures/Screenshots/Screenshot 2026-12-29.png"
        );
        assert_eq!(list[1].remote_path, "/sdcard/DCIM/Camera/IMG_001.jpg");
    }

    #[test]
    fn parses_super_gallery_entries_filtering_images() {
        let payload = json!({
            "success": true,
            "items": [
                {"id": 42, "name": "foto_playa.jpg", "mime_type": "image/jpeg"},
                {"id": 43, "name": "clip.mp4", "mime_type": "video/mp4"},
                {"id": "44", "display_name": "captura.png", "mime_type": "image/png"}
            ]
        });
        let parsed = parse_gallery_entries(&payload, 12);
        assert_eq!(parsed.len(), 2);
        assert_eq!(parsed[0].id, "42");
        assert_eq!(parsed[0].name, "foto_playa.jpg");
        assert_eq!(parsed[1].id, "44");
        assert_eq!(parsed[1].name, "captura.png");
    }

    #[test]
    fn sanitizes_photo_filenames_safely() {
        assert_eq!(
            sanitize_photo_filename("../../etc/passwd.png", "1"),
            "passwd.png"
        );
        assert_eq!(
            sanitize_photo_filename("/sdcard/DCIM/Camera/IMG 2026.jpg", "2"),
            "IMG 2026.jpg"
        );
        assert_eq!(sanitize_photo_filename("...", "99"), "synapse_99.jpg");
    }
}
