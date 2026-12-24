//! The form of a session that the person makes themselves (007 and 012, contracts/window.md).

use std::collections::HashSet;

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::component::select::SelectEvent;
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, AppContext as _, Context, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Render, SharedString,
    StatefulInteractiveElement as _, Styled as _, Subscription, WeakEntity, Window, div, px,
};
use paguri_core::address::clean_url;
use paguri_core::keys::{AccessKeys, check_key_id, check_secret};
use paguri_core::list::full_name;
use paguri_core::profile::ProfileName;
use paguri_core::session::{
    Access, Assumer, Draft, Session, SessionId, SessionKind, account_of, check_alias,
    check_mfa_device, check_provider, check_role, check_session_name,
};
use paguri_service::{Command, Error, Passed, Snapshot};

use crate::assets::Icon;
use crate::fields::{
    Changed, Named, Names, Pick, Regions, field, input, name_list, names, region_list, regions,
};
use crate::messages::{self, Message, StartsFrom};
use crate::theme::{self, TextSize as _, color};
use crate::widgets::{button, on_click, quiet_button, turning};
use crate::window::MainWindow;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Method {
    User,
    Chained,
    Federated,
}

impl Method {
    const ALL: [(Self, &'static str); 3] = [
        (Self::User, "AWS IAM User"),
        (Self::Chained, "AWS IAM Role Chained"),
        (Self::Federated, "AWS IAM Role Federated"),
    ];

    fn of(access: &Access) -> Self {
        match access {
            Access::User { .. } => Self::User,
            Access::Chained { .. } => Self::Chained,
            Access::Federated { .. } => Self::Federated,
        }
    }
}

/// A line that says itself what is wrong with it. The others are a `Pick`.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Line {
    Alias,
    Role,
    Provider,
    Name,
    Assumer,
    Device,
    KeyId,
    Secret,
}

enum Test {
    Runs,
    Said(Message),
}

pub struct SessionForm {
    view: WeakEntity<MainWindow>,
    /// None: a new one.
    editing: Option<SessionId>,
    method: Entity<Names<Method>>,
    profile: Entity<Pick>,
    alias: Entity<InputState>,
    region: Entity<Regions>,
    role: Entity<InputState>,
    url: Entity<Pick>,
    provider: Entity<InputState>,
    name: Entity<InputState>,
    assumer: Entity<Names<Assumer>>,
    device: Entity<InputState>,
    /// Hidden, and never filled in by Paguri.
    key_id: Entity<InputState>,
    secret: Entity<InputState>,
    wrong: Vec<(Line, SharedString)>,
    problem: Option<SharedString>,
    test: Option<Test>,
    /// Until the service has answered.
    sent: bool,
    cancel: FocusHandle,
    submit: FocusHandle,
    try_it: FocusHandle,
    _changes: Vec<Subscription>,
}

/// What the form shows for a session. None for one that comes with a sync.
fn filled_in(snapshot: &Snapshot, session: &Session) -> Option<Draft> {
    let access = match &session.kind {
        SessionKind::SingleSignOn { .. } => return None,
        SessionKind::Federated {
            address,
            role_arn,
            provider_arn,
        } => {
            let mut addresses = snapshot.addresses.iter();
            let (address, _) = addresses.find(|(a, _)| a.id() == *address)?;
            Access::Federated {
                url: address.url().into(),
                role_arn: role_arn.clone(),
                provider_arn: provider_arn.clone(),
            }
        }
        SessionKind::IamRoleChained {
            assumer,
            role_arn,
            role_session_name,
        } => Access::Chained {
            assumer: assumer.clone(),
            role_arn: role_arn.clone(),
            role_session_name: role_session_name.clone().unwrap_or_default(),
        },
        SessionKind::IamUser { mfa_device } => Access::User {
            mfa_device: mfa_device.clone().unwrap_or_default(),
        },
    };
    Some(Draft {
        alias: session.alias.clone(),
        profile: session.profile.clone(),
        region: session.region.clone(),
        access,
    })
}

