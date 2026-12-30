//! Panel modal de estado del puente MCP (Servidor, Aplicaciones/Herramientas, Agentes).

use crate::features::mcp::status::McpServerStatus;
use crate::ui::theme::{self, Palette};
use crate::ui::{self, app::SynapseApp};
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, scroll::ScrollableElement};
use gpui_kit::{
    Context, FontWeight, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window,
    div, px,
};
use std::collections::BTreeMap;

#[derive(Default)]
pub struct McpModalState {
    pub open: bool,
    pub refreshing: bool,
    pub status: Option<McpServerStatus>,
    pub error: Option<String>,
}

struct ToolGroup {
    name: String,
    availability: String,
    detail: Option<String>,
    tools: Vec<(String, Option<String>, bool, bool)>,
}

fn app_label(id: &str) -> &str {
    match id {
        "synapse" | "aurora_synapse" => "Synapse",
        "super_gallery" => "Super Galería",
        "luna_fetch" => "Luna Fetch",
        "prisma" => "Prisma",
        "prisma_upscaler" => "Prisma Upscaler",
        "davinci_flow" => "DaVinci Flow",
        "gallery_dl" => "Gallery-DL GUI",
        other => other,
    }
}

fn group_tools(status: &McpServerStatus) -> Vec<ToolGroup> {
    let mut map: BTreeMap<String, ToolGroup> = BTreeMap::new();

    for app in &status.apps {
        let avail = match app.availability.as_deref() {
            Some("available") => "available",
            Some("offline") => "unavailable",
            _ if app.reachable => "available",
            _ if !app.supported => "unavailable",
            _ => "unknown",
        };
        map.insert(
            app.id.clone(),
            ToolGroup {
                name: if app.name.is_empty() {
                    app_label(&app.id).to_string()
                } else {
                    app.name.clone()
                },
                availability: avail.to_string(),
                detail: app.detail.clone(),
                tools: Vec::new(),
            },
        );
    }

    for tool in &status.tools {
        let entry = map.entry(tool.app_id.clone()).or_insert_with(|| ToolGroup {
            name: app_label(&tool.app_id).to_string(),
            availability: "unknown".to_string(),
            detail: None,
            tools: Vec::new(),
        });
        entry.tools.push((
            tool.name.clone(),
            tool.description.clone(),
            tool.read_only,
            tool.destructive,
        ));
    }

    map.into_values().collect()
}

fn describe_idle(idle_seconds: Option<u64>) -> Option<String> {
    let secs = idle_seconds?;
    if secs < 60 {
        Some(format!("hace {secs} s"))
    } else if secs < 3600 {
        Some(format!("hace {} min", secs / 60))
    } else {
        Some(format!("hace {} h", secs / 3600))
    }
}

