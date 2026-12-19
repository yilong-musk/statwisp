use super::{Command, Frame, Palette, Rect};
use statwisp::settings::{Draft, Metric};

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
            Self::Reset => *metrics = Metric::DEFAULTS.to_vec(),
            _ => {}
        }
    }
}

impl Frame {
    pub fn metrics(&mut self, p: &Palette, draft: &Draft, error: Option<&str>) {
        let labels = draft.language.labels();
        let metrics = &draft.metrics;
        self.label(Rect(218, 18, 320, 36), labels.displayed_metrics, 23, p.text);
        self.text(
            Rect(550, 23, 110, 30),
            &format!("{} / {}", metrics.len(), Metric::ALL.len()),
            14,
            p.accent,
        );
        self.button(
            p,
            Rect(672, 22, 140, 32),
            labels.reset,
            Command::Metric(MetricEdit::Reset),
            false,
        );
        self.label(
            Rect(218, 54, 594, 22),
            error.unwrap_or(labels.immediate),
            13,
            if error.is_some() { p.danger } else { p.muted },
        );
        let available = Metric::ALL.iter().filter(|m| !metrics.contains(m));
        for (index, &m) in metrics.iter().chain(available).enumerate() {
            let y = 88 + 35 * index as i32;
            let active = index < metrics.len();
            if active {
                self.fill(Rect(218, y, 594, 34), p.surface);
                self.text(Rect(225, y, 36, 34), &(index + 1).to_string(), 13, p.accent);
            }
            self.label(
                Rect(272, y, 280, 34),
                m.long_name(),
                14,
                if active { p.text } else { p.muted },
            );
            let mut button = |x, w, label, edit, enabled| {
                let r = Rect(x, y + 4, w, 26);
                if enabled {
                    self.button(p, r, label, Command::Metric(edit), false)
                } else {
                    self.text(r, label, 13, p.border)
                }
            };
            if active {
                button(620, 36, "↑", MetricEdit::Move(m, -1), index > 0);
                button(
                    662,
                    36,
                    "↓",
                    MetricEdit::Move(m, 1),
                    index + 1 < metrics.len(),
                );
                button(
                    706,
                    96,
                    labels.remove,
                    MetricEdit::Remove(m),
                    metrics.len() > 1,
                );
            } else {
                button(706, 96, labels.add, MetricEdit::Add(m), true);
            }
        }
    }
}