/// What a chained session can start from. Those with one name also say their account, or region.
fn assumers(snapshot: &Snapshot) -> Vec<Named<Assumer>> {
    let (mut once, mut twice) = (HashSet::new(), HashSet::new());
    let sessions = snapshot.sessions.iter().map(|(session, _)| session);
    let all: Vec<_> = sessions
        .filter_map(|s| Some((s, Assumer::of(s)?, full_name(s))))
        .collect();
    for (.., name) in &all {
        if !once.insert(name) {
            twice.insert(name);
        }
    }
    let named = |(session, value, name): &(&Session, Assumer, String)| {
        let more = match &session.kind {
            _ if !twice.contains(name) => None,
            SessionKind::SingleSignOn { account_id, .. } => Some(account_id.as_str()),
            SessionKind::Federated { role_arn, .. } => account_of(role_arn),
            _ => Some(session.region.as_str()),
        };
        let title = match more {
            Some(more) => format!("{name} · {more}"),
            None => name.clone(),
        };
        Named {
            title: title.into(),
            value: value.clone(),
        }
    };
    all.iter().map(named).collect()
}

impl SessionForm {
    fn new(
        view: WeakEntity<MainWindow>,
        editing: Option<SessionId>,
        first: Draft,
        profiles: Vec<ProfileName>,
        snapshot: &Snapshot,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let methods = Method::ALL.map(|(value, title)| Named {
            title: title.into(),
            value,
        });
        let method = Method::of(&first.access);
        let method = names(methods.into(), Some(&method), false, window, cx);
        let [mut role, mut url, mut provider, mut name, mut device] = [const { String::new() }; 5];
        let mut chosen = None;
        match first.access {
            Access::Federated {
                url: of_page,
                role_arn,
                provider_arn,
            } => (url, role, provider) = (of_page, role_arn, provider_arn),
            Access::Chained {
                assumer,
                role_arn,
                role_session_name,
            } => (chosen, role, name) = (Some(assumer), role_arn, role_session_name),
            Access::User { mfa_device } => device = mfa_device,
        }
        let profile = Pick::profile("Named profile", profiles, &first.profile, window, cx);
        let region = regions(&first.region, window, cx);
        let addresses = snapshot.addresses.iter();
        let addresses = addresses.map(|(a, _)| a.url().to_owned().into()).collect();
        let url = Pick::address(addresses, &url, window, cx);
        let assumer = names(assumers(snapshot), chosen.as_ref(), true, window, cx);
        let mut text = |value: String, placeholder: &'static str| {
            cx.new(|cx| {
                let input = InputState::new(window, cx).default_value(value);
                input.placeholder(placeholder)
            })
        };
        let alias = text(first.alias, "");
        let role = text(role, "");
        let provider = text(provider, "");
        let name = text(name, "Optional");
        let device = text(device, "Optional · ARN or serial number");
        let [key_id, secret] =
            [(); 2].map(|()| cx.new(|cx| InputState::new(window, cx).masked(true)));
        let mut changes: Vec<_> = [
            (&alias, Line::Alias),
            (&role, Line::Role),
            (&provider, Line::Provider),
            (&name, Line::Name),
            (&device, Line::Device),
            (&key_id, Line::KeyId),
            (&secret, Line::Secret),
        ]
        .map(|(input, line)| {
            cx.subscribe(input, move |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.changed(Some(line), cx);
                }
            })
        })
        .into();
        changes.extend([
            cx.subscribe(&profile, |this, _, _: &Changed, cx| this.changed(None, cx)),
            cx.subscribe(&url, |this, _, _: &Changed, cx| this.changed(None, cx)),
            cx.subscribe(&region, |this, _, _: &SelectEvent<_>, cx| {
                this.changed(None, cx);
            }),
            cx.subscribe(&method, |this, _, _: &SelectEvent<_>, cx| {
                this.wrong.clear();
                this.problem = None;
                this.changed(None, cx);
            }),
            cx.subscribe(&assumer, |this, _, _: &SelectEvent<_>, cx| {
                this.changed(Some(Line::Assumer), cx);
            }),
        ]);
        Self {
            view,
            editing,
            method,
            profile,
            alias,
            region,
            role,
            url,
            provider,
            name,
            assumer,
            device,
            key_id,
            secret,
            wrong: Vec::new(),
            problem: None,
            test: None,
            sent: false,
            cancel: cx.focus_handle().tab_stop(true),
            submit: cx.focus_handle().tab_stop(true),
            try_it: cx.focus_handle().tab_stop(true),
            _changes: changes,
        }
    }

    fn method(&self, cx: &App) -> Method {
        let chosen = self.method.read(cx).selected_value();
        chosen.copied().unwrap_or(Method::Federated)
    }

    /// What was said about it is not true any more.
    fn changed(&mut self, line: Option<Line>, cx: &mut Context<Self>) {
        self.wrong.retain(|(wrong, _)| Some(*wrong) != line);
        self.end_test(cx);
        cx.notify();
    }

    fn end_test(&mut self, cx: &mut Context<Self>) {
        if matches!(self.test.take(), Some(Test::Runs)) {
            let _ = self.view.update(cx, |v, _| v.send(Command::CancelTest));
        }
    }

    fn wrong_in(&self, line: Line, cx: &App) -> Option<SharedString> {
        let mut wrong = self.wrong.iter();
        let wrong = wrong.find(|(l, _)| *l == line).map(|(_, text)| text);
        match line {
            Line::Provider => wrong.cloned().or_else(|| self.other_account(cx)),
            _ => wrong.cloned(),
        }
    }

    /// Both are complete and do not belong together.
    fn other_account(&self, cx: &App) -> Option<SharedString> {
        let (role, provider) = (self.role.read(cx).value(), self.provider.read(cx).value());
        let (role, provider) = (role.trim(), provider.trim());
        check_role(role).and(check_provider(provider)).ok()?;
        let account = account_of(role)?;
        (account_of(provider) != Some(account)).then(|| {
            format!("The role is in account {account}. Both must be in the same account.").into()
        })
    }

    /// None: something is wrong, and is said. The first of it gets the focus.
    fn read(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Option<(Draft, Option<AccessKeys>)> {
        let method = self.method(cx);
        let typed = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        let (alias, role_arn) = (typed(&self.alias), typed(&self.role));
        let (provider_arn, name) = (typed(&self.provider), typed(&self.name));
        let device = typed(&self.device);
        let (key_id, secret) = (typed(&self.key_id), typed(&self.secret));
        let assumer = self.assumer.read(cx).selected_value().cloned();
        let profile = ProfileName::new(self.profile.read(cx).value(cx));
        let url = clean_url(&self.url.read(cx).value(cx));

        let optional = |text: &str, check: fn(&str) -> paguri_core::Result<()>| match text {
            "" => Ok(()),
            text => check(text),
        };
        let kept = self.editing.is_some() && key_id.is_empty() && secret.is_empty();
        let mut checks = vec![(Line::Alias, check_alias(&alias))];
        match method {
            Method::Federated => checks.extend([
                (Line::Role, check_role(&role_arn)),
                (Line::Provider, check_provider(&provider_arn)),
            ]),
            Method::Chained => {
                let choose = paguri_core::Error::WrongInput("Choose the session it starts from");
                checks.extend([
                    (Line::Role, check_role(&role_arn)),
                    (Line::Name, optional(&name, check_session_name)),
                    (Line::Assumer, assumer.as_ref().map(drop).ok_or(choose)),
                ]);
            }
            Method::User => {
                checks.push((Line::Device, optional(&device, check_mfa_device)));
                if !kept {
                    checks.push((Line::KeyId, check_key_id(&key_id)));
                    checks.push((Line::Secret, check_secret(&secret)));
                }
            }
        }
        let sentence = |error| SharedString::from(format!("{error}."));
        let wrong = checks.into_iter();
        let wrong = wrong.filter_map(|(line, check)| Some((line, sentence(check.err()?))));
        self.wrong = wrong.collect();
        self.problem = None;
        for (pick, wrong) in [
            (&self.profile, profile.as_ref().err().cloned()),
            (&self.url, url.as_ref().err().cloned()),
        ] {
            pick.update(cx, |pick, cx| {
                pick.wrong = wrong.map(sentence);
                cx.notify();
            });
        }
        cx.notify();

        let wrong = |line| self.wrong_in(line, cx).is_some();
        let text = |line, input: &Entity<InputState>| (wrong(line), input.focus_handle(cx));
        // In the order of the form.
        let mut lines = vec![
            (profile.is_err(), self.profile.read(cx).focus_handle(cx)),
            text(Line::Alias, &self.alias),
        ];
        match method {
            Method::Federated => lines.extend([
                text(Line::Role, &self.role),
                (url.is_err(), self.url.read(cx).focus_handle(cx)),
                text(Line::Provider, &self.provider),
            ]),
            Method::Chained => lines.extend([
                text(Line::Role, &self.role),
                text(Line::Name, &self.name),
                (wrong(Line::Assumer), self.assumer.focus_handle(cx)),
            ]),
            Method::User => lines.extend([
                text(Line::Device, &self.device),
                text(Line::KeyId, &self.key_id),
                text(Line::Secret, &self.secret),
            ]),
        }
        if let Some((_, focus)) = lines.iter().find(|(wrong, _)| *wrong) {
            window.focus(focus, cx);
            return None;
        }
        let access = match method {
            Method::Federated => Access::Federated {
                url: url.ok()?,
                role_arn,
                provider_arn,
            },
            Method::Chained => Access::Chained {
                assumer: assumer?,
                role_arn,
                role_session_name: name,
            },
            Method::User => Access::User { mfa_device: device },
        };
        let keys = match method {
            Method::User if !kept => Some(AccessKeys::new(&key_id, &secret).ok()?),
            _ => None,
        };
        let region = self.region.read(cx).selected_value();
        let draft = Draft {
            alias,
            profile: profile.ok()?,
            region: region.map(ToString::to_string).unwrap_or_default(),
            access,
        };
        Some((draft, keys))
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sent {
            return;
        }
        let Some((draft, keys)) = self.read(window, cx) else {
            return;
        };
        self.end_test(cx);
        self.sent = true;
        let command = match self.editing {
            Some(session) => Command::EditSession {
                session,
                draft,
                keys,
            },
            None => Command::CreateSession { draft, keys },
        };
        let _ = self.view.update(cx, |v, _| v.send(command));
    }

    fn try_credentials(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sent || matches!(self.test, Some(Test::Runs)) {
            return;
        }
        self.test = None;
        let (Some((draft, keys)), Some(session)) = (self.read(window, cx), self.editing) else {
            return;
        };
        self.test = Some(Test::Runs);
        let command = Command::TestSession {
            session,
            draft,
            keys,
        };
        let _ = self.view.update(cx, |v, _| v.send(command));
    }

    /// None: none is chosen, or another access method.
    pub(crate) fn assumer(&self, cx: &App) -> Option<Assumer> {
        let chosen = self.assumer.read(cx).selected_value().cloned();
        chosen.filter(|_| self.method(cx) == Method::Chained)
    }

    pub(crate) fn tested(
        &mut self,
        session: SessionId,
        result: &Result<Passed, Error>,
        assumer: Option<&StartsFrom>,
        cx: &mut Context<Self>,
    ) {
        if self.editing != Some(session) || !matches!(self.test, Some(Test::Runs)) {
            return;
        }
        let alias = self.alias.read(cx).value();
        let message = messages::tested(alias.trim(), assumer, result);
        self.test = Some(Test::Said(message));
        cx.notify();
    }

    /// What was typed stays.
    pub(crate) fn failed(&mut self, error: &Error, cx: &mut Context<Self>) {
        self.sent = false;
        self.problem = Some(format!("{error}.").into());
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn wrong(&self, cx: &App) -> [Option<SharedString>; 5] {
        [
            self.profile.read(cx).wrong.clone(),
            self.wrong_in(Line::Alias, cx),
            self.wrong_in(Line::Role, cx),
            self.url.read(cx).wrong.clone(),
            self.wrong_in(Line::Provider, cx),
        ]
    }

    /// All that the form itself found.
    #[cfg(test)]
    pub(crate) fn said(&self) -> Vec<SharedString> {
        self.wrong.iter().map(|(_, text)| text.clone()).collect()
    }

    #[cfg(test)]
    pub(crate) fn problem(&self) -> Option<SharedString> {
        self.problem.clone()
    }

    fn text_line(
        &self,
        line: Line,
        state: &Entity<InputState>,
        name: &'static str,
        hint: Option<&'static str>,
        cx: &App,
    ) -> AnyElement {
        let wrong = self.wrong_in(line, cx);
        let is_arn = matches!(line, Line::Role | Line::Provider | Line::Device)
            && !state.read(cx).value().is_empty();
        let shown = input(state, name, wrong.is_some())
            .when(is_arn, |i| i.font_family(theme::MONO).text_px(10.5));
        field(name, shown, wrong.as_ref(), hint).into_any_element()
    }

    /// Those that follow the access method.
    fn lines(&self, cx: &App) -> Vec<AnyElement> {
        let text = |line, state, name| self.text_line(line, state, name, None, cx);
        match self.method(cx) {
            Method::Federated => vec![
                text(Line::Role, &self.role, "Role ARN"),
                self.url.clone().into_any_element(),
                text(Line::Provider, &self.provider, "Identity Provider"),
            ],
            Method::Chained => {
                let wrong = self.wrong_in(Line::Assumer, cx);
                let name = "Assumer Session";
                let nothing = "No session to start from";
                let list = name_list(&self.assumer, name, nothing, wrong.is_some());
                vec![
                    text(Line::Role, &self.role, "Role ARN"),
                    text(Line::Name, &self.name, "Role Session Name"),
                    field(name, list, wrong.as_ref(), None).into_any_element(),
                ]
            }
            Method::User => {
                let hint = self.editing.map(|_| "Leave empty to keep the saved keys");
                let secret = (Line::Secret, &self.secret, "Secret Access Key");
                vec![
                    text(Line::Device, &self.device, "Mfa Device"),
                    text(Line::KeyId, &self.key_id, "Access Key ID"),
                    self.text_line(secret.0, secret.1, secret.2, hint, cx),
                ]
            }
        }
    }
}

impl Render for SessionForm {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let form = cx.entity();
        let submit = on_click(move |window, cx| form.update(cx, |f, cx| f.submit(window, cx)));
        let view = self.view.clone();
        let cancel = on_click(move |window, cx| {
            let _ = view.update(cx, |v, cx| v.close_session_form(window, cx));
        });
        let name = match self.editing {
            Some(_) => "Edit Session",
            None => "Create Session",
        };
        let method = name_list(&self.method, "Access method", "", false);
        let region = region_list(&self.region, "Region", false);
        let said = match &self.test {
            Some(Test::Said(message)) => Some(
                div()
                    .id("test-result")
                    .aria_label(format!("{}. {}", message.title, message.text))
                    .mb(px(12.))
                    .border_1()
                    .border_color(color(theme::BORDER_STRONG))
                    .rounded(px(6.))
                    .overflow_hidden()
                    .bg(color(theme::ELEVATED))
                    .child(messages::card(message, None::<AnyElement>))
                    .test_support(),
            ),
            _ => None,
        };
        let runs = matches!(self.test, Some(Test::Runs));
        let form = cx.entity();
        let try_it =
            on_click(move |window, cx| form.update(cx, |f, cx| f.try_credentials(window, cx)));
        let try_it = button(
            "test",
            "Test credentials",
            None,
            false,
            try_it.filter(|_| !runs),
        )
        .when(runs, |b| {
            b.child(turning(Icon::Loading, 14., theme::BRIGHT))
        })
        .test_support()
        .track_focus(&self.try_it);
        div()
            .id("session-form")
            .mt(px(12.))
            .flex()
            .flex_col()
            .when(self.editing.is_none(), |d| {
                d.child(field("Access method", method, None, None))
            })
            .child(self.profile.clone())
            .child(self.text_line(Line::Alias, &self.alias, "Session Alias", None, cx))
            .child(field("Region", region, None, None))
            .children(self.lines(cx))
            .children(self.problem.clone().map(|problem| {
                div()
                    .mb(px(12.))
                    .text_px(12.)
                    .line_height(px(17.))
                    .text_color(color(theme::RED))
                    .child(problem)
            }))
            .children(said)
            .child(
                div()
                    .mt(px(12.))
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(
                        button("submit", name, None, true, submit)
                            .test_support()
                            .track_focus(&self.submit),
                    )
                    .child(
                        quiet_button("cancel", "Cancel", cancel)
                            .test_support()
                            .track_focus(&self.cancel),
                    )
                    .when(self.editing.is_some(), |d| {
                        d.child(div().flex_1()).child(try_it)
                    }),
            )
            .test_support()
    }
}

