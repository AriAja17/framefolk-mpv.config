use crate::model::*;
use serde_json::Value;
use std::collections::BTreeMap;
use std::path::Path;

const FALLBACK_RULES: &str = r#"{
  "rules": [
    {"id":"auto-intel-sdr","description":"Intel GPU with an SDR panel","when":{"gpu_vendor":"Intel","display_hdr":false},"options":{
      "vo":"gpu-next","gpu-api":"d3d11","hwdec":"d3d11va",
      "target-colorspace-hint":"yes","target-colorspace-hint-mode":"target",
      "target-prim":"bt.709","target-trc":"gamma2.2","tone-mapping":"bt.2446a",
      "hdr-compute-peak":"auto","ao":"wasapi","audio-exclusive":"yes","audio-channels":"stereo"
    }},
    {"id":"auto-hdr-display","description":"Genuine HDR panel","when":{"display_hdr":true},"options":{
      "vo":"gpu-next","target-colorspace-hint":"auto","target-colorspace-hint-mode":"target"
    }},
    {"id":"auto-headphones","description":"Headphones or IEM","when":{"audio_device":"headphones"},"options":{"audio-channels":"stereo"}},
    {"id":"auto-battery","description":"Battery priority","when":{"priority":"battery"},"options":{"profile":"fast"}}
  ]
}"#;

/// Full rules embedded into the binary at compile time (committed source copy,
/// NOT the git-ignored `docs/` tree). Used when `docs/canonical/rules.yaml`
/// is not readable at runtime (e.g. packaged app), so release builds still get
/// the complete rule set (incl. `auto-subs-file`, `auto-quality`).
const EMBEDDED_RULES: &str = include_str!("../../rules.yaml");

fn load_rules() -> Value {
    // Prefer reading the canonical file fresh in dev (edits apply without a
    // rebuild); always fall back to the embedded full copy, then the tiny
    // built-in last resort.
    let manifest_dir = env!("CARGO_MANIFEST_DIR");
    let canonical = Path::new(manifest_dir).join("../docs/canonical/rules.yaml");
    let text = std::fs::read_to_string(&canonical).unwrap_or_else(|_| EMBEDDED_RULES.to_string());
    serde_json::from_str::<Value>(&text)
        .or_else(|_| serde_json::from_str::<Value>(EMBEDDED_RULES))
        .unwrap_or_else(|_| serde_json::from_str::<Value>(FALLBACK_RULES).unwrap())
}

fn screen_is_hdr(hw: &HardwareProfile, answers: &WizardAnswers) -> bool {
    match answers.screen {
        ScreenKind::Hdr => true,
        ScreenKind::Sdr => false,
        ScreenKind::Unknown => hw.display.hdr_capable,
    }
}

fn matches(when: &Value, hw: &HardwareProfile, answers: &WizardAnswers) -> bool {
    let Some(map) = when.as_object() else {
        return true;
    };
    for (key, value) in map {
        let ok = match key.as_str() {
            "gpu_vendor" => value.as_str() == Some(hw.gpu.vendor.as_str()),
            "display_hdr" => value.as_bool().unwrap_or(false) == screen_is_hdr(hw, answers),
            "audio_device" => {
                let actual = match answers.audio_device {
                    AudioKind::Headphones => "headphones",
                    AudioKind::Speakers => "speakers",
                };
                value.as_str() == Some(actual)
            }
            "priority" => {
                let actual = match answers.priority {
                    Priority::Quality => "quality",
                    Priority::Battery => "battery",
                };
                value.as_str() == Some(actual)
            }
            "subtitle_file_selected" => {
                value.as_bool().unwrap_or(false) == answers.subtitle_file.is_some()
            }
            _ => false,
        };
        if !ok {
            return false;
        }
    }
    true
}

fn option_map(value: &Value) -> BTreeMap<String, String> {
    let mut out = BTreeMap::new();
    if let Some(map) = value.as_object() {
        for (k, v) in map {
            let text = match v {
                Value::String(s) => s.clone(),
                Value::Bool(b) => b.to_string(),
                Value::Number(n) => n.to_string(),
                Value::Null => continue,
                _ => continue,
            };
            out.insert(k.clone(), text);
        }
    }
    out
}

fn primary_id(hw: &HardwareProfile, answers: &WizardAnswers) -> String {
    if screen_is_hdr(hw, answers) {
        "auto-hdr-display".into()
    } else if hw.gpu.vendor == "Intel" {
        "auto-intel-sdr".into()
    } else {
        "auto-generic".into()
    }
}

/// Remap a Windows-named value to a portable `auto`, or None to keep it.
/// Pure + testable regardless of host OS. Only applied when `!cfg!(windows)`.
fn windows_only_remap(key: &str, value: &str) -> Option<&'static str> {
    match (key, value) {
        ("gpu-api", "d3d11") => Some("auto"),
        ("hwdec", "d3d11va") => Some("auto"),
        ("ao", "wasapi") => Some("auto"),
        _ => None,
    }
}

