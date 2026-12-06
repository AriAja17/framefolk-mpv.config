//! Best-effort Linux detection. Only called on Linux, but compiled everywhere.
//! Pure parsers are unit-tested; live OS queries are read-only.

use crate::generator::writer::config_dir;
use crate::model::*;
use std::process::Command;

use super::edid::edid_hdr_capable;
use super::vendor_from;

fn run(cmd: &str, args: &[&str]) -> Option<String> {
    let output = Command::new(cmd).args(args).output().ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

/// Extract GPU vendor from `lspci` output (VGA/3D/Display line).
pub(crate) fn vendor_from_gpu_lspci(output: &str) -> String {
    for line in output.lines() {
        let lower = line.to_lowercase();
        if lower.contains("vga") || lower.contains("3d") || lower.contains("display") {
            return vendor_from(line);
        }
    }
    "Unknown".into()
}

/// Extract GPU model from `lspci` output (text after the last ':').
pub(crate) fn gpu_model_lspci(output: &str) -> String {
    for line in output.lines() {
        let lower = line.to_lowercase();
        if lower.contains("vga") || lower.contains("3d") || lower.contains("display") {
            if let Some(pos) = line.rfind(':') {
                let model = line[pos + 1..].trim();
                if !model.is_empty() {
                    return model.to_string();
                }
            }
        }
    }
    "Unknown GPU".into()
}

/// Parse "current WxH" from `xrandr --query` output.
pub(crate) fn parse_xrandr_current(output: &str) -> Option<(u32, u32)> {
    for line in output.lines() {
        if let Some(idx) = line.find("current") {
            let rest = line[idx + "current".len()..]
                .trim_start_matches(|c: char| c == ' ' || c == ':' || c == ',');
            let parts: Vec<&str> = rest
                .split(|c: char| c == ' ' || c == 'x' || c == 'X' || c == ',')
                .filter(|s| !s.is_empty())
                .collect();
            for pair in parts.windows(2) {
                if let (Ok(w), Ok(h)) = (pair[0].parse::<u32>(), pair[1].parse::<u32>()) {
                    return Some((w, h));
                }
            }
        }
    }
    None
}

/// GPU vendor via sysfs hex id (`/sys/class/drm/card*/device/vendor`).
fn gpu_vendor_sysfs() -> Option<String> {
    let dir = std::fs::read_dir("/sys/class/drm").ok()?;
    for entry in dir.flatten() {
        let vendor_path = entry.path().join("device/vendor");
        if let Ok(content) = std::fs::read_to_string(&vendor_path) {
            let hex = content.trim().to_lowercase();
            return Some(
                match hex.as_str() {
                    "0x8086" => "Intel",
                    "0x10de" => "NVIDIA",
                    "0x1002" | "0x1022" => "AMD",
                    _ => "Unknown",
                }
                .into(),
            );
        }
    }
    None
}

/// First non-empty EDID from `/sys/class/drm/<connector>/edid`.
fn linux_edid() -> Option<Vec<u8>> {
    let dir = std::fs::read_dir("/sys/class/drm").ok()?;
    for entry in dir.flatten() {
        let edid_path = entry.path().join("edid");
        if let Ok(bytes) = std::fs::read(&edid_path) {
            if !bytes.is_empty() {
                return Some(bytes);
            }
        }
    }
    None
}

fn mpv_version() -> String {
    run("mpv", &["--version"])
        .and_then(|s| s.lines().next().map(|l| l.to_string()))
        .unwrap_or_else(|| "not found".into())
}

#[allow(dead_code)]
pub fn detect_linux() -> HardwareProfile {
    let lspci = run("lspci", &[]).unwrap_or_default();

    let vendor = gpu_vendor_sysfs().unwrap_or_else(|| vendor_from_gpu_lspci(&lspci));
    let model = gpu_model_lspci(&lspci);

    let (width, height) = run("xrandr", &["--query"])
        .and_then(|out| parse_xrandr_current(&out))
        .unwrap_or((1920, 1080));

    let edid_data = linux_edid();
    let hdr_capable = edid_data.as_deref().map(edid_hdr_capable).unwrap_or(false);
    let note = if edid_data.is_some() {
        "HDR read from EDID where available; the wizard always asks; your answer wins."
    } else {
        "EDID not readable; HDR capability unknown. The wizard always asks; your answer wins."
    };
    let display = DisplayInfo {
        width,
        height,
        hdr_capable,
        edid: String::new(),
        id: None,
        name: None,
        primary: Some(true),
    };

    HardwareProfile {
        os: Os::Linux,
        gpu: GpuInfo { vendor, model },
        display: display.clone(),
        displays: vec![display],
        // Conservative on Linux: not reliably distinguishable; wizard confirms.
        audio: AudioInfo {
            kind: "headphones".into(),
        },
        mpv: MpvInfo {
            version: mpv_version(),
            config_dir: config_dir().to_string_lossy().to_string(),
        },
        confident: false,
        note: note.into(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lspci_vendor_intel() {
        let out = "00:02.0 VGA compatible controller: Intel Corporation UHD Graphics 620 (rev 07)";
        assert_eq!(vendor_from_gpu_lspci(out), "Intel");
    }

    #[test]
    fn lspci_vendor_unknown_without_gpu_line() {
        assert_eq!(
            vendor_from_gpu_lspci("00:1f.3 Audio device: Realtek"),
            "Unknown"
        );
    }

    #[test]
    fn lspci_model_extracted() {
        let out = "00:02.0 VGA compatible controller: Intel Corporation UHD Graphics 620 (rev 07)";
        assert_eq!(
            gpu_model_lspci(out),
            "Intel Corporation UHD Graphics 620 (rev 07)"
        );
    }

    #[test]
    fn xrandr_current_parsed() {
        let out = "Screen 0: minimum 320 x 200, current 1920 x 1080, maximum 8192 x 8192\n\
                   eDP-1 connected 1920x1080+0+0";
        assert_eq!(parse_xrandr_current(out), Some((1920, 1080)));
    }

    #[test]
    fn xrandr_current_none_when_absent() {
        assert_eq!(parse_xrandr_current("no info"), None);
    }
}
