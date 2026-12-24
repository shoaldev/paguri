//! Lines of a form: a label, what is chosen or typed, and what is said below it.

use gpui_kit::component::IndexPath;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::input::{Input, InputEvent, InputState};
use gpui_kit::component::searchable_list::SearchableListItem;
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, EventEmitter, FocusHandle, Focusable as _, IntoElement,
    ParentElement as _, Render, SharedString, Styled, Subscription, Window, div, px,
};
use paguri_core::integration::REGIONS;
use paguri_core::profile::ProfileName;

use crate::assets::{Icon, icon};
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
                .text_right()
                .line_height(px(15.))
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

/// For a name that goes to a file, or an address: in the font of the files, but not its placeholder.
pub fn name_input(state: &Entity<InputState>, name: &'static str, wrong: bool, cx: &App) -> Input {
    let typed = !state.read(cx).value().is_empty();
    input(state, name, wrong).when(typed, |i| i.font_family(theme::MONO))
}

/// A line of a list that stands for something else than its text.
#[derive(Clone)]
pub struct Named<T> {
    pub title: SharedString,
    pub value: T,
}

impl<T: Clone + PartialEq> SearchableListItem for Named<T> {
    type Value = T;

    fn title(&self) -> SharedString {
        self.title.clone()
    }

    fn value(&self) -> &T {
        &self.value
    }
}

pub type Names<T> = SelectState<SearchableVec<Named<T>>>;

/// A list with this one chosen.
pub fn names<T: Clone + PartialEq + 'static>(
    all: Vec<Named<T>>,
    chosen: Option<&T>,
    searchable: bool,
    window: &mut Window,
    cx: &mut App,
) -> Entity<Names<T>> {
    let row = all.iter().position(|n| Some(&n.value) == chosen);
    let row = row.map(|row| IndexPath::default().row(row));
    let all = SearchableVec::new(all);
    cx.new(|cx| SelectState::new(all, row, window, cx).searchable(searchable))
}

