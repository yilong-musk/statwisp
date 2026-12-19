#![cfg_attr(target_os = "windows", windows_subsystem = "windows")]

#[path = "../../statwisp/src/desktop/rune/protocol.rs"]
mod protocol;

use protocol::{Message, Request, Snapshot};
use rune::{App, AppSpec, Color, Cx, El, TextStyle, WindowOptions, col, el, row, spacer, text};
use std::io::{self, Write};

fn send(request: Request) {
    let mut out = io::stdout().lock();
    if serde_json::to_writer(&mut out, &request).is_ok() {
        let _ = out.write_all(b"\n").and_then(|_| out.flush());
    }
}

fn button(key: impl Into<String>, label: &str, action: Request, primary: bool) -> El {
    let (bg, hover, fg) = if primary {
        (0x63e6bd, 0x8bf4d4, 0x0c302b)
    } else {
        (0x233447, 0x314862, 0xe6f0ff)
    };
    row()
        .key(key.into())
        .role("button")
        .label(label.to_owned())
        .focusable(true)
        .h(34.0)
        .px(16.0)
        .radius(9.0)
        .center()
        .fill(Color::srgb(bg))
        .hover(Color::srgb(hover))
        .on_press(move |_: &mut Snapshot| send(action))
        .child(
            text(label.to_owned())
                .font(TextStyle::new(13.0, 550.0))
                .color(Color::srgb(fg)),
        )
}

