#[allow(dead_code)]
mod mock;
#[cfg(target_os = "windows")]
mod windows;

use crate::model::HardwareProfile;

pub fn detect() -> HardwareProfile {
    #[cfg(target_os = "windows")]
    {
        windows::detect_windows()
    }
    #[cfg(not(target_os = "windows"))]
    {
        mock::detect_mock()
    }
}