fn remap_windows_only(options: &mut BTreeMap<String, String>) {
    for (key, value) in options.iter_mut() {
        if let Some(portable) = windows_only_remap(key, value) {
            *value = portable.to_string();
        }
    }
}

fn render_profile(profile: &GeneratedProfile) -> String {
    let mut out = format!("[{}]\n", profile.id);
    if !profile.description.is_empty() {
        out.push_str(&format!("profile-desc=\"{}\"\n", profile.description));
    }
    out.push_str("profile-restore=copy-equal\n");
    for (k, v) in &profile.options {
        out.push_str(&format!("{}={}\n", k, v));
    }
    out
}

pub fn build(hw: &HardwareProfile, answers: &WizardAnswers) -> GeneratedConfig {
    let rules = load_rules();
    let list = rules
        .get("rules")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    let main_id = primary_id(hw, answers);

    let mut primary_options = BTreeMap::new();
    let mut primary_description = "Framefolk detected setup".to_string();
    let mut subs_options: Option<BTreeMap<String, String>> = None;

    for rule in &list {
        let id = rule.get("id").and_then(Value::as_str).unwrap_or("");
        if !matches(rule.get("when").unwrap_or(&Value::Null), hw, answers) {
            continue;
        }
        if id == "auto-subs-file" {
            let mut opts = option_map(rule.get("options").unwrap_or(&Value::Null));
            if let Some(sub) = &answers.subtitle_file {
                let normalized = sub.replace('\\', "/");
                let font_dir = Path::new(sub)
                    .parent()
                    .map(|p| p.to_string_lossy().replace('\\', "/"))
                    .unwrap_or_default();
                for value in opts.values_mut() {
                    if value == "REPLACE_WITH_SELECTED_SUBTITLE" {
                        *value = normalized.clone();
                    }
                    if value == "REPLACE_WITH_FONT_DIRECTORY" {
                        *value = font_dir.clone();
                    }
                }
            }
            subs_options = Some(opts);
            continue;
        }
        if id == main_id.as_str() {
            if let Some(desc) = rule.get("description").and_then(Value::as_str) {
                primary_description = desc.to_string();
            }
        }
        for (k, v) in option_map(rule.get("options").unwrap_or(&Value::Null)) {
            primary_options.insert(k, v);
        }
    }

    if !answers.subtitle_language.is_empty() {
        primary_options.insert("slang".into(), answers.subtitle_language.clone());
    }

    let mut profiles = vec![GeneratedProfile {
        id: main_id.clone(),
        description: primary_description,
        options: primary_options,
    }];

    if subs_options.is_some() {
        profiles.push(GeneratedProfile {
            id: "auto-subs-file".into(),
            description: "External subtitle chosen in Framefolk".into(),
            options: subs_options.unwrap(),
        });
    }

    // Cross-OS: on non-Windows, replace OS-named options with portable `auto`.
    // Windows output is unchanged. (Generated rules are authored Windows-first.)
    if !cfg!(windows) {
        for p in profiles.iter_mut() {
            remap_windows_only(&mut p.options);
        }
    }

    let mut mpv_conf = String::from("# AUTO-GENERATED by Framefolk. Do not edit manually.\n\n");
    if answers.make_default {
        mpv_conf.push_str(&format!("profile={}\n\n", main_id));
    }
    for p in &profiles {
        mpv_conf.push_str(&render_profile(p));
        mpv_conf.push('\n');
    }

    let mut input_conf = String::from("# AUTO-GENERATED by Framefolk. Do not edit manually.\n");
    input_conf.push_str(&format!("F6  apply-profile {}\n", main_id));
    input_conf.push_str(&format!("Shift+F6  apply-profile {} restore\n", main_id));
    if profiles.iter().any(|p| p.id == "auto-subs-file") {
        input_conf.push_str("F7  apply-profile auto-subs-file\n");
        input_conf.push_str("Shift+F7  apply-profile auto-subs-file restore\n");
    }

    GeneratedConfig {
        mpv_conf,
        input_conf,
        profiles,
        make_default: answers.make_default,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn hw_intel_sdr() -> HardwareProfile {
        HardwareProfile {
            os: Os::Windows,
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
                version: "mpv v0.38.0".into(),
                config_dir: "C:/mpv".into(),
            },
            confident: true,
            note: String::new(),
        }
    }

    fn base_answers() -> WizardAnswers {
        WizardAnswers {
            screen: ScreenKind::Sdr,
            audio_device: AudioKind::Headphones,
            subtitle_language: "eng,ind".into(),
            priority: Priority::Quality,
            subtitle_file: None,
            make_default: false,
        }
    }

    fn profile<'a>(config: &'a GeneratedConfig, id: &str) -> &'a GeneratedProfile {
        config
            .profiles
            .iter()
            .find(|p| p.id == id)
            .unwrap_or_else(|| panic!("profile {id} not found"))
    }

    #[test]
    fn intel_sdr_uses_intel_profile() {
        let config = build(&hw_intel_sdr(), &base_answers());
        let main = &config.profiles[0];
        assert_eq!(main.id, "auto-intel-sdr");
        assert_eq!(main.options.get("vo").map(String::as_str), Some("gpu-next"));
        assert_eq!(
            main.options.get("target-prim").map(String::as_str),
            Some("bt.709")
        );
        assert_eq!(
            main.options.get("slang").map(String::as_str),
            Some("eng,ind")
        );
    }

    #[test]
    fn hdr_answer_switches_to_hdr_profile() {
        let mut answers = base_answers();
        answers.screen = ScreenKind::Hdr;
        let config = build(&hw_intel_sdr(), &answers);
        assert_eq!(config.profiles[0].id, "auto-hdr-display");
    }

    #[test]
    fn battery_priority_uses_fast_profile() {
        let mut answers = base_answers();
        answers.priority = Priority::Battery;
        let config = build(&hw_intel_sdr(), &answers);
        assert_eq!(
            config.profiles[0]
                .options
                .get("profile")
                .map(String::as_str),
            Some("fast")
        );
    }

    #[test]
    fn subtitle_file_adds_subs_profile_without_placeholder() {
        let mut answers = base_answers();
        answers.subtitle_file = Some("C:/media/movie.ass".into());
        let config = build(&hw_intel_sdr(), &answers);

        let subs = profile(&config, "auto-subs-file");
        assert_eq!(
            subs.options.get("sub-file").map(String::as_str),
            Some("C:/media/movie.ass")
        );
        assert_eq!(
            subs.options.get("sub-fonts-dir").map(String::as_str),
            Some("C:/media")
        );
        for value in subs.options.values() {
            assert!(!value.contains("REPLACE_WITH"));
        }
        assert!(config.input_conf.contains("F7"));
    }

    #[test]
    fn make_default_writes_profile_line() {
        let mut answers = base_answers();
        answers.make_default = true;
        let config = build(&hw_intel_sdr(), &answers);
        assert!(config.mpv_conf.contains("profile=auto-intel-sdr"));
    }

    #[test]
    fn generated_files_start_with_marker() {
        let config = build(&hw_intel_sdr(), &base_answers());
        assert!(config.mpv_conf.starts_with("# AUTO-GENERATED by Framefolk"));
        assert!(config
            .input_conf
            .starts_with("# AUTO-GENERATED by Framefolk"));
    }

    #[test]
    fn windows_only_options_remap_to_portable_auto() {
        assert_eq!(windows_only_remap("gpu-api", "d3d11"), Some("auto"));
        assert_eq!(windows_only_remap("hwdec", "d3d11va"), Some("auto"));
        assert_eq!(windows_only_remap("ao", "wasapi"), Some("auto"));
        // Already-portable values and unrelated keys are untouched.
        assert_eq!(windows_only_remap("gpu-api", "auto"), None);
        assert_eq!(windows_only_remap("ao", "pulse"), None);
        assert_eq!(windows_only_remap("vo", "gpu-next"), None);
        assert_eq!(windows_only_remap("profile", "fast"), None);
    }

    #[test]
    fn embedded_rules_are_full_and_valid() {
        // EMBEDDED_RULES (committed src-tauri/rules.yaml, embedded via
        // include_str!) must parse and contain the COMPLETE rule set, so
        // packaged releases don't silently lose rules.
        let value: Value = serde_json::from_str(EMBEDDED_RULES).unwrap();
        let rules = value.get("rules").and_then(Value::as_array).unwrap();
        assert_eq!(rules.len(), 7, "embedded should have all 7 rules");
        let ids: Vec<&str> = rules
            .iter()
            .filter_map(|r| r.get("id").and_then(Value::as_str))
            .collect();
        for expected in [
            "auto-generic",
            "auto-intel-sdr",
            "auto-hdr-display",
            "auto-headphones",
            "auto-quality",
            "auto-battery",
            "auto-subs-file",
        ] {
            assert!(ids.contains(&expected), "missing embedded rule {expected}");
        }
    }

    #[test]
    fn primary_profile_desc_comes_from_main_rule() {
        let config = build(&hw_intel_sdr(), &base_answers());
        assert!(config.profiles[0]
            .description
            .to_lowercase()
            .contains("intel"));
    }

    #[test]
    fn unknown_condition_key_does_not_match() {
        let when = serde_json::json!({ "not_a_real_key": true });
        assert!(!matches(&when, &hw_intel_sdr(), &base_answers()));
    }
}
