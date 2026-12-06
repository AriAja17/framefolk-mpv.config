use crate::generator::validator::find_mpv;
use crate::generator::writer::config_dir;
use crate::model::*;
use serde_json::Value;
use std::process::Command;

use super::edid::edid_hdr_capable;
use super::vendor_from;

fn powershell(script: &str) -> Option<String> {
    let output = Command::new("powershell.exe")
        .args(["-NoProfile", "-Command", script])
        .output()
        .ok()?;
    if !output.status.success() {
        return None;
    }
    Some(String::from_utf8_lossy(&output.stdout).trim().to_string())
}

fn bytes_to_string(value: Option<&Value>) -> String {
    let Some(Value::Array(items)) = value else {
        return String::new();
    };
    items
        .iter()
        .filter_map(|v| v.as_u64())
        .filter(|&b| b != 0)
        .map(|b| b as u8 as char)
        .collect()
}

/// Read the raw EDID bytes of the first monitor from the registry.
/// PowerShell prints the byte array as comma-separated decimals.
fn edid_bytes() -> Option<Vec<u8>> {
    let script = r#"Get-ChildItem 'HKLM:\SYSTEM\CurrentControlSet\Enum\DISPLAY' -ErrorAction SilentlyContinue | ForEach-Object { Get-ChildItem $_.PSPath -ErrorAction SilentlyContinue } | ForEach-Object { $e = (Get-ItemProperty "$($_.PSPath)\Device Parameters" -Name EDID -ErrorAction SilentlyContinue).EDID; if ($e) { ($e -join ',') } } | Select-Object -First 1"#;
    let out = powershell(script)?;
    let bytes: Vec<u8> = out
        .split(',')
        .filter_map(|s| s.trim().parse::<u8>().ok())
        .collect();
    if bytes.is_empty() {
        None
    } else {
        Some(bytes)
    }
}

/// Friendly names of the currently active audio render devices.
fn active_audio_names() -> Vec<String> {
    let script = r#"$base = 'HKLM:\SOFTWARE\Microsoft\Windows\CurrentVersion\MMDevices\Audio\Render'; Get-ChildItem $base -ErrorAction SilentlyContinue | Where-Object { $st = Get-ItemProperty $_.PSPath -Name DeviceState -ErrorAction SilentlyContinue; $st -and ($st.DeviceState -eq 1) } | ForEach-Object { $p = Get-ItemProperty "$($_.PSPath)\Properties" -ErrorAction SilentlyContinue; if ($p) { $n = $p.PSObject.Properties['{a45c254e-df1c-4efd-8020-67d146a850e0},2']; if ($n) { $n.Value } } }"#;
    let out = match powershell(script) {
        Some(o) => o,
        None => return Vec::new(),
    };
    out.lines()
        .map(|l| l.trim().to_string())
        .filter(|l| !l.is_empty())
        .collect()
}

/// Classify active render devices. Returns (kind, confident).
/// Unknown devices fall back to "headphones" with confident=false so the
/// wizard asks instead of trusting a guess.
fn classify_audio(names: &[String]) -> (String, bool) {
    for name in names {
        let lower = name.to_lowercase();
        if lower.contains("headphone")
            || lower.contains("headset")
            || lower.contains("earphone")
            || lower.contains("earbud")
        {
            return ("headphones".into(), true);
        }
    }
    for name in names {
        let lower = name.to_lowercase();
        if lower.contains("speaker") {
            return ("speakers".into(), true);
        }
    }
    ("headphones".into(), false)
}

pub fn detect_windows() -> HardwareProfile {
    let mut confident = false;

    let gpu_json = powershell(
        "Get-CimInstance Win32_VideoController | Select-Object -First 1 Name,CurrentHorizontalResolution,CurrentVerticalResolution | ConvertTo-Json -Compress",
    );
    let (gpu_name, width, height) =
        match gpu_json.and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
            Some(v) => {
                let name = v
                    .get("Name")
                    .and_then(Value::as_str)
                    .unwrap_or("Unknown GPU")
                    .to_string();
                let w = v
                    .get("CurrentHorizontalResolution")
                    .and_then(Value::as_u64)
                    .unwrap_or(1920) as u32;
                let h = v
                    .get("CurrentVerticalResolution")
                    .and_then(Value::as_u64)
                    .unwrap_or(1080) as u32;
                confident = true;
                (name, w, h)
            }
            None => ("Unknown GPU".into(), 1920, 1080),
        };

    let monitor_json = powershell(
        "Get-CimInstance -Namespace root\\wmi -ClassName WmiMonitorID | Select-Object -First 1 ManufacturerName,ProductCodeID | ConvertTo-Json -Compress",
    );
    let edid = match monitor_json.and_then(|s| serde_json::from_str::<Value>(&s).ok()) {
        Some(v) => {
            let maker = bytes_to_string(v.get("ManufacturerName"));
            let product = bytes_to_string(v.get("ProductCodeID"));
            format!("{}{}", maker, product)
        }
        None => String::new(),
    };

    // HDR capability comes from the panel's own EDID descriptor, never from
    // the OS toggle. If EDID cannot be read, capability stays unknown.
    let edid_data = edid_bytes();
    let hdr_capable = edid_data.as_deref().map(edid_hdr_capable).unwrap_or(false);
    let note = if edid_data.is_some() {
        "HDR capability was read from the panel EDID. The wizard always asks; your answer wins."
            .to_string()
    } else {
        "EDID was not readable, so HDR capability is unknown. The wizard always asks; your answer wins."
            .to_string()
    };

    let (audio_kind, audio_confident) = classify_audio(&active_audio_names());

    let mpv_version = match find_mpv() {
        Ok(path) => Command::new(path)
            .arg("--version")
            .output()
            .ok()
            .and_then(|o| {
                String::from_utf8_lossy(&o.stdout)
                    .lines()
                    .next()
                    .map(|s| s.to_string())
            })
            .unwrap_or_else(|| "unknown".into()),
        Err(_) => "not found".into(),
    };

    HardwareProfile {
        os: Os::Windows,
        gpu: GpuInfo {
            vendor: vendor_from(&gpu_name),
            model: gpu_name,
        },
        display: DisplayInfo {
            width,
            height,
            hdr_capable,
            edid,
        },
        audio: AudioInfo { kind: audio_kind },
        mpv: MpvInfo {
            version: mpv_version,
            config_dir: config_dir().to_string_lossy().to_string(),
        },
        confident: confident && audio_confident,
        note,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn audio_names_classify_headphones() {
        let names = vec!["Headphones (USB Audio)".to_string()];
        assert_eq!(classify_audio(&names), ("headphones".to_string(), true));
    }

    #[test]
    fn audio_names_classify_speakers() {
        let names = vec!["Speakers (Realtek(R) Audio)".to_string()];
        assert_eq!(classify_audio(&names), ("speakers".to_string(), true));
    }

    #[test]
    fn headphones_win_over_speakers() {
        let names = vec![
            "Speakers (Realtek(R) Audio)".to_string(),
            "Headset (WH-1000XM4 Hands-Free)".to_string(),
        ];
        assert_eq!(classify_audio(&names), ("headphones".to_string(), true));
    }

    #[test]
    fn unknown_audio_is_not_confident() {
        let names = vec!["NVIDIA High Definition Audio".to_string()];
        assert_eq!(classify_audio(&names), ("headphones".to_string(), false));
        assert_eq!(classify_audio(&[]), ("headphones".to_string(), false));
    }
}
