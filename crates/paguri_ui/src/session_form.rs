//! The form of a session that the person makes themselves (012, contracts/window.md).

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    App, AppContext as _, Context, Entity, FocusHandle, Focusable as _, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription, WeakEntity,
    Window, div, px,
};
use paguri_core::address::clean_url;
use paguri_core::profile::ProfileName;
use paguri_core::session::{
    Federated, Session, SessionId, SessionKind, account_of, check_alias, check_provider, check_role,
};
use paguri_service::{Command, Error, Snapshot};

use crate::fields::{Pick, Regions, field, fixed, input, region_list, regions};
use crate::theme::{self, TextSize as _, color};
use crate::widgets::{button, on_click, quiet_button};
use crate::window::MainWindow;

pub struct SessionForm {
    view: WeakEntity<MainWindow>,
    /// None: a new one.
    editing: Option<SessionId>,
    profile: Entity<Pick>,
    alias: Entity<InputState>,
    region: Entity<Regions>,
    role: Entity<InputState>,
    url: Entity<Pick>,
    provider: Entity<InputState>,
    wrong_alias: Option<SharedString>,
    wrong_role: Option<SharedString>,
    wrong_provider: Option<SharedString>,
    problem: Option<SharedString>,
    /// Until the service has answered, with the sessions that there were.
    sent: Option<(Federated, Vec<SessionId>)>,
    cancel: FocusHandle,
    submit: FocusHandle,
    _changes: [Subscription; 3],
}

/// What the form shows for a session. None for one that is not federated.
fn filled_in(snapshot: &Snapshot, session: &Session) -> Option<Federated> {
    let SessionKind::Federated {
        address,
        role_arn,
        provider_arn,
    } = &session.kind
    else {
        return None;
    };
    let mut addresses = snapshot.addresses.iter();
    let (address, _) = addresses.find(|(a, _)| a.id() == *address)?;
    Some(Federated {
        alias: session.alias.clone(),
        profile: session.profile.clone(),
        region: session.region.clone(),
        url: address.url().into(),
        role_arn: role_arn.clone(),
        provider_arn: provider_arn.clone(),
    })
}

