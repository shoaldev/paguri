//! The window of Paguri. It draws what `paguri_service` says and sends it commands.

mod action_bar;
mod assets;
mod change;
mod choose_role;
mod fields;
mod integration_form;
mod login_window;
mod messages;
mod mfa_code;
mod notifications;
mod options;
mod session_form;
mod sidebar;
mod table;
#[cfg(test)]
mod tests;
mod theme;
mod title_bar;
mod widgets;
mod window;

use std::path::PathBuf;

use gpui_kit::component::TitleBar;
use gpui_kit::{
    App, AppContext as _, Bounds, DisplayId, Menu, MenuItem, QuitMode, TaskExt as _,
    TitlebarOptions, WindowBounds, WindowOptions, point, px, size,
};
use paguri_core::layout::{Layout, Mode, Place};
use paguri_service::{Error, Service};

use crate::window::{MainWindow, Quit};

/// Shows the window, or why there is no service, and returns when the app ends. The sessions are
/// stopped by then. `window.json` is in `folder`.
pub fn run(service: Result<Service, Error>, folder: PathBuf) {
    gpui_kit::application()
        .with_assets(assets::Assets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            gpui_kit::init(cx);
            theme::install(cx);
            window::bind_keys(cx);
            // Windows and Linux show it as the sender of notifications.
            cx.set_app_identity("dev.coris.paguri", "Paguri");
            cx.on_action(|_: &Quit, cx| cx.quit());
            cx.set_menus(vec![
                Menu::new("Paguri").items([MenuItem::action("Quit Paguri", Quit)]),
            ]);

            let commands = service.as_ref().map(|s| s.commands().clone());
            let commands = commands.map_err(Clone::clone);
            let mut service = service.ok();
            // In the callback, not in the future: that one gets 200 ms (research R5).
            cx.on_app_quit(move |_| {
                if let Some(service) = service.take() {
                    service.shut_down();
                }
                async {}
            })
            .detach();

            let options = options(&Layout::load(&folder), cx);
            gpui_kit::open_window(options, cx, |window, cx| {
                cx.new(|cx| MainWindow::new(commands, folder, window, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}

fn options(layout: &Layout, cx: &App) -> WindowOptions {
    let (width, height) = theme::WINDOW;
    let kept = layout.place.as_ref().and_then(|place| restored(place, cx));
    let (bounds, display) = kept.unwrap_or_else(|| {
        let centered = Bounds::centered(None, size(width, height), cx);
        (WindowBounds::Windowed(centered), None)
    });
    WindowOptions {
        window_bounds: Some(bounds),
        display_id: display,
        window_min_size: Some(size(theme::WINDOW_MIN.0, theme::WINDOW_MIN.1)),
        titlebar: Some(TitlebarOptions {
            title: Some("Paguri".into()),
            // In the middle of a bar of 52 px.
            traffic_light_position: Some(point(px(14.), px(19.))),
            ..TitleBar::title_bar_options()
        }),
        app_id: Some("paguri".into()),
        ..TitleBar::window_options()
    }
}

/// None when the display is gone or the window does not fit on it any more.
fn restored(place: &Place, cx: &App) -> Option<(WindowBounds, Option<DisplayId>)> {
    let display = match &place.display {
        Some(id) => cx
            .displays()
            .into_iter()
            .find(|d| d.uuid().is_ok_and(|uuid| uuid.to_string() == *id))?,
        None => cx.primary_display()?,
    };
    let on = display.bounds();
    let (x, y) = (on.origin.x.as_f32(), on.origin.y.as_f32());
    if !place.fits(x, y, on.size.width.as_f32(), on.size.height.as_f32()) {
        return None;
    }
    let bounds = Bounds::new(
        point(px(place.x), px(place.y)),
        size(px(place.width), px(place.height)),
    );
    let bounds = match place.mode {
        Mode::Windowed => WindowBounds::Windowed(bounds),
        Mode::Maximized => WindowBounds::Maximized(bounds),
        Mode::FullScreen => WindowBounds::Fullscreen(bounds),
    };
    Some((bounds, Some(display.id())))
}
