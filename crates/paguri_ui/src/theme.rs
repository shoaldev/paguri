//! Colors, sizes and fonts of `../paguri-design`, also as the theme of the components.

use std::borrow::Cow;

use gpui_kit::component::{Theme, ThemeMode};
use gpui_kit::{Anchor, App, Hsla, Pixels, Styled, px, rgb};

pub const BACKGROUND: u32 = 0x282c34;
pub const PANEL: u32 = 0x21252b;
pub const SUNKEN: u32 = 0x1d1f23;
pub const ELEVATED: u32 = 0x2c313a;
/// The section of the sidebar that is shown.
pub const CURRENT: u32 = 0x323842;
pub const SELECTED_ROW: u32 = 0x2f4358;
pub const BORDER: u32 = 0x181a1f;
pub const BORDER_STRONG: u32 = 0x3e4452;
pub const FOREGROUND: u32 = 0xabb2bf;
pub const BRIGHT: u32 = 0xd7dae0;
pub const MUTED: u32 = 0x9da5b4;
pub const IDLE: u32 = 0x495162;
pub const CYAN: u32 = 0x56b6c2;
pub const PRIMARY: u32 = 0x61afef;
pub const GREEN: u32 = 0x98c379;
pub const YELLOW: u32 = 0xe5c07b;
pub const RED: u32 = 0xe06c75;
pub const PURPLE: u32 = 0xc678dd;
pub const ORANGE: u32 = 0xd19a66;

/// `.off` of the design: drawn, but works only with a later spec.
pub const DISABLED: f32 = 0.45;

pub const WINDOW: (Pixels, Pixels) = (px(1080.), px(720.));
pub const WINDOW_MIN: (Pixels, Pixels) = (px(880.), px(430.));
/// The top bar and the bar at the bottom.
pub const BAR: Pixels = px(52.);
pub const SIDEBAR: Pixels = px(208.);
pub const HEADER: Pixels = px(34.);
pub const ROW: Pixels = px(42.);
pub const MESSAGE: Pixels = px(360.);

pub const MONO: &str = "JetBrains Mono";
pub const SANS: &str = "Inter";

pub fn color(token: u32) -> Hsla {
    rgb(token).into()
}

/// The small text of the design is not on the scale of `text_xs` and the like.
pub trait TextSize: Styled + Sized {
    fn text_px(self, size: f32) -> Self {
        self.text_size(px(size))
    }
}

impl<T: Styled> TextSize for T {}

pub fn install(cx: &mut App) {
    let fonts: [&'static [u8]; 4] = [
        include_bytes!("../assets/fonts/Inter-Regular.ttf"),
        include_bytes!("../assets/fonts/Inter-Medium.ttf"),
        include_bytes!("../assets/fonts/Inter-SemiBold.ttf"),
        include_bytes!("../assets/fonts/JetBrainsMono-Regular.ttf"),
    ];
    // Without them the system's fonts are used: not as designed, but it can be read.
    let _ = cx
        .text_system()
        .add_fonts(fonts.map(Cow::Borrowed).to_vec());

    Theme::change(ThemeMode::Dark, None, cx);
    Theme::update(cx, |t| {
        t.font_family = SANS.into();
        t.mono_font_family = MONO.into();
        t.font_size = px(13.);
        t.radius = px(6.);
        t.radius_lg = px(6.);
        t.background = color(BACKGROUND);
        t.foreground = color(FOREGROUND);
        t.muted_foreground = color(MUTED);
        t.border = color(BORDER);
        t.input = color(BORDER_STRONG);
        t.ring = color(PRIMARY);
        t.caret = color(PRIMARY);
        t.selection = color(PRIMARY).opacity(0.3);
        t.popover = color(ELEVATED);
        t.popover_foreground = color(BRIGHT);
        t.accent = color(BORDER_STRONG);
        t.accent_foreground = color(BRIGHT);
        t.title_bar = color(PANEL);
        t.title_bar_border = color(BORDER);
        t.table = color(BACKGROUND);
        t.table_head = color(BACKGROUND);
        t.table_head_foreground = color(MUTED);
        t.table_row_border = color(PANEL);
        t.table_hover = color(ELEVATED);
        t.table_active = color(SELECTED_ROW);
        t.list.active_highlight = true;
        t.overlay = color(SUNKEN).opacity(0.7);
        t.notification.placement = Anchor::BottomRight;
        t.notification.width = MESSAGE;
        // Not over the buttons of the bar at the bottom.
        t.notification.margins.bottom = BAR + px(16.);
    });
}
