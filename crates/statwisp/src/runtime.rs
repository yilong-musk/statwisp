use std::{
    io,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, RecvTimeoutError, Sender},
    },
    thread::{self, JoinHandle},
    time::Instant,
};

use statwisp_core::Snapshot;

use crate::{
    Sampler, Sources,
    settings::{Metric, Settings},
};

#[derive(Debug)]
pub enum Reading {
    Waiting,
    Live(Snapshot),
    Stale,
    Paused,
    Unavailable(String),
}

enum Control {
    Start(u64, Settings),
    Pause,
    Stop,
}

struct Update {
    generation: u64,
    sample: Result<Snapshot, String>,
}

#[derive(Default)]
struct Latest(Mutex<Option<Update>>);

impl Latest {
    fn publish(&self, update: Update, wake: &impl Fn() -> bool) -> bool {
        // A filled slot already has a wakeup in flight.
        let pending = self
            .0
            .lock()
            .expect("slot poisoned")
            .replace(update)
            .is_some();
        pending || wake()
    }

    fn take(&self) -> Option<Update> {
        self.0.lock().expect("slot poisoned").take()
    }
}

pub struct Runtime {
    settings: Settings,
    reading: Reading,
    generation: u64,
    latest: Arc<Latest>,
    tray: bool,
    sources: Arc<Mutex<Sources>>,
    control: Sender<Control>,
    worker: Option<JoinHandle<()>>,
}

impl Runtime {
    pub fn start(settings: Settings, wake: impl Fn() -> bool + Send + 'static) -> io::Result<Self> {
        let (control, receiver) = mpsc::channel();
        let latest = Arc::new(Latest::default());
        let slot = latest.clone();
        let sources = Arc::new(Mutex::new(Sources::for_metrics(&settings.draft().metrics)));
        let selection = sources.clone();
        let worker = thread::Builder::new()
            .name("statwisp-sampler".into())
            .spawn(move || collect(receiver, slot, selection, wake))?;
        let mut runtime = Self {
            settings,
            reading: Reading::Waiting,
            generation: 0,
            latest,
            tray: false,
            sources,
            control,
            worker: Some(worker),
        };
        runtime.restart();
        Ok(runtime)
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn reading(&self) -> &Reading {
        &self.reading
    }

    pub fn paused(&self) -> bool {
        matches!(self.reading, Reading::Paused)
    }

    pub fn toggle_pause(&mut self) {
        if self.paused() {
            self.restart();
        } else {
            self.reading = Reading::Paused;
            self.send(Control::Pause);
        }
    }

    pub fn set_tray_available(&mut self, available: bool) {
        if self.tray != available {
            self.tray = available;
            self.update_sources();
        }
    }

    fn update_sources(&self) {
        // Tray details show every metric, including those hidden on the overlay.
        let metrics = if self.tray {
            &Metric::ALL[..]
        } else {
            &self.settings.draft().metrics
        };
        *self.sources.lock().expect("sources poisoned") = Sources::for_metrics(metrics);
    }

    pub fn configure(&mut self, settings: Settings) {
        let sampling_changed = self.settings.draft().sampling != settings.draft().sampling;
        self.settings = settings;
        self.update_sources();
        if sampling_changed && !self.paused() {
            self.restart();
        }
    }

    pub fn restart(&mut self) {
        self.generation += 1;
        self.reading = Reading::Waiting;
        self.send(Control::Start(self.generation, self.settings.clone()));
    }

    fn send(&mut self, command: Control) {
        if self.control.send(command).is_err() {
            self.reading = Reading::Unavailable("Sampler stopped".into());
        }
    }

    pub fn sample_ready(&mut self, now: Instant) {
        if let Some(update) = self.latest.take()
            && !self.paused()
            && update.generation == self.generation
        {
            self.reading = match update.sample {
                Ok(snapshot) => Reading::Live(snapshot),
                Err(error) => Reading::Unavailable(error),
            };
            self.expire(now);
        }
    }

    pub fn deadline(&self) -> Option<Instant> {
        match self.reading {
            Reading::Live(sample) => Some(sample.at + self.settings.interval() * 3),
            _ => None,
        }
    }

    pub fn expire(&mut self, now: Instant) -> bool {
        if self.deadline().is_some_and(|time| now >= time) {
            self.reading = Reading::Stale;
            true
        } else {
            false
        }
    }

    pub fn stop(&self) {
        let _ = self.control.send(Control::Stop);
    }
}

impl Drop for Runtime {
    fn drop(&mut self) {
        self.stop();
        if let Some(worker) = self.worker.take()
            && worker.join().is_err()
        {
            eprintln!("Sampler thread panicked");
        }
    }
}

fn collect(
    receiver: Receiver<Control>,
    slot: Arc<Latest>,
    sources: Arc<Mutex<Sources>>,
    wake: impl Fn() -> bool,
) {
    let mut command = receiver.recv();
    while let Ok(control) = command {
        let (generation, settings) = match control {
            Control::Stop => return,
            Control::Pause => {
                command = receiver.recv();
                continue;
            }
            Control::Start(generation, settings) => (generation, settings),
        };
        let mut sampler = Sampler::new();
        let mut deadline = Instant::now();
        command = loop {
            let selection = *sources.lock().expect("sources poisoned");
            let sample = sampler
                .as_mut()
                .map(|s| s.sample_for(&settings, selection))
                .map_err(|e| e.clone());
            if !slot.publish(Update { generation, sample }, &wake) {
                return;
            }
            if sampler.is_err() {
                break receiver.recv();
            }
            let now = Instant::now();
            deadline += settings.interval();
            if deadline <= now {
                deadline = now + settings.interval();
            }
            match receiver.recv_timeout(deadline - now) {
                Ok(next) => break Ok(next),
                Err(RecvTimeoutError::Timeout) => (),
                Err(RecvTimeoutError::Disconnected) => return,
            }
        };
    }
}

#[cfg(test)]
mod tests {
    use std::{cell::Cell, time::Duration};

