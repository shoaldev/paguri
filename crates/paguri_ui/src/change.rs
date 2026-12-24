//! Another profile or region for a session, and the question about an entry that Paguri did not
//! write (006, contracts/window.md).

use std::path::{MAIN_SEPARATOR, Path};

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, Styled as _, StyledText,
    TextRun, WeakEntity, Window, div, font, px,
};
use paguri_core::aws_files::{ForeignFile, Question};
use paguri_core::profile::ProfileName;
use paguri_core::session::SessionId;
use paguri_core::workspace::Method;
use paguri_service::Command;

use crate::fields::{Pick, Regions, field, region_list, regions};
use crate::theme::{self, TextSize as _, color};
use crate::widgets::{button, on_click, quiet_button};
use crate::window::{Agree, MainWindow};

enum What {
    Profile(Entity<Pick>),
    Region(Entity<Regions>),
}

pub struct Change {
    view: WeakEntity<MainWindow>,
    session: SessionId,
    what: What,
    cancel: FocusHandle,
    submit: FocusHandle,
}

impl Change {
    fn new(
        view: WeakEntity<MainWindow>,
        session: SessionId,
        what: What,
        cx: &mut Context<Self>,
    ) -> Self {
        Self {
            view,
            session,
            what,
            cancel: cx.focus_handle().tab_stop(true),
            submit: cx.focus_handle().tab_stop(true),
        }
    }

    #[cfg(test)]
    pub(crate) fn wrong(&self, cx: &App) -> Option<gpui_kit::SharedString> {
        match &self.what {
            What::Profile(pick) => pick.read(cx).wrong.clone(),
            What::Region(_) => None,
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(view) = self.view.upgrade() else {
            return;
        };
        let Some((session, _)) = view.read(cx).session(self.session).cloned() else {
            return;
        };
        let command = match &self.what {
            What::Profile(pick) => match ProfileName::new(pick.read(cx).value(cx)) {
                Ok(profile) => (profile != session.profile).then_some(Command::UseProfile {
                    session: self.session,
                    profile,
                }),
                Err(error) => {
                    window.focus(&pick.read(cx).focus_handle(cx), cx);
                    return pick.update(cx, |pick, cx| {
                        pick.wrong = Some(format!("{error}.").into());
                        cx.notify();
                    });
                }
            },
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
        let (shown, hint) = match &self.what {
            What::Profile(pick) => (
                pick.clone().into_any_element(),
                "An active session restarts with the new profile.",
            ),
            What::Region(list) => {
                let list = region_list(list, "Region", false);
                (
                    field("Region", list, None, None).into_any_element(),
                    "An active session restarts in the new region.",
                )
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
            .child(shown)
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
        let chosen = session.profile.clone();
        let pick = Pick::profile("Named Profile", self.profiles(), &chosen, window, cx);
        let first = pick.read(cx).focus_handle(cx);
        let what = What::Profile(pick);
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
        let change = cx.new(|cx| Change::new(view.clone(), id, what, cx));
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

    pub(crate) fn close_question(
        &mut self,
        session: SessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if let Some(old) = self.questions.remove(&session) {
            window.close_dialog_by_id(old, cx);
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
        self.close_question(session, window, cx);
        let home = std::env::home_dir();
        let files = question.files.iter();
        let method = self.snapshot.as_ref().map(|s| s.method);
        let method = method.unwrap_or_default();
        let texts: Vec<_> = files.map(|f| texts(f, method, home.as_deref())).collect();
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
fn texts(file: &ForeignFile, method: Method, home: Option<&Path>) -> [Sentence; 2] {
    let path = short(&file.path, home);
    let what = match (method, file.config) {
        (Method::CredentialFile, true) => (
            "Tools read this profile in ",
            path,
            " first. Starting this session takes its role and Single Sign-On settings out; the \
             rest stays.",
        ),
        (Method::CredentialFile, false) => (
            "You already have this profile in ",
            path,
            ". Starting this session replaces it.",
        ),
        (Method::CredentialProcess, true) => (
            "You already have this profile in ",
            path,
            ". Starting this session takes its settings for keys, role, login and region out; \
             the rest stays.",
        ),
        (Method::CredentialProcess, false) => (
            "Tools read this profile in ",
            path,
            " first. Starting this session takes it out.",
        ),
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

    fn said(method: Method, config: bool, path: &str, copy: &str) -> [String; 2] {
        let file = ForeignFile {
            path: path.into(),
            copy: copy.into(),
            config,
        };
        let said = texts(&file, method, Some(Path::new("/home/me")));
        said.map(|(before, path, after)| {
            format!("{before}{path}{after}").replace(MAIN_SEPARATOR, "/")
        })
    }

    #[test]
    fn says_what_happens_to_each_file() {
        let path = "/home/me/.aws/credentials";
        let config = "/home/me/.aws/config";
        let tools_ask =
            |config, path| said(Method::CredentialProcess, config, path, "/x")[0].clone();
        assert_eq!(
            tools_ask(false, path),
            "Tools read this profile in ~/.aws/credentials first. Starting this session takes it \
             out."
        );
        assert_eq!(
            tools_ask(true, config),
            "You already have this profile in ~/.aws/config. Starting this session takes its \
             settings for keys, role, login and region out; the rest stays."
        );
        let said = |config, path, copy: &str| said(Method::CredentialFile, config, path, copy);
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
}
