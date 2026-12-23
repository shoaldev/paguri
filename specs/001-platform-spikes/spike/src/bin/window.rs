//! US1: is the interface library good enough? A table of 200 rows, a text field, a dialog, and a
//! call of two seconds on Tokio (FR-004).

use std::time::{Duration, Instant};

use gpui_kit::component::WindowExt as _;
use gpui_kit::component::button::Button;
use gpui_kit::component::input::{Input, InputState};
use gpui_kit::component::table::{Column, DataTable, TableDelegate, TableState};
use gpui_kit::*;
use tokio::sync::oneshot;

const ROWS: usize = 200;

struct Sessions {
    columns: Vec<Column>,
    status: Vec<SharedString>,
}

impl Sessions {
    fn text(&self, row: usize, column: usize) -> SharedString {
        match column {
            0 => format!("Example Corp {row:03}").into(),
            1 => "111122223333".into(),
            2 => "ReadOnly".into(),
            3 => "eu-west-1".into(),
            _ => self.status[row].clone(),
        }
    }
}

impl TableDelegate for Sessions {
    fn columns_count(&self, _: &App) -> usize {
        self.columns.len()
    }

    fn rows_count(&self, _: &App) -> usize {
        ROWS
    }

    fn column(&self, column: usize, _: &App) -> Column {
        self.columns[column].clone()
    }

    fn render_td(
        &mut self,
        row: usize,
        column: usize,
        _: &mut Window,
        _: &mut Context<TableState<Self>>,
    ) -> impl IntoElement {
        self.text(row, column)
    }
}

struct Spike {
    table: Entity<TableState<Sessions>>,
    field: Entity<InputState>,
    dialog_field: Entity<InputState>,
    tokio: tokio::runtime::Handle,
    /// Counts up ten times a second: it stops if anything blocks the window.
    ticks: usize,
}

impl Spike {
    fn new(tokio: tokio::runtime::Handle, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let columns = [
            ("name", "Name", 220.),
            ("account", "Account", 140.),
            ("role", "Role", 140.),
            ("region", "Region", 120.),
            ("status", "Status", 160.),
        ]
        .map(|(key, name, width)| Column::new(key, name).width(px(width)))
        .into();
        let sessions = Sessions {
            columns,
            status: vec!["Inactive".into(); ROWS],
        };
        cx.spawn(async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(Duration::from_millis(100))
                    .await;
                let ticked = this.update(cx, |this, cx| {
                    this.ticks += 1;
                    cx.notify();
                });
                if ticked.is_err() {
                    return;
                }
            }
        })
        .detach();
        Self {
            table: cx.new(|cx| TableState::new(sessions, window, cx)),
            field: cx.new(|cx| InputState::new(window, cx).placeholder("Tiếng Việt")),
            dialog_field: cx.new(|cx| InputState::new(window, cx).placeholder("In the dialog")),
            tokio,
            ticks: 0,
        }
    }

    fn set_status(&self, row: usize, status: &'static str, cx: &mut App) {
        self.table.update(cx, |table, cx| {
            table.delegate_mut().status[row] = status.into();
            cx.notify();
        });
    }

    /// Two seconds on a Tokio thread; the row changes when it answers.
    fn call(&mut self, cx: &mut Context<Self>) {
        let row = self.table.read(cx).selected_row().unwrap_or(0);
        self.set_status(row, "Pending", cx);
        let (answer, answered) = oneshot::channel();
        self.tokio.spawn(async move {
            tokio::time::sleep(Duration::from_secs(2)).await;
            let _ = answer.send("Active");
        });
        let before = self.ticks;
        cx.spawn(async move |this, cx| {
            if let Ok(status) = answered.await {
                let _ = this.update(cx, |this, cx| {
                    this.set_status(row, status, cx);
                    println!(
                        "call: row {row} {status}, {} ticks meanwhile",
                        this.ticks - before
                    );
                });
            }
        })
        .detach();
    }

    fn open_dialog(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let field = self.dialog_field.clone();
        window.open_dialog(cx, move |dialog, _, _| {
            dialog.title("A dialog").child(Input::new(&field))
        });
        self.dialog_field
            .update(cx, |field, cx| field.focus(window, cx));
    }
}

impl Render for Spike {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let typed = self.field.read(cx).value();
        div()
            .size_full()
            .flex()
            .flex_col()
            .gap_2()
            .p_4()
            .bg(rgb(0xffffff))
            .child(Input::new(&self.field))
            .child(format!("Typed: {typed}"))
            .child(
                div()
                    .flex()
                    .gap_2()
                    .child(
                        Button::new("dialog").label("Open dialog").on_click(
                            cx.listener(|this, _, window, cx| this.open_dialog(window, cx)),
                        ),
                    )
                    .child(
                        Button::new("call")
                            .label("Call for two seconds")
                            .on_click(cx.listener(|this, _, _, cx| this.call(cx))),
                    )
                    .child(format!("{}", self.ticks)),
            )
            .child(div().flex_1().min_h_0().child(DataTable::new(&self.table)))
    }
}

fn main() {
    let start = Instant::now();
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(1)
        .enable_time()
        .build()
        .expect("start Tokio");
    let handle = runtime.handle().clone();

    gpui_kit::application()
        .with_assets(gpui_kit::assets::Assets)
        .with_quit_mode(QuitMode::LastWindowClosed)
        .run(move |cx| {
            gpui_kit::init(cx);
            gpui_kit::open_window(WindowOptions::default(), cx, move |window, cx| {
                window.on_next_frame(move |_, _| println!("first frame: {:.0?}", start.elapsed()));
                cx.new(|cx| Spike::new(handle, window, cx))
            })
            .detach_and_log_err(cx);
            cx.activate(true);
        });
}
