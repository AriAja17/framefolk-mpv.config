use crate::generator::validator::find_mpv;
use crate::generator::writer::config_dir;
use crate::model::*;
use serde_json::Value;
use std::process::Command;

use super::edid::{edid_hdr_capable, edid_resolution};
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

/// One active monitor, with its registry EDID if PowerShell could match it.
struct MonitorEntry {
    id: String,
    name: String,
    edid: Vec<u8>,
}

/// Parse the JSON emitted by `monitor_entries` (a single object or an array).
fn parse_monitors(value: &Value) -> Vec<MonitorEntry> {
    let items: Vec<&Value> = match value {
        Value::Array(list) => list.iter().collect(),
        Value::Object(_) => vec![value],
        _ => Vec::new(),
    };
    items
        .into_iter()
        .filter_map(|item| {
            let id = item.get("Id").and_then(Value::as_str)?.to_string();
            let name = item
                .get("Name")
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty())
                .map(str::to_string)
                .unwrap_or_else(|| id.clone());
            let edid = item
                .get("Edid")
                .and_then(Value::as_str)
                .map(|text| {
                    text.split(',')
                        .filter_map(|b| b.trim().parse::<u8>().ok())
                        .collect::<Vec<u8>>()
                })
                .unwrap_or_default();
            Some(MonitorEntry { id, name, edid })
        })
        .collect()
}

/// Enumerate active monitors. Resolution and HDR capability come from each
/// monitor's own EDID (best effort); `WmiMonitorID` supplies the identity.
fn monitor_entries() -> Vec<MonitorEntry> {
    let script = r#"$list = @(); Get-CimInstance -Namespace root\wmi -ClassName WmiMonitorID -ErrorAction SilentlyContinue | ForEach-Object { $inst = [string]$_.InstanceName; $parts = $inst -split '\\'; $id = if ($parts.Length -ge 2) { $parts[1] } else { $inst }; $uid = if ($parts.Length -ge 3) { ($parts[2] -replace '_\d+$', '') } else { '' }; $edid = (Get-ItemProperty -Path "HKLM:\SYSTEM\CurrentControlSet\Enum\DISPLAY\$id\$uid\Device Parameters" -Name EDID -ErrorAction SilentlyContinue).EDID; $name = ''; if ($_.UserFriendlyName) { $name = -join ($_.UserFriendlyName | Where-Object { $_ -ne 0 } | ForEach-Object { [char]$_ }) }; if (-not $name) { $name = $id }; $list += [pscustomobject]@{ Id = $inst; Name = $name; Edid = if ($edid) { ($edid -join ',') } else { '' } } }; ConvertTo-Json -InputObject @($list) -Compress -Depth 3"#;
    match powershell(script) {
        Some(out) => match serde_json::from_str::<Value>(&out) {
            Ok(value) => parse_monitors(&value),
            Err(_) => Vec::new(),
        },
        None => Vec::new(),
    }
}

/// Build the display list. Falls back to the single detected display when the
/// monitor enumeration is unavailable.
fn detect_displays(width: u32, height: u32) -> Vec<DisplayInfo> {
    let entries = monitor_entries();
    if !entries.is_empty() {
        return entries
            .iter()
            .enumerate()
            .map(|(index, entry)| {
                let resolution = edid_resolution(&entry.edid).unwrap_or((width, height));
                DisplayInfo {
                    width: resolution.0,
                    height: resolution.1,
                    hdr_capable: edid_hdr_capable(&entry.edid),
                    edid: entry.name.clone(),
                    id: Some(entry.id.clone()),
                    name: Some(entry.name.clone()),
                    primary: Some(index == 0),
                }
            })
            .collect();
    }

    let edid_name = powershell(
        "Get-CimInstance -Namespace root\\wmi -ClassName WmiMonitorID | Select-Object -First 1 ManufacturerName,ProductCodeID | ConvertTo-Json -Compress",
    )
    .and_then(|s| serde_json::from_str::<Value>(&s).ok())
    .map(|v| {
        let maker = bytes_to_string(v.get("ManufacturerName"));
        let product = bytes_to_string(v.get("ProductCodeID"));
        format!("{}{}", maker, product)
    })
    .unwrap_or_default();

    let edid_data = edid_bytes();
    let hdr_capable = edid_data.as_deref().map(edid_hdr_capable).unwrap_or(false);
    let (width, height) = edid_data
        .as_deref()
        .and_then(edid_resolution)
        .unwrap_or((width, height));

    vec![DisplayInfo {
        width,
        height,
        hdr_capable,
        edid: edid_name,
        id: None,
        name: None,
        primary: Some(true),
    }]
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

    let displays = detect_displays(width, height);
    let display = displays.first().cloned().unwrap_or_else(|| DisplayInfo {
        width,
        height,
        hdr_capable: false,
        edid: String::new(),
        id: None,
        name: None,
        primary: Some(true),
    });

    let note = if displays.iter().any(|d| !d.edid.is_empty()) {
        "HDR capability was read from each panel's EDID. The wizard always asks; your answer wins."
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
        display,
        displays,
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

    #[test]
    fn parse_monitors_accepts_single_object_and_array() {
        let single = serde_json::json!({
            "Id": "DISPLAY\\LEN40A9\\4&x_0",
            "Name": "LEN40A9",
            "Edid": "0,255,255"
        });
        let parsed = parse_monitors(&single);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].name, "LEN40A9");
        assert_eq!(parsed[0].edid, vec![0u8, 255, 255]);

        let array = serde_json::json!([
            {"Id": "DISPLAY1", "Name": "", "Edid": ""},
            {"Id": "DISPLAY2", "Name": "Second", "Edid": ""}
        ]);
        let parsed = parse_monitors(&array);
        assert_eq!(parsed.len(), 2);
        // Empty friendly name falls back to the identifier.
        assert_eq!(parsed[0].name, "DISPLAY1");
        assert_eq!(parsed[1].name, "Second");
        assert!(parsed[0].edid.is_empty());
    }

    #[test]
    #[ignore = "queries the live OS; run manually on Windows"]
    fn live_detection_returns_at_least_one_display() {
        let hw = detect_windows();
        println!("displays: {:?}", hw.displays);
        assert!(!hw.displays.is_empty());
        assert_eq!(hw.display.width, hw.displays[0].width);
        assert_eq!(hw.display.hdr_capable, hw.displays[0].hdr_capable);
    }
}