/// Vista embebida del estado MCP para integrarse como pestaña dentro de Ajustes.
pub fn render_embedded(
    app: &SynapseApp,
    p: Palette,
    wide_layout: bool,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::Div {
    let refresh_entity = cx.entity().clone();
    let state = &app.mcp;
    let status = state.status.as_ref();

    let (server_label, server_color, server_note) = if state.refreshing && status.is_none() {
        ("Consultando…", p.info, "Consultando el puente MCP…".to_string())
    } else if let Some(err) = &state.error {
        ("Error", p.error, err.clone())
    } else if let Some(st) = status {
        if st.running {
            (
                "Activo",
                p.success,
                "El puente MCP está escuchando y responde peticiones.".to_string(),
            )
        } else {
            (
                "Inactivo",
                p.muted,
                st.error
                    .clone()
                    .unwrap_or_else(|| "El puente MCP no está en marcha.".to_string()),
            )
        }
    } else {
        (
            "No disponible",
            p.warning,
            "Sin datos del puente MCP.".to_string(),
        )
    };

    let endpoint = status
        .and_then(|s| {
            s.endpoint.clone().or_else(|| {
                s.host
                    .as_ref()
                    .map(|h| format!("{h}:{}", s.port.unwrap_or(49296)))
            })
        })
        .unwrap_or_else(|| "—".to_string());
    let transport = status
        .map(|s| s.transport.clone())
        .unwrap_or_else(|| "—".to_string());
    let tool_count = status
        .map(|s| s.tool_count.to_string())
        .unwrap_or_else(|| "—".to_string());
    let protocol_ver = status
        .and_then(|s| s.protocol_version.clone())
        .unwrap_or_else(|| "—".to_string());

    let groups = status.map(group_tools).unwrap_or_default();

    let mut apps_card = ui::section_card(p).w_full().child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::hex(p.foreground))
                    .child("Aplicaciones y herramientas"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme::hex(p.muted))
                    .child(format!("{} grupos", groups.len())),
            ),
    );

    if status.is_none() {
        apps_card = apps_card.child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child("Sin datos del backend. No se puede afirmar qué aplicaciones están disponibles."),
        );
    } else if groups.is_empty() {
        apps_card = apps_card.child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child("El puente no publica herramientas."),
        );
    } else {
        let build_group_card = |group: ToolGroup| -> (usize, gpui_kit::Div) {
            let weight = group.tools.len() + 2;
            let (avail_label, avail_color) = match group.availability.as_str() {
                "available" => ("Disponible", p.success),
                "unavailable" => ("No disponible", p.muted),
                _ => ("Desconocido", p.warning),
            };
            let detail = group.detail.unwrap_or_else(|| match group.availability.as_str() {
                "available" => "Respondiendo ahora mismo a través del puente.".into(),
                "unavailable" => "No disponible ahora mismo: no responde o el adaptador no la soporta.".into(),
                _ => "Sin datos suficientes para afirmar nada.".into(),
            });

            let mut row = div()
                .w_full()
                .min_w_0()
                .overflow_hidden()
                .p(px(12.0))
                .rounded(px(10.0))
                .bg(theme::hex(p.background))
                .border_1()
                .border_color(theme::hex(p.border_subtle))
                .flex()
                .flex_col()
                .gap(px(8.0))
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .flex()
                        .items_center()
                        .justify_between()
                        .gap(px(8.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::hex(p.foreground))
                                .truncate()
                                .child(group.name),
                        )
                        .child(ui::badge_chip(
                            avail_label,
                            avail_color,
                            avail_color,
                            Some(avail_color),
                        )),
                )
                .child(
                    div()
                        .w_full()
                        .min_w_0()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child(detail),
                );

            for (name, desc, read_only, destructive) in group.tools {
                let mut badge_row = div()
                    .w_full()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_wrap()
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(6.0))
                            .bg(theme::hex(p.surface))
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::hex(p.accent_foreground))
                            .child(name),
                    );
                if read_only {
                    badge_row =
                        badge_row.child(ui::badge_chip("solo lectura", p.info, p.info, None));
                }
                if destructive {
                    badge_row =
                        badge_row.child(ui::badge_chip("destructiva", p.error, p.error, None));
                }
                let mut tool_block = div()
                    .w_full()
                    .min_w_0()
                    .pt(px(2.0))
                    .flex()
                    .flex_col()
                    .gap(px(3.0))
                    .child(badge_row);
                if let Some(d) = desc {
                    tool_block = tool_block.child(
                        div()
                            .w_full()
                            .min_w_0()
                            .text_xs()
                            .text_color(theme::hex(p.muted))
                            .child(d),
                    );
                }
                row = row.child(tool_block);
            }
            (weight, row)
        };

        if wide_layout {
            let mut left_col = div().flex_1().min_w_0().flex().flex_col().gap(px(12.0));
            let mut right_col = div().flex_1().min_w_0().flex().flex_col().gap(px(12.0));
            let mut left_weight = 0usize;
            let mut right_weight = 0usize;

            for group in groups {
                let (w, card) = build_group_card(group);
                if left_weight <= right_weight {
                    left_col = left_col.child(card);
                    left_weight += w;
                } else {
                    right_col = right_col.child(card);
                    right_weight += w;
                }
            }

            apps_card = apps_card.child(
                div()
                    .w_full()
                    .flex()
                    .flex_row()
                    .items_start()
                    .gap(px(12.0))
                    .child(left_col)
                    .child(right_col),
            );
        } else {
            for group in groups {
                let (_, card) = build_group_card(group);
                apps_card = apps_card.child(card);
            }
        }
    }

    let facts_grid = div()
        .grid()
        .grid_cols(2)
        .gap(px(8.0))
        .child(fact_cell(p, "Dirección", endpoint))
        .child(fact_cell(p, "Transporte", transport))
        .child(fact_cell(p, "Herramientas", tool_count))
        .child(fact_cell(p, "Protocolo", protocol_ver));

    let server_card = ui::section_card(p)
        .w_full()
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .child(
                    div()
                        .text_sm()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Servidor MCP"),
                )
                .child(ui::badge_chip(
                    server_label,
                    server_color,
                    server_color,
                    Some(server_color),
                )),
        )
        .child(div().text_xs().text_color(theme::hex(p.muted)).child(server_note))
        .child(facts_grid);

    let agents_card = render_agents_card(p, status).w_full();

    let top_row = if wide_layout {
        div()
            .w_full()
            .flex()
            .flex_row()
            .items_start()
            .gap(px(16.0))
            .child(div().flex_1().min_w_0().child(server_card))
            .child(div().flex_1().min_w_0().child(agents_card))
    } else {
        div()
            .w_full()
            .flex()
            .flex_col()
            .gap(px(14.0))
            .child(server_card)
            .child(agents_card)
    };

    div()
        .w_full()
        .flex()
        .flex_col()
        .gap(px(14.0))
        .child(
            div()
                .flex()
                .items_center()
                .justify_between()
                .gap(px(12.0))
                .child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child("Tres conceptos distintos: servidor encendido, aplicaciones disponibles y agentes conectados."),
                )
                .child(
                    ui::secondary_btn(
                        "mcp-embedded-refresh-btn",
                        p,
                        if state.refreshing {
                            "Actualizando…"
                        } else {
                            "Actualizar"
                        },
                    )
                    .on_click(move |_, _, cx| {
                        refresh_entity.update(cx, |this, cx| this.refresh_mcp_status(cx));
                    }),
                ),
        )
        .child(top_row)
        .child(apps_card)
}

