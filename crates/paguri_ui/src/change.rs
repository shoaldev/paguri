//! Another profile or region for a session, and the question about an entry that Paguri did not
//! write (006, contracts/window.md).

use std::path::{MAIN_SEPARATOR, Path};

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::searchable_list::SearchableListItem;
use gpui_kit::component::select::{SearchableVec, Select, SelectEvent, SelectState};
use gpui_kit::component::{IndexPath, WindowExt as _};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString, Styled as _,
    StyledText, Subscription, TextRun, WeakEntity, Window, div, font, px,
};
use paguri_core::aws_files::{ForeignFile, Question};
use paguri_core::profile::ProfileName;
use paguri_core::session::SessionId;
use paguri_service::Command;

use crate::assets::{Icon, icon};
use crate::fields::{Regions, field, name_input, region_list, regions};
use crate::theme::{self, TextSize as _, color};
use crate::widgets::{button, on_click, quiet_button};
use crate::window::{Agree, MainWindow};

const NEW: &str = "Add a new named profile";

/// A line in the list of profiles. None: a new one.
#[derive(Clone)]
struct Choice(Option<ProfileName>);

impl SearchableListItem for Choice {
    type Value = Option<ProfileName>;

    fn title(&self) -> SharedString {
        let name = self.0.as_ref().map(|name| name.as_str().to_owned());
        name.map_or(NEW.into(), SharedString::from)
    }

    fn value(&self) -> &Self::Value {
        &self.0
    }

    /// A new one can always be added.
    fn matches(&self, query: &str) -> bool {
        self.0.is_none() || self.title().to_lowercase().contains(&query.to_lowercase())
    }

