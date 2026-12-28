//! The window and the tray of Paguri. They draw what `paguri_service` says and send it commands.

mod action_bar;
mod assets;
mod background;
mod change;
mod choose_role;
mod fields;
mod filters;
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
mod tray;
mod widgets;
mod window;

use std::path::PathBuf;
use std::rc::Rc;

use gpui_kit::component::TitleBar;
use gpui_kit::{
    App, Bounds, DisplayId, Entity, Global, Menu, MenuItem, QuitMode, Task, TitlebarOptions,
    WindowBounds, WindowOptions, point, px, size,
};
use paguri_core::layout::{Layout, Mode, Place};
use paguri_service::{Command, Error, Service};

use crate::background::{Background, HasTray};
use crate::tray::Tray;
use crate::window::Quit;

/// For the callbacks of the system that know nothing else.
struct Running(Entity<Background>);

impl Global for Running {}

/// Shows the window and the tray, or why there is no service, and returns when the app ends. The
/// sessions are stopped by then. `window.json` is in `folder`.
pub fn run(service: Result<Service, Error>, folder: PathBuf) {
    // With a service Paguri runs on without a window.
    let quits = if service.is_ok() {
        QuitMode::Explicit
    } else {
        QuitMode::LastWindowClosed
    };
    let application = gpui_kit::application()
        .with_assets(assets::Assets)
        .with_quit_mode(quits);
    // macOS: a click on the Dock, or Paguri was started again.
    application.on_reopen(|cx| {
        if let Some(Running(background)) = cx.try_global() {
            let background = background.clone();
            background.update(cx, |b, cx| b.open(cx));
        }
    });
    application.run(move |cx| {
        gpui_kit::init(cx);
        theme::install(cx);
        window::bind_keys(cx);
        // Windows and Linux show it as the sender of notifications.
        cx.set_app_identity("dev.shoal.Paguri", "Paguri");
        cx.set_menus(vec![
            Menu::new("Paguri").items([MenuItem::action("Quit Paguri", Quit)]),
        ]);

        let commands = service.as_ref().map(|s| s.commands().clone());
        let commands = commands.map_err(Clone::clone);
        let to_end = commands.clone();
        cx.on_action(move |_: &Quit, cx| {
            // Only here: when the computer shuts down there is no time for an update.
            if let Ok(commands) = &to_end {
                commands.send(Command::Quit);
            }
            cx.quit();
        });
        if let Ok(commands) = commands.clone() {
            cx.on_system_wake(move |_| commands.send(Command::Woke))
                .detach();
        }
        let mut service = service.ok();
        let tray = service.as_ref().and_then(|_| Tray::new(cx));
        // In the callback, not in the future: that one gets 200 ms (research R5).
        cx.on_app_quit(move |_| {
            if let Some(service) = service.take() {
                service.shut_down();
            }
            async {}
        })
        .detach();

        let has_tray: HasTray = if tray.is_some() {
            Rc::new(tray::is_shown)
        } else {
            Rc::new(|_| Task::ready(false))
        };
        let background = Background::new(commands, folder, has_tray, cx);
        if let Some(tray) = tray {
            tray.follow(&background, cx);
        }
        background.update(cx, |b, cx| b.open(cx));
        cx.set_global(Running(background));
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
        // The name of the entry in the launcher of Linux.
        app_id: Some("dev.shoal.Paguri".into()),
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
