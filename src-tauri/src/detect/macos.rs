//! Best-effort macOS detection via `system_profiler`. Only called on macOS,
//! but compiled everywhere. Pure parsing is unit-tested; queries are read-only.

use crate::generator::writer::config_dir;
use crate::model::*;
use serde_json::Value;
use std::process::Command;

use super::vendor_from;

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(cmd).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Parse "1920 x 1080" style pixels string.
pub(crate) fn parse_pixels(text: &str) -> Option<(u32, u32)> {
    let lower = text.to_lowercase();
    let x = lower.find('x')?;
    let w: u32 = lower[..x].trim().parse().ok()?;
    let h: u32 = lower[x + 1..]
        .trim()
        .split(|c: char| !c.is_ascii_digit())
        .next()?
        .parse()
        .ok()?;
    Some((w, h))
}

fn mpv_version() -> String {
    run("mpv", &["--version"])
        .and_then(|s| s.lines().next().map(|l| l.to_string()))
        .unwrap_or_else(|| "not found".into())
}

#[allow(dead_code)]
pub fn detect_macos() -> HardwareProfile {
    let displays = run("system_profiler", &["SPDisplaysDataType", "-json"])
        .and_then(|s| serde_json::from_str::<Value>(&s).ok());

    let mut vendor = "Unknown".to_string();
    let mut model = "Unknown GPU".to_string();
    let mut width = 1920u32;
    let mut height = 1080u32;

    if let Some(json) = &displays {
        if let Some(list) = json.get("SPDisplaysDataType").and_then(Value::as_array) {
            if let Some(gpu) = list.first() {
                if let Some(name) = gpu.get("_name").and_then(Value::as_str) {
                    model = name.to_string();
                    vendor = vendor_from(name);
                }
                if let Some(vendor_name) = gpu.get("spdisplays_vendor").and_then(Value::as_str) {
                    vendor = vendor_from(vendor_name);
                }
                // First attached screen pixels, e.g. "_spdisplays_pixels": "1920 x 1080".
                if let Some(ndrvs) = gpu.get("spdisplays_ndrvs").and_then(Value::as_array) {
                    if let Some(screen) = ndrvs.first() {
                        if let Some(px) = screen
                            .get("_spdisplays_pixels")
                            .and_then(Value::as_str)
                            .and_then(parse_pixels)
                        {
                            width = px.0;
                            height = px.1;
                        }
                    }
                }
            }
        }
    }

    let display = DisplayInfo {
        width,
        height,
        // No trustworthy simple HDR signal; wizard confirms.
        hdr_capable: false,
        edid: String::new(),
        id: None,
        name: None,
        primary: Some(true),
    };

    HardwareProfile {
        os: Os::Macos,
        gpu: GpuInfo { vendor, model },
        display: display.clone(),
        displays: vec![display],
        // Conservative on macOS; wizard confirms.
        audio: AudioInfo {
            kind: "headphones".into(),
        },
        mpv: MpvInfo {
            version: mpv_version(),
            config_dir: config_dir().to_string_lossy().to_string(),
        },
        confident: false,
        note: "macOS detection is best-effort; the wizard always asks; your answer wins.".into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_pixels_string() {
        assert_eq!(parse_pixels("1920 x 1080"), Some((1920, 1080)));
    }

    #[test]
    fn parses_pixels_with_extra_text() {
        assert_eq!(parse_pixels("2560 x 1600 (Retina)"), Some((2560, 1600)));
    }

    #[test]
    fn pixels_none_when_unparseable() {
        assert_eq!(parse_pixels("unknown"), None);
    }

    #[test]
    fn vendor_apple_detected() {
        assert_eq!(vendor_from("Apple M1"), "Apple");
    }
}
