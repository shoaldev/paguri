//! The table of sessions and the menu of a row. Which rows it shows is decided in
//! `paguri_core::list`.

use gpui_kit::base::TestSupportExt as _;
use gpui_kit::component::menu::{PopupMenu, PopupMenuItem};
use gpui_kit::component::table::{Column as TableColumn, DataTable, TableDelegate, TableState};
use gpui_kit::component::tooltip::Tooltip;
use gpui_kit::component::{Icon as MenuIcon, Sizable as _, Size};
use gpui_kit::prelude::FluentBuilder as _;
use gpui_kit::{
    AnyElement, App, ClickEvent, Context, DismissEvent, Div, Entity, FocusHandle, Focusable as _,
    InteractiveElement as _, IntoElement, ParentElement as _, Pixels, Point, SharedString,
    Stateful, StatefulInteractiveElement as _, Styled as _, TextRun, WeakEntity, Window, anchored,
    deferred, div, font, point, px,
};
use paguri_core::list::{Column, Section, Sort};
use paguri_core::session::{Assumer, Session, SessionKind, State};

use crate::assets::{Icon, aws, icon};
use crate::theme::{self, TextSize as _, color};
use crate::widgets::{button, icon_button, on_click, pressable, turning};
use crate::window::{MainWindow, ShownMenu, pin_name, start_name};

/// Before the columns with a name: the icon.
const ICON: Pixels = px(50.);
/// After them: the dot, below the button for the columns.
const DOT: Pixels = px(44.);
const GAP: Pixels = px(10.);

/// Width of what a column shows, without the gap.
fn width(column: Column) -> Pixels {
    px(match column {
        Column::Session => 176.,
        Column::Role => 156.,
        Column::Provider => 146.,
        Column::Profile => 104.,
        Column::Region => 112.,
    })
}

pub struct Sessions {
    pub rows: Vec<(Session, State)>,
    pub sort: Option<Sort>,
    pub section: Section,
    pub search: SharedString,
    pub view: WeakEntity<MainWindow>,
}

pub fn state(
    sessions: Sessions,
    window: &mut Window,
    cx: &mut Context<TableState<Sessions>>,
) -> TableState<Sessions> {
    TableState::new(sessions, window, cx)
        .col_movable(false)
        .col_resizable(false)
        .col_selectable(false)
        .sortable(false)
        .loop_selection(false)
}

pub fn table(state: &Entity<TableState<Sessions>>) -> impl IntoElement {
    DataTable::new(state)
        .accessibility_label("Sessions")
        .bordered(false)
        .fixed_cols_border(false)
        .header_row_height(theme::HEADER)
        .with_size(Size::Size(theme::ROW))
}

impl TableDelegate for Sessions {
    fn columns_count(&self, _: &App) -> usize {
        Column::ALL.len() + 2
    }

    fn rows_count(&self, _: &App) -> usize {
        self.rows.len()
    }

    fn column(&self, col: usize, _: &App) -> TableColumn {
        let column = match named(col) {
            Some(column) => {
                TableColumn::new(column.name(), column.name()).width(width(column) + GAP)
            }
            None if col == 0 => TableColumn::new("icon", "Start").width(ICON).fixed_left(),
            None => TableColumn::new("dot", "State").width(DOT).fixed_right(),
        };
        column.p_0()
    }

    fn render_th(
        &mut self,
        col: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let Some(column) = named(col) else {
            return match col {
                0 => div().into_any_element(),
                // Its icon is 24 px from the edge; the component leaves 8 px free.
                _ => div()
                    .w_full()
                    .pr(px(2.))
                    .flex()
                    .justify_end()
                    .child(icon_button("columns", "Columns", Icon::Table, 16., None))
                    .into_any_element(),
            };
        };
        let view = self.view.clone();
        let press = on_click(move |_, cx| {
            let _ = view.update(cx, |v, cx| v.sort_by(column, cx));
        });
        let sort = self.sort.filter(|s| s.column == column);
        let arrow = sort.map(|s| {
            if s.descending {
                Icon::ChevronDown
            } else {
                Icon::ChevronUp
            }
        });
        pressable(column.name(), format!("Sort by {}", column.name()), press)
            // The border does not move the name away from the texts below it.
            .ml(px(-5.))
            .px(px(4.))
            .h(px(24.))
            .gap(px(4.))
            .rounded(px(4.))
            .text_px(12.)
            .text_color(color(theme::MUTED))
            .hover(|s| s.text_color(color(theme::BRIGHT)))
            .child(column.name())
            .children(arrow.map(|arrow| icon(arrow, 12., theme::MUTED)))
            .test_support()
            .into_any_element()
    }