    fn render(&self, _: &mut Window, _: &mut App) -> impl IntoElement {
        let (shown, family) = match self.0 {
            Some(_) => (Icon::Account, theme::MONO),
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

type Profiles = SelectState<SearchableVec<Choice>>;

enum What {
    Profile {
        list: Entity<Profiles>,
        /// In place of the list when a new one is wanted.
        new: Option<Entity<InputState>>,
    },
    Region(Entity<Regions>),
}

pub struct Change {
    view: WeakEntity<MainWindow>,
    session: SessionId,
    what: What,
    pub(crate) wrong: Option<SharedString>,
    cancel: FocusHandle,
    submit: FocusHandle,
    _changes: Option<Subscription>,
}

impl Change {
    fn new(
        view: WeakEntity<MainWindow>,
        session: SessionId,
        what: What,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let changes = match &what {
            What::Profile { list, .. } => Some(cx.subscribe_in(list, window, Self::on_choice)),
            What::Region(_) => None,
        };
        Self {
            view,
            session,
            what,
            wrong: None,
            cancel: cx.focus_handle().tab_stop(true),
            submit: cx.focus_handle().tab_stop(true),
            _changes: changes,
        }
    }

    fn on_choice(
        &mut self,
        _: &Entity<Profiles>,
        event: &SelectEvent<SearchableVec<Choice>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let (SelectEvent::Confirm(Some(None)), What::Profile { new, .. }) = (event, &mut self.what)
        else {
            return;
        };
        let name = cx.new(|cx| InputState::new(window, cx).placeholder(NEW));
        name.update(cx, |name, cx| name.focus(window, cx));
        self._changes = Some(cx.subscribe(&name, |this, _, event, cx| {
            if matches!(event, InputEvent::Change) {
                this.wrong = None;
                cx.notify();
            }
        }));
        *new = Some(name);
        cx.notify();
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view.upgrade() else {
            return;
        };
        let Some((session, _)) = view.read(cx).session(self.session).cloned() else {
            return;
        };
        let command = match &self.what {
            What::Profile { list, new } => {
                let profile = match new {
                    Some(name) => ProfileName::new(name.read(cx).value().trim()),
                    None => {
                        let chosen = list.read(cx).selected_value().cloned().flatten();
                        Ok(chosen.unwrap_or_else(|| session.profile.clone()))
                    }
                };
                match profile {
                    Ok(profile) => (profile != session.profile).then_some(Command::UseProfile {
                        session: self.session,
                        profile,
                    }),
                    Err(error) => {
                        if let Some(name) = new {
                            name.update(cx, |name, cx| name.focus(window, cx));
                        }
                        self.wrong = Some(format!("{error}.").into());
                        return cx.notify();
                    }
                }
            }
            What::Region(list) => {
                let region = list.read(cx).selected_value().map(ToString::to_string);
                let region = region.filter(|region| *region != session.region);
                region.map(|region| {
                    let mut session = session;
                    session.region = region;
                    Command::ChangeSession(session)
                })
            }
        };
        view.update(cx, |view, cx| {
            if let Some(command) = command {
                view.send(command);
            }
            view.close_change(window, cx);
        });
    }
}

impl Render for Change {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let (label, shown, hint) = match &self.what {
            What::Profile { new, list } => {
                let label = "Named Profile";
                let shown = match new {
                    Some(name) => {
                        name_input(name, label, self.wrong.is_some(), cx).into_any_element()
                    }
                    None => {
                        let list = Select::new(list)
                            .accessibility_label(label)
                            .h(px(30.))
                            .bg(color(theme::SUNKEN))
                            .font_family(theme::MONO);
                        div().h(px(30.)).child(list).into_any_element()
                    }
                };
                let hint = "An active session restarts with the new profile.";
                (label, shown, hint)
            }
            What::Region(list) => {
                let shown = region_list(list, "Region", false).into_any_element();
                let hint = "An active session restarts in the new region.";
                ("Region", shown, hint)
            }
        };
        let change = cx.entity();
        let submit = on_click(move |window, cx| change.update(cx, |c, cx| c.submit(window, cx)));
        let view = self.view.clone();
        let cancel = on_click(move |window, cx| {
            let _ = view.update(cx, |v, cx| v.close_change(window, cx));
        });
        div()
            .id("change")
            .mt(px(12.))
            .flex()
            .flex_col()
            .child(field(label, shown, self.wrong.as_ref(), None))
            .child(
                div()
                    .text_px(12.)
                    .line_height(px(17.))
                    .text_color(color(theme::MUTED))
                    .child(hint),
            )
            .child(
                div()
                    .mt(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        button("submit", "Change", None, true, submit)
                            .test_support()
                            .track_focus(&self.submit),
                    )
                    .child(
                        quiet_button("cancel", "Cancel", cancel)
                            .test_support()
                            .track_focus(&self.cancel),
                    ),
            )
            .test_support()
    }
}

impl MainWindow {
    pub(crate) fn change_profile(
        &mut self,
        id: SessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((session, _)) = self.session(id) else {
            return;
        };
        let profiles = self.profiles();
        let row = profiles.iter().position(|p| *p == session.profile);
        let row = row.map(|row| IndexPath::default().row(row));
        let choices = profiles.into_iter().map(Some).chain([None]).map(Choice);
        let choices = SearchableVec::new(choices.collect::<Vec<_>>());
        let list = cx.new(|cx| SelectState::new(choices, row, window, cx).searchable(true));
        let first = list.focus_handle(cx);
        let what = What::Profile { list, new: None };
        self.open_change(id, "Change Named Profile", what, &first, window, cx);
    }

    pub(crate) fn change_region(
        &mut self,
        id: SessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((session, _)) = self.session(id) else {
            return;
        };
        let list = regions(&session.region, window, cx);
        let first = list.focus_handle(cx);
        self.open_change(id, "Change Region", What::Region(list), &first, window, cx);
    }

    fn open_change(
        &mut self,
        id: SessionId,
        title: &'static str,
        what: What,
        first: &FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Closed here, or it would take the focus from the dialog.
        self.close_menu(window, cx);
        self.close_change(window, cx);
        let view = cx.weak_entity();
        let change = cx.new(|cx| Change::new(view.clone(), id, what, window, cx));
        let shown = change.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            let (view, change) = (view.clone(), shown.clone());
            let close = move |window: &mut Window, cx: &mut App| {
                let _ = view.update(cx, |v, cx| v.close_change(window, cx));
            };
            let on_cancel = close.clone();
            dialog
                // Plain text, or the dialog has no name for a screen reader.
                .title(title)
                .text_color(color(theme::BRIGHT))
                .w(px(432.))
                // A click beside it would throw away what was typed.
                .overlay_closable(false)
                .on_ok(move |_, window, cx| {
                    if change.read(cx).cancel.is_focused(window) {
                        close(window, cx);
                    } else {
                        change.update(cx, |c, cx| c.submit(window, cx));
                    }
                    false
                })
                .on_cancel(move |_, window, cx| {
                    on_cancel(window, cx);
                    false
                })
                .child(shown.clone())
        });
        window.focus(first, cx);
        self.change = Some((id, change));
    }

    pub(crate) fn close_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((id, _)) = self.change.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    /// A session that went takes its dialog along.
    pub(crate) fn follow_change(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let session = self.change.as_ref().map(|(_, c)| c.read(cx).session);
        if session.is_some_and(|id| self.session(id).is_none()) {
            self.close_change(window, cx);
        }
    }