/// `nothing`: said when there is nothing to choose from.
pub fn name_list<T: Clone + PartialEq + 'static>(
    state: &Entity<Names<T>>,
    name: &'static str,
    nothing: &'static str,
    wrong: bool,
) -> impl IntoElement {
    let list = Select::new(state)
        .accessibility_label(name)
        .placeholder(nothing)
        .h(px(30.))
        .text_px(13.)
        .bg(color(theme::SUNKEN))
        .when(wrong, |s| s.border_color(color(theme::RED)));
    // It would take all the height there is.
    div().h(px(30.)).child(list)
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

/// A line in a list that also takes something new.
#[derive(Clone)]
struct Choice {
    /// None: the new one.
    text: Option<SharedString>,
    kind: Kind,
}

/// What a list holds.
#[derive(Clone, Copy)]
struct Kind {
    add: &'static str,
    shown: Icon,
    size: f32,
}

impl SearchableListItem for Choice {
    type Value = Option<SharedString>;

    fn title(&self) -> SharedString {
        self.text.clone().unwrap_or(self.kind.add.into())
    }

    fn value(&self) -> &Self::Value {
        &self.text
    }

    /// A new one can always be added.
    fn matches(&self, query: &str) -> bool {
        self.text.is_none() || self.title().to_lowercase().contains(&query.to_lowercase())
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (shown, family) = match self.text {
            Some(_) => (self.kind.shown, theme::MONO),
            None => (Icon::Add, theme::SANS),
        };
        div()
            .flex()
            .items_center()
            .gap(px(8.))
            .min_w_0()
            .child(icon(shown, 16., theme::BRIGHT))
            .child(div().truncate().font_family(family).child(self.title()))
    }
}

type Choices = SelectState<SearchableVec<Choice>>;

/// A line of a form: one of a list, or a new one, which is typed in place of the list.
pub struct Pick {
    label: &'static str,
    kind: Kind,
    list: Entity<Choices>,
    typed: Entity<InputState>,
    /// Whether that is shown in place of the list.
    is_new: bool,
    /// Goes when something else is typed or chosen.
    pub wrong: Option<SharedString>,
    _changes: [Subscription; 2],
}

/// Something else was typed or chosen.
pub struct Changed;

impl EventEmitter<Changed> for Pick {}

impl Pick {
    pub fn profile(
        label: &'static str,
        all: Vec<ProfileName>,
        chosen: &ProfileName,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let kind = Kind {
            add: "Add a new named profile",
            shown: Icon::Account,
            size: 13.,
        };
        let all = all.iter().map(|p| p.to_string().into()).collect();
        cx.new(|cx| Self::new(label, kind, all, chosen.as_str(), window, cx))
    }

    pub fn address(
        all: Vec<SharedString>,
        chosen: &str,
        window: &mut Window,
        cx: &mut App,
    ) -> Entity<Self> {
        let kind = Kind {
            add: "Add a new identity provider url",
            shown: Icon::Link,
            size: 10.5,
        };
        cx.new(|cx| Self::new("SAML 2.0 Url", kind, all, chosen, window, cx))
    }

    fn new(
        label: &'static str,
        kind: Kind,
        all: Vec<SharedString>,
        chosen: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let none = all.is_empty();
        let row = all.iter().position(|text| *text == chosen);
        let row = row.map(|row| IndexPath::default().row(row));
        let choices = all.into_iter().map(Some).chain([None]);
        let choices = choices.map(|text| Choice { text, kind });
        let choices = SearchableVec::new(choices.collect::<Vec<_>>());
        let list = cx.new(|cx| SelectState::new(choices, row, window, cx).searchable(true));
        let on_choice = cx.subscribe_in(&list, window, Self::on_choice);
        let typed = cx.new(|cx| InputState::new(window, cx).placeholder(kind.add));
        let on_change = cx.subscribe(&typed, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.wrong = None;
                cx.emit(Changed);
                cx.notify();
            }
        });
        Self {
            label,
            kind,
            list,
            typed,
            // Nothing to choose from.
            is_new: none,
            wrong: None,
            _changes: [on_choice, on_change],
        }
    }

    fn on_choice(
        &mut self,
        _: &Entity<Choices>,
        event: &SelectEvent<SearchableVec<Choice>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let SelectEvent::Confirm(Some(chosen)) = event else {
            return;
        };
        self.wrong = None;
        if chosen.is_none() {
            self.is_new = true;
            self.typed.update(cx, |typed, cx| typed.focus(window, cx));
        }
        cx.emit(Changed);
        cx.notify();
    }

    /// Empty when nothing was typed or chosen.
    pub fn value(&self, cx: &App) -> SharedString {
        if self.is_new {
            return self.typed.read(cx).value().trim().to_owned().into();
        }
        let chosen = self.list.read(cx).selected_value();
        chosen.cloned().flatten().unwrap_or_default()
    }

    pub fn focus_handle(&self, cx: &App) -> FocusHandle {
        if self.is_new {
            self.typed.focus_handle(cx)
        } else {
            self.list.focus_handle(cx)
        }
    }
}

impl Render for Pick {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (label, size) = (self.label, self.kind.size);
        let shown = if self.is_new {
            let typed = !self.typed.read(cx).value().is_empty();
            name_input(&self.typed, label, self.wrong.is_some(), cx)
                .when(typed, |i| i.text_px(size))
                .into_any_element()
        } else {
            let list = Select::new(&self.list)
                .accessibility_label(label)
                .placeholder(self.kind.add)
                .h(px(30.))
                .bg(color(theme::SUNKEN))
                .text_px(size)
                .font_family(theme::MONO);
            // It would take all the height there is.
            div().h(px(30.)).child(list).into_any_element()
        };
        field(self.label, shown, self.wrong.as_ref(), None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    #[test]
    fn a_new_one_can_always_be_added() {
        let kind = Kind {
            add: "Add",
            shown: Icon::Account,
            size: 13.,
        };
        let choice = |text: Option<&'static str>| Choice {
            text: text.map(Into::into),
            kind,
        };
        let shop = choice(Some("Shop-prod"));
        assert!(shop.matches("SHOP") && !shop.matches("billing"));
        assert!(choice(None).matches("billing"));
    }
}
