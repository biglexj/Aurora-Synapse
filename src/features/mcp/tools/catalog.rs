use super::ToolSpec;
use crate::features::mcp::routes;
use serde_json::{Value, json};

/// Construye el catálogo completo de herramientas.
pub(super) fn build_catalog() -> Vec<ToolSpec> {
    let object = |properties: Value, required: Vec<&str>| -> Value {
        json!({
            "type": "object",
            "properties": properties,
            "required": required,
            "additionalProperties": false,
        })
    };

    vec![
        ToolSpec {
            name: "gallery_devices", description: "Teléfonos con Super Galería anunciados por los mismos beacons LAN que usa Prisma. Descubrimiento no implica autorización.",
            read_only: true, destructive: false, schema: object(json!({}), vec![]),
        },
        ToolSpec {
            name: "gallery_status", description: "Estado real de Super Galería: conexión, respuesta del teléfono y autorización del catálogo. No revela credenciales.",
            read_only: true, destructive: false, schema: object(json!({}), vec![]),
        },
        ToolSpec {
            name: "gallery_list", description: "Consulta fotos, vídeos y música del teléfono autorizado. Catálogo paginado; excluye bóveda, ocultos, papelera y carpetas excluidas. Usa los IDs devueltos para descargar.",
            read_only: true, destructive: false,
            schema: object(json!({
                "query": {"type": "string"}, "media_type": {"type": "string", "enum": ["all", "image", "video", "audio"]},
                "offset": {"type": "integer", "minimum": 0, "maximum": 10000}, "limit": {"type": "integer", "minimum": 1, "maximum": 100}
            }), vec![]),
        },
        ToolSpec {
            name: "gallery_download", description: "Descarga por ID del catálogo del teléfono a una ruta absoluta nueva en este equipo. Comprueba tamaño y SHA-256; nunca sobrescribe.",
            read_only: false, destructive: false,
            schema: object(json!({"media_id": {"type": "string"}, "output_path": {"type": "string"}}), vec!["media_id", "output_path"]),
        },
        ToolSpec {
            name: "gallery_send", description: "Envía un archivo local a Super Galería mediante su receptor existente, con autorización de agentes. Solo confirma completed cuando el teléfono devuelve tamaño y SHA-256 coincidentes.",
            read_only: false, destructive: false,
            schema: object(json!({"file_path": {"type": "string"}}), vec!["file_path"]),
        },
        ToolSpec {
            name: "apps_list",
            description: "Lista las aplicaciones, sus herramientas soportadas y su disponibilidad \
                          comprobada ahora. cli_available solo indica que la CLI está instalada; \
                          no garantiza que el motor o la GPU estén disponibles.",
            read_only: true,
            destructive: false,
            schema: object(json!({}), vec![]),
        },
        ToolSpec {
            name: "classify_intent",
            description: "Clasifica un texto o enlace (dominio, tipo MIME) y devuelve la app del \
                          ecosistema que mejor encaja, con el motivo de la decisión.",
            read_only: true,
            destructive: false,
            schema: object(
                json!({
                    "input": {
                        "type": "string",
                        "description": "URL, nombre de archivo o texto libre a clasificar."
                    }
                }),
                vec!["input"],
            ),
        },
        ToolSpec {
            name: "luna_status",
            description: "Comprueba si Luna Fetch está vivo y responde en su servidor Synapse \
                          local (ping y estado del nodo).",
            read_only: true,
            destructive: false,
            schema: object(json!({}), vec![]),
        },
        ToolSpec {
            name: "luna_download",
            description: "Pide a Luna Fetch encolar una descarga desde una URL. \
                          Luna confirma la recepción con HTTP 200.",
            read_only: false,
            destructive: false,
            schema: object(
                json!({
                    "url": { "type": "string", "description": "URL a descargar." },
                    "media_type": {
                        "type": "string",
                        "enum": ["audio", "video"],
                        "description": "Tipo de medio; audio para música."
                    },
                    "quality": { "type": "string", "description": "Perfil de calidad opcional." },
                    "auto_play": {
                        "type": "boolean",
                        "description": "Reproducir en Prisma al terminar."
                    }
                }),
                vec!["url"],
            ),
        },
        ToolSpec {
            name: "luna_analyze",
            description: "Pide a Luna Fetch analizar una URL (metadatos, disponibilidad) sin \
                          descargar nada ni abrir la interfaz. Solo consulta: no modifica \
                          archivos ni la cola de descargas. El despachador de Luna no devuelve \
                          acuse de recibo.",
            read_only: true,
            destructive: false,
            schema: object(
                json!({
                    "url": { "type": "string", "description": "URL a analizar." }
                }),
                vec!["url"],
            ),
        },
        ToolSpec {
            name: "luna_open_folder",
            description: "Pide a Luna Fetch abrir una carpeta en su explorador.",
            read_only: false,
            destructive: false,
            schema: object(
                json!({
                    "path": { "type": "string", "description": "Ruta de la carpeta." }
                }),
                vec!["path"],
            ),
        },
        ToolSpec {
            name: "luna_focus",
            description: "Trae la ventana de Luna Fetch al frente, sin cambiar de pestaña.",
            read_only: false,
            destructive: false,
            schema: object(json!({}), vec![]),
        },
        ToolSpec {
            name: "prisma_status",
            description: "Consulta el estado del servidor Synapse de Prisma.",
            read_only: true,
            destructive: false,
            schema: object(json!({}), vec![]),
        },
        ToolSpec {
            name: "prisma_playback",
            description: "Devuelve qué se está reproduciendo en Prisma: título, artista, álbum, \
                          posición, duración y si es vídeo.",
            read_only: true,
            destructive: false,
            schema: object(json!({}), vec![]),
        },
        ToolSpec {
            name: "prisma_play",
            description:
                "Reproduce un archivo (audio, vídeo, imagen) en Prisma mediante su esquema \
                          prisma:// y, si hace falta, entrega el handoff por HTTP.",
            read_only: false,
            destructive: false,
            schema: object(
                json!({
                    "file_path": { "type": "string", "description": "Ruta del archivo a abrir." },
                    "autoplay": {
                        "type": "boolean",
                        "description": "Reproducir de inmediato (por defecto true)."
                    }
                }),
                vec!["file_path"],
            ),
        },
        ToolSpec {
            name: "prisma_control",
            description: "Controla la reproducción de Prisma: play_pause, next, previous, \
                          seek_forward, seek_backward, volume_up, volume_down, toggle_mute, \
                          shuffle, lyrics, queue, search y otros verbos aceptados por Prisma.",
            read_only: false,
            destructive: false,
            schema: object(
                json!({
                    "command": {
                        "type": "string",
                        "enum": routes::PRISMA_COMMANDS,
                        "description": "Verbo de control aceptado por Prisma."
                    },
                    "value": { "type": "number", "description": "Valor opcional del comando." },
                    "text": { "type": "string", "description": "Texto para el comando search." }
                }),
                vec!["command"],
            ),
        },
        ToolSpec {
            name: "upscaler_status",
            description: "Estado del upscaler: microservicio en 127.0.0.1:8085, GPU, motores \
                          disponibles y si el ejecutable de escritorio con motor embebido está \
                          instalado.",
            read_only: true,
            destructive: false,
            schema: object(json!({}), vec![]),
        },
        ToolSpec {
            name: "upscaler_models",
            description: "Lista los modelos de super-resolución disponibles en el microservicio \
                          del upscaler.",
            read_only: true,
            destructive: false,
            schema: object(json!({}), vec![]),
        },
        ToolSpec {
            name: "upscaler_scale",
            description: "Escala una imagen. Usa el microservicio HTTP si está activo; si no, \
                          ejecuta la CLI local y guarda un PNG nuevo sin sobrescribir.",
            read_only: false,
            destructive: false,
            schema: object(
                json!({
                    "input_path": { "type": "string", "description": "Ruta de la imagen de entrada." },
                    "output_path": { "type": "string", "description": "Ruta absoluta de un PNG nuevo. Si se omite se genera un nombre único junto a la entrada. Nunca sobrescribe." },
                    "scale": { "type": "integer", "minimum": 1, "maximum": 4, "description": "Factor de escala." },
                    "engine": { "type": "string", "enum": ["ncnn", "nis", "fsr1", "dlss-nr", "rtx-video"], "description": "Motor de escalado." },
                    "model": { "type": "string", "description": "Modelo de super-resolución." },
                    "sharpness": { "type": "number", "minimum": 0, "maximum": 1, "description": "Nitidez (0..1)." }
                }),
                vec!["input_path"],
            ),
        },
        ToolSpec {
            name: "dispatch",
            description: "Despacho genérico acotado a las combinaciones que el puente ya \
                          traduce: luna/<acción> y prisma/remote. No permite ejecutar comandos \
                          del sistema ni acciones arbitrarias.",
            read_only: false,
            destructive: false,
            schema: object(
                json!({
                    "target_app": {
                        "type": "string",
                        "enum": ["luna", "prisma"],
                        "description": "App destino."
                    },
                    "action": {
                        "type": "string",
                        "description": "Acción admitida por la app destino."
                    },
                    "payload": { "type": "object", "description": "Parámetros de la acción." }
                }),
                vec!["target_app", "action"],
            ),
        },
        ToolSpec {
            name: "davinciflow_status",
            description: "Estado de DaVinci Flow: transporte de Resolve, proveedor de IA activo, \
                          modelo y credenciales disponibles.",
            read_only: true,
            destructive: false,
            schema: object(json!({}), vec![]),
        },
        ToolSpec {
            name: "davinciflow_templates",
            description: "Catálogo de plantillas de títulos y efectos disponible en el Media Pool \
                          de Resolve.",
            read_only: true,
            destructive: false,
            schema: object(json!({}), vec![]),
        },
        ToolSpec {
            name: "davinciflow_capture",
            description: "Captura los subtítulos de la línea de tiempo activa de Resolve con sus \
                          fotogramas.",
            read_only: true,
            destructive: false,
            schema: object(
                json!({
                    "track": { "type": "integer", "description": "Pista de subtítulos a leer." },
                    "first": { "type": "integer", "description": "Primer subtítulo a leer." },
                    "last": { "type": "integer", "description": "Último subtítulo a leer." }
                }),
                vec![],
            ),
        },
        ToolSpec {
            name: "davinciflow_fetch_media",
            description: "Descarga un video o pista de música de una URL (YouTube, Suno, TikTok, \
                          SoundCloud...) y lo importa en el Media Pool de Resolve bajo la carpeta \
                          organizada (Videos o Música).",
            read_only: false,
            destructive: false,
            schema: object(
                json!({
                    "url": { "type": "string", "description": "URL del video o canción a descargar." },
                    "kind": { "type": "string", "enum": ["video", "audio"], "description": "Tipo de medio: video (MP4) o audio (MP3/Música)." },
                    "import_to_resolve": { "type": "boolean", "description": "Si es true, se importa directamente al Media Pool de Resolve en su carpeta correspondiente." },
                    "custom_bin_name": { "type": "string", "description": "Nombre de carpeta opcional en el Media Pool." }
                }),
                vec!["url"],
            ),
        },
        ToolSpec {
            name: "davinciflow_create_fusion_effect",
            description: "Genera un efecto Fusion (Text+ con animación y brillo opcional) y lo \
                          inserta como composición editable.",
            read_only: false,
            destructive: false,
            schema: object(
                json!({
                    "text": { "type": "string", "description": "Texto del efecto." },
                    "role": { "type": "string", "description": "Rol tipográfico: main, context o accent." },
                    "animation_preset": { "type": "string", "description": "Animación: none, pop_bounce, slide_up, fade_smooth, kinetic_pulse o typewriter." },
                    "position_x": { "type": "number", "minimum": 0.0, "maximum": 1.0, "description": "Posición horizontal (0 a 1)." },
                    "position_y": { "type": "number", "minimum": 0.0, "maximum": 1.0, "description": "Posición vertical (0 a 1)." },
                    "glow": { "type": "number", "minimum": 0.0, "maximum": 1.0, "description": "Intensidad del brillo (0 a 1)." },
                    "theme": { "type": "string", "description": "Tema de marca: ely o aurora." },
                    "start_frame": { "type": "number", "description": "Fotograma de inicio." },
                    "duration_frames": { "type": "number", "description": "Duración en fotogramas." },
                    "track_index": { "type": "integer", "description": "Pista de vídeo de destino." }
                }),
                vec!["text"],
            ),
        },
        ToolSpec {
            name: "davinciflow_insert_native_title",
            description: "Inserta un título nativo de Resolve (Text+, Fade On, Headline…) en la \
                          línea de tiempo, editable en el Inspector.",
            read_only: false,
            destructive: false,
            schema: object(
                json!({
                    "template_name": { "type": "string", "description": "Nombre del título nativo, por ejemplo Text+ o Fade On." },
                    "start_frame": { "type": "number", "description": "Fotograma de inicio." },
                    "duration_frames": { "type": "number", "description": "Duración en fotogramas." },
                    "track_index": { "type": "integer", "description": "Pista de vídeo de destino." }
                }),
                vec!["template_name"],
            ),
        },
        ToolSpec {
            name: "davinciflow_write_subtitles",
            description: "Escribe subtítulos en la pista nativa de subtítulos de Resolve y \
                          devuelve el archivo SRT generado.",
            read_only: false,
            destructive: true,
            schema: object(
                json!({
                    "cues": {
                        "type": "array",
                        "description": "Subtítulos a escribir, con texto, start_frame, end_frame y track_index."
                    },
                    "track_index": { "type": "integer", "description": "Pista de subtítulos de destino." },
                    "file_name": { "type": "string", "description": "Nombre base del archivo SRT." }
                }),
                vec!["cues"],
            ),
        },
    ]
}
