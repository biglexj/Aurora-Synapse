use crate::ui::theme::{self, Palette};
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::{
    AnyElement, Div, InteractiveElement, ObjectFit, ParentElement, RenderImage, SharedString,
    Stateful, StatefulInteractiveElement, Styled, StyledImage, div, px,
};

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum StatusTone {
    Success,
    Error,
    Info,
    Warning,
}

impl StatusTone {
    pub fn color(self, p: Palette) -> u32 {
        match self {
            StatusTone::Success => p.success,
            StatusTone::Error => p.error,
            StatusTone::Info => p.info,
            StatusTone::Warning => p.warning,
        }
    }

    pub fn icon(self) -> IconName {
        match self {
            StatusTone::Success => IconName::CircleCheck,
            StatusTone::Error => IconName::CircleX,
            StatusTone::Info => IconName::Info,
            StatusTone::Warning => IconName::TriangleAlert,
        }
    }
}

pub fn badge_chip(label: impl Into<SharedString>, bg: u32, fg: u32, border: Option<u32>) -> Div {
    let border_color = match border {
        Some(b) => theme::hexa(b, 0.45),
        None => theme::hexa(bg, 0.0),
    };
    div()
        .px(px(10.0))
        .py(px(5.0))
        .rounded(px(999.0))
        .bg(theme::hexa(bg, 0.16))
        .border_1()
        .border_color(border_color)
        .text_color(theme::hex(fg))
        .text_xs()
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .flex()
        .items_center()
        .justify_center()
        .child(label.into())
}

pub fn icon_btn(
    id: impl Into<gpui_kit::ElementId>,
    p: Palette,
    icon: IconName,
) -> gpui_kit::Stateful<Div> {
    use gpui_kit::InteractiveElement;
    div()
        .id(id.into())
        .size(px(30.0))
        .rounded(px(9.0))
        .bg(theme::hex(p.surface))
        .border_1()
        .border_color(theme::hex(p.border_subtle))
        .flex()
        .items_center()
        .justify_center()
        .cursor_pointer()
        .hover(move |s| {
            s.bg(theme::hex(p.surface_hover))
                .border_color(theme::hex(p.control_border))
        })
        .active(move |s| s.bg(theme::hex(p.surface_pressed)))
        .child(Icon::new(icon).size(px(15.0)).text_color(theme::hex(p.foreground)))
}

pub fn secondary_btn(
    id: impl Into<gpui_kit::ElementId>,
    p: Palette,
    label: impl Into<SharedString>,
) -> gpui_kit::Stateful<Div> {
    use gpui_kit::InteractiveElement;
    div()
        .id(id.into())
        .px(px(12.0))
        .py(px(5.0))
        .rounded(px(9.0))
        .bg(theme::hex(p.surface))
        .border_1()
        .border_color(theme::hex(p.control_border))
        .text_color(theme::hex(p.foreground))
        .text_xs()
        .font_weight(gpui_kit::FontWeight::MEDIUM)
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .hover(move |s| s.bg(theme::hex(p.surface_hover)))
        .active(move |s| s.bg(theme::hex(p.surface_pressed)))
        .child(label.into())
}

pub fn primary_btn(
    id: impl Into<gpui_kit::ElementId>,
    p: Palette,
    label: impl Into<SharedString>,
) -> gpui_kit::Stateful<Div> {
    use gpui_kit::InteractiveElement;
    div()
        .id(id.into())
        .px(px(14.0))
        .py(px(5.0))
        .rounded(px(9.0))
        .bg(theme::hex(p.accent))
        .border_1()
        .border_color(theme::hex(p.accent))
        .text_color(theme::hex(p.on_accent))
        .text_xs()
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .hover(move |s| {
            s.bg(theme::hex(p.accent_hover))
                .border_color(theme::hex(p.accent_hover))
        })
        .active(move |s| {
            s.bg(theme::hex(p.accent_pressed))
                .border_color(theme::hex(p.accent_pressed))
        })
        .child(label.into())
}

