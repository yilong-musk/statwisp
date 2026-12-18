use std::{
    fs,
    io::{self, Write},
    path::Path,
    time::Duration,
};

use serde::Deserialize;
use tempfile::NamedTempFile;
use toml_edit::{Array, DocumentMut, Value};

const DEFAULTS: &str = include_str!("../../../config/statwisp.example.toml");
pub const MIN_INTERVAL: u64 = 500;
pub const MAX_INTERVAL: u64 = 10_000;
pub const MIN_OPACITY: u8 = 20;
pub const MAX_OPACITY: u8 = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Settings(Draft);

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Draft {
    schema_version: u32,
    #[serde(default = "Metric::defaults")]
    pub metrics: Vec<Metric>,
    pub sampling: Sampling,
    #[serde(default)]
    pub taskbar: Taskbar,
    #[serde(default)]
    pub macos: MacOS,
    pub overlay: Overlay,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Taskbar {
    pub visible: bool,
}

#[derive(Clone, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(default, deny_unknown_fields)]
pub struct MacOS {
    pub all_spaces: bool,
    pub compact_menu_bar: bool,
}

impl Default for Taskbar {
    fn default() -> Self {
        Self { visible: true }
    }
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Sampling {
    pub interval_ms: u64,
    pub interfaces: Vec<String>,
}

#[derive(Clone, Debug, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Overlay {
    pub visible: bool,
    pub always_on_top: bool,
    pub click_through: bool,
    pub opacity_percent: u8,
    #[serde(default)]
    pub skin: Skin,
    #[serde(default)]
    pub size: OverlaySize,
}

#[derive(Clone, Copy, Debug, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Metric {
    Download,
    Upload,
    Cpu,
    Ram,
    Gpu,
    Vram,
    Read,
    Write,
}

impl Metric {
    pub const ALL: [Self; 8] = [
        Self::Download,
        Self::Upload,
        Self::Cpu,
        Self::Ram,
        Self::Gpu,
        Self::Vram,
        Self::Read,
        Self::Write,
    ];

    fn defaults() -> Vec<Self> {
        Self::ALL.to_vec()
    }

