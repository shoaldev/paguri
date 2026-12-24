//! The form of an integration, and the window that waits for a login (005, contracts/window.md).

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::StyledExt as _;
use gpui_kit::component::WindowExt as _;
use gpui_kit::component::input::{InputEvent, InputState};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, AppContext as _, Context, Entity, FocusHandle, InteractiveElement as _,
    IntoElement, ParentElement as _, Render, SharedString, Styled as _, Subscription, WeakEntity,
    Window, div, px,
};
use paguri_core::integration::{Integration, check_alias, clean_start_url};
use paguri_service::{Code, Command, Error, Kind};

use crate::assets::Icon;
use crate::fields::{Regions, field, fixed, input, region_list, regions};
use crate::theme::{self, TextSize as _, color};
use crate::widgets::{button, on_click, quiet_button, turning};
use crate::window::MainWindow;

pub struct Form {
    view: WeakEntity<MainWindow>,
    /// None: a new one.
    editing: Option<Integration>,
    pub(crate) alias: Entity<InputState>,
    url: Entity<InputState>,
    region: Entity<Regions>,
    pub(crate) wrong_alias: Option<SharedString>,
    pub(crate) wrong_url: Option<SharedString>,
    pub(crate) problem: Option<SharedString>,
    /// AWS is asked whether it knows the address.
    pub(crate) busy: bool,
    cancel: FocusHandle,
    submit: FocusHandle,
    _changes: [Subscription; 2],
}

impl Form {
    fn new(
        view: WeakEntity<MainWindow>,
        editing: Option<Integration>,
        default_region: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let (alias, url, region) = match &editing {
            Some(i) => (i.alias.clone(), i.start_url.clone(), i.region.as_str()),
            None => (String::new(), String::new(), default_region),
        };
        let alias = cx.new(|cx| InputState::new(window, cx).default_value(alias));
        let url = cx.new(|cx| {
            InputState::new(window, cx)
                .default_value(url)
                .placeholder("https://example.awsapps.com/start")
        });
        let region = regions(region, window, cx);
        let changes = [
            cx.subscribe(&alias, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.wrong_alias = None;
                    cx.notify();
                }
            }),
            cx.subscribe(&url, |this, _, event, cx| {
                if matches!(event, InputEvent::Change) {
                    this.wrong_url = None;
                    cx.notify();
                }
            }),
        ];
        Self {
            view,
            editing,
            alias,
            url,
            region,
            wrong_alias: None,
            wrong_url: None,
            problem: None,
            busy: false,
            cancel: cx.focus_handle().tab_stop(true),
            submit: cx.focus_handle().tab_stop(true),
            _changes: changes,
        }
    }

    fn submit(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.busy {
            return;
        }
        let sentence = |error| SharedString::from(format!("{error}."));
        let alias = self.alias.read(cx).value().trim().to_owned();
        let start_url = self.url.read(cx).value().to_string();
        self.problem = None;
        self.wrong_alias = check_alias(&alias).err().map(sentence);
        self.wrong_url = clean_start_url(&start_url).err().map(sentence);
        cx.notify();
        if self.wrong_alias.is_some() || self.wrong_url.is_some() {
            return;
        }
        let region = self.region.read(cx).selected_value();
        let region = region.map(ToString::to_string).unwrap_or_default();
        let command = match &self.editing {
            Some(integration) => Command::RenameIntegration {
                integration: integration.id(),
                alias,
            },
            None => Command::AddIntegration {
                alias,
                start_url,
                region,
            },
        };
        self.busy = self.editing.is_none();
        let done = !self.busy;
        let _ = self.view.update(cx, |view, cx| {
            view.send(command);
            if done {
                view.close_form(window, cx);
            }
        });
    }

    /// Nothing was added; what was typed stays.
    pub(crate) fn failed(&mut self, error: &Error, cx: &mut Context<Self>) {
        self.busy = false;
        if error.kind() == Kind::WrongInput {
            let text = "No portal at this address. Check the URL and the region.";
            self.wrong_url = Some(text.into());
        } else {
            self.problem = Some(format!("{error}.").into());
        }
        cx.notify();
    }
}

