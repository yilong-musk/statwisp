mod editor;
mod forms;
pub(super) use editor::{Edit, Editor, MetricEdit};

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Section {
    Overview,
    Settings,
    Metrics,
}
mod protocol;

use super::{Command, Desktop, Event};
pub(super) use protocol::Request;
use protocol::{Message, Meter, Snapshot};
use std::{
    env,
    io::{self, BufRead, BufReader, Write},
    process::{Child, Stdio},
    sync::{Arc, Mutex, mpsc},
    thread,
    time::{Duration, Instant},
};
use winit::event_loop::ActiveEventLoop;

#[derive(Default)]
struct Pending {
    snapshot: Option<Box<Snapshot>>,
    focus: bool,
}

pub(super) struct Rune {
    child: Child,
    actions: Vec<Command>,
    revision: u64,
    pending: Arc<Mutex<Pending>>,
    wake: Option<mpsc::SyncSender<()>>,
}

impl Rune {
    fn launch(app: &Desktop) -> io::Result<Self> {
        let path =
            env::current_exe()?.with_file_name(format!("statwisp-rune{}", env::consts::EXE_SUFFIX));
        let child = std::process::Command::new(path)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let pid = child.id();
        let pending = Arc::new(Mutex::new(Pending::default()));
        let (wake, receiver) = mpsc::sync_channel(1);
        let mut rune = Self {
            child,
            actions: Vec::new(),
            revision: 0,
            pending: pending.clone(),
            wake: Some(wake),
        };
        let mut input = rune.child.stdin.take().expect("piped stdin");
        let output = rune.child.stdout.take().expect("piped stdout");
        let proxy = app.proxy.clone();
        thread::Builder::new()
            .name("rune-reader".into())
            .spawn(move || {
                for line in BufReader::new(output).lines().map_while(Result::ok) {
                    if let Ok(request) = serde_json::from_str(&line)
                        && proxy.send_event(Event::Rune(pid, Some(request))).is_err()
                    {
                        return;
                    }
                }
                let _ = proxy.send_event(Event::Rune(pid, None));
            })?;
        // A slow window must never block the sampler or accumulate old readings.
        thread::Builder::new()
            .name("rune-writer".into())
            .spawn(move || -> io::Result<()> {
                while receiver.recv().is_ok() {
                    let next = std::mem::take(&mut *pending.lock().expect("rune queue"));
                    let mut send = |message| -> io::Result<()> {
                        let mut bytes = serde_json::to_vec(&message)?;
                        bytes.push(b'\n');
                        input.write_all(&bytes)
                    };
                    if let Some(snapshot) = next.snapshot {
                        send(Message::Snapshot(snapshot))?;
                    }
                    if next.focus {
                        send(Message::Focus)?;
                    }
                }
                Ok(())
            })?;
        Ok(rune)
    }

    fn notify(&self) {
        if let Some(wake) = &self.wake {
            let _ = wake.try_send(());
        }
    }
}

impl Desktop {
    pub(super) fn publish(&mut self) {
        let mut actions = Vec::new();
        let revision = self
            .rune
            .as_ref()
            .expect("active client")
            .revision
            .wrapping_add(1);
        let form = self.form(revision, &mut actions);
        let draft = self.runtime.settings().draft();
        let labels = draft.language.labels();
        let paused = self.runtime.paused();
        let visible = self.overlay.is_some();
        let snapshot = Snapshot {
            form,
            state: self.view.state().into(),
            interval_ms: draft.sampling.interval_ms,
            readings: draft
                .metrics
                .iter()
                .map(|metric| {
                    let meter = self.view.meter(*metric);
                    Meter {
                        name: metric.long_name().into(),
                        value: meter.to_string(),
                        level: meter.lit,
                    }
                })
                .collect(),
            paused,
            pause_label: if paused { labels.resume } else { labels.pause }.into(),
            overlay: self.tray.as_ref().map(|_| {
                (
                    visible,
                    if visible {
                        labels.hide_overlay
                    } else {
                        labels.show_overlay
                    }
                    .into(),
                )
            }),
            settings_label: labels.settings.into(),
            metrics_label: labels.manage_metrics.into(),
        };
        let client = self.rune.as_mut().expect("active client");
        client.actions = actions;
        client.revision = revision;
        client.pending.lock().expect("rune queue").snapshot = Some(Box::new(snapshot));
        client.notify();
    }
}

impl Drop for Rune {
    fn drop(&mut self) {
        self.wake = None;
        let deadline = Instant::now() + Duration::from_millis(300);
        while matches!(self.child.try_wait(), Ok(None)) && Instant::now() < deadline {
            thread::sleep(Duration::from_millis(5));
        }
        if let Ok(None) = self.child.try_wait() {
            let _ = self.child.kill();
        }
        let _ = self.child.wait();
    }
}

impl Desktop {
    pub(super) fn open_main(&mut self, section: Section) {
        if section == Section::Settings {
            self.editor.refresh_interfaces();
        }
        self.editor.offset = 0;
        self.section = section;
        if let Some(client) = &self.rune {
            client.pending.lock().expect("rune queue").focus = true;
            client.notify();
            return;
        }
        match Rune::launch(self) {
            Ok(client) => self.rune = Some(client),
            Err(error) => eprintln!("Rune unavailable: {error}"),
        }
    }

    pub(super) fn rune_request(
        &mut self,
        el: &ActiveEventLoop,
        pid: u32,
        request: Option<Request>,
    ) {
        let Some(client) = self.rune.as_ref().filter(|p| p.child.id() == pid) else {
            return;
        };
        let command = match request {
            None => {
                self.rune = None;
                return;
            }
            Some(Request::Choose(revision, index)) if revision == client.revision => {
                let Some(&command) = client.actions.get(index) else {
                    return;
                };
                command
            }
            Some(Request::Pause(paused)) if paused != self.runtime.paused() => Command::TogglePause,
            Some(Request::Overlay(visible))
                if self.tray.is_some() && visible != self.overlay.is_some() =>
            {
                Command::ToggleOverlay
            }
            Some(Request::Settings) => Command::Open(Section::Settings),
            Some(Request::Metrics) => Command::Open(Section::Metrics),
            Some(Request::Overview) => Command::Open(Section::Overview),
            _ => return,
        };
        self.command(el, command);
    }
}
