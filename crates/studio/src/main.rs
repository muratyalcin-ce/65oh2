mod app;
mod display;
mod editor;
mod export;
mod layout;
mod syntax;
mod theme;
mod trace;
mod widgets;

use std::borrow::Cow;

use gpui::{
    App, AppContext as _, Application, Bounds, TitlebarOptions, WindowBounds, WindowOptions, px,
    size,
};

const FONT_DATA: &[u8] = include_bytes!("../assets/fonts/VT323-Regular.ttf");

fn main() {
    Application::new().run(|cx: &mut App| {
        let autorun = std::env::args().any(|argument| argument == "--run");
        if let Err(error) = cx.text_system().add_fonts(vec![Cow::Borrowed(FONT_DATA)]) {
            eprintln!("could not load the bundled VT323 font: {error}");
        }
        cx.bind_keys(editor::key_bindings());
        cx.bind_keys(app::key_bindings());

        let bounds = Bounds::centered(None, size(px(1440.0), px(900.0)), cx);
        let window = cx
            .open_window(
                WindowOptions {
                    window_bounds: Some(WindowBounds::Windowed(bounds)),
                    window_min_size: Some(size(px(1000.0), px(760.0))),
                    titlebar: Some(TitlebarOptions {
                        title: Some("6502 Studio".into()),
                        ..Default::default()
                    }),
                    ..Default::default()
                },
                move |_, cx| cx.new(move |cx| app::Studio::new(cx, autorun)),
            )
            .expect("failed to open the 6502 Studio window");

        window
            .update(cx, |studio, window, cx| {
                studio.focus_editor(window, cx);
            })
            .ok();

        cx.activate(true);
    });
}