impl SessionForm {
    fn new(
        view: WeakEntity<MainWindow>,
        editing: Option<SessionId>,
        first: Federated,
        profiles: Vec<ProfileName>,
        addresses: Vec<SharedString>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let profile = Pick::profile("Named profile", profiles, &first.profile, window, cx);
        let region = regions(&first.region, window, cx);
        let url = Pick::address(addresses, &first.url, window, cx);
        let mut text =
            |value: String| cx.new(|cx| InputState::new(window, cx).default_value(value));
        let alias = text(first.alias);
        let role = text(first.role_arn);
        let provider = text(first.provider_arn);
        let changes = [
            cx.subscribe(&alias, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.wrong_alias = None;
                    cx.notify();
                }
            }),
            cx.subscribe(&role, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.wrong_role = None;
                    cx.notify();
                }
            }),
            cx.subscribe(&provider, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.wrong_provider = None;
                    cx.notify();
                }
            }),
        ];
        Self {
            view,
            editing,
            profile,
            alias,
            region,
            role,
            url,
            provider,
            wrong_alias: None,
            wrong_role: None,
            wrong_provider: None,
            problem: None,
            sent: None,
            cancel: cx.focus_handle().tab_stop(true),
            submit: cx.focus_handle().tab_stop(true),
            _changes: changes,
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

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.sent.is_some() {
            return;
        }
        let sentence = |error| SharedString::from(format!("{error}."));
        let typed = |input: &Entity<InputState>| input.read(cx).value().trim().to_owned();
        let (alias, role_arn) = (typed(&self.alias), typed(&self.role));
        let provider_arn = typed(&self.provider);
        let profile = ProfileName::new(self.profile.read(cx).value(cx));
        let url = clean_url(&self.url.read(cx).value(cx));
        self.problem = None;
        self.wrong_alias = check_alias(&alias).err().map(sentence);
        self.wrong_role = check_role(&role_arn).err().map(sentence);
        self.wrong_provider = check_provider(&provider_arn).err().map(sentence);
        let wrong_provider = self.wrong_provider.is_some() || self.other_account(cx).is_some();
        let wrong_fields = [
            (profile.is_err(), self.profile.read(cx).focus_handle(cx)),
            (self.wrong_alias.is_some(), self.alias.focus_handle(cx)),
            (self.wrong_role.is_some(), self.role.focus_handle(cx)),
            (url.is_err(), self.url.read(cx).focus_handle(cx)),
            (wrong_provider, self.provider.focus_handle(cx)),
        ];
        let first = wrong_fields.iter().find(|(wrong, _)| *wrong);
        if let Some((_, focus)) = first {
            window.focus(focus, cx);
        }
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
        let (None, Ok(profile), Ok(url)) = (first, profile, url) else {
            return;
        };
        let region = self.region.read(cx).selected_value();
        let new = Federated {
            alias,
            profile,
            region: region.map(ToString::to_string).unwrap_or_default(),
            url,
            role_arn,
            provider_arn,
        };
        let view = self.view.clone();
        let _ = view.update(cx, |view, cx| {
            let sessions = view.snapshot.iter().flat_map(|s| &s.sessions);
            let there: Vec<_> = sessions.map(|(s, _)| s.id()).collect();
            self.sent = Some((new.clone(), there));
            if self.is_done(view.snapshot.as_ref()) {
                // Nothing was changed.
                return view.close_session_form(window, cx);
            }
            view.send(match self.editing {
                Some(session) => Command::EditFederated { session, new },
                None => Command::AddFederated(new),
            });
        });
    }

    /// The service has what was sent, or the session is gone.
    fn is_done(&self, snapshot: Option<&Snapshot>) -> bool {
        let Some(snapshot) = snapshot else {
            return false;
        };
        let mut sessions = snapshot.sessions.iter().map(|(session, _)| session);
        if let Some(id) = self.editing
            && !sessions.clone().any(|s| s.id() == id)
        {
            return true;
        }
        self.sent.as_ref().is_some_and(|(new, there)| {
            sessions.any(|s| {
                let is = self
                    .editing
                    .map_or(!there.contains(&s.id()), |id| id == s.id());
                is && filled_in(snapshot, s).as_ref() == Some(new)
            })
        })
    }

    /// What was typed stays.
    pub(crate) fn failed(&mut self, error: &Error, cx: &mut Context<Self>) {
        self.sent = None;
        self.problem = Some(format!("{error}.").into());
        cx.notify();
    }

    #[cfg(test)]
    pub(crate) fn wrong(&self, cx: &App) -> [Option<SharedString>; 5] {
        [
            self.profile.read(cx).wrong.clone(),
            self.wrong_alias.clone(),
            self.wrong_role.clone(),
            self.url.read(cx).wrong.clone(),
            self.wrong_provider
                .clone()
                .or_else(|| self.other_account(cx)),
        ]
    }

    #[cfg(test)]
    pub(crate) fn problem(&self) -> Option<SharedString> {
        self.problem.clone()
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
        let wrong_provider = self.wrong_provider.clone();
        let wrong_provider = wrong_provider.or_else(|| self.other_account(cx));
        let long = |state, name, wrong| {
            input(state, name, wrong)
                .font_family(theme::MONO)
                .text_px(10.5)
        };
        let alias = input(&self.alias, "Session Alias", self.wrong_alias.is_some());
        let role = long(&self.role, "Role ARN", self.wrong_role.is_some());
        let provider = long(
            &self.provider,
            "Identity Provider",
            wrong_provider.is_some(),
        );
        let region = region_list(&self.region, "Region", false);
        div()
            .id("session-form")
            .mt(px(12.))
            .flex()
            .flex_col()
            .when(self.editing.is_none(), |d| {
                let method = fixed("AWS IAM Role Federated");
                d.child(field("Access method", method, None, None))
            })
            .child(self.profile.clone())
            .child(field(
                "Session Alias",
                alias,
                self.wrong_alias.as_ref(),
                None,
            ))
            .child(field("Region", region, None, None))
            .child(field("Role ARN", role, self.wrong_role.as_ref(), None))
            .child(self.url.clone())
            .child(field(
                "Identity Provider",
                provider,
                wrong_provider.as_ref(),
                None,
            ))
            .children(self.problem.clone().map(|problem| {
                div()
                    .mb(px(12.))
                    .text_px(12.)
                    .line_height(px(17.))
                    .text_color(color(theme::RED))
                    .child(problem)
            }))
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
                    ),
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
                let first = Federated {
                    alias: String::new(),
                    profile: ProfileName::default(),
                    region: snapshot.default_region.clone(),
                    url: String::new(),
                    role_arn: String::new(),
                    provider_arn: String::new(),
                };
                ("Amazon AWS session", first)
            }
        };
        let addresses = snapshot.addresses.iter();
        let addresses = addresses.map(|(a, _)| a.url().to_owned().into()).collect();
        let profiles = self.profiles();
        let view = cx.weak_entity();
        let form = cx.new(|cx| {
            let view = view.clone();
            SessionForm::new(view, editing, first, profiles, addresses, window, cx)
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
        if let Some((id, _)) = self.session_form.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    pub(crate) fn follow_session_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let form = self.session_form.as_ref();
        if form.is_some_and(|(_, f)| f.read(cx).is_done(self.snapshot.as_ref())) {
            self.close_session_form(window, cx);
        }
    }
}