    fn key(self) -> &'static str {
        match self {
            Self::Download => "download",
            Self::Upload => "upload",
            Self::Cpu => "cpu",
            Self::Ram => "ram",
            Self::Gpu => "gpu",
            Self::Vram => "vram",
            Self::Read => "read",
            Self::Write => "write",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Download => "Download",
            Self::Upload => "Upload",
            Self::Cpu => "CPU",
            Self::Ram => "RAM",
            Self::Gpu => "GPU",
            Self::Vram if cfg!(all(target_os = "macos", target_arch = "aarch64")) => "Shared",
            Self::Vram => "VRAM",
            Self::Read => "Read",
            Self::Write => "Write",
        }
    }

    pub fn is_network(self) -> bool {
        matches!(self, Self::Download | Self::Upload)
    }

    pub fn split_header(metrics: &[Self]) -> (&[Self], &[Self]) {
        let leading = metrics.iter().take_while(|m| m.is_network()).count();
        // For sparse layouts, a full network header is wider than the meters below it.
        metrics.split_at(if metrics.len() <= 3 { 0 } else { leading })
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Skin {
    #[default]
    Classic,
    Graphite,
}

impl Skin {
    pub const ALL: [Self; 2] = [Self::Classic, Self::Graphite];

    pub fn key(self) -> &'static str {
        match self {
            Self::Classic => "classic",
            Self::Graphite => "graphite",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Classic => "Classic",
            Self::Graphite => "Graphite",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum OverlaySize {
    Small,
    #[default]
    Medium,
    Large,
}

impl OverlaySize {
    pub const ALL: [Self; 3] = [Self::Small, Self::Medium, Self::Large];

    pub fn key(self) -> &'static str {
        match self {
            Self::Small => "small",
            Self::Medium => "medium",
            Self::Large => "large",
        }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Small => "Small",
            Self::Medium => "Medium",
            Self::Large => "Large",
        }
    }

    pub fn dimensions_for(self, metrics: &[Metric]) -> (u16, u16) {
        let (header, columns) = Metric::split_header(metrics);
        let (width, height) = self.dimensions();
        let (padding, rate, min) = match self {
            Self::Small => (14, 86, 82),
            Self::Medium => (18, 98, 104),
            Self::Large => (24, 109, 116),
        };
        let meters = (width - padding) * columns.len() as u16 / 6;
        let rates = rate * header.len() as u16;
        let width = (padding + meters.max(rates)).max(min);
        (
            if cfg!(target_os = "windows") {
                width
            } else {
                width.max(170)
            },
            height,
        )
    }

    pub fn dimensions(self) -> (u16, u16) {
        match self {
            Self::Small => (248, 100),
            Self::Medium => (300, 116),
            Self::Large => (352, 136),
        }
    }
}

impl Settings {
    pub fn defaults() -> Result<Self, String> {
        Self::parse(DEFAULTS)
    }

    pub fn parse(source: &str) -> Result<Self, String> {
        let config: Draft = toml_edit::de::from_str(source).map_err(|e| e.to_string())?;
        config.validate()?;
        Ok(Self(config))
    }

    pub fn draft(&self) -> &Draft {
        &self.0
    }

    pub fn interval(&self) -> Duration {
        Duration::from_millis(self.0.sampling.interval_ms)
    }

    pub fn interfaces(&self) -> &[String] {
        &self.0.sampling.interfaces
    }

    pub fn overlay(&self) -> &Overlay {
        &self.0.overlay
    }
}

impl Draft {
    fn validate(&self) -> Result<(), String> {
        if self.schema_version != 1 {
            return Err("Unsupported schema_version, expected 1".into());
        }
        if self.metrics.is_empty()
            || self
                .metrics
                .iter()
                .enumerate()
                .any(|(i, metric)| self.metrics[..i].contains(metric))
        {
            return Err("Choose at least one metric and list each metric only once".into());
        }
        if !(MIN_INTERVAL..=MAX_INTERVAL).contains(&self.sampling.interval_ms) {
            return Err("sampling.interval_ms must be in 500..=10000".into());
        }
        if self
            .sampling
            .interfaces
            .iter()
            .any(|name| name.trim().is_empty())
        {
            return Err("Network interface names cannot be blank".into());
        }
        if !(MIN_OPACITY..=MAX_OPACITY).contains(&self.overlay.opacity_percent) {
            return Err("overlay.opacity_percent must be in 20..=100".into());
        }
        Ok(())
    }

    pub fn save(&self, path: &Path, active: &Settings) -> Result<Settings, String> {
        self.validate()?;
        let source = match fs::read_to_string(path) {
            Ok(source) => {
                if &Settings::parse(&source)? != active {
                    return Err("File changed on disk. Reload before saving.".into());
                }
                Some(source)
            }
            Err(e) if e.kind() == io::ErrorKind::NotFound => None,
            Err(e) => return Err(e.to_string()),
        };
        let mut doc = source
            .as_deref()
            .unwrap_or(DEFAULTS)
            .parse::<DocumentMut>()
            .map_err(|e| e.to_string())?;
        if source.is_none() || self.metrics != active.draft().metrics {
            let metrics: Array = self.metrics.iter().map(|metric| metric.key()).collect();
            doc["metrics"] = toml_edit::value(metrics);
        }
        let mut set = |section: &str, key: &str, mut value: Value| {
            let field = &mut doc[section][key];
            if let Some(existing) = field.as_value() {
                *value.decor_mut() = existing.decor().clone();
            }
            *field = toml_edit::Item::Value(value);
        };
        set(
            "sampling",
            "interval_ms",
            (self.sampling.interval_ms as i64).into(),
        );
        if source.is_none() || self.sampling.interfaces != active.interfaces() {
            let interfaces: Array = self
                .sampling
                .interfaces
                .iter()
                .map(String::as_str)
                .collect();
            set("sampling", "interfaces", interfaces.into());
        }
        set("taskbar", "visible", self.taskbar.visible.into());
        if source.is_none() || self.macos != active.draft().macos {
            set("macos", "all_spaces", self.macos.all_spaces.into());
            set(
                "macos",
                "compact_menu_bar",
                self.macos.compact_menu_bar.into(),
            );
        }
        set("overlay", "visible", self.overlay.visible.into());
        set(
            "overlay",
            "always_on_top",
            self.overlay.always_on_top.into(),
        );
        set(
            "overlay",
            "click_through",
            self.overlay.click_through.into(),
        );
        set(
            "overlay",
            "opacity_percent",
            i64::from(self.overlay.opacity_percent).into(),
        );
        set("overlay", "skin", self.overlay.skin.key().into());
        set("overlay", "size", self.overlay.size.key().into());
        let output = doc.to_string();
        let settings = Settings::parse(&output)?;
        if settings.draft() != self {
            return Err("Could not encode settings".into());
        }
        replace_file(path, output.as_bytes(), source.is_some()).map_err(|e| e.to_string())?;
        Ok(settings)
    }
}

fn replace_file(path: &Path, contents: &[u8], existing: bool) -> io::Result<()> {
    let target = if path.is_symlink() {
        path.canonicalize()?
    } else {
        path.to_owned()
    };
    let parent = target
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    fs::create_dir_all(parent)?;
    let mut file = NamedTempFile::new_in(parent)?;
    file.write_all(contents)?;
    file.as_file().sync_all()?;
    if existing {
        file.persist(target)?;
    } else {
        file.persist_noclobber(target)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn example_obeys_the_schema_and_invalid_edits_are_rejected() {
        let defaults = Settings::defaults().expect("valid defaults");
        assert!(defaults.draft().taskbar.visible);
        assert_eq!(defaults.draft().metrics, Metric::ALL);
        let legacy = DEFAULTS
            .lines()
            .filter(|line| !line.starts_with("metrics ="))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(Settings::parse(&legacy).expect("legacy defaults"), defaults);
        for invalid in ["[]", r#"["cpu", "cpu"]"#, r#"["bad"]"#] {
            assert!(Settings::parse(&format!("metrics = {invalid}\n{legacy}")).is_err());
        }
        assert_eq!(defaults.overlay().opacity_percent, 80);
        assert_eq!(defaults.overlay().skin, Skin::Classic);
        assert_eq!(defaults.overlay().size, OverlaySize::Medium);
        for (key, value) in [
            ("1000", "0"),
            ("opacity_percent = 80", "opacity_percent = 101"),
            ("classic", "unknown"),
            ("medium", "unknown"),
            ("visible", "visble"),
            ("version = 1", "version = 2"),
        ] {
            assert!(Settings::parse(&DEFAULTS.replace(key, value)).is_err());
        }
    }

    #[test]
    fn save_round_trips_and_protects_existing_settings() -> Result<(), Box<dyn std::error::Error>> {
        let dir = tempfile::tempdir()?;
        let path = dir.path().join("config/statwisp.toml");
        let active = Settings::defaults()?;
        let mut draft = active.draft().clone();
        draft.sampling.interfaces = vec![r#"Mobile "A""#.into(), "Wi-Fi".into()];
        draft.overlay.visible = false;
        let saved = draft.save(&path, &active)?;
        assert_eq!(
            Settings::parse(&fs::read_to_string(&path)?)?.draft(),
            &draft
        );
        let source = fs::read_to_string(&path)?
            .replace("[taskbar]\nvisible = true\n", "")
            .replace(
                "[macos]\nall_spaces = false\ncompact_menu_bar = false\n",
                "",
            )
            .replace("1000", "1000 # ms")
            .replace("skin = \"classic\"\n", "")
            .replace("size = \"medium\"\n", "");
        assert_eq!(Settings::parse(&source)?, saved);
        draft.overlay.skin = Skin::Graphite;
        draft.taskbar.visible = false;
        draft.macos.all_spaces = true;
        draft.macos.compact_menu_bar = true;
        draft.overlay.size = OverlaySize::Small;
        fs::write(&path, &source)?;
        draft.sampling.interval_ms = 0;
        assert!(draft.save(&path, &saved).is_err());
        draft.sampling.interval_ms = 2500;
        draft.metrics = vec![Metric::Gpu, Metric::Download, Metric::Cpu];
        assert!(draft.save(&path, &active).is_err());
        assert_eq!(fs::read_to_string(&path)?, source);
        let updated = draft.save(&path, &saved)?;
        let output = fs::read_to_string(&path)?;
        assert!(output.contains("2500 # ms"));
        assert_eq!(Settings::parse(&output)?.draft(), &draft);

        fs::remove_file(&path)?;
        draft.overlay.opacity_percent = 85;
        draft.save(&path, &updated)?;
        assert_eq!(Settings::parse(&fs::read_to_string(path)?)?.draft(), &draft);
        Ok(())
    }
}
