//! Diálogo modal de actualización disponible.

use crate::platform;
use crate::ui::theme::{self, Palette};
use crate::ui::{self, app::SynapseApp};
use crate::features::updates::{UpdateCheckResult, sanitize_release_notes};
use gpui_kit::assets::IconName;
use gpui_kit::component::{Icon, scroll::ScrollableElement};
use gpui_kit::{
    Context, FontWeight, IntoElement, ParentElement, StatefulInteractiveElement, Styled, Window,
    div, px,
};

pub fn render(
    update: &UpdateCheckResult,
    backdrop: Option<&std::sync::Arc<gpui_kit::RenderImage>>,
    p: Palette,
    window: &Window,
    cx: &mut Context<SynapseApp>,
) -> gpui_kit::AnyElement {
    let view_entity = cx.entity().clone();
    let close_btn = view_entity.clone();
    let postpone_btn = view_entity.clone();

    let sanitized = sanitize_release_notes(&update.release_notes);
    let exe_url = update.exe_url.clone();
    let apk_url = update.apk_url.clone();
    let html_url = update.html_url.clone();

    let header = div()
        .px(px(18.0))
        .py(px(14.0))
        .border_b_1()
        .border_color(theme::hex(p.border_subtle))
        .flex()
        .items_start()
        .justify_between()
        .gap(px(12.0))
        .child(
            div()
                .flex()
                .items_start()
                .gap(px(12.0))
                .child(
                    div()
                        .size(px(38.0))
                        .rounded(px(10.0))
                        .bg(theme::hexa(p.accent, 0.16))
                        .flex()
                        .items_center()
                        .justify_center()
                        .child(
                            Icon::new(IconName::Rocket)
                                .size(px(18.0))
                                .text_color(theme::hex(p.accent_foreground)),
                        ),
                )
                .child(
                    div()
                        .flex()
                        .flex_col()
                        .gap(px(4.0))
                        .child(
                            div()
                                .text_xs()
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme::hex(p.accent_foreground))
                                .child("NUEVA ACTUALIZACIÓN DISPONIBLE"),
                        )
                        .child(
                            div()
                                .text_base()
                                .font_weight(FontWeight::BOLD)
                                .text_color(theme::hex(p.foreground))
                                .child(update.release_name.clone()),
                        )
                        .child(
                            div()
                                .flex()
                                .items_center()
                                .gap(px(6.0))
                                .child(ui::badge_chip(
                                    format!("Actual: v{}", update.current_version),
                                    p.muted,
                                    p.foreground,
                                    Some(p.border_subtle),
                                ))
                                .child(
                                    div()
                                        .text_xs()
                                        .text_color(theme::hex(p.muted))
                                        .child("→"),
                                )
                                .child(ui::badge_chip(
                                    format!("Nueva: v{}", update.latest_version),
                                    p.accent,
                                    p.accent_foreground,
                                    Some(p.accent),
                                )),
                        ),
                ),
        )
        .child(
            ui::icon_btn("update-close-btn", p, IconName::X).on_click(move |_, window, cx| {
                close_btn.update(cx, |this, cx| {
                    this.close_update_modal(window, cx);
                });
            }),
        );

    let mut notes = div()
        .flex_1()
        .p(px(18.0))
        .flex()
        .flex_col()
        .gap(px(8.0))
        .overflow_y_scrollbar()
        .child(
            div()
                .text_xs()
                .font_weight(FontWeight::SEMIBOLD)
                .text_color(theme::hex(p.muted))
                .child("Notas de la versión:"),
        );

    for line in sanitized.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() {
            notes = notes.child(div().h(px(4.0)));
        } else {
            notes = notes.child(
                div()
                    .text_sm()
                    .text_color(theme::hex(p.foreground))
                    .child(trimmed.to_string()),
            );
        }
    }

    let mut actions = div()
        .px(px(18.0))
        .py(px(12.0))
        .border_t_1()
        .border_color(theme::hex(p.border_subtle))
        .flex()
        .items_center()
        .justify_end()
        .gap(px(8.0));

    if let Some(url) = exe_url.clone() {
        actions = actions.child(
            ui::primary_btn("update-download-exe", p, "Descargar instalador (.exe)").on_click(
                move |_, _, _| {
                    let _ = platform::open_url_or_uri(&url);
                },
            ),
        );
    }
    if let Some(url) = apk_url.clone() {
        actions = actions.child(
            ui::secondary_btn("update-download-apk", p, "Descargar APK").on_click(move |_, _, _| {
                let _ = platform::open_url_or_uri(&url);
            }),
        );
    }
    if exe_url.is_none() && apk_url.is_none() {
        actions = actions.child(
            ui::primary_btn("update-open-github", p, "Abrir lanzamiento en GitHub").on_click(
                move |_, _, _| {
                    let _ = platform::open_url_or_uri(&html_url);
                },
            ),
        );
    }
    actions = actions.child(
        ui::secondary_btn("update-postpone", p, "Posponer").on_click(move |_, window, cx| {
            postpone_btn.update(cx, |this, cx| {
                this.close_update_modal(window, cx);
            });
        }),
    );

    let close_backdrop = view_entity;
    ui::modal_shell(
        "update-modal-shell",
        p,
        540.0,
        window.viewport_size(),
        backdrop,
        move |window, cx| {
            close_backdrop.update(cx, |this, cx| {
                this.close_update_modal(window, cx);
            });
        },
        div()
            .flex_1()
            .min_h_0()
            .flex()
            .flex_col()
            .child(header)
            .child(notes)
            .child(actions)
            .into_any_element(),
    )
    .into_any_element()
}