fn view(s: &Snapshot, _: &mut Cx<Snapshot>) -> El {
    let mint = Color::srgb(0x63e6bd);
    let subtle = Color::srgb(0xa3b6ca);
    let white = Color::srgb(0xf3f8ff);
    let mut brand = row().gap(3.0).center_y();
    for height in [10., 20., 30., 18., 10.] {
        brand = brand.child(el().size(4., height).radius(2.).fill(mint));
    }
    let header = row()
        .w_full()
        .center_y()
        .gap(12.)
        .child(brand)
        .child(
            text("StatWisp")
                .font(TextStyle::new(23., 650.))
                .color(white),
        )
        .child(spacer())
        .child(
            el().size(8., 8.)
                .radius(4.)
                .fill(if s.state == "Live" { mint } else { subtle }),
        )
        .child(
            text(format!("{}  ·  {} ms", s.state, s.interval_ms))
                .font(TextStyle::new(13., 500.))
                .color(subtle),
        )
        .child(button(
            "pause",
            &s.pause_label,
            Request::Pause(!s.paused),
            true,
        ));
    if let Some(form) = &s.form {
        let control = |choice: &protocol::Choice| {
            button(
                format!("action-{}", choice.index),
                &choice.label,
                Request::Choose(form.revision, choice.index),
                choice.selected,
            )
        };
        let mut page = col()
            .w_full()
            .h_full()
            .fill(Color::srgb(0x0f1926))
            .px(24.)
            .py(20.)
            .child(el().h(18.))
            .child(
                row()
                    .w_full()
                    .center_y()
                    .gap(14.)
                    .child(button("home", "‹  StatWisp", Request::Overview, false))
                    .child(
                        text(form.title.clone())
                            .font(TextStyle::new(21., 600.))
                            .color(white),
                    )
                    .child(spacer())
                    .child(text(form.page.clone()).color(subtle)),
            )
            .child(el().h(14.));
        for (name, controls) in &form.rows {
            let mut line = row()
                .w_full()
                .h(44.)
                .center_y()
                .gap(8.)
                .child(
                    text(name.clone())
                        .font(TextStyle::new(14., 500.))
                        .color(white)
                        .truncate_fade(),
                )
                .child(spacer());
            for item in controls {
                line = line.child(control(item));
            }
            page = page.child(line);
        }
        let mut footer = row().w_full().gap(8.).center_y();
        for item in &form.footer {
            footer = footer.child(control(item));
        }
        footer = footer.child(spacer());
        for item in &form.navigation {
            footer = footer.child(control(item));
        }
        return page
            .child(spacer())
            .child(
                text(form.notice.clone())
                    .font(TextStyle::new(12., 450.))
                    .color(if form.error {
                        Color::srgb(0xff998c)
                    } else {
                        subtle
                    })
                    .truncate_fade(),
            )
            .child(el().h(12.))
            .child(footer);
    }
    let columns = match s.readings.len() {
        1..=3 => 1,
        4..=6 => 2,
        _ => 3,
    };
    let rows = s.readings.len().div_ceil(columns).max(1);
    let width = 684. / columns as f32 - 12.;
    let height = 396. / rows as f32 - 12.;
    let compact = height < 100.;
    let mut grid = col().gap(12.);
    for group in s.readings.chunks(columns) {
        let mut line = row().gap(12.);
        for reading in group {
            let ink = match reading.name.as_str() {
                "Upload" | "Disk write" => Color::srgb(0x91bbff),
                _ => mint,
            };
            let inset = if compact { 12. } else { 18. };
            let mut bar = row().gap(3.);
            for i in 0..10 {
                let color = if i < reading.level {
                    ink
                } else {
                    Color::srgb(0x304258)
                };
                bar = bar.child(
                    el().size(
                        (width - inset * 2. - 27.) / 10.,
                        if compact { 4. } else { 6. },
                    )
                    .radius(2.)
                    .fill(color),
                );
            }
            let font = if compact {
                16.
            } else if columns == 3 || reading.value.len() > 13 {
                21.
            } else {
                30.
            };
            let card = col()
                .key(reading.name.clone())
                .size(width, height)
                .px(inset)
                .py(if compact { 7. } else { 15. })
                .radius(14.)
                .fill(Color::srgb(0x192738))
                .border(1., Color::srgb(0x253649))
                .child(
                    text(reading.name.clone())
                        .font(TextStyle::new(13., 500.))
                        .color(subtle),
                )
                .child(spacer())
                .child(
                    text(reading.value.clone())
                        .font(TextStyle::new(font, 600.))
                        .color(white),
                )
                .child(spacer())
                .child(bar);
            line = line.child(card);
        }
        grid = grid.child(line);
    }
    let mut actions = row().w_full().center_y().gap(10.);
    if let Some((visible, label)) = &s.overlay {
        actions = actions.child(button("overlay", label, Request::Overlay(!visible), false));
    }
    actions = actions
        .child(spacer())
        .child(button("metrics", &s.metrics_label, Request::Metrics, false))
        .child(button(
            "settings",
            &s.settings_label,
            Request::Settings,
            false,
        ));
    col()
        .w_full()
        .h_full()
        .fill(Color::srgb(0x0f1926))
        .px(24.)
        .py(20.)
        .child(el().h(18.))
        .child(header)
        .child(spacer())
        .child(grid)
        .child(spacer())
        .child(actions)
}

fn main() {
    let Some(Ok(line)) = io::stdin().lines().next() else {
        return;
    };
    let Ok(Message::Snapshot(initial)) = serde_json::from_str(&line) else {
        return;
    };
    let app = App::new(AppSpec::without_init("StatWisp", (720., 544.), view))
        .window_options(WindowOptions::default().resizable(false));
    let handle = app.handle();
    app.init(move || *initial)
        .on_ready(move |_| {
            handle.set_dock_icon(true);
            let handle = handle.clone();
            std::thread::spawn(move || {
                for line in io::stdin().lines().map_while(Result::ok) {
                    match serde_json::from_str::<Message>(&line) {
                        Ok(Message::Snapshot(next)) => handle.update(move |s, tx| {
                            *s = *next;
                            tx.instant();
                        }),
                        Ok(Message::Focus) => handle.open(),
                        Err(_) => break,
                    }
                }
                handle.quit();
            });
        })
        .run();
}