pub fn modal_shell(
    id: &'static str,
    p: Palette,
    width_px: f32,
    viewport: gpui_kit::Size<gpui_kit::Pixels>,
    backdrop: Option<&std::sync::Arc<RenderImage>>,
    on_close: impl Fn(&mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    body: AnyElement,
) -> Stateful<Div> {
    let card_w = (viewport.width - px(48.0)).max(px(1.0)).min(px(width_px));
    let card_max_h = (viewport.height - px(40.0)).max(px(120.0));
    div()
        .id(id)
        .absolute()
        .inset_0()
        .occlude()
        .child(
            div()
                .absolute()
                .inset_0()
                .overflow_hidden()
                .children(backdrop.cloned().map(|img| {
                    gpui_kit::img(img)
                        .absolute()
                        .inset_0()
                        .size_full()
                        .object_fit(ObjectFit::Cover)
                }))
                .child(
                    div()
                        .absolute()
                        .inset_0()
                        .bg(theme::hexa(p.background, 0.70)),
                ),
        )
        .flex()
        .items_center()
        .justify_center()
        .p(px(20.0))
        .on_click(move |_, window, cx| {
            cx.stop_propagation();
            on_close(window, cx);
        })
        .child(
            div()
                .id(SharedString::from(format!("{id}-card")))
                .w(card_w)
                .max_w_full()
                .max_h(card_max_h)
                .rounded(px(16.0))
                .bg(theme::hex(p.surface_raised))
                .border_1()
                .border_color(theme::hex(p.border_subtle))
                .overflow_hidden()
                .flex()
                .flex_col()
                .occlude()
                .on_click(|_, _, cx| cx.stop_propagation())
                .child(body),
        )
}

pub fn status_banner(p: Palette, tone: StatusTone, text: impl Into<SharedString>) -> Div {
    let color = tone.color(p);
    div()
        .px(px(12.0))
        .py(px(9.0))
        .rounded(px(10.0))
        .bg(theme::hexa(color, 0.13))
        .border_1()
        .border_color(theme::hexa(color, 0.45))
        .flex()
        .items_center()
        .gap(px(8.0))
        .child(Icon::new(tone.icon()).size(px(15.0)).text_color(theme::hex(color)))
        .child(
            div()
                .flex_1()
                .text_sm()
                .text_color(theme::hex(p.foreground))
                .child(text.into()),
        )
}

pub fn pill_chip(
    id: impl Into<gpui_kit::ElementId>,
    p: Palette,
    active: bool,
    label: impl Into<SharedString>,
) -> gpui_kit::Stateful<Div> {
    use gpui_kit::InteractiveElement;
    let mut el = div()
        .id(id.into())
        .px(px(12.0))
        .py(px(5.0))
        .rounded(px(999.0))
        .text_xs()
        .font_weight(if active {
            gpui_kit::FontWeight::SEMIBOLD
        } else {
            gpui_kit::FontWeight::MEDIUM
        })
        .cursor_pointer()
        .flex()
        .items_center()
        .gap(px(5.0));

    if active {
        el = el
            .bg(theme::hex(p.selection))
            .border_1()
            .border_color(theme::hex(p.accent_foreground))
            .text_color(theme::hex(p.foreground));
    } else {
        el = el
            .bg(theme::hex(p.surface))
            .border_1()
            .border_color(theme::hex(p.border_subtle))
            .text_color(theme::hex(p.muted))
            .hover(move |s| {
                s.bg(theme::hex(p.surface_hover))
                    .text_color(theme::hex(p.foreground))
            });
    }
    el.child(label.into())
}

pub fn section_card(p: Palette) -> Div {
    div()
        .p(px(14.0))
        .rounded(px(12.0))
        .bg(theme::hex(p.surface))
        .border_1()
        .border_color(theme::hex(p.border_subtle))
        .flex()
        .flex_col()
        .gap(px(10.0))
}
