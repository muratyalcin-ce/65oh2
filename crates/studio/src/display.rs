//! GPU-painted 64 x 32 pixel display for the memory-mapped framebuffer.

use gpui::{
    App, Bounds, Element, ElementId, GlobalElementId, LayoutId, PaintQuad, Pixels, Style, Window,
    fill, point, prelude::*, px, rgb, size,
};
use mos6502_machine::{DISPLAY_HEIGHT, DISPLAY_SIZE, DISPLAY_WIDTH, Display};

use crate::theme;

pub(crate) struct DisplayElement {
    pixels: Box<[u8; DISPLAY_SIZE]>,
}

impl DisplayElement {
    pub fn new(display: &Display) -> Self {
        Self {
            pixels: Box::new(*display.pixels()),
        }
    }
}

impl IntoElement for DisplayElement {
    type Element = Self;

    fn into_element(self) -> Self::Element {
        self
    }
}

pub(crate) struct PrepaintState {
    quads: Vec<PaintQuad>,
}

impl Element for DisplayElement {
    type RequestLayoutState = ();
    type PrepaintState = PrepaintState;

    fn id(&self) -> Option<ElementId> {
        None
    }

    fn source_location(&self) -> Option<&'static core::panic::Location<'static>> {
        None
    }

    fn request_layout(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        window: &mut Window,
        cx: &mut App,
    ) -> (LayoutId, Self::RequestLayoutState) {
        let mut style = Style::default();
        style.size.width = gpui::relative(1.0).into();
        style.size.height = gpui::relative(1.0).into();
        (window.request_layout(style, [], cx), ())
    }

    fn prepaint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        _window: &mut Window,
        _cx: &mut App,
    ) -> Self::PrepaintState {
        let cell_width = bounds.size.width / px(DISPLAY_WIDTH as f32);
        let cell_height = bounds.size.height / px(DISPLAY_HEIGHT as f32);
        let cell = cell_width.min(cell_height);
        if cell <= 0.0 {
            return PrepaintState { quads: Vec::new() };
        }

        let width = cell * DISPLAY_WIDTH as f32;
        let height = cell * DISPLAY_HEIGHT as f32;
        let origin = point(
            bounds.left() + (bounds.size.width - px(width)) * 0.5,
            bounds.top() + (bounds.size.height - px(height)) * 0.5,
        );

        let mut quads = Vec::new();
        for y in 0..DISPLAY_HEIGHT {
            for x in 0..DISPLAY_WIDTH {
                let value = self.pixels[y * DISPLAY_WIDTH + x];
                if value == 0 {
                    continue;
                }
                let color = match value {
                    1 => theme::DISPLAY_DIM,
                    2 => theme::DISPLAY_ON,
                    _ => theme::DISPLAY_BRIGHT,
                };
                let position = point(
                    origin.x + px(x as f32 * cell),
                    origin.y + px(y as f32 * cell),
                );
                quads.push(fill(
                    Bounds::new(position, size(px(cell - 1.0), px(cell - 1.0))),
                    rgb(color),
                ));
            }
        }

        PrepaintState { quads }
    }

    fn paint(
        &mut self,
        _id: Option<&GlobalElementId>,
        _inspector_id: Option<&gpui::InspectorElementId>,
        bounds: Bounds<Pixels>,
        _request_layout: &mut Self::RequestLayoutState,
        prepaint: &mut Self::PrepaintState,
        window: &mut Window,
        _cx: &mut App,
    ) {
        window.paint_quad(fill(bounds, rgb(theme::DISPLAY_OFF)));
        for quad in prepaint.quads.drain(..) {
            window.paint_quad(quad);
        }
    }
}
