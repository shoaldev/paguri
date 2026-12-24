//! Buttons and lines that several parts of the window share. Every one that works is a Tab stop
//! and shows a ring when it was reached by keyboard.

use std::time::Duration;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    Animation, AnimationExt as _, App, ClickEvent, Div, ElementId, InteractiveElement as _,
    IntoElement, ParentElement as _, Role, SharedString, Stateful, StatefulInteractiveElement as _,
    Styled as _, Transformation, Window, div, percentage, px, transparent_black,
};

use crate::assets::{Icon, icon};
use crate::theme::{self, TextSize as _, color};

/// None for what a later spec makes work: drawn, but faint and not a Tab stop (research R6).
pub type OnClick = Option<Box<dyn Fn(&ClickEvent, &mut Window, &mut App)>>;

pub fn on_click(f: impl Fn(&mut Window, &mut App) + 'static) -> OnClick {
    Some(Box::new(move |_, window, cx| f(window, cx)))
}

/// Something to press. The border is there from the start, so that the ring moves nothing.
pub fn pressable(
    id: impl Into<ElementId>,
    name: impl Into<SharedString>,
    f: OnClick,
) -> Stateful<Div> {
    let button = div()
        .id(id)
        .role(Role::Button)
        .aria_label(name)
        .flex()
        .items_center()
        .flex_shrink_0()
        .border_1()
        .border_color(transparent_black());
    match f {
        None => button.opacity(theme::DISABLED),
        Some(f) => button
            .tab_index(0)
            .focus_visible(|s| s.border_color(color(theme::PRIMARY)))
            .cursor_pointer()
            .on_click(f),
    }
}

/// An icon in a square of 28 px, with its name as a tooltip.
pub fn icon_button(
    id: &'static str,
    name: &'static str,
    shown: Icon,
    size: f32,
    f: OnClick,
) -> impl IntoElement {
    icon_button_with(id, name, icon(shown, size, theme::MUTED), f)
}

pub fn icon_button_with(
    id: &'static str,
    name: &'static str,
    shown: impl IntoElement,
    f: OnClick,
) -> impl IntoElement {
    let works = f.is_some();
    pressable(id, name, f)
        .size(px(28.))
        .justify_center()
        .rounded(px(5.))
        .when(works, |b| b.hover(|s| s.bg(color(theme::CURRENT))))
        .tooltip(move |window, cx| Tooltip::new(name).build(window, cx))
        .child(shown)
        .test_support()
}

/// `.btn` of the design; `.pri` when it is the first choice.
pub fn button(
    id: &'static str,
    name: &'static str,
    shown: Option<Icon>,
    primary: bool,
    f: OnClick,
) -> Stateful<Div> {
    let (text, fill, edge) = if primary {
        (theme::SUNKEN, theme::PRIMARY, theme::PRIMARY)
    } else {
        (theme::BRIGHT, theme::ELEVATED, theme::BORDER_STRONG)
    };
    let works = f.is_some();
    pressable(id, name, f)
        .h(px(28.))
        .px(px(12.))
        .gap(px(6.))
        .rounded(px(6.))
        .bg(color(fill))
        .border_color(color(edge))
        // On a blue button a blue ring would not be seen.
        .focus_visible(|s| {
            s.border_color(color(if primary {
                theme::BRIGHT
            } else {
                theme::PRIMARY
            }))
        })
        .when(works, |b| b.hover(|s| s.opacity(0.9)))
        .text_px(12.)
        .text_color(color(text))
        .map(|b| {
            if primary {
                b.font_semibold()
            } else {
                b.font_medium()
            }
        })
        .children(shown.map(|shown| icon(shown, 14., text)))
        .child(name)
}

/// `.gh` of the design: a button beside the first choice.
pub fn quiet_button(id: &'static str, name: &'static str, f: OnClick) -> Stateful<Div> {
    pressable(id, name, f)
        .h(px(28.))
        .px(px(12.))
        .rounded(px(6.))
        .hover(|s| s.bg(color(theme::ELEVATED)))
        .text_px(12.)
        .font_medium()
        .text_color(color(theme::FOREGROUND))
        .child(name)
}

/// Something goes on.
pub fn turning(shown: Icon, size: f32, token: u32) -> impl IntoElement {
    icon(shown, size, token).with_animation(
        "turning",
        Animation::new(Duration::from_secs(1)).repeat(),
        |icon, part| icon.with_transformation(Transformation::rotate(percentage(part))),
    )
}

/// The thin line between groups of icons.
pub fn divider() -> Div {
    div()
        .w(px(1.))
        .h(px(18.))
        .flex_shrink_0()
        .bg(color(theme::BORDER_STRONG))
}
