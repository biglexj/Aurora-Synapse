# SYN-200 — Tareas técnicas

## Fase 1 — Teléfono → PC (`scrcpy` + ADB USB/Wi-Fi en escritorio)

- [x] Registrar proceso `SYN-200`, actualizar `process/README.md` y `ROADMAP.md`.
- [x] Crear `src/features/screen/` (`mod.rs`, `adb.rs`, `scrcpy.rs`, `tests.rs`) y declararlo en `src/features/mod.rs`.
- [x] Añadir `mirror: MirrorOptions` y `last_adb_wifi_addr: String` a `Preferences` en `src/platform/config.rs`.
- [x] Crear `src/ui/modals/screen_modal.rs` y `src/ui/screen_actions.rs`, registrarlos en `src/ui/modals/mod.rs` y `src/ui/mod.rs`.
- [x] Integrar botón **Pantalla**, ciclo de vida de sesiones, cierre limpio en `Quit` y manejo de `Escape` en `src/ui/app.rs` y `src/ui/components/header_dispatch.rs`.
- [x] Actualizar mapa local en `docs/architecture.md`.
- [x] Verificar con `mise check` (`0 warnings`) y `mise test` (`76 passed; 0 failed`).
- [ ] Validar manualmente con teléfono Android físico conectado por USB y Wi-Fi.

## Fase 2 — Migración de Synapse móvil a Kotlin + Jetpack Compose

- [x] Inicializar proyecto Android Kotlin + Jetpack Compose (`android/`, Gradle wrapper 8.13, temas Aurora y Clásico).
- [x] Migrar emparejamiento QR/LAN (`POST /pair/claim`, `GET /paired/status`, `POST /paired/dispatch`), almacenamiento seguro en `AndroidKeyStore` y `Share Sheet` (`ACTION_SEND`).
- [x] Añadir descubrimiento UDP `49289` en Android (`UdpBeaconListener.kt` con `MulticastLock`) y emisor UDP `49289` en Synapse escritorio (`start_broadcaster()`).
- [x] Implementar decodificador H.264 de baja latencia (`H264SurfaceDecoder.kt`) y receptor TCP/Annex-B (`MonitorStreamClient.kt`) en Android (USB `adb reverse` / Wi-Fi).
- [x] Compilar APK debug (`android/app/build/outputs/apk/debug/app-debug.apk`).
- [ ] Validar APK e interacción real en dispositivo físico.

## Fase 3 — PC → Teléfono (Espejo DXGI + Monitor extendido IDD)

- [x] Registrar puerto TCP `49297` (`Synapse Screen Stream`) en `Docs/features/aurora-synapse/port-and-network-registry.md`.
- [x] Implementar captura DXGI Desktop Duplication + codificación H.264 (`h264_mf` con fallback `libopenh264`) en `src/features/screen/host.rs`.
- [x] Implementar transporte por USB (`adb reverse`) y Wi-Fi LAN hacia la app Android Compose.
- [x] Detectar monitores reales y drivers virtuales IDD opcionales en Windows (`enumerate_displays()`).
- [x] Conectar controles reales en la pestaña **PC → Teléfono (Monitor)** de `screen_modal.rs`.
- [ ] Validar stream real DXGI/IDD en dispositivo físico.
