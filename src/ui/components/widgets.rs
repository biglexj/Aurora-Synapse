use crate::ui::theme::{self, Palette};
use gpui_kit::assets::IconName;
use gpui_kit::component::Icon;
use gpui_kit::{
    AnyElement, Div, InteractiveElement, MouseButton, ParentElement, SharedString, Stateful,
    StatefulInteractiveElement, Styled, div, px,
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
    let mut el = div()
        .px(px(8.0))
        .py(px(3.0))
        .rounded(px(999.0))
        .bg(theme::hexa(bg, 0.16))
        .text_color(theme::hex(fg))
        .text_xs()
        .font_weight(gpui_kit::FontWeight::SEMIBOLD);
    if let Some(b) = border {
        el = el.border_1().border_color(theme::hexa(b, 0.45));
    }
    el.child(label.into())
}

pub fn icon_btn(
    id: impl Into<gpui_kit::ElementId>,
    p: Palette,
    icon: IconName,
) -> gpui_kit::Stateful<Div> {
    use gpui_kit::InteractiveElement;
    div()
        .id(id.into())
        .size(px(36.0))
        .rounded(px(10.0))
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
        .child(Icon::new(icon).size(px(16.0)).text_color(theme::hex(p.foreground)))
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
        .py(px(7.0))
        .rounded(px(9.0))
        .bg(theme::hex(p.surface))
        .border_1()
        .border_color(theme::hex(p.control_border))
        .text_color(theme::hex(p.foreground))
        .text_sm()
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
        .py(px(8.0))
        .rounded(px(9.0))
        .bg(theme::hex(p.accent))
        .text_color(theme::hex(p.on_accent))
        .text_sm()
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .cursor_pointer()
        .flex()
        .items_center()
        .justify_center()
        .gap(px(6.0))
        .hover(move |s| s.bg(theme::hex(p.accent_hover)))
        .active(move |s| s.bg(theme::hex(p.accent_pressed)))
        .child(label.into())
}

pub fn modal_shell(
    id: &'static str,
    p: Palette,
    width_px: f32,
    backdrop: Option<&std::sync::Arc<gpui_kit::Image>>,
    on_close: impl Fn(&mut gpui_kit::Window, &mut gpui_kit::App) + 'static,
    body: AnyElement,
) -> Stateful<Div> {
    div()
        .id(id)
        .absolute()
        .inset_0()
        .children(backdrop.map(|img| {
            gpui_kit::img(img.clone())
                .absolute()
                .inset_0()
                .size_full()
        }))
        .child(
            div()
                .absolute()
                .inset_0()
                .bg(theme::hexa(p.background, 0.70)),
        )
        .flex()
        .items_center()
        .justify_center()
        .p(px(20.0))
        .on_mouse_down(MouseButton::Left, move |_, window, cx| on_close(window, cx))
        .child(
            div()
                .w(px(width_px))
                .max_w_full()
                .max_h(px(680.0))
                .rounded(px(16.0))
                .bg(theme::hex(p.surface_raised))
                .border_1()
                .border_color(theme::hex(p.border_subtle))
                .overflow_hidden()
                .flex()
                .flex_col()
                .on_mouse_down(MouseButton::Left, |_, _, cx| cx.stop_propagation())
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
        .px(px(11.0))
        .py(px(6.0))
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
