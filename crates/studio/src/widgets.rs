//! Small reusable pieces of the workbench UI.

use gpui::{ClickEvent, Div, SharedString, Window, div, prelude::*, px, rgb};

use crate::theme;

pub fn panel() -> Div {
    div()
        .flex()
        .flex_col()
        .h_full()
        .min_w_0()
        .overflow_hidden()
        .border_1()
        .border_color(rgb(theme::BORDER))
        .bg(rgb(theme::PANEL))
}

pub fn panel_header(title: impl Into<SharedString>) -> Div {
    div()
        .flex()
        .flex_row()
        .items_center()
        .justify_between()
        .h(px(29.0))
        .px_3()
        .flex_none()
        .border_b_1()
        .border_color(rgb(theme::BORDER))
        .bg(rgb(theme::PANEL_ALT))
        .child(
            div()
                .font_family(theme::MONO_FONT)
                .text_size(px(theme::UI_FONT_SIZE))
                .text_color(rgb(theme::TEXT))
                .child(title.into()),
        )
}

pub fn button(
    id: &'static str,
    label: impl Into<SharedString>,
    accent: bool,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(27.0))
        .px_3()
        .border_1()
        .border_color(if accent {
            rgb(theme::ACCENT)
        } else {
            rgb(theme::BORDER)
        })
        .bg(rgb(theme::BG))
        .text_size(px(theme::UI_FONT_SIZE))
        .font_family(theme::MONO_FONT)
        .text_color(if accent {
            rgb(theme::ACCENT)
        } else {
            rgb(theme::TEXT)
        })
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(rgb(theme::TEXT))
                .border_color(rgb(theme::TEXT))
                .text_color(rgb(theme::BG))
        })
        .on_click(on_click)
        .child(label.into())
}

pub fn tiny_button(
    id: &'static str,
    label: impl Into<SharedString>,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut gpui::App) + 'static,
) -> impl IntoElement {
    div()
        .id(id)
        .flex()
        .items_center()
        .justify_center()
        .h(px(21.0))
        .px_2()
        .border_1()
        .border_color(rgb(theme::BORDER))
        .bg(rgb(theme::BG))
        .text_color(rgb(theme::MUTED))
        .text_size(px(theme::UI_FONT_SIZE))
        .font_family(theme::MONO_FONT)
        .cursor_pointer()
        .hover(|style| {
            style
                .bg(rgb(theme::TEXT))
                .border_color(rgb(theme::TEXT))
                .text_color(rgb(theme::BG))
        })
        .on_click(on_click)
        .child(label.into())
}
