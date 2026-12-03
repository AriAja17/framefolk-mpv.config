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
#[serde(rename_all = "lowercase")]
pub enum AudioKind {
    Headphones,
    Speakers,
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
    pub priority: Priority,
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
