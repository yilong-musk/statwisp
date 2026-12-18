use super::{Command, Frame, Labels, Palette, Rect};
use crate::{
    desktop::updates::{Action, HEIGHT, State, WIDTH},
    updater::CURRENT,
};

impl Frame {
    pub(in crate::desktop) fn updates(
        &mut self,
        p: &Palette,
        l: &Labels,
        state: &State,
        dirty: bool,
    ) {
        self.background(p, WIDTH, HEIGHT);
        self.hits.push((Rect(0, 0, WIDTH, 44), Command::Drag));
        self.label(Rect(16, 8, 220, 28), l.update_title, 16, p.text);
        self.text(Rect(240, 8, 148, 28), &format!("v{CURRENT}"), 13, p.muted);
        self.fill(Rect(16, 44, 372, 1), p.border);
        let button = |x, w, label, action, selected| {
            (
                Rect(x, 150, w, 30),
                label,
                Command::Update(action),
                selected,
            )
        };
        let mut buttons = Vec::new();
        let (title, detail) = match state {
            State::Available(update) => {
                buttons.push(button(16, 110, l.skip_update, Action::Skip, false));
                buttons.push(button(134, 88, l.later, Action::Dismiss, false));
                let detail = match update.size() {
                    Some(_) if dirty => l.unsaved.to_owned(),
                    Some(size) => {
                        buttons.push(button(230, 158, l.install_update, Action::Install, true));
                        format!("{:.1} MiB  ·  {}", size as f64 / 1048576., l.restart_hint)
                    }
                    None => l.manual_update.to_owned(),
                };
                self.button(
                    p,
                    Rect(230, 58, 158, 26),
                    l.release_notes,
                    Command::Update(Action::Releases),
                    false,
                );
                (format!("{} v{}", l.available, update.version), detail)
            }
            State::Downloading(percent) => {
                self.fill(Rect(16, 108, 372, 5), p.control);
                self.fill(Rect(16, 108, 372 * i32::from(*percent) / 100, 5), p.accent);
                buttons.push(button(280, 108, l.cancel, Action::Dismiss, false));
                (format!("{} {percent}%", l.downloading), String::new())
            }
            State::Installing => (l.installing.to_owned(), l.restart_hint.to_owned()),
            State::Checking | State::Idle => {
                buttons.push(button(280, 108, l.cancel, Action::Dismiss, false));
                (l.checking.to_owned(), "GitHub Releases".to_owned())
            }
            State::Current | State::Failed(_) => {
                buttons.push(button(16, 152, l.releases, Action::Releases, false));
                buttons.push(button(280, 108, l.done, Action::Dismiss, true));
                if let State::Failed(reason) = state {
                    buttons.push(button(176, 96, l.retry, Action::Retry, false));
                    (l.update_failed.to_owned(), reason.to_string())
                } else {
                    (l.current_version.to_owned(), String::new())
                }
            }
        };
        self.label(
            Rect(
                16,
                56,
                if matches!(state, State::Available(_)) {
                    210
                } else {
                    372
                },
                30,
            ),
            &title,
            15,
            if matches!(state, State::Failed(_)) {
                p.danger
            } else {
                p.accent
            },
        );
        self.label(Rect(16, 94, 372, 30), &detail, 13, p.text);
        for (rect, label, cmd, selected) in buttons {
            self.button(p, rect, label, cmd, selected);
        }
    }
}
