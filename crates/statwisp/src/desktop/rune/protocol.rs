use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize)]
pub struct Meter {
    pub name: String,
    pub value: String,
    pub level: u8,
}

#[derive(Serialize, Deserialize)]
pub struct Snapshot {
    pub form: Option<Form>,
    pub state: String,
    pub interval_ms: u64,
    pub readings: Vec<Meter>,
    pub paused: bool,
    pub pause_label: String,
    pub overlay: Option<(bool, String)>,
    pub settings_label: String,
    pub metrics_label: String,
}

#[derive(Serialize, Deserialize)]
pub enum Message {
    Snapshot(Box<Snapshot>),
    Focus,
}

#[derive(Clone, Copy, Serialize, Deserialize)]
pub enum Request {
    Overview,
    Choose(u64, usize),
    Pause(bool),
    Overlay(bool),
    Settings,
    Metrics,
}

#[derive(Serialize, Deserialize)]
pub struct Form {
    pub title: String,
    pub notice: String,
    pub error: bool,
    pub page: String,
    pub revision: u64,
    pub rows: Vec<(String, Vec<Choice>)>,
    pub navigation: Vec<Choice>,
    pub footer: Vec<Choice>,
}

#[derive(Serialize, Deserialize)]
pub struct Choice {
    pub label: String,
    pub selected: bool,
    pub index: usize,
}