    fn render_tr(
        &mut self,
        row: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> Stateful<Div> {
        div().id(("row", row)).group("row")
    }

    fn render_td(
        &mut self,
        row: usize,
        col: usize,
        window: &mut Window,
        cx: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let (session, state) = &self.rows[row];
        let cell = div().size_full().flex().items_center();
        let Some(column) = named(col) else {
            if col > 0 {
                let dot = if *state == State::Active {
                    theme::GREEN
                } else {
                    theme::IDLE
                };
                let dot = div().size(px(8.)).rounded_full().bg(color(dot));
                return cell.justify_end().pr(px(16.)).child(dot).into_any_element();
            }
            let view = self.view.upgrade();
            let selected = view.is_some_and(|v| v.read(cx).selected == Some(session.id()));
            return cell
                .child(self.start_icon(row, selected))
                .into_any_element();
        };
        let text = SharedString::from(column.text(session).to_owned());
        let cut = |size, family, token| {
            let cell = cut_text(
                (column.name(), row),
                text.clone(),
                size,
                family,
                width(column),
                window,
            );
            cell.text_color(color(token)).into_any_element()
        };
        let shown = match column {
            _ if text.is_empty() => return div().into_any_element(),
            Column::Session => cut(13., theme::SANS, theme::BRIGHT),
            Column::Role => cut(12., theme::SANS, theme::FOREGROUND),
            Column::Profile => cut(12., theme::MONO, theme::FOREGROUND),
            Column::Provider => {
                let token = match session.kind {
                    SessionKind::SingleSignOn { .. } => theme::PRIMARY,
                    SessionKind::Federated { .. } => theme::CYAN,
                    SessionKind::IamRoleChained { .. } => theme::PURPLE,
                    SessionKind::IamUser { .. } => theme::ORANGE,
                };
                chip(text)
                    .h(px(20.))
                    .px(px(8.))
                    .rounded_full()
                    .bg(color(token).opacity(0.15))
                    .text_color(color(token))
                    .into_any_element()
            }
            Column::Region => chip(text)
                .h(px(18.))
                .px(px(6.))
                .rounded(px(4.))
                .border_1()
                .border_color(color(theme::BORDER_STRONG))
                .bg(color(theme::ELEVATED))
                .font_family(theme::MONO)
                .into_any_element(),
        };
        cell.child(shown).into_any_element()
    }

    fn cell_label(&self, row: usize, col: usize, _: &App) -> Option<SharedString> {
        let (session, state) = &self.rows[row];
        let label = match named(col) {
            Some(column) => column.text(session).to_owned(),
            None if col == 0 => return None,
            None => match state {
                State::Inactive => "Inactive",
                State::Pending => "Starting",
                State::Active => "Active",
            }
            .to_owned(),
        };
        Some(label.into())
    }

    fn render_empty(
        &mut self,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        let view = self.view.clone();
        let search = self.search.trim();
        let (text, clear) = if search.is_empty() && self.section == Section::Pinned {
            ("No pinned sessions. Pin one from its menu.".into(), None)
        } else {
            let press = on_click(move |window, cx| {
                let _ = view.update(cx, |v, cx| v.clear_search(window, cx));
            });
            let clear = button("clear-search", "Clear search", None, false, press);
            (
                format!("No sessions match “{search}”"),
                Some(clear.test_support()),
            )
        };
        div()
            .id("nothing")
            .aria_label(text.clone())
            .size_full()
            .flex()
            .flex_col()
            .items_center()
            .justify_center()
            .gap(px(12.))
            .text_color(color(theme::MUTED))
            .child(div().max_w(px(420.)).truncate().child(text))
            .children(clear)
            .test_support()
    }

    fn render_last_empty_col(
        &mut self,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        div()
    }
}

/// None for the icon and the dot.
fn named(col: usize) -> Option<Column> {
    Column::ALL.get(col.checked_sub(1)?).copied()
}

fn chip(text: SharedString) -> Div {
    div().flex().items_center().text_px(11.).child(text)
}

/// One line with "…"; the whole text is a tooltip when it does not fit.
fn cut_text(
    id: (&'static str, usize),
    text: SharedString,
    size: f32,
    family: &'static str,
    width: Pixels,
    window: &Window,
) -> Stateful<Div> {
    let text = SharedString::from(text.replace('\n', " "));
    let run = TextRun {
        len: text.len(),
        font: font(family),
        color: color(theme::FOREGROUND),
        background_color: None,
        underline: None,
        strikethrough: None,
    };
    let line = window
        .text_system()
        .shape_line(text.clone(), px(size), &[run], None);
    div()
        .id(id)
        .w(width)
        .truncate()
        .font_family(family)
        .text_px(size)
        .child(text.clone())
        .when(line.width > width, |d| {
            d.tooltip(move |window, cx| Tooltip::new(text.clone()).build(window, cx))
        })
}

impl Sessions {
    /// What a click does is drawn under the pointer and on the selected row.
    fn start_icon(&self, row: usize, selected: bool) -> impl IntoElement + use<> {
        let (session, state) = &self.rows[row];
        let (id, view) = (session.id(), self.view.clone());
        let shown: AnyElement = match state {
            State::Active => icon(Icon::Stop, 16., theme::GREEN).into_any_element(),
            State::Pending => turning(Icon::Loading, 16., theme::PRIMARY).into_any_element(),
            State::Inactive if selected => icon(Icon::Play, 16., theme::BRIGHT).into_any_element(),
            State::Inactive => div()
                .size(px(24.))
                .child(div().group_hover("row", |s| s.invisible()).child(aws(24.)))
                .child(
                    div()
                        .absolute()
                        .top(px(4.))
                        .left(px(4.))
                        .invisible()
                        .group_hover("row", |s| s.visible())
                        .child(icon(Icon::Play, 16., theme::BRIGHT)),
                )
                .relative()
                .into_any_element(),
        };
        div()
            .id(("start", row))
            .aria_label(start_name(*state))
            .ml(px(16.))
            .size(px(24.))
            .flex()
            .items_center()
            .justify_center()
            .cursor_pointer()
            .tooltip({
                let name = start_name(*state);
                move |window, cx| Tooltip::new(name).build(window, cx)
            })
            .on_click(move |event: &ClickEvent, _, cx| {
                cx.stop_propagation();
                // The second click of a double-click would undo the first.
                if event.click_count() == 1 {
                    let _ = view.update(cx, |v, _| v.toggle(id));
                }
            })
            .child(shown)
            .test_support()
    }
}

impl MainWindow {
    pub(crate) fn open_menu(
        &mut self,
        at: Point<Pixels>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let Some((session, state)) = self.selected_session() else {
            return;
        };
        let (id, start, pin) = (session.id(), start_name(state), pin_name(session));
        let start_icon = if state == State::Inactive {
            Icon::Play
        } else {
            Icon::Stop
        };
        let (can_edit, assumer) = (session.integration().is_none(), Assumer::of(session));
        let view = cx.entity();
        let menu = PopupMenu::build(window, cx, move |menu, window, cx| {
            let item =
                move |name: &'static str,
                      shown: Icon,
                      f: fn(&mut Self, _, &mut Window, &mut Context<Self>)| {
                    let view = view.clone();
                    PopupMenuItem::new(name)
                        .icon(MenuIcon::new(shown).size(px(16.)))
                        .on_click(move |_, window, cx| {
                            view.update(cx, |v, cx| f(v, id, window, cx));
                        })
                };
            let in_change = item.clone();
            let change = Some(MenuIcon::new(Icon::Star).size(px(16.)));
            menu.min_w(px(212.))
                .item(item(start, start_icon, |v, id, _, _| v.toggle(id)))
                .separator()
                .submenu_with_icon(change, "Change", window, cx, move |menu, _, _| {
                    let item = &in_change;
                    menu.min_w(px(150.))
                        .item(item("Named Profile", Icon::Account, Self::change_profile))
                        .item(item("Region", Icon::Globe, Self::change_region))
                })
                .when(assumer.is_some(), |menu| {
                    menu.item(item(
                        "Create Chained Session",
                        Icon::Key,
                        Self::create_chained,
                    ))
                })
                .separator()
                .item(item(pin, Icon::Pin, |v, id, _, _| v.toggle_pin(id)))
                .when(can_edit, |menu| {
                    menu.item(item("Edit Session", Icon::Edit, |v, id, window, cx| {
                        v.open_session_form(Some(id), window, cx);
                    }))
                })
                .item(item("Delete Session", Icon::Trash, Self::ask_to_delete))
        });
        let back = self.table.focus_handle(cx);
        self.show_menu(menu, at, back, window, cx);
    }

    /// `back` gets the focus when it closes.
    pub(crate) fn show_menu(
        &mut self,
        popup: Entity<PopupMenu>,
        at: Point<Pixels>,
        back: FocusHandle,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let closed = cx.subscribe_in(&popup, window, |this, _, _: &DismissEvent, window, cx| {
            this.close_menu(window, cx);
        });
        window.focus(&popup.focus_handle(cx), cx);
        self.menu = Some(ShownMenu {
            popup,
            at,
            back,
            _closed: closed,
        });
        cx.notify();
    }

    /// Call it before a dialog opens: the menu would take the focus from it, and the dialog gives
    /// the focus back to where it was.
    pub(crate) fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(menu) = self.menu.take() {
            window.focus(&menu.back, cx);
            cx.notify();
        }
    }

    /// Below the selected row, for a menu that was not opened by the pointer.
    pub(crate) fn below_selected(&self, cx: &App) -> Point<Pixels> {
        let table = self.table.read(cx);
        let row = table.selected_row().unwrap_or(0);
        let list = &table.vertical_scroll_handle.0.borrow().base_handle;
        let below = list.bounds().top() + list.offset().y + theme::ROW * (row + 1) as f32;
        point(
            list.bounds().left() + ICON,
            below.clamp(list.bounds().top(), list.bounds().bottom()),
        )
    }

    pub(crate) fn menu_layer(&self) -> Option<impl IntoElement> {
        let menu = self.menu.as_ref()?;
        let menu = anchored()
            .position(menu.at)
            .snap_to_window()
            .child(menu.popup.clone());
        Some(deferred(menu).with_priority(1))
    }
}
