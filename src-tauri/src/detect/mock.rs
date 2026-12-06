use crate::generator::validator::find_mpv;
use crate::model::*;

pub fn detect_mock() -> HardwareProfile {
    let display = DisplayInfo {
        width: 1920,
        height: 1080,
        hdr_capable: false,
        edid: "LEN40A9".into(),
        id: None,
        name: None,
        primary: Some(true),
    };
    HardwareProfile {
        os: Os::Linux,
        gpu: GpuInfo {
            vendor: "Intel".into(),
            model: "UHD Graphics 620".into(),
        },
        display: display.clone(),
        displays: vec![display],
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mock_profile_is_intel_sdr_1080p() {
        let hw = detect_mock();
        assert_eq!(hw.gpu.vendor, "Intel");
        assert_eq!(hw.display.width, 1920);
        assert_eq!(hw.display.height, 1080);
        assert!(!hw.display.hdr_capable);
        assert_eq!(hw.display.edid, "LEN40A9");
        assert!(!hw.confident);
    }
}
