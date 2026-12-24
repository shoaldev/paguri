//! The icon and the menu of the system tray (008, contracts/window.md). What they show is decided
//! without the system; the thin part that hands it over is at the end.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;

use gpui_kit::{App, Entity, Task};
use paguri_core::list;
use paguri_core::list::full_name;
use paguri_core::session::{Session, SessionId, SessionKind, State};
use paguri_service::Snapshot;
use tokio::sync::mpsc;
use tray_icon::menu::{CheckMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem};
use tray_icon::{Icon, TrayIcon, TrayIconBuilder};

use crate::background::Background;
use crate::messages::sessions;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Click {
    Toggle(SessionId),
    Show,
    Sync,
    Options,
    Quit,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Entry {
    Separator,
    Item {
        label: String,
        checked: bool,
        enabled: bool,
        click: Click,
    },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Shape {
    Idle,
    Active,
    LoginEnded,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shown {
    pub entries: Vec<Entry>,
    pub shape: Shape,
    pub tooltip: String,
}

/// None: the service has said nothing yet.
pub fn shown(snapshot: Option<&Snapshot>) -> Shown {
    let mut entries = Vec::new();
    if let Some(snapshot) = snapshot {
        for group in list::menu(&snapshot.sessions, &snapshot.stopped) {
            if group.is_empty() {
                continue;
            }
            entries.extend(group.iter().map(|row| {
                let (session, state) = &snapshot.sessions[*row];
                Entry::Item {
                    // One is a shortcut.
                    label: name(session).replace('&', "&&"),
                    checked: *state == State::Active,
                    enabled: true,
                    click: Click::Toggle(session.id()),
                }
            }));
            entries.push(Entry::Separator);
        }
    }
    let item = |label: &str, enabled, click| Entry::Item {
        label: label.into(),
        checked: false,
        enabled,
        click,
    };
    // Windows has no dots at what opens a window.
    let options = if cfg!(windows) {
        "Options"
    } else {
        "Options…"
    };
    let syncs = snapshot.is_some_and(|s| !s.integrations.is_empty());
    entries.extend([
        item("Show Paguri", true, Click::Show),
        item("Sync", syncs, Click::Sync),
        item(options, true, Click::Options),
        Entry::Separator,
        item("Quit Paguri", true, Click::Quit),
    ]);
    let states = snapshot.iter().flat_map(|s| &s.sessions);
    let active = states.filter(|(_, s)| *s == State::Active).count();
    let (shape, tooltip) = match active {
        _ if snapshot.is_some_and(|s| s.needs_login) => {
            (Shape::LoginEnded, "Paguri: login ended".into())
        }
        0 => (Shape::Idle, "Paguri".into()),
        _ => (
            Shape::Active,
            format!("Paguri: {} active", sessions(active, "")),
        ),
    };
    Shown {
        entries,
        shape,
        tooltip,
    }
}

/// The sessions of one account have the same alias.
fn name(session: &Session) -> String {
    match session.kind {
        SessionKind::SingleSignOn { .. } => full_name(session),
        _ => session.alias.clone(),
    }
}

/// Width, height and the pixels as red, green, blue and alpha.
pub fn pixels(shape: Shape, cx: &App) -> Option<(u32, u32, Vec<u8>)> {
    let drawing: &[u8] = match shape {
        Shape::Idle => include_bytes!("../assets/tray/idle.svg"),
        Shape::Active => include_bytes!("../assets/tray/active.svg"),
        Shape::LoginEnded => include_bytes!("../assets/tray/login-ended.svg"),
    };
    let image = cx.svg_renderer().render_single_frame(drawing, 1.).ok()?;
    let size = image.size(0);
    let mut pixels = image.as_bytes(0)?.to_vec();
    for pixel in pixels.as_chunks_mut::<4>().0 {
        pixel.swap(0, 2);
        let alpha = u32::from(pixel[3]);
        // GPUI has multiplied the colors by it.
        for color in &mut pixel[..3] {
            let plain = (u32::from(*color) * 255 + alpha / 2).checked_div(alpha);
            *color = plain.unwrap_or(0).min(255) as u8;
        }
    }
    let (width, height) = (size.width.0, size.height.0);
    Some((width.try_into().ok()?, height.try_into().ok()?, pixels))
}

/// The number of an entry is its name in the menu of the system.
fn menu(entries: &[Entry]) -> tray_icon::menu::Result<Menu> {
    let menu = Menu::new();
    for (number, entry) in entries.iter().enumerate() {
        match entry {
            Entry::Separator => menu.append(&PredefinedMenuItem::separator())?,
            Entry::Item {
                label,
                checked,
                enabled,
                ..
            } => {
                let id = number.to_string();
                if *checked {
                    menu.append(&CheckMenuItem::with_id(id, label, *enabled, true, None))?;
                } else {
                    menu.append(&MenuItem::with_id(id, label, *enabled, None))?;
                }
            }
        }
    }
    Ok(menu)
}

fn icon(shape: Shape, cx: &App) -> Option<Icon> {
    let (width, height, pixels) = pixels(shape, cx)?;
    Icon::from_rgba(pixels, width, height).ok()
}

/// Of the system.
pub struct Tray {
    icon: TrayIcon,
    shown: Shown,
}

impl Tray {
    /// On the main thread, once GPUI runs. None if the system refuses.
    pub fn new(cx: &App) -> Option<Self> {
        let shown = shown(None);
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu(&shown.entries).ok()?))
            .with_tooltip(&shown.tooltip);
        let icon = icon(shown.shape, cx)?;
        // Only its shape, in the color of the menu bar.
        #[cfg(target_os = "macos")]
        let tray = tray.with_icon_templated(icon);
        #[cfg(not(target_os = "macos"))]
        let tray = tray.with_icon(icon);
        let icon = tray.build().ok()?;
        Some(Self { icon, shown })
    }

    /// Nothing can be done when the system refuses one of these: the next change tries again.
    fn show(&mut self, new: Shown, cx: &App) {
        if new.entries != self.shown.entries {
            self.set_menu(&new.entries);
        }
        if new.tooltip != self.shown.tooltip {
            let _ = self.icon.set_tooltip(Some(&new.tooltip));
        }
        if new.shape != self.shown.shape
            && let Some(icon) = icon(new.shape, cx)
        {
            #[cfg(target_os = "macos")]
            let _ = self.icon.set_icon_templated(Some(icon));
            #[cfg(not(target_os = "macos"))]
            let _ = self.icon.set_icon(Some(icon));
        }
        self.shown = new;
    }

    fn set_menu(&self, entries: &[Entry]) {
        if let Ok(menu) = menu(entries) {
            self.icon.set_menu(Some(Box::new(menu)));
        }
    }

    /// Shows what Paguri knows and hands on what is clicked, until the app ends.
    pub fn follow(self, background: &Entity<Background>, cx: &mut App) {
        let (sender, mut clicks) = mpsc::unbounded_channel();
        MenuEvent::set_event_handler(Some(Arc::new(move |event: MenuEvent| {
            let _ = sender.send(event.id.0);
        })));
        let tray = Rc::new(RefCell::new(Some(self)));
        let of_clicks = tray.clone();
        let this = background.downgrade();
        cx.spawn(async move |cx| {
            while let Some(id) = clicks.recv().await {
                let click = of_clicks.borrow().as_ref().and_then(|tray| {
                    // The system has changed the check mark by itself.
                    tray.set_menu(&tray.shown.entries);
                    match tray.shown.entries.get(id.parse::<usize>().ok()?)? {
                        Entry::Item { click, .. } => Some(*click),
                        Entry::Separator => None,
                    }
                });
                if let Some(click) = click {
                    let _ = this.update(cx, |this, cx| this.clicked(click, cx));
                }
            }
        })
        .detach();
        let of_changes = tray.clone();
        cx.observe(background, move |background, cx| {
            let new = shown(background.read(cx).snapshot.as_ref());
            if let Some(tray) = of_changes.borrow_mut().as_mut() {
                tray.show(new, cx);
            }
        })
        .detach();
        // Windows keeps the icon of a program that ends without taking it away.
        cx.on_app_quit(move |_| {
            tray.borrow_mut().take();
            async {}
        })
        .detach();
    }
}

/// Whether anything shows the icon. `tray-icon` does not tell.
#[cfg(target_os = "linux")]
pub fn is_shown(cx: &App) -> Task<bool> {
    async fn ask() -> zbus::Result<bool> {
        let bus = zbus::Connection::session().await?;
        let watcher = zbus::Proxy::new(
            &bus,
            "org.kde.StatusNotifierWatcher",
            "/StatusNotifierWatcher",
            "org.kde.StatusNotifierWatcher",
        );
        let watcher = watcher.await?;
        watcher.get_property("IsStatusNotifierHostRegistered").await
    }
    cx.background_executor()
        .spawn(async { ask().await.unwrap_or(false) })
}

#[cfg(not(target_os = "linux"))]
pub fn is_shown(_: &App) -> Task<bool> {
    Task::ready(true)
}
