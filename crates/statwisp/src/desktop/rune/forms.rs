use super::{
    Command, Desktop, Edit, MetricEdit, Section,
    protocol::{Choice, Form},
};
use statwisp::{
    i18n::Language,
    settings::{Metric, OverlaySize, Skin},
};

const ROWS: usize = 8;

impl Desktop {
    pub(super) fn form(&mut self, revision: u64, actions: &mut Vec<Command>) -> Option<Form> {
        let editor = &mut self.editor;
        let draft = &editor.draft;
        let labels = draft.language.labels();
        let mut choice = |label: &str, selected, command| {
            let index = actions.len();
            actions.push(command);
            Choice {
                label: label.into(),
                selected,
                index,
            }
        };
        let mut rows = Vec::new();
        let mut footer = Vec::new();
        let (title, notice) = match self.section {
            Section::Overview => return None,
            Section::Metrics => {
                let metrics = &draft.metrics;
                let mut action = |label: &str, edit| choice(label, false, Command::Metric(edit));
                for (i, &metric) in metrics.iter().enumerate() {
                    let mut buttons = Vec::new();
                    if i > 0 {
                        buttons.push(action("↑", MetricEdit::Move(metric, -1)));
                    }
                    if i + 1 < metrics.len() {
                        buttons.push(action("↓", MetricEdit::Move(metric, 1)));
                    }
                    if metrics.len() > 1 {
                        buttons.push(action(labels.remove, MetricEdit::Remove(metric)));
                    }
                    rows.push((format!("{:02}    {}", i + 1, metric.long_name()), buttons));
                }
                for metric in Metric::ALL.iter().filter(|m| !metrics.contains(m)) {
                    rows.push((
                        metric.long_name().into(),
                        vec![action(labels.add, MetricEdit::Add(*metric))],
                    ));
                }
                footer.push(action(labels.reset, MetricEdit::Reset));
                (labels.displayed_metrics, labels.immediate)
            }
            Section::Settings => {
                let overlay = &draft.overlay;
                let sampling = &draft.sampling;
                let mut edit =
                    |label: &str, selected, edit| choice(label, selected, Command::Edit(edit));
                rows.push((
                    format!(
                        "{}    {} ms",
                        labels.sampling_interval, sampling.interval_ms
                    ),
                    vec![
                        edit("−", false, Edit::Interval(-500)),
                        edit("+", false, Edit::Interval(500)),
                    ],
                ));
                rows.push((
                    format!("{}    {}%", labels.opacity, overlay.opacity_percent),
                    vec![
                        edit("−", false, Edit::Opacity(-5)),
                        edit("+", false, Edit::Opacity(5)),
                    ],
                ));
                rows.push((
                    labels.skin.into(),
                    Skin::ALL
                        .into_iter()
                        .map(|skin| {
                            edit(skin.label(labels), skin == overlay.skin, Edit::Skin(skin))
                        })
                        .collect(),
                ));
                rows.push((
                    labels.overlay_size.into(),
                    OverlaySize::ALL
                        .into_iter()
                        .map(|size| {
                            edit(size.label(labels), size == overlay.size, Edit::Size(size))
                        })
                        .collect(),
                ));
                rows.push((
                    labels.language.into(),
                    Language::ALL
                        .into_iter()
                        .map(|lang| {
                            edit(
                                lang.labels().name,
                                lang == draft.language,
                                Edit::Language(lang),
                            )
                        })
                        .collect(),
                ));
                let mut toggle = |name: &str, enabled: bool, cmd| {
                    rows.push((
                        name.into(),
                        vec![edit(if enabled { "✓" } else { "−" }, enabled, cmd)],
                    ));
                };
                toggle(labels.auto_check, draft.updates.auto_check, Edit::AutoCheck);
                toggle(labels.pin, overlay.always_on_top, Edit::Pin);
                #[cfg(not(target_os = "windows"))]
                toggle(labels.startup, overlay.visible, Edit::Visibility);
                #[cfg(target_os = "macos")]
                {
                    toggle(labels.all_spaces, draft.macos.all_spaces, Edit::AllSpaces);
                    toggle(
                        labels.compact,
                        draft.macos.compact_menu_bar,
                        Edit::CompactMenuBar,
                    );
                }
                if (self.supports_click_through && self.tray.is_some()) || overlay.click_through {
                    toggle(
                        labels.click_through,
                        overlay.click_through,
                        Edit::ClickThrough,
                    );
                }
                rows.push((
                    labels.interfaces.into(),
                    vec![edit(labels.all, sampling.interfaces.is_empty(), Edit::All)],
                ));
                for (index, name) in editor.interfaces.iter().enumerate() {
                    let selected = sampling.interfaces.contains(name);
                    rows.push((
                        name.clone(),
                        vec![edit(
                            if selected { "✓" } else { "+" },
                            selected,
                            Edit::Interface(index),
                        )],
                    ));
                }
                footer.push(choice(labels.reload, false, Command::Reload));
                if editor.dirty {
                    footer.push(choice(labels.discard, false, Command::Discard));
                }
                footer.push(choice(labels.save, true, Command::Save));
                (
                    labels.settings,
                    if editor.notice.is_empty() {
                        &editor.path
                    } else {
                        editor.notice
                    },
                )
            }
        };
        let mut navigation = Vec::new();
        let pages = rows.len().div_ceil(ROWS);
        editor.offset = editor.offset.min(pages - 1);
        if editor.offset > 0 {
            navigation.push(choice("‹", false, Command::Scroll(-1)));
        }
        if editor.offset + 1 < pages {
            navigation.push(choice("›", false, Command::Scroll(1)));
        }
        Some(Form {
            title: title.into(),
            notice: self.error.as_deref().unwrap_or(notice).into(),
            error: self.error.is_some(),
            page: format!("{} / {}", editor.offset + 1, pages),
            rows: rows
                .into_iter()
                .skip(editor.offset * ROWS)
                .take(ROWS)
                .collect(),
            revision,
            footer,
            navigation,
        })
    }
}
