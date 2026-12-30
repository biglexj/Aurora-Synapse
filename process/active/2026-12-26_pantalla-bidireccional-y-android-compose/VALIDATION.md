# SYN-200 — Validación (Fase 1)

## Comprobaciones automatizadas

- [x] `mise check` (`cargo check --all-targets`) finalizó con código `0` y `0 warnings` (2026-12-27).
- [x] `mise test` (`cargo test --lib`) superó las `77` pruebas unitarias (`77 passed; 0 failed`, incluyendo las `5` pruebas de `features::screen::tests`, 2026-12-27).
- [x] `android/`: `.\gradlew.bat :app:compileDebugKotlin :app:testDebugUnitTest :app:assembleDebug --no-daemon` finalizó con `BUILD SUCCESSFUL`, `0 warnings`, `7` pruebas JVM (`SynapseCoreTest`) y APK debug generado en `android/app/build/outputs/apk/debug/app-debug.apk` (2026-12-27).
- [x] Instalación por ADB inalámbrico (`adb-ZY22MNRV4G-nV7DK3._adb-tls-connect._tcp`, `motorola_edge_60_fusion`) de `app-debug.apk` (`Success`) y arranque de `com.biglexj.synapse/.MainActivity` (2026-12-27).

## Comprobaciones funcionales pendientes en dispositivo físico

- [ ] Detección de dispositivo Android conectado por USB (`adb devices -l`).
- [ ] Inicio y detención de reflejo `scrcpy` por USB con opciones configuradas (resolución, FPS, bitrate, audio, pantalla apagada, siempre encima, solo lectura).
- [ ] Paso USB → Wi-Fi (`adb tcpip` + `adb connect`) y reflejo por Wi-Fi sin cable.
- [ ] Emparejamiento inalámbrico Android 11+ (`adb pair`) y conexión `IP:puerto`.
- [ ] Limpieza de sesiones `scrcpy` al salir de Synapse desde la bandeja del sistema.
