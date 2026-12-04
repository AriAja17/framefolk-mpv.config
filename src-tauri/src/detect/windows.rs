use crate::generator::validator::find_mpv;
use crate::generator::writer::config_dir;
use crate::model::*;
use serde_json::Value;
use std::process::Command;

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

fn vendor_from(name: &str) -> String {
    let upper = name.to_uppercase();
    if upper.contains("INTEL") {
        "Intel".into()
    } else if upper.contains("NVIDIA") || upper.contains("GEFORCE") {
        "NVIDIA".into()
    } else if upper.contains("AMD") || upper.contains("RADEON") {
        "AMD".into()
    } else {
        "Unknown".into()
    }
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
            hdr_capable: false,
            edid,
        },
        audio: AudioInfo {
            kind: "headphones".into(),
        },
        mpv: MpvInfo {
            version: mpv_version,
            config_dir: config_dir().to_string_lossy().to_string(),
        },
        confident,
        note: "HDR capability is never trusted from the OS; the wizard always asks.".into(),
    }
}
