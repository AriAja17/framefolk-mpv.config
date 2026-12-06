pub(crate) mod edid;
#[allow(dead_code)]
mod mock;
// Compiled everywhere (so it's syntax/type-checked on all hosts); only CALLED on
// its target OS. Pure parsers inside are unit-tested cross-platform.
#[allow(dead_code)]
mod linux;
#[allow(dead_code)]
mod macos;
#[cfg(target_os = "windows")]
mod windows;

use crate::model::HardwareProfile;

/// Map a vendor/GPU name to a normalized vendor string. Shared by all OS
/// backends so the detection vocabulary stays identical everywhere.
pub(crate) fn vendor_from(name: &str) -> String {
    let upper = name.to_uppercase();
    if upper.contains("INTEL") {
        "Intel".into()
    } else if upper.contains("NVIDIA") || upper.contains("GEFORCE") {
        "NVIDIA".into()
    } else if upper.contains("AMD") || upper.contains("RADEON") {
        "AMD".into()
    } else if upper.contains("APPLE") {
        "Apple".into()
    } else {
        "Unknown".into()
    }
}

pub fn detect() -> HardwareProfile {
    #[cfg(target_os = "windows")]
    {
        windows::detect_windows()
    }
    #[cfg(target_os = "linux")]
    {
        linux::detect_linux()
    }
    #[cfg(target_os = "macos")]
    {
        macos::detect_macos()
    }
    #[cfg(not(any(target_os = "windows", target_os = "linux", target_os = "macos")))]
    {
        mock::detect_mock()
    }
}