    pub(crate) fn ask_to_replace(
        &mut self,
        session: SessionId,
        profile: &ProfileName,
        question: Question,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(old) = self.questions.remove(&session) {
            window.close_dialog_by_id(old, cx);
        }
        let home = std::env::home_dir();
        let files = question.files.iter();
        let texts: Vec<_> = files.map(|f| texts(f, home.as_deref())).collect();
        let command = Command::Start {
            session,
            agreement: Some(question.agreement),
        };
        let title = format!("Replace {profile}?").into();
        let content = move || replaces(&texts);
        let id = self.ask(title, Agree::Replace, content, command, window, cx);
        self.questions.insert(session, id);
    }
}

/// What stands before a path, the path, and what comes after it.
type Sentence = (&'static str, String, &'static str);

/// What happens to the file, and where its copy goes.
fn texts(file: &ForeignFile, home: Option<&Path>) -> [Sentence; 2] {
    let path = short(&file.path, home);
    let what = if file.config {
        (
            "Tools read this profile in ",
            path,
            " first. Starting this session takes its role and Single Sign-On settings out; the \
             rest stays.",
        )
    } else {
        (
            "You already have this profile in ",
            path,
            ". Starting this session replaces it.",
        )
    };
    [what, ("A copy is kept in ", short(&file.copy, home), ".")]
}

fn short(path: &Path, home: Option<&Path>) -> String {
    match home.and_then(|home| path.strip_prefix(home).ok()) {
        Some(rest) => format!("~{MAIN_SEPARATOR}{}", rest.display()),
        None => path.display().to_string(),
    }
}

fn replaces(files: &[[Sentence; 2]]) -> AnyElement {
    let sentence = |(before, path, after): &Sentence, token| {
        let run = |text: &str, family, token| TextRun {
            len: text.len(),
            font: font(family),
            color: color(token),
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let runs = vec![
            run(before, theme::SANS, theme::MUTED),
            run(path, theme::MONO, token),
            run(after, theme::SANS, theme::MUTED),
        ];
        let text = format!("{before}{path}{after}");
        StyledText::new(text).with_runs(runs)
    };
    div()
        .flex()
        .flex_col()
        .gap(px(12.))
        .children(files.iter().enumerate().map(|(n, [what, copy])| {
            div()
                .when(n > 0, |d| d.mt(px(4.)))
                .child(
                    div()
                        .line_height(px(20.))
                        .child(sentence(what, theme::BRIGHT)),
                )
                .child(
                    div()
                        .mt(px(8.))
                        .text_px(12.)
                        .line_height(px(17.))
                        .child(sentence(copy, theme::MUTED)),
                )
        }))
        .into_any_element()
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::prelude::v1::test;

    fn said(config: bool, path: &str, copy: &str) -> [String; 2] {
        let file = ForeignFile {
            path: path.into(),
            copy: copy.into(),
            config,
        };
        let said = texts(&file, Some(Path::new("/home/me")));
        said.map(|(before, path, after)| {
            format!("{before}{path}{after}").replace(MAIN_SEPARATOR, "/")
        })
    }

    #[test]
    fn says_what_happens_to_each_file() {
        let path = "/home/me/.aws/credentials";
        assert_eq!(
            said(false, path, &format!("{path}.before-paguri")),
            [
                "You already have this profile in ~/.aws/credentials. Starting this session \
                 replaces it.",
                "A copy is kept in ~/.aws/credentials.before-paguri.",
            ]
        );
        assert_eq!(
            said(true, "/etc/aws/config", "/etc/aws/config.before-paguri"),
            [
                "Tools read this profile in /etc/aws/config first. Starting this session takes \
                 its role and Single Sign-On settings out; the rest stays.",
                "A copy is kept in /etc/aws/config.before-paguri.",
            ]
        );
    }

    #[test]
    fn only_the_home_folder_is_shortened() {
        let home = Some(Path::new("/home/me"));
        for path in ["/home/meg/x", "/x/home/me/x"] {
            assert_eq!(short(Path::new(path), home), path);
            assert_eq!(short(Path::new(path), None), path);
        }
    }

    #[test]
    fn a_new_profile_can_always_be_added() {
        let shop = Choice(ProfileName::new("Shop-prod").ok());
        assert!(shop.matches("SHOP") && !shop.matches("billing"));
        assert!(Choice(None).matches("billing"));
    }
}
