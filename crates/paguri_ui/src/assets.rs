//! Icons, logos and the mark, by name.

use std::borrow::Cow;

use gpui_kit::assets::{Assets as KitAssets, IconNamed};
use gpui_kit::component::IconName;
use gpui_kit::{
    AssetSource, Div, Img, ParentElement as _, Result, SharedString, Styled as _, Svg, div, img,
    px, svg,
};

use crate::theme::{self, color};

macro_rules! icons {
    ($($icon:ident => $name:literal,)*) => {
        /// A Codicon of the design.
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Icon {
            $($icon,)*
        }

        impl Icon {
            const ALL: &[Self] = &[$(Self::$icon,)*];

            fn asset(self) -> (&'static str, &'static [u8]) {
                match self {
                    $(Self::$icon => (
                        concat!("paguri/", $name, ".svg"),
                        include_bytes!(concat!("../assets/icons/", $name, ".svg")),
                    ),)*
                }
            }

        }
    };
}

icons! {
    Account => "account",
    Add => "add",
    Browser => "browser",
    Check => "check",
    ChevronDown => "chevron-down",
    ChevronRight => "chevron-right",
    ChevronUp => "chevron-up",
    WindowClose => "chrome-close",
    WindowMaximize => "chrome-maximize",
    WindowMinimize => "chrome-minimize",
    Close => "close",
    Copy => "copy",
    Stop => "debug-stop",
    Edit => "edit",
    Error => "error",
    Filter => "filter",
    Globe => "globe",
    Info => "info",
    Key => "key",
    Sidebar => "layout-sidebar-left",
    WebConsole => "link-external",
    Link => "link",
    List => "list-flat",
    Loading => "loading",
    Passed => "pass-filled",
    Pin => "pinned",
    Play => "play",
    Search => "search",
    Settings => "settings-gear",
    SignOut => "sign-out",
    Star => "star-empty",
    Sync => "sync",
    Table => "table",
    Tag => "tag",
    Trash => "trash",
    Warning => "warning",
}

/// The components ask for these by names of their own.
const REPLACED: [(IconName, Icon); 8] = [
    (IconName::Check, Icon::Check),
    (IconName::ChevronDown, Icon::ChevronDown),
    (IconName::ChevronRight, Icon::ChevronRight),
    (IconName::Close, Icon::Close),
    (IconName::WindowClose, Icon::WindowClose),
    (IconName::WindowMaximize, Icon::WindowMaximize),
    (IconName::WindowMinimize, Icon::WindowMinimize),
    (IconName::WindowRestore, Icon::WindowMaximize),
];

const MARK: &str = "paguri/logos/mark.svg";
const MARK_SMALL: &str = "paguri/logos/mark-small.svg";

impl IconNamed for Icon {
    fn path(self) -> SharedString {
        self.asset().0.into()
    }
}

/// An icon takes the color given here, not that of the text around it.
pub fn icon(icon: Icon, size: f32, token: u32) -> Svg {
    svg()
        .path(icon.path())
        .size(px(size))
        .flex_shrink_0()
        .text_color(color(token))
}

/// Its name in plain text: a logo needs the permission of Amazon (011, research R8).
pub fn aws(size: f32) -> Div {
    div()
        .size(px(size))
        .flex_shrink_0()
        .flex()
        .items_center()
        .justify_center()
        .text_size(px(10.))
        .font_weight(gpui_kit::FontWeight::SEMIBOLD)
        .text_color(color(theme::MUTED))
        .child("AWS")
}

/// For 24 px and less there is a drawing of its own.
pub fn mark(size: f32) -> Img {
    logo(if size > 24. { MARK } else { MARK_SMALL }, size)
}

fn logo(path: &'static str, size: f32) -> Img {
    img(path).size(px(size)).flex_shrink_0()
}

pub struct Assets;

impl AssetSource for Assets {
    fn load(&self, path: &str) -> Result<Option<Cow<'static, [u8]>>> {
        let replaced = REPLACED.iter().find(|(name, _)| {
            let name: SharedString = name.clone().path();
            name.as_ref() == path
        });
        let named = Icon::ALL.iter().copied().find(|i| i.asset().0 == path);
        let icon = named.or(replaced.map(|(_, icon)| *icon));
        if let Some(icon) = icon {
            return Ok(Some(Cow::Borrowed(icon.asset().1)));
        }
        let logo: &[u8] = match path {
            MARK => {
                let mark = include_str!("../assets/logos/paguri-mark.svg");
                // Its nodes are filled with the color behind it, here not that of a panel.
                return Ok(Some(mark.replace("#21252b", "#282c34").into_bytes().into()));
            }
            MARK_SMALL => include_bytes!("../assets/logos/paguri-mark-small.svg"),
            _ => return KitAssets.load(path),
        };
        Ok(Some(Cow::Borrowed(logo)))
    }

    fn list(&self, path: &str) -> Result<Vec<SharedString>> {
        KitAssets.list(path)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn is_svg(path: &str) -> bool {
        let asset = Assets.load(path).unwrap();
        asset.is_some_and(|a| a.starts_with(b"<svg"))
    }

    #[test]
    fn every_name_has_a_drawing() {
        for icon in Icon::ALL {
            assert!(is_svg(&icon.path()), "{icon:?}");
        }
        for path in [MARK, MARK_SMALL] {
            assert!(is_svg(path), "{path}");
        }
    }

    #[test]
    fn components_get_the_icons_of_the_design() {
        for (name, icon) in REPLACED {
            let path: SharedString = name.path();
            let drawn = Assets.load(&path).unwrap().unwrap();
            assert_eq!(drawn, icon.asset().1, "{path}");
        }
    }
}
