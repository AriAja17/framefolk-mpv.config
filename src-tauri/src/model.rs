use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(rename_all = "lowercase")]
pub enum Os {
    Windows,
    Linux,
    Macos,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GpuInfo {
    pub vendor: String,
    pub model: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayInfo {
    pub width: u32,
    pub height: u32,
    pub hdr_capable: bool,
    pub edid: String,
    /// Stable OS identifier for the monitor, when available.
    #[serde(default)]
    pub id: Option<String>,
    /// Human-friendly monitor name, when available.
    #[serde(default)]
    pub name: Option<String>,
    /// True for the primary display. Best effort; older JSON may omit it.
    #[serde(default)]
    pub primary: Option<bool>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AudioInfo {
    pub kind: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MpvInfo {
    pub version: String,
    pub config_dir: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct HardwareProfile {
    pub os: Os,
    pub gpu: GpuInfo,
    pub display: DisplayInfo,
    #[serde(default)]
    pub displays: Vec<DisplayInfo>,
    pub audio: AudioInfo,
    pub mpv: MpvInfo,
    #[serde(default)]
    pub confident: bool,
    #[serde(default)]
    pub note: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum ScreenKind {
    Sdr,
    Hdr,
    Unknown,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AudioKind {
    Laptop,
    Headphones,
    HomeTheater,
}

impl AudioKind {
    pub fn as_str(&self) -> &'static str {
        match self {
            AudioKind::Laptop => "laptop",
            AudioKind::Headphones => "headphones",
            AudioKind::HomeTheater => "home_theater",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Preset {
    Simple,
    Balanced,
    Quality,
}

impl Default for Preset {
    fn default() -> Self {
        Preset::Balanced
    }
}

impl Preset {
    pub fn as_str(&self) -> &'static str {
        match self {
            Preset::Simple => "simple",
            Preset::Balanced => "balanced",
            Preset::Quality => "quality",
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Priority {
    Quality,
    Battery,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct WizardAnswers {
    pub screen: ScreenKind,
    pub audio_device: AudioKind,
    pub subtitle_language: String,
    #[serde(default)]
    pub audio_language: Option<String>,
    #[serde(default)]
    pub sub_font_size: Option<u32>,
    pub priority: Priority,
    #[serde(default)]
    pub preset: Preset,
    #[serde(default)]
    pub safe_mode: bool,
    #[serde(default)]
    pub display_index: Option<usize>,
    pub subtitle_file: Option<String>,
    #[serde(default)]
    pub make_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratedProfile {
    pub id: String,
    pub description: String,
    pub options: BTreeMap<String, String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GeneratedConfig {
    pub mpv_conf: String,
    pub input_conf: String,
    pub profiles: Vec<GeneratedProfile>,
    pub make_default: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ValidationReport {
    pub ok: bool,
    pub messages: Vec<String>,
}

/// The user's current config files, read without modifying them.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExistingConfig {
    pub mpv_conf: String,
    pub input_conf: String,
    pub mpv_conf_path: String,
    pub input_conf_path: String,
    pub exists: bool,
}

/// Exactly what `apply_config` would write, shown without writing anything.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct MergedPreview {
    pub mpv_conf: String,
    pub input_conf: String,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wizard_answers_accept_legacy_json_with_defaults() {
        let legacy = r#"{
            "screen": "sdr",
            "audio_device": "headphones",
            "subtitle_language": "eng,ind",
            "priority": "quality",
            "subtitle_file": null
        }"#;
        let answers: WizardAnswers = serde_json::from_str(legacy).unwrap();
        assert_eq!(answers.preset, Preset::Balanced);
        assert!(!answers.safe_mode);
        assert_eq!(answers.display_index, None);
        assert_eq!(answers.audio_language, None);
        assert_eq!(answers.sub_font_size, None);
    }

    #[test]
    fn audio_kind_uses_snake_case_wire_values() {
        assert_eq!(
            serde_json::to_string(&AudioKind::HomeTheater).unwrap(),
            "\"home_theater\""
        );
        let kind: AudioKind = serde_json::from_str("\"laptop\"").unwrap();
        assert!(matches!(kind, AudioKind::Laptop));
    }

    #[test]
    fn preset_uses_lowercase_wire_values() {
        let preset: Preset = serde_json::from_str("\"quality\"").unwrap();
        assert_eq!(preset, Preset::Quality);
    }

    #[test]
    fn hardware_profile_parses_old_json_without_displays() {
        let old = r#"{
            "os": "windows",
            "gpu": {"vendor": "Intel", "model": "UHD Graphics 620"},
            "display": {"width": 1920, "height": 1080, "hdr_capable": false, "edid": "LEN40A9"},
            "audio": {"kind": "headphones"},
            "mpv": {"version": "mpv v0.38.0", "config_dir": "C:/mpv"}
        }"#;
        let hw: HardwareProfile = serde_json::from_str(old).unwrap();
        assert!(hw.displays.is_empty());
        assert_eq!(hw.display.width, 1920);
        assert_eq!(hw.display.id, None);
        assert_eq!(hw.display.primary, None);
    }
}