#[allow(dead_code)]
pub fn render(
    app: &SynapseApp,
    p: Palette,
    window: &Window,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::AnyElement {
    let view_entity = cx.entity().clone();
    let close_entity = view_entity.clone();
    let refresh_entity = view_entity.clone();

    let state = &app.mcp;
    let status = state.status.as_ref();

    let (server_label, server_color, server_note) = if state.refreshing && status.is_none() {
        ("Consultando…", p.info, "Consultando el puente MCP…".to_string())
    } else if let Some(err) = &state.error {
        ("Error", p.error, err.clone())
    } else if let Some(st) = status {
        if st.running {
            (
                "Activo",
                p.success,
                "El puente MCP está escuchando y responde peticiones.".to_string(),
            )
        } else {
            (
                "Inactivo",
                p.muted,
                st.error
                    .clone()
                    .unwrap_or_else(|| "El puente MCP no está en marcha.".to_string()),
            )
        }
    } else {
        (
            "No disponible",
            p.warning,
            "Sin datos del puente MCP.".to_string(),
        )
    };

    let endpoint = status
        .and_then(|s| {
            s.endpoint.clone().or_else(|| {
                s.host
                    .as_ref()
                    .map(|h| format!("{h}:{}", s.port.unwrap_or(49296)))
            })
        })
        .unwrap_or_else(|| "—".to_string());
    let transport = status
        .map(|s| s.transport.clone())
        .unwrap_or_else(|| "—".to_string());
    let tool_count = status
        .map(|s| s.tool_count.to_string())
        .unwrap_or_else(|| "—".to_string());
    let protocol_ver = status
        .and_then(|s| s.protocol_version.clone())
        .unwrap_or_else(|| "—".to_string());

    let groups = status.map(group_tools).unwrap_or_default();

    let header = div()
        .px(px(18.0))
        .py(px(14.0))
        .border_b_1()
        .border_color(theme::hex(p.border_subtle))
        .flex()
        .items_center()
        .justify_between()
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(10.0))
                .child(Icon::new(IconName::Plug).size(px(18.0)).text_color(theme::hex(p.accent_foreground)))
                .child(
                    div()
                        .text_base()
                        .font_weight(FontWeight::BOLD)
                        .text_color(theme::hex(p.foreground))
                        .child("Estado del MCP"),
                ),
        )
        .child(
            div()
                .flex()
                .items_center()
                .gap(px(8.0))
                .child(
                    ui::secondary_btn(
                        "mcp-refresh-btn",
                        p,
                        if state.refreshing {
                            "Actualizando…"
                        } else {
                            "Actualizar"
                        },
                    )
                    .on_click(move |_, _, cx| {
                        refresh_entity.update(cx, |this, cx| this.refresh_mcp_status(cx));
                    }),
                )
                .child(
                    ui::icon_btn("mcp-close-btn", p, IconName::X).on_click(move |_, window, cx| {
                        close_entity.update(cx, |this, cx| {
                            this.close_mcp_modal(window, cx);
                        });
                    }),
                ),
        );

    let mut body = div()
        .flex_1()
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(14.0))
        .overflow_y_scrollbar()
        .child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child("Tres conceptos distintos: que el servidor esté encendido no implica que una aplicación esté disponible, ni que haya un agente conectado."),
        )
        .child(
            ui::section_card(p)
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_sm()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::hex(p.foreground))
                                .child("Servidor MCP"),
                        )
                        .child(ui::badge_chip(server_label, server_color, server_color, Some(server_color))),
                )
                .child(div().text_xs().text_color(theme::hex(p.muted)).child(server_note))
                .child(
                    div()
                        .grid()
                        .grid_cols(2)
                        .gap(px(8.0))
                        .child(fact_cell(p, "Dirección", endpoint))
                        .child(fact_cell(p, "Transporte", transport))
                        .child(fact_cell(p, "Herramientas", tool_count))
                        .child(fact_cell(p, "Protocolo", protocol_ver)),
                ),
        );

    // 2. Aplicaciones y herramientas
    let mut apps_card = ui::section_card(p).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::hex(p.foreground))
                    .child("Aplicaciones y herramientas"),
            )
            .child(
                div()
                    .text_xs()
                    .text_color(theme::hex(p.muted))
                    .child(format!("{} grupos", groups.len())),
            ),
    );

    if status.is_none() {
        apps_card = apps_card.child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child("Sin datos del backend. No se puede afirmar qué aplicaciones están disponibles."),
        );
    } else if groups.is_empty() {
        apps_card = apps_card.child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child("El puente no publica herramientas."),
        );
    } else {
        for group in groups {
            let (avail_label, avail_color) = match group.availability.as_str() {
                "available" => ("Disponible", p.success),
                "unavailable" => ("No disponible", p.muted),
                _ => ("Desconocido", p.warning),
            };
            let detail = group.detail.unwrap_or_else(|| match group.availability.as_str() {
                "available" => "Respondiendo ahora mismo a través del puente.".into(),
                "unavailable" => "No disponible ahora mismo: no responde o el adaptador no la soporta.".into(),
                _ => "Sin datos suficientes para afirmar nada.".into(),
            });

            let mut row = div()
                .p(px(10.0))
                .rounded(px(9.0))
                .bg(theme::hex(p.background))
                .border_1()
                .border_color(theme::hex(p.border_subtle))
                .flex()
                .flex_col()
                .gap(px(5.0))
                .child(
                    div()
                        .flex()
                        .items_center()
                        .justify_between()
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::SEMIBOLD)
                                .text_color(theme::hex(p.foreground))
                                .child(group.name),
                        )
                        .child(ui::badge_chip(avail_label, avail_color, avail_color, Some(avail_color))),
                )
                .child(div().text_xs().text_color(theme::hex(p.muted)).child(detail));

            for (name, desc, read_only, destructive) in group.tools {
                let mut tool_line = div()
                    .pt(px(4.0))
                    .flex()
                    .items_center()
                    .gap(px(6.0))
                    .flex_wrap()
                    .child(
                        div()
                            .px(px(6.0))
                            .py(px(2.0))
                            .rounded(px(6.0))
                            .bg(theme::hex(p.surface))
                            .text_xs()
                            .font_weight(FontWeight::MEDIUM)
                            .text_color(theme::hex(p.accent_foreground))
                            .child(name),
                    );
                if read_only {
                    tool_line = tool_line.child(ui::badge_chip("solo lectura", p.info, p.info, None));
                }
                if destructive {
                    tool_line = tool_line.child(ui::badge_chip("destructiva", p.error, p.error, None));
                }
                if let Some(d) = desc {
                    tool_line = tool_line.child(
                        div()
                            .text_xs()
                            .text_color(theme::hex(p.muted))
                            .child(d),
                    );
                }
                row = row.child(tool_line);
            }
            apps_card = apps_card.child(row);
        }
    }
    body = body.child(apps_card);

    // 3. Agentes conectados
    let agents_card = render_agents_card(p, status);
    body = body.child(agents_card);

    let close_backdrop = view_entity;
    ui::modal_shell(
        "mcp-modal-shell",
        p,
        660.0,
        window.viewport_size(),
        app.modal_backdrop.as_ref(),
        move |window, cx| {
            close_backdrop.update(cx, |this, cx| {
                this.close_mcp_modal(window, cx);
            });
        },
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(header)
            .child(body)
            .into_any_element(),
    )
    .into_any_element()
}

