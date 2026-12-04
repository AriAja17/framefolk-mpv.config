use crate::generator::validator::find_mpv;
use crate::model::*;

pub fn detect_mock() -> HardwareProfile {
    HardwareProfile {
        os: Os::Linux,
        gpu: GpuInfo {
            vendor: "Intel".into(),
            model: "UHD Graphics 620".into(),
        },
        display: DisplayInfo {
            width: 1920,
            height: 1080,
            hdr_capable: false,
            edid: "LEN40A9".into(),
        },
        audio: AudioInfo {
            kind: "headphones".into(),
        },
        mpv: MpvInfo {
            version: find_mpv()
                .map(|_| "detected".into())
                .unwrap_or_else(|_| "unknown".into()),
            config_dir: crate::generator::writer::config_dir()
                .to_string_lossy()
                .to_string(),
        },
        confident: false,
        note: "Mock profile. On non-Windows systems detection is not implemented yet.".into(),
    }
}
