use super::{Command, Frame, Palette, Rect};
use statwisp::settings::Metric;

#[derive(Clone, Copy, PartialEq)]
pub(in crate::desktop) enum MetricEdit {
    Add(Metric),
    Remove(Metric),
    Move(Metric, isize),
    Reset,
}

impl MetricEdit {
    pub(in crate::desktop) fn apply(self, metrics: &mut Vec<Metric>) {
        match self {
            Self::Add(metric) if !metrics.contains(&metric) => metrics.push(metric),
            Self::Remove(metric) if metrics.len() > 1 => metrics.retain(|m| *m != metric),
            Self::Move(metric, delta) => {
                if let Some(index) = metrics.iter().position(|m| *m == metric)
                    && let Some(to) = index.checked_add_signed(delta)
                    && to < metrics.len()
                {
                    metrics.swap(index, to);
                }
            }
            Self::Reset => *metrics = Metric::ALL.to_vec(),
            _ => {}
        }
    }
}

impl Frame {
    pub fn metrics(&mut self, p: &Palette, metrics: &[Metric], error: Option<&str>) {
        self.background(p, 344, 438);
        self.hits.push((Rect(0, 0, 344, 72), Command::Drag));
        self.label(Rect(16, 12, 240, 30), "Displayed metrics", 18, p.text);
        self.text(
            Rect(290, 12, 48, 30),
            &format!("{} / 8", metrics.len()),
            13,
            p.muted,
        );
        self.label(
            Rect(16, 43, 312, 24),
            error.unwrap_or("Changes apply and save immediately."),
            12,
            if error.is_some() { p.danger } else { p.muted },
        );
        self.fill(Rect(16, 72, 312, 1), p.border);
        let available = Metric::ALL.iter().filter(|m| !metrics.contains(m));
        for (index, &m) in metrics.iter().chain(available).enumerate() {
            let y = 82 + 36 * index as i32;
            let active = index < metrics.len();
            let name = match m {
                Metric::Download => "Download",
                Metric::Upload => "Upload",
                Metric::Read => "Disk read",
                Metric::Write => "Disk write",
                _ => m.label(),
            };
            self.label(
                Rect(16, y, 20, 26),
                &if active {
                    (index + 1).to_string()
                } else {
                    "–".into()
                },
                13,
                p.muted,
            );
            self.label(
                Rect(42, y, 136, 26),
                name,
                14,
                if active { p.text } else { p.muted },
            );
            let mut button = |x, w, label, edit, enabled| {
                let r = Rect(x, y, w, 26);
                if enabled {
                    self.button(p, r, label, Command::Metric(edit), false)
                } else {
                    self.text(r, label, 13, p.idle)
                }
            };
            if active {
                button(186, 30, "↑", MetricEdit::Move(m, -1), index > 0);
                button(
                    222,
                    30,
                    "↓",
                    MetricEdit::Move(m, 1),
                    index + 1 < metrics.len(),
                );
                button(258, 70, "Remove", MetricEdit::Remove(m), metrics.len() > 1);
            } else {
                button(258, 70, "+ Add", MetricEdit::Add(m), true);
            }
        }
        self.fill(Rect(16, 370, 312, 1), p.border);
        self.button(
            p,
            Rect(16, 392, 108, 28),
            "Reset defaults",
            Command::Metric(MetricEdit::Reset),
            false,
        );
        self.button(p, Rect(250, 392, 78, 28), "Done", Command::Done, true);
    }
}