    use super::*;

    #[test]
    fn coalesces_samples_until_the_consumer_takes_the_latest() {
        let slot = Latest::default();
        let calls = Cell::new(0);
        let publish = |generation| {
            slot.publish(
                Update {
                    generation,
                    sample: Err("offline".into()),
                },
                &|| {
                    assert!(slot.0.try_lock().is_ok());
                    calls.set(calls.get() + 1);
                    true
                },
            )
        };
        assert!(publish(1) && publish(2));
        assert_eq!(calls.get(), 1);
        assert_eq!(slot.take().expect("latest").generation, 2);
        assert!(publish(3));
        assert_eq!(calls.get(), 2);
    }

    #[test]
    fn resume_resets_the_baseline_and_exit_interrupts_the_wait() {
        let source = include_str!("../../../config/statwisp.example.toml").replace("1000", "10000");
        let settings = Settings::parse(&source).expect("valid interval");
        let (tx, rx) = mpsc::channel();
        let mut runtime = Runtime::start(settings, move || tx.send(()).is_ok()).expect("worker");
        rx.recv_timeout(Duration::from_secs(3))
            .expect("initial wake");
        runtime.toggle_pause();
        runtime.sample_ready(Instant::now());
        assert!(runtime.paused() && runtime.deadline().is_none());
        runtime.toggle_pause();
        rx.recv_timeout(Duration::from_secs(3))
            .expect("resume wake");
        runtime.sample_ready(Instant::now());
        let Reading::Live(sample) = runtime.reading() else {
            panic!("expected a baseline")
        };
        assert!(sample.cpu_percent.is_none() && sample.network.is_none() && sample.disk.is_none());
        let deadline = sample.at + Duration::from_secs(30);
        assert_eq!(runtime.deadline(), Some(deadline));
        assert!(runtime.expire(deadline));
        assert!(matches!(runtime.reading(), Reading::Stale));
        assert_eq!(runtime.deadline(), None);
        let start = Instant::now();
        drop(runtime);
        assert!(start.elapsed() < Duration::from_secs(1));
    }
}