impl MainWindow {
    /// None: a new one.
    pub(crate) fn open_session_form(
        &mut self,
        editing: Option<SessionId>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let access = Access::Federated {
            url: String::new(),
            role_arn: String::new(),
            provider_arn: String::new(),
        };
        self.open_session_form_with(editing, access, window, cx);
    }

    /// A new one that starts from this one.
    pub(crate) fn create_chained(
        &mut self,
        assumer: SessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let assumer = self.session(assumer).and_then(|(s, _)| Assumer::of(s));
        if let Some(assumer) = assumer {
            let access = Access::Chained {
                assumer,
                role_arn: String::new(),
                role_session_name: String::new(),
            };
            self.open_session_form_with(None, access, window, cx);
        }
    }

    /// `access`: for a new one.
    fn open_session_form_with(
        &mut self,
        editing: Option<SessionId>,
        access: Access,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Closed here, or it would take the focus from the form.
        self.close_menu(window, cx);
        let Some(snapshot) = self
            .snapshot
            .as_ref()
            .filter(|_| self.session_form.is_none())
        else {
            return;
        };
        let (title, first) = match editing {
            Some(id) => {
                let session = self.session(id);
                let Some(filled_in) = session.and_then(|(s, _)| filled_in(snapshot, s)) else {
                    return;
                };
                ("Edit session", filled_in)
            }
            None => {
                let first = Draft {
                    alias: String::new(),
                    profile: ProfileName::default(),
                    region: snapshot.default_region.clone(),
                    access,
                };
                ("Amazon AWS session", first)
            }
        };
        let profiles = self.profiles();
        let view = cx.weak_entity();
        let form = cx.new(|cx| {
            let view = view.clone();
            SessionForm::new(view, editing, first, profiles, snapshot, window, cx)
        });
        let shown = form.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            let (view, form) = (view.clone(), shown.clone());
            let close = move |window: &mut Window, cx: &mut App| {
                let _ = view.update(cx, |v, cx| v.close_session_form(window, cx));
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
                    if form.read(cx).cancel.is_focused(window) {
                        close(window, cx);
                    } else if form.read(cx).try_it.is_focused(window) {
                        form.update(cx, |f, cx| f.try_credentials(window, cx));
                    } else {
                        form.update(cx, |f, cx| f.submit(window, cx));
                    }
                    false
                })
                .on_cancel(move |_, window, cx| {
                    on_cancel(window, cx);
                    false
                })
                .child(shown.clone())
        });
        let first = form.read(cx).profile.read(cx).focus_handle(cx);
        window.focus(&first, cx);
        self.session_form = Some((id, form));
    }

    fn close_session_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((id, form)) = self.session_form.take() {
            if form.update(cx, |f, _| matches!(f.test.take(), Some(Test::Runs))) {
                self.send(Command::CancelTest);
            }
            window.close_dialog_by_id(id, cx);
        }
    }

    /// The session that was edited is gone.
    pub(crate) fn follow_session_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let form = self.session_form.as_ref();
        let editing = form.and_then(|(_, form)| form.read(cx).editing);
        if editing.is_some_and(|id| self.session(id).is_none()) {
            self.close_session_form(window, cx);
        }
    }

    pub(crate) fn session_saved(
        &mut self,
        id: SessionId,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let form = self.session_form.as_ref().map(|(_, form)| form.read(cx));
        if form.is_some_and(|f| f.sent && f.editing.is_none_or(|editing| editing == id)) {
            self.close_session_form(window, cx);
        }
    }
}
