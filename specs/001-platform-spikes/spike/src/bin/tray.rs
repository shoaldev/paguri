//! US2: does a tray icon live beside a GPUI window in one process?
//!
//! Close the window: the program keeps running. The tray menu opens it again. Every five seconds
//! the sessions of the menu and the color of the icon change.

use std::sync::Arc;
use std::time::Duration;

use gpui_kit::*;
use tokio::sync::mpsc;
use tray_icon::menu::{Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIconBuilder};

const SHOW: &str = "show";
const QUIT: &str = "quit";

enum Event {
    Menu(String),
    Tick,
}

struct Hello;

impl Render for Hello {
    fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
        div()
            .size_full()
            .flex()
            .items_center()
            .justify_center()
            .bg(rgb(0xffffff))
            .child("Close this window, then use the tray")
    }
}

fn icon(round: usize) -> Icon {
    let color = [[0xe0, 0x50, 0x30, 0xff], [0x30, 0x90, 0x50, 0xff]][round % 2];
    Icon::from_rgba(color.repeat(32 * 32), 32, 32).expect("32x32 RGBA")
}

/// Three sessions, Show and Quit.
fn menu(round: usize) -> Menu {
    let menu = Menu::new();
    for n in 1..=3 {
        let name = format!("Session {n}, round {round}");
        menu.append(&MenuItem::with_id(format!("session-{n}"), name, true, None))
            .expect("append a session");
    }
    menu.append(&PredefinedMenuItem::separator())
        .expect("append the separator");
    menu.append(&MenuItem::with_id(SHOW, "Show", true, None))
        .expect("append Show");
    menu.append(&MenuItem::with_id(QUIT, "Quit", true, None))
        .expect("append Quit");
    menu
}

fn show(cx: &mut App) {
    if let Some(window) = cx.windows().first().copied() {
        let _ = window.update(cx, |_, window, _| window.activate_window());
    } else {
        gpui_kit::open_window(WindowOptions::default(), cx, |_, cx| cx.new(|_| Hello))
            .detach_and_log_err(cx);
    }
    cx.activate(true);
}

/// Whether anything shows tray icons. `tray-icon` does not tell: it starts its D-Bus service
/// either way.
#[cfg(target_os = "linux")]
fn tray_host() -> zbus::Result<bool> {
    let bus = zbus::blocking::Connection::session()?;
    let watcher = zbus::blocking::Proxy::new(
        &bus,
        "org.kde.StatusNotifierWatcher",
        "/StatusNotifierWatcher",
        "org.kde.StatusNotifierWatcher",
    )?;
    watcher.get_property("IsStatusNotifierHostRegistered")
}

fn main() {
    #[cfg(target_os = "linux")]
    match tray_host() {
        Ok(shown) => println!("tray host: {shown}"),
        Err(error) => println!("tray host: none ({error})"),
    }

    let (sender, mut events) = mpsc::unbounded_channel();
    let ticks = sender.clone();
    MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
        let _ = sender.send(Event::Menu(event.id.0));
    })));

    gpui_kit::application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx| {
            gpui_kit::init(cx);
            cx.on_window_closed(|cx, _| println!("window closed, {} left", cx.windows().len()))
                .detach();
            show(cx);

            // Made here, once the loop of GPUI runs, on the main thread.
            let tray = match TrayIconBuilder::new()
                .with_icon(icon(0))
                .with_menu(Box::new(menu(0)))
                .with_tooltip("Paguri spike")
                .build()
            {
                Ok(tray) => tray,
                Err(error) => {
                    println!("tray: {error}");
                    return;
                }
            };
            println!("tray: made");

            let timer = cx.background_executor().clone();
            cx.background_executor()
                .spawn(async move {
                    loop {
                        timer.timer(Duration::from_secs(5)).await;
                        if ticks.send(Event::Tick).is_err() {
                            return;
                        }
                    }
                })
                .detach();

            cx.spawn(async move |cx| {
                let mut round = 0;
                while let Some(event) = events.recv().await {
                    match event {
                        Event::Tick => {
                            round += 1;
                            tray.set_menu(Some(Box::new(menu(round))));
                            if let Err(error) = tray.set_icon(Some(icon(round))) {
                                println!("tray icon: {error}");
                            }
                            println!("round {round}");
                        }
                        Event::Menu(id) => {
                            println!("menu: {id}");
                            match id.as_str() {
                                SHOW => cx.update(show),
                                QUIT => cx.update(|cx| cx.quit()),
                                _ => {}
                            }
                        }
                    }
                }
            })
            .detach();
        });
}