impl Render for Form {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let locked = self.busy || self.editing.is_some();
        let form = cx.entity();
        let submit = on_click(move |window, cx| form.update(cx, |f, cx| f.submit(window, cx)));
        let view = self.view.clone();
        let cancel = on_click(move |window, cx| {
            let _ = view.update(cx, |v, cx| v.cancel_form(window, cx));
        });
        let name = match (&self.editing, self.busy) {
            (Some(_), _) => "Save",
            (None, true) => "Checking the address",
            (None, false) => "Add integration",
        };
        let alias = input(&self.alias, "Alias", self.wrong_alias.is_some()).disabled(self.busy);
        let url = input(&self.url, "Portal Url", self.wrong_url.is_some()).disabled(locked);
        let url = url.font_family(theme::MONO).text_px(12.);
        div()
            .id("integration-form")
            .mt(px(12.))
            .flex()
            .flex_col()
            .child(field(
                "Integration type",
                fixed("AWS Single Sign-On"),
                None,
                None,
            ))
            .child(field("Alias *", alias, self.wrong_alias.as_ref(), None))
            .child(field("Portal Url *", url, self.wrong_url.as_ref(), None))
            .child(field(
                "Aws Region",
                region_list(&self.region, "Aws Region", locked),
                None,
                Some("Where SSO is set up, not where you work."),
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
                            .when(self.busy, |b| {
                                b.opacity(theme::DISABLED).child(turning(
                                    Icon::Loading,
                                    14.,
                                    theme::SUNKEN,
                                ))
                            })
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
    pub(crate) fn open_form(
        &mut self,
        editing: Option<Integration>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        // Closed here, or it would take the focus from the form.
        self.close_menu(window, cx);
        if self.form.is_some() {
            return;
        }
        let title = match editing {
            Some(_) => "Edit Integration",
            None => "Add New Integration",
        };
        let region = self.snapshot.as_ref().map(|s| s.default_region.clone());
        let region = region.unwrap_or_default();
        let view = cx.weak_entity();
        let form = cx.new(|cx| Form::new(view.clone(), editing, &region, window, cx));
        let shown = form.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            let (view, form) = (view.clone(), shown.clone());
            dialog
                // Plain text, or the dialog has no name for a screen reader.
                .title(title)
                .text_color(color(theme::BRIGHT))
                .w(px(432.))
                // A click beside it would throw away what was typed.
                .overlay_closable(false)
                .on_ok(move |_, window, cx| {
                    let on_cancel = form.read(cx).cancel.is_focused(window);
                    let view = form.read(cx).view.clone();
                    if on_cancel {
                        let _ = view.update(cx, |v, cx| v.cancel_form(window, cx));
                    } else {
                        form.update(cx, |f, cx| f.submit(window, cx));
                    }
                    false
                })
                .on_cancel(move |_, window, cx| {
                    let _ = view.update(cx, |v, cx| v.cancel_form(window, cx));
                    false
                })
                .child(shown.clone())
        });
        let alias = form.read(cx).alias.clone();
        alias.update(cx, |alias, cx| alias.focus(window, cx));
        self.form = Some((id, form));
    }