fn render_agents_card(p: Palette, status: Option<&McpServerStatus>) -> gpui_kit::Div {
    let (badge_label, badge_color, note) = match status {
        None => (
            "Desconocido",
            p.warning,
            "Sin datos del backend: no se puede afirmar que haya un agente conectado.",
        ),
        Some(st) if !st.running => (
            "Inactivo",
            p.muted,
            "Servidor MCP inactivo: no puede haber un agente conectado.",
        ),
        Some(st) if !st.agents.is_empty() => {
            let any_live = st.agents.iter().any(|a| a.connected);
            if any_live {
                (
                    "Conectado",
                    p.success,
                    "«Conectado» significa que el cliente hizo una petición MCP aceptada dentro de la ventana de inactividad.",
                )
            } else {
                ("Sin confirmar", p.warning, "Sesiones registradas sin actividad reciente.")
            }
        }
        Some(st) if st.agent_connected == Some(false) => (
            "Ninguno",
            p.muted,
            "No hay ningún cliente de agente conectado al puente.",
        ),
        Some(st) if st.agent_connected == Some(true) => (
            "Conectado",
            p.success,
            "El backend informa de un agente conectado.",
        ),
        Some(_) => (
            "Desconocido",
            p.warning,
            "Sin evidencia de agente conectado: el backend no informa de sesiones MCP vivas.",
        ),
    };

    let mut card = ui::section_card(p).child(
        div()
            .flex()
            .items_center()
            .justify_between()
            .child(
                div()
                    .text_sm()
                    .font_weight(FontWeight::SEMIBOLD)
                    .text_color(theme::hex(p.foreground))
                    .child("Agentes conectados"),
            )
            .child(ui::badge_chip(badge_label, badge_color, badge_color, Some(badge_color))),
    );

    if let Some(st) = status.filter(|s| s.running && !s.agents.is_empty()) {
        for agent in &st.agents {
            let mut row = div()
                .p(px(8.0))
                .rounded(px(8.0))
                .bg(theme::hex(p.background))
                .flex()
                .items_center()
                .gap(px(8.0))
                .flex_wrap()
                .child(
                    div()
                        .text_xs()
                        .font_weight(FontWeight::SEMIBOLD)
                        .text_color(theme::hex(p.foreground))
                        .child(agent.client.clone()),
                )
                .child(ui::badge_chip(
                    if agent.connected { "Conectado" } else { "Desconectado" },
                    if agent.connected { p.success } else { p.muted },
                    if agent.connected { p.success } else { p.muted },
                    None,
                ));
            if let Some(proto) = &agent.protocol_version {
                row = row.child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child(format!("protocolo {proto}")),
                );
            }
            if let Some(idle) = describe_idle(agent.idle_seconds) {
                row = row.child(
                    div()
                        .text_xs()
                        .text_color(theme::hex(p.muted))
                        .child(format!("última petición {idle}")),
                );
            }
            card = card.child(row);
        }
    }

    card.child(div().text_xs().text_color(theme::hex(p.muted)).child(note))
}

fn fact_cell(p: Palette, title: &'static str, value: String) -> gpui_kit::Div {
    div()
        .p(px(8.0))
        .rounded(px(8.0))
        .bg(theme::hex(p.background))
        .flex()
        .flex_col()
        .gap(px(2.0))
        .child(
            div()
                .text_xs()
                .text_color(theme::hex(p.muted))
                .child(title),
        )
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::hex(p.foreground))
                .child(value),
        )
}
