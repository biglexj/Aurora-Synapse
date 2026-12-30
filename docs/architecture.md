# Arquitectura local de Synapse

Alcance: describe **la implementación de este repositorio en la rama `main` (Rust + GPUI)**. La versión anterior basada en Tauri v2 + React + Android se conserva congelada en la rama `v-tauri`. El diseño del protocolo, los contratos de payload, el registro de puertos y las reglas de versión viven en Core y se enlazan desde aquí; no se replican.

- Protocolo y arquitectura canónicas: [Aurora Synapse en Core](../../Docs/features/aurora-synapse/README.md).
- Puerto y red canónicos: [registro de puertos y red](../../Docs/features/aurora-synapse/port-and-network-registry.md).
- Comandos: [estándar Mise](../../Docs/global/architecture/mise-command-standard.md) · [scripts y alias](../../Docs/global/architecture/command-scripts-standard.md).

## Identidad

**Synapse** (antes *Aurora Synapse*) es el orquestador global y el puente universal multiplataforma del ecosistema **biglexj**. Recibe contenido desde dispositivos móviles emparejados, la barra de despacho de escritorio, enlaces y archivos, y lo enruta de forma determinista hacia las aplicaciones satélite (Gallery-DL GUI, Luna Fetch, Prisma, Prisma Upscaler, Ely-Tesia, WinTTS, LyraFlow, DaVinci Flow, DaVinci Exportador, MouziFlow, Super Galería).

## Stack

| Capa | Tecnología |
|---|---|
| Aplicación e interfaz | Rust + GPUI (`gpui-kit`) |
| Temas y tokens | Adaptador nativo (`src/ui/theme.rs`, `src/platform/config.rs`) con los temas **Aurora** (predeterminado, paleta `biglex-app-base.json` `1.0.0`) y **Clásico** (paleta azul previa), dentro del [sistema de diseño de Core](../../Docs/global/design/design_system.md) |
| Integración de escritorio | Bandeja del sistema (`tray-icon`), bloqueo de instancia única, inicio automático en Windows y persistencia de ventana (`src/platform/platform.rs`) |
| Puente MCP | Módulo Rust propio (`src/features/mcp/`) con transporte HTTP loopback y stdio |
| Pares LAN y QR | Módulo Rust propio (`src/features/peer/`) sobre puerto `49295` |

## Mapa del repositorio

| Ruta | Contenido |
|---|---|
| `src/main.rs`, `src/lib.rs` | Entrada nativa GPUI, modos CLI (`--mcp-stdio`, `--mcp-http`, `--gallery-pair`), activos incrustados, servicios en segundo plano y árbol en 3 capas (`features/`, `platform/`, `ui/`). |
| `src/features/` | Dominios de negocio: `catalog/` (catálogo, clasificador e intención), `mcp/` (servidor, catálogo/handlers de herramientas, despacho, validación, estado, beacon UDP `49289` y credenciales de galería), `peer/` (emparejamiento QR y receptor LAN), `screen/` (reflejo `scrcpy` + ADB USB/Wi-Fi y servidor PC → Teléfono DXGI/H.264 `49297`) y `updates/` (comprobador SemVer en GitHub). |
| `src/platform/` | Configuración local (`config.rs`), adaptadores de sistema/bandeja/instancia única (`platform.rs`) y captura desenfocada para modales (`modal_backdrop.rs`). |
| `src/ui/` | Interfaz GPUI modular: `app.rs`, `actions.rs`, `screen_actions.rs`, `theme.rs`, `components/` (`header_dispatch.rs`, `catalog_view.rs`, `widgets.rs`) y `modals/` (`about_modal.rs`, `mcp_modal.rs`, `screen_modal.rs`, `update_modal.rs` y `settings/` con pestañas Conexiones, Apariencia y General). |
| `android/` | Aplicación móvil nativa Kotlin + Jetpack Compose (`com.biglexj.synapse`): `Share Sheet`, descubrimiento UDP `49289`, vinculación QR/LAN con `AndroidKeyStore`, temas Aurora/Clásico y receptor H.264 `MediaCodec` sobre TCP `49297` (`SYN-200`). |
| `assets/` | Iconos de aplicaciones del ecosistema y recursos de marca (`icon.ico`, `icon.webp`, `tray-icon.png`). |
| `packaging/windows/` | Instalador Inno Setup y su migración. |
| `scripts/` | Implementación de comandos: `mise-task.ts`, `build/`, `packaging/`, `mcp/`, `sync-icons.ps1`. |
| `docs/mcp/` | Documentación funcional del puente: base, plan, sesiones, contrato de interfaz y verificación. |
| `process/` | Procesos del proyecto (`SYN-110*`). |