    pub(crate) fn close_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some((id, _)) = self.form.take() {
            window.close_dialog_by_id(id, cx);
        }
    }

    fn cancel_form(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let busy = self.form.as_ref().is_some_and(|(_, f)| f.read(cx).busy);
        if busy {
            self.send(Command::CancelLogIn);
        }
        self.close_form(window, cx);
    }

    /// The login window is there while the service has a code.
    pub(crate) fn follow_login(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let login = self.snapshot.as_ref().and_then(|s| s.login.as_ref());
        let code = login.and_then(|l| l.code.clone());
        if self.waiting.as_ref().map(|(_, code)| code) == code.as_ref() {
            return;
        }
        if let Some((id, _)) = self.waiting.take() {
            window.close_dialog_by_id(id, cx);
        }
        let Some(code) = code else {
            return;
        };
        // It takes the place of the form that asked for it.
        if self.form.as_ref().is_some_and(|(_, f)| f.read(cx).busy) {
            self.close_form(window, cx);
        }
        self.close_menu(window, cx);
        open_page(&code, cx);
        let view = cx.weak_entity();
        let (again, cancel) = (cx.focus_handle(), cx.focus_handle());
        let (again, cancel) = (again.tab_stop(true), cancel.tab_stop(true));
        let shown = code.clone();
        let id = window.open_dialog(cx, move |dialog, _, _| {
            let give_up = {
                let view = view.clone();
                move |cx: &mut gpui_kit::App| {
                    let _ = view.update(cx, |v, _| v.send(Command::CancelLogIn));
                }
            };
            let (on_escape, on_enter) = (give_up.clone(), give_up.clone());
            let (page, page_again) = (shown.clone(), shown.clone());
            let (again_focused, cancel_focused) = (again.clone(), cancel.clone());
            let buttons = div()
                .mt(px(4.))
                .flex()
                .items_center()
                .gap(px(8.))
                .child(
                    button(
                        "open-again",
                        "Open the page again",
                        Some(Icon::WebConsole),
                        false,
                        on_click(move |_, cx| open_page(&page, cx)),
                    )
                    .test_support()
                    .track_focus(&again),
                )
                .child(
                    quiet_button("cancel", "Cancel", on_click(move |_, cx| give_up(cx)))
                        .test_support()
                        .track_focus(&cancel),
                );
            dialog
                .w(px(432.))
                .close_button(false)
                .overlay_closable(false)
                .on_ok(move |_, window, cx| {
                    if cancel_focused.is_focused(window) {
                        on_enter(cx);
                    } else if again_focused.is_focused(window) {
                        open_page(&page_again, cx);
                    }
                    false
                })
                // It goes when the service has cancelled.
                .on_cancel(move |_, _, cx| {
                    on_escape(cx);
                    false
                })
                .child(waiting(
                    "Finish the login in your browser",
                    "Check that the code on the AWS page is the same, then allow access.",
                    Some(&shown.code),
                    buttons,
                ))
        });
        self.waiting = Some((id, code));
    }
}

/// The address comes from AWS; nothing but a page is opened.
fn open_page(code: &Code, cx: &gpui_kit::App) {
    if code.url.starts_with("https://") {
        cx.open_url(&code.url);
    }
}

/// Paguri can only wait for the person.
pub fn waiting(
    title: &'static str,
    text: &'static str,
    code: Option<&str>,
    buttons: impl IntoElement,
) -> AnyElement {
    div()
        .id("log-in")
        .py(px(24.))
        .flex()
        .flex_col()
        .items_center()
        .gap(px(16.))
        .child(turning(Icon::Loading, 26., theme::PRIMARY))
        .child(
            div()
                .mt(px(8.))
                .text_px(16.)
                .font_semibold()
                .text_color(color(theme::BRIGHT))
                .child(title),
        )
        .child(
            div()
                .w(px(if code.is_some() { 290. } else { 320. }))
                .text_center()
                .line_height(px(20.))
                .text_color(color(theme::MUTED))
                .child(text),
        )
        .children(code.map(|code| {
            div()
                .px(px(16.))
                .py(px(8.))
                .rounded(px(6.))
                .bg(color(theme::SUNKEN))
                .font_family(theme::MONO)
                .text_px(20.)
                .text_color(color(theme::BRIGHT))
                .child(code.to_owned())
        }))
        .child(buttons)
        .test_support()
        .into_any_element()
}
