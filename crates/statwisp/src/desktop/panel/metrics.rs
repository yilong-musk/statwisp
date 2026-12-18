use super::{Command, Frame, Palette, Rect};
use statwisp::settings::{Draft, Metric};

const ROW: i32 = 30;
const FOOTER: i32 = 82 + ROW * Metric::ALL.len() as i32;
pub(in crate::desktop) const METRICS_HEIGHT: i32 = FOOTER + 62;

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
        self.background(p, 344, METRICS_HEIGHT);
        self.hits.push((Rect(0, 0, 344, 72), Command::Drag));
        self.label(Rect(16, 12, 240, 30), labels.displayed_metrics, 18, p.text);
        self.text(
            Rect(270, 12, 58, 30),
            &format!("{} / {}", metrics.len(), Metric::ALL.len()),
            13,
            p.muted,
        );
        self.label(
            Rect(16, 43, 312, 24),
            error.unwrap_or(labels.immediate),
            12,
            if error.is_some() { p.danger } else { p.muted },
        );
        self.fill(Rect(16, 72, 312, 1), p.border);
        let available = Metric::ALL.iter().filter(|m| !metrics.contains(m));
        for (index, &m) in metrics.iter().chain(available).enumerate() {
            let y = 82 + ROW * index as i32;
            let active = index < metrics.len();
            let name = match m {
                Metric::Read => "Disk read",
                Metric::Write => "Disk write",
                Metric::DiskActivity => "Disk activity",
                Metric::CpuFreq => "CPU frequency",
                Metric::CpuPower => "CPU power",
                Metric::GpuFreq => "GPU frequency",
                Metric::GpuPower => "GPU power",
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
                button(
                    258,
                    70,
                    labels.remove,
                    MetricEdit::Remove(m),
                    metrics.len() > 1,
                );
            } else {
                button(258, 70, labels.add, MetricEdit::Add(m), true);
            }
        }
        self.fill(Rect(16, FOOTER, 312, 1), p.border);
        self.button(
            p,
            Rect(16, FOOTER + 16, 108, 28),
            labels.reset,
            Command::Metric(MetricEdit::Reset),
            false,
        );
        self.button(
            p,
            Rect(250, FOOTER + 16, 78, 28),
            labels.done,
            Command::Done,
            true,
        );
    }
}