## Puertos y servicios de esta implementación

| Puerto | Uso | Nota |
|---|---|---|
| `49295` | Servidor HTTP LAN de Synapse (`POST /paired/dispatch`, `GET /status`) | Escucha en `0.0.0.0`. Las rutas heredadas `/synapse` y `/dispatch` siguen funcionando con credencial, pero responden con el aviso de obsolescencia. |
| `49289` | Beacon UDP de descubrimiento Zero-Config | Difusión compartida por diseño; el beacon anuncia el puerto HTTP del emisor. |
| `49296` | Puente MCP | Solo loopback (`127.0.0.1:49296`); configurable con `SYNAPSE_MCP_ADDR` (o `AURORA_SYNAPSE_MCP_ADDR`). |
| `49286` | Canal IPC propio | **Reservado y no implementado** en este repositorio: no hay named pipe propia. |

Otros puertos (`49288` Luna Fetch, `49290` Prisma, `49291` Ely-Tesia, `49292` LyraFlow, `49285` WinTTS) son de otras aplicaciones del ecosistema y se consultan, no se sirven aquí.

## Puente MCP

- Transporte HTTP: `http://127.0.0.1:49296/mcp`, o por línea de comandos con `synapse.exe --mcp-http`.
- Transporte stdio: `synapse.exe --mcp-stdio`.
- Recurso de capacidades: `aurora-synapse://capabilities`, derivado del registro ejecutable de herramientas.
- Variable de entorno del consumidor: `AURORA_SYNAPSE_MCP_URL`; para escalado con GPU, `AURORA_SYNAPSE_TIMEOUT_MS=150000`.
- Detalle completo del contrato: [docs/mcp/FOUNDATION.md](mcp/FOUNDATION.md) · [docs/mcp/SESIONES.md](mcp/SESIONES.md) · [docs/mcp/UI_CONTRACT.md](mcp/UI_CONTRACT.md).

## Decisiones de producto locales

- **Rejilla de aplicaciones**: 2 columnas por defecto; 3 desde 680 px, 4 desde 960 px, 5 desde 1280 px y 6 desde 1560 px.
- **Residencia en segundo plano**: cerrar la ventana minimiza a la bandeja del sistema para mantener la escucha reactiva.
- **Persistencia de ventana**: tamaño y posición guardados en `%LOCALAPPDATA%\Synapse\preferences.json`.
- **Instancia única**: bloqueo de instancia única en Windows (`acquire_single_instance`), enfocando la ventana existente al relanzar.
- **Actualizaciones**: consulta de lanzamientos en GitHub (`src/features/updates/mod.rs`) y diálogo nativo en `src/ui/modals/update_modal.rs`.

## Operación

Los comandos de uso son los de Mise; el detalle está en el [README](../README.md).

| Tarea | Efecto |
|---|---|
| `mise dev` | Ejecuta la aplicación en desarrollo (`cargo run`). |
| `mise build` | Compila el binario nativo de escritorio en modo release (`cargo build --release`). |
| `mise check` | Verificación estática del código Rust (`cargo check --all-targets`). |
| `mise test` | Pruebas unitarias de Rust (`cargo test --lib`). |
| `mise release` | Prepara el instalador Inno Setup y `SHA256SUMS.txt` en `release/`; no publica. |
| `mise publish` | Publicación explícita: requiere autorización. `--plan` y `--check` son de solo lectura. |

`release` y `publish` nunca se encadenan: `release` no modifica el remoto, y `publish` no se ejecuta como efecto secundario de `build` ni de `release`.
