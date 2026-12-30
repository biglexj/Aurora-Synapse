---
trigger: always_on
---

# Estructura de Synapse

Este mapa complementa [Base para Aplicaciones de Escritorio Rust + GPUI](../../../Docs/stacks/rust/gpui-desktop-baseline.md) y la [organización de proyectos de Core](../../../Docs/global/architecture/project-structure.md).

| Ruta | Responsabilidad |
| --- | --- |
| `src/main.rs`, `src/lib.rs` | Entrada delgada (`synapse` / `synapse_lib`, binario `synapse.exe`), servidor MCP y arranque GPUI. |
| `src/features/` | Catálogo del ecosistema, emparejamiento peer, dispatch MCP y comprobación de actualizaciones. |
| `src/platform/` | Configuración persistente, instancia única, bandeja del sistema, captura y backdrop modal. |
| `src/ui/` | Estado raíz (`app.rs`), tema Aurora/Clásico (`theme.rs`), iconos (`icons.rs`), tarjetas y modales. |
| `assets/`, `packaging/`, `scripts/`, `docs/`, `process/` | Recursos canónicos, empaquetado Inno Setup, tareas Mise (`dev`, `build`, `check`, `test`, `release`, `publish`) y contratos locales. |
