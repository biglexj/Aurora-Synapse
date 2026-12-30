# SYN-200 — Migración Android a Kotlin + Jetpack Compose y Pantalla Bidireccional (USB y Wi-Fi)

- **Identificador:** `SYN-200`
- **Estado:** Activo — Fase 1 en implementación
- **Fecha:** 2026-12-26
- **Alcance:** Synapse escritorio (Rust + GPUI) y hoja de ruta de Synapse móvil (Kotlin + Jetpack Compose)

## Objetivo

1. Definir la migración oficial de la aplicación móvil de Synapse (congelada en la rama `v-tauri`) hacia **Kotlin + Jetpack Compose nativo**, dado que `gpui-kit` `0.9.1` (`gpui-pre-platform` `0.3.12`) no dispone de backend para Android.
2. Incorporar la nueva función de **pantalla bidireccional por USB y Wi-Fi**:
   - **Teléfono → PC:** reflejo y control nativo desde Synapse escritorio mediante `scrcpy` + `adb`.
   - **PC → Teléfono:** uso del teléfono como **espejo inmediato** (captura DXGI sin driver) y como **monitor secundario extendido real** (driver virtual IDD opcional en Windows).

## Decisión arquitectónica

| Capa / Plataforma | Tecnología decidida | Motivo |
| --- | --- | --- |
| Escritorio (Windows) | Rust + GPUI (`gpui-kit`) | Stack vigente en `main`. |
| Móvil (Android) | Kotlin + Jetpack Compose nativo | Estándar Android del ecosistema ([base Android](../../../../Docs/platforms/android/android-baseline.md)); acceso directo a `MediaCodec`, `SurfaceView`, `Share Sheet` y `AndroidKeyStore`. GPUI excluye `target_os = "android"`. |
| Reflejo Teléfono → PC (Fase 1) | `scrcpy` + `adb` (USB y Wi-Fi) | Ya instalados localmente (`scrcpy 3.1`, `adb`), baja latencia, control de teclado/ratón, audio y paso USB → Wi-Fi. |
| Espejo / Monitor PC → Teléfono (Fase 3) | DXGI Desktop Duplication + H.264/WebRTC + IDD opcional | Espejo inmediato sin instalar drivers; monitor extendido real mediante driver virtual IDD opcional en Windows. |
| Transporte | **USB** (`adb` / `adb reverse`) y **Wi-Fi** (LAN) | Ambos transportes soportados en todas las fases. |

## Fases

### Fase 1 — Pantalla Teléfono → PC en Synapse escritorio (`scrcpy` + ADB USB/Wi-Fi) *(en curso)*
- Dominio `src/features/screen/` (`adb.rs`, `scrcpy.rs`, `tests.rs`): detección de herramientas (`PATH`, variables `SYNAPSE_ADB_PATH` / `SYNAPSE_SCRCPY_PATH` y rutas comunes), parseo de `adb devices -l`, detección de IP Wi-Fi del dispositivo, paso USB → Wi-Fi (`adb tcpip` + `adb connect`), emparejamiento inalámbrico Android 11+ (`adb pair`), construcción de argumentos y ciclo de vida de sesiones `scrcpy` sin ventanas de consola.
- Persistencia de preferencias (`mirror`, `last_adb_wifi_addr`) en `%LOCALAPPDATA%\Synapse\preferences.json`.
- Modal nativo `src/ui/modals/screen_modal.rs` y acciones `src/ui/screen_actions.rs`, accesible desde el botón **Pantalla** en la cabecera.
- Pestaña **PC → Teléfono (Monitor)** informativa y honesta sobre el estado de Fases 2 y 3, sin controles simulados.

### Fase 2 — Migración de Synapse móvil a Kotlin + Jetpack Compose *(pendiente)*
- Nuevo proyecto Android en Gradle con Compose Material 3 Expressive, temas **Aurora** y **Clásico**.
- `Share Sheet` nativo, descubrimiento UDP `49289`, emparejamiento QR/LAN con `AndroidKeyStore`.
- Receptor de video de baja latencia (`MediaCodec` + `SurfaceView`) preparado para Fase 3 por USB (`adb reverse`) y Wi-Fi LAN.

### Fase 3 — PC → Teléfono: espejo inmediato y monitor extendido IDD *(pendiente)*
- Servidor de captura DXGI Desktop Duplication + codificación H.264 en Synapse escritorio.
- Soporte dual: espejo de monitor/ventana existente (sin driver) y creación/gestión opcional de pantalla virtual mediante driver IDD en Windows.
- Retorno táctil opcional desde el teléfono hacia Windows y transmisión por USB (`adb reverse`) y Wi-Fi LAN.

## Criterios de finalización (Fase 1)

- `mise check` finaliza con código `0` y `0 warnings`.
- `mise test` supera todas las pruebas unitarias, incluidas las de `features::screen::tests`.
- Prueba manual en dispositivo Android físico por USB y Wi-Fi registrada aparte en `VALIDATION.md`.
