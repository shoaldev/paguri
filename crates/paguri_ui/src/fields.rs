//! Lines of a form: a label, what is chosen or typed, and what is said below it.

use gpui_kit::component::IndexPath;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::select::{SearchableVec, Select, SelectState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Entity, IntoElement, ParentElement as _, SharedString, Styled, Window,
    div, px,
};
use paguri_core::integration::REGIONS;

use crate::theme::{self, TextSize as _, color};

const LABELS: f32 = 114.;

pub type Regions = SelectState<SearchableVec<SharedString>>;

pub fn field(
    label: &'static str,
    input: impl IntoElement,
    wrong: Option<&SharedString>,
    hint: Option<&'static str>,
) -> impl IntoElement {
    let below = match wrong {
        Some(wrong) => Some(below(wrong.clone(), theme::RED)),
        None => hint.map(|hint| below(hint.into(), theme::MUTED)),
    };
    div()
        .flex()
        .gap(px(14.))
        .mb(px(12.))
        .child(
            div()
                .w(px(LABELS))
                .h(px(30.))
                .flex_shrink_0()
                .flex()
                .items_center()
                .justify_end()
                .text_px(12.5)
                .font_medium()
                .text_color(color(theme::BRIGHT))
                .child(label),
        )
        .child(div().flex_1().min_w_0().child(input).children(below))
}

/// What is said below a field.
pub fn below(text: SharedString, token: u32) -> impl IntoElement {
    div()
        .mt(px(6.))
        .text_px(12.)
        .line_height(px(17.))
        .text_color(color(token))
        .child(text)
}

pub fn input(state: &Entity<InputState>, name: &'static str, wrong: bool) -> Input {
    // The method `h` of an input is only for one with several lines.
    Styled::h(Input::new(state), px(30.))
        .aria_label(name)
        .text_px(13.)
        .bg(color(theme::SUNKEN))
        .text_color(color(theme::BRIGHT))
        .when(wrong, |i| i.border_color(color(theme::RED)))
}

/// For the name of a profile: in the font of the files, but not its placeholder.
pub fn name_input(
    state: &Entity<InputState>,
    name: &'static str,
    wrong: bool,
    cx: &App,
) -> impl IntoElement {
    let typed = !state.read(cx).value().is_empty();
    input(state, name, wrong).when(typed, |i| i.font_family(theme::MONO))
}

/// Looks like a field, but there is only this one value.
pub fn fixed(text: &'static str) -> impl IntoElement {
    div()
        .h(px(30.))
        .px(px(10.))
        .flex()
        .items_center()
        .rounded(px(6.))
        .border_1()
        .border_color(color(theme::BORDER_STRONG))
        .bg(color(theme::SUNKEN))
        .text_color(color(theme::BRIGHT))
        .opacity(theme::DISABLED)
        .child(text)
}

/// The regions, with this one chosen.
pub fn regions(region: &str, window: &mut Window, cx: &mut App) -> Entity<Regions> {
    let mut regions: Vec<_> = REGIONS.map(SharedString::from).into();
    // Written by hand into the workspace.
    if !REGIONS.contains(&region) {
        regions.push(region.to_owned().into());
    }
    let row = regions.iter().position(|r| *r == region);
    let row = row.map(|row| IndexPath::default().row(row));
    cx.new(|cx| SelectState::new(SearchableVec::new(regions), row, window, cx).searchable(true))
}

pub fn region_list(
    state: &Entity<Regions>,
    name: &'static str,
    disabled: bool,
) -> impl IntoElement {
    let list = Select::new(state)
        .accessibility_label(name)
        .h(px(30.))
        .bg(color(theme::SUNKEN))
        .font_family(theme::MONO)
        .disabled(disabled);
    // It would take all the height there is.
    div().h(px(30.)).child(list)
}
