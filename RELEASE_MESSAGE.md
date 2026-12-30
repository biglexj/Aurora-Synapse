# ⚡ Synapse v2.0.0 — Edición nativa en Rust + GPUI y Android Compose

**Synapse 2.0.0** consolida el salto a una arquitectura 100 % nativa en **Rust + GPUI** para Windows y **Kotlin + Jetpack Compose** para Android, incorporando monitor y audio bidireccional de ultra baja latencia, monitor virtual offline, cámara web remota, portapapeles universal y puente **MCP / LAN**.

---

### Capturas de pantalla (PC v2.0.0)

| Apps y Sinergias | Ajustes · Pantalla y Audio |
| :---: | :---: |
| ![Apps y Sinergias](https://raw.githubusercontent.com/biglexj/Aurora-Synapse/v2.0.0/docs/screenshots/apps_light.png) | ![Ajustes Pantalla y Audio](https://raw.githubusercontent.com/biglexj/Aurora-Synapse/v2.0.0/docs/screenshots/settings_screen_audio.png) |

| Ajustes · Conexiones | Ajustes · Puente MCP |
| :---: | :---: |
| ![Ajustes Conexiones](https://raw.githubusercontent.com/biglexj/Aurora-Synapse/v2.0.0/docs/screenshots/settings_connections.png) | ![Ajustes MCP](https://raw.githubusercontent.com/biglexj/Aurora-Synapse/v2.0.0/docs/screenshots/settings_mcp.png) |

---

### Novedades destacadas

- **Rediseño integral en PC y Android:**
  - **PC (`Rust + GPUI`):** **Inicio** con galería **Imágenes** del teléfono a la izquierda (Super Galería o ADB), **Portapapeles universal** (30 %) y **Cámara web** (70 %) a la derecha; **Ajustes** a ancho completo con cabecera fija y distribución en 2 columnas (`General`, `Conexiones`, `Pantalla y Audio`, `MCP`), alturas uniformes de botones y etiquetas, y copia rápida del código de vinculación en un clic.
  - **Android (`Kotlin + Jetpack Compose`):** barra flotante simple en **Apps** para pegar enlaces o buscar mientras las tarjetas se deslizan por debajo, giro automático a horizontal al expandir el monitor, y temas **Aurora**, **Clásico** y **Dinámico** (Material You).
- **Monitor PC → Teléfono por hardware (USB y Wi-Fi):** H.264 nativo (`h264_amf`, `h264_nvenc`, `h264_mf` sin parpadeo por filler `NAL 12`), túnel USB `adb reverse` automático, prevención de suspensión durante la sesión, multitouch, teclado remoto automático, PiP y barra flotante minimizable al borde.
- **Monitor virtual 100 % offline y pre-inicio de sesión:** Driver IddCx firmado (`MttVDD`) que adapta la pantalla virtual a la resolución nativa del teléfono y servicio opcional `SynapsePreLogin` para ver y desbloquear Windows antes de iniciar sesión.
- **Cámara del teléfono como webcam del PC:** Video en vivo 720p/1080p a 30 fps sobre `SYNV`, cambio remoto directo entre cámara **Trasera** y **Frontal** desde el PC, vista previa optimizada (caché de sonda DirectShow, refresco de 33 ms y buffers YUV reutilizados) y soporte de cámara virtual en Windows (`UnityCapture`).
- **Portapapeles universal bidireccional (texto e imágenes):** Sincronización automática PC ↔ teléfono sobre `SYNC` (Wi-Fi y USB) para texto e imágenes/capturas hasta 8 MiB, detección mejorada de capturas en Android 14+ (`ScreenCaptureCallback`), reintentos escalonados, prevención de eco y soporte para compartir imágenes directamente al portapapeles del PC.
- **Audio bidireccional y micrófono automático:** Escucha el PC en el móvil (WASAPI Loopback 48 kHz) y usa el teléfono como micrófono de Windows con cambio y restauración automática del dispositivo predeterminado (`IPolicyConfig`).
- **Inicio silencioso y puente MCP / LAN:** Arranque automático en segundo plano (`--autostart`) sin abrir ventana, escuchando en `49295` (LAN), `49296` (MCP con 27 herramientas) y `49297` (monitor/stream/cámara/portapapeles).

---

### Descarga e integridad

- **Windows x64:** `Synapse-Setup-2.0.0.exe` (instalador Inno Setup por usuario, sin elevación).
- **Android (ARM64):** `Synapse-2.0.0.apk`.
- **Integridad:** `SHA256SUMS.txt` con las sumas SHA-256 oficiales (`sha256sum -c SHA256SUMS.txt`).

> La edición heredada (Tauri v2 + React) permanece congelada en la rama `v-tauri`.
