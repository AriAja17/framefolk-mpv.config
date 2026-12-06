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
            "audio_device" => value.as_str() == Some(answers.audio_device.as_str()),
            "preset" => value.as_str() == Some(answers.preset.as_str()),
            "safe_mode" => value.as_bool().unwrap_or(false) == answers.safe_mode,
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

/// Keys that only make sense for the richer presets. `Simple` and safe mode
/// remove them so the output stays minimal and conservative.
const ADVANCED_VIDEO_KEYS: [&str; 9] = [
    "gpu-api",
    "hwdec",
    "target-colorspace-hint-mode",
    "target-prim",
    "target-trc",
    "hdr-compute-peak",
    "dither-depth",
    "deband",
    "temporal-dither",
];

/// Enforce each preset tier after the rules have been merged. The rule file
/// describes the tiers; this function guarantees the invariants ("simple" has
/// the fewest options, "quality" enables the extra picture work) and prevents a
/// hardware rule from quietly re-enabling a removed option.
fn apply_preset(options: &mut BTreeMap<String, String>, preset: Preset) {
    match preset {
        Preset::Simple => {
            for key in ADVANCED_VIDEO_KEYS {
                options.remove(key);
            }
            options.insert("vo".into(), "gpu".into());
            options.insert("tone-mapping".into(), "auto".into());
            options.insert("target-colorspace-hint".into(), "no".into());
        }
        Preset::Balanced => {}
        Preset::Quality => {
            options.insert("vo".into(), "gpu-next".into());
            options.insert("dither-depth".into(), "auto".into());
            options.insert("deband".into(), "yes".into());
            options
                .entry("temporal-dither".into())
                .or_insert_with(|| "yes".into());
        }
    }
}

/// Safe mode wins over preset and priority video rules. Audio and subtitle
/// preferences are untouched because they live on different keys.
fn apply_safe_mode(options: &mut BTreeMap<String, String>) {
    for key in ADVANCED_VIDEO_KEYS {
        options.remove(key);
    }
    options.remove("vo");
    options.remove("tone-mapping");
    options.remove("target-colorspace-hint");
    options.insert("vo".into(), "gpu".into());
    options.insert("hwdec".into(), "no".into());
    options.insert("target-colorspace-hint".into(), "no".into());
    options.insert("tone-mapping".into(), "auto".into());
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

    let slang = answers.subtitle_language.trim();
    if !slang.is_empty() {
        primary_options.insert("slang".into(), slang.to_string());
    }
    if let Some(lang) = answers
        .audio_language
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        primary_options.insert("alang".into(), lang.to_string());
    }
    if let Some(size) = answers.sub_font_size.filter(|size| *size > 0) {
        primary_options.insert("sub-font-size".into(), size.to_string());
    }

    // Preset tier, then safe mode (safe mode wins over both preset and priority
    // video rules). Audio/subtitle keys are untouched.
    apply_preset(&mut primary_options, answers.preset);
    if answers.safe_mode {
        apply_safe_mode(&mut primary_options);
    }

    let mut profiles = vec![GeneratedProfile {
        id: main_id.clone(),
        description: primary_description,
        options: primary_options,
    }];

    if let Some(options) = subs_options {
        profiles.push(GeneratedProfile {
            id: "auto-subs-file".into(),
            description: "External subtitle chosen in Framefolk".into(),
            options,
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
    if answers.safe_mode {
        mpv_conf.push_str(
            "# Safe mode: conservative video settings (no hardware decoding, no HDR signaling).\n\n",
        );
    }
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
        let display = DisplayInfo {
            width: 1920,
            height: 1080,
            hdr_capable: false,
            edid: "LEN40A9".into(),
            id: Some("DISPLAY1".into()),
            name: Some("LEN40A9".into()),
            primary: Some(true),
        };
        HardwareProfile {
            os: Os::Windows,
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
            audio_language: Some("eng".into()),
            sub_font_size: None,
            priority: Priority::Quality,
            preset: Preset::Balanced,
            safe_mode: false,
            display_index: None,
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
        assert_eq!(rules.len(), 13, "embedded should have all 13 rules");
        let ids: Vec<&str> = rules
            .iter()
            .filter_map(|r| r.get("id").and_then(Value::as_str))
            .collect();
        for expected in [
            "auto-generic",
            "auto-intel-sdr",
            "auto-hdr-display",
            "preset-simple",
            "preset-balanced",
            "preset-quality",
            "auto-audio-laptop",
            "auto-audio-headphones",
            "auto-audio-home-theater",
            "auto-quality",
            "auto-battery",
            "safe-mode",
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

    #[test]
    fn preset_tiers_change_option_count() {
        let hw = hw_intel_sdr();
        let mut simple = base_answers();
        simple.preset = Preset::Simple;
        let mut balanced = base_answers();
        balanced.preset = Preset::Balanced;
        let mut quality = base_answers();
        quality.preset = Preset::Quality;

        let simple_opts = profile(&build(&hw, &simple), "auto-intel-sdr")
            .options
            .len();
        let balanced_opts = profile(&build(&hw, &balanced), "auto-intel-sdr")
            .options
            .len();
        let quality_opts = profile(&build(&hw, &quality), "auto-intel-sdr")
            .options
            .len();

        assert!(
            simple_opts < balanced_opts,
            "simple ({simple_opts}) must have fewer options than balanced ({balanced_opts})"
        );
        assert!(
            quality_opts > balanced_opts,
            "quality ({quality_opts}) must have more options than balanced ({balanced_opts})"
        );
    }

    #[test]
    fn quality_preset_enables_gpu_next_and_dithering() {
        let mut answers = base_answers();
        answers.preset = Preset::Quality;
        let config = build(&hw_intel_sdr(), &answers);
        let main = profile(&config, "auto-intel-sdr");
        assert_eq!(main.options.get("vo").map(String::as_str), Some("gpu-next"));
        assert_eq!(main.options.get("deband").map(String::as_str), Some("yes"));
        assert_eq!(
            main.options.get("dither-depth").map(String::as_str),
            Some("auto")
        );
    }

    #[test]
    fn simple_preset_is_safe_and_small() {
        let mut answers = base_answers();
        answers.preset = Preset::Simple;
        let config = build(&hw_intel_sdr(), &answers);
        let main = profile(&config, "auto-intel-sdr");
        assert_eq!(main.options.get("vo").map(String::as_str), Some("gpu"));
        assert_eq!(
            main.options.get("tone-mapping").map(String::as_str),
            Some("auto")
        );
        assert!(!main.options.contains_key("hwdec"));
        assert!(!main.options.contains_key("gpu-api"));
        assert!(!config.mpv_conf.contains("gpu-next"));
    }

    #[test]
    fn safe_mode_overrides_quality_video() {
        let mut answers = base_answers();
        answers.preset = Preset::Quality;
        answers.safe_mode = true;
        let config = build(&hw_intel_sdr(), &answers);

        assert!(config.mpv_conf.contains("hwdec=no"));
        assert!(!config.mpv_conf.contains("gpu-next"));
        assert!(!config.mpv_conf.contains("d3d11va"));
        assert!(config.mpv_conf.contains("vo=gpu\n"));
        assert!(config.mpv_conf.contains("target-colorspace-hint=no"));
        assert!(config.mpv_conf.contains("Safe mode"));
        // Audio preferences still apply in safe mode.
        assert!(config.mpv_conf.contains("audio-channels=stereo"));
    }

    #[test]
    fn subtitle_and_audio_preferences_are_emitted_only_when_set() {
        let mut answers = base_answers();
        answers.subtitle_language = "ind".into();
        answers.audio_language = Some("jpn".into());
        answers.sub_font_size = Some(48);
        let config = build(&hw_intel_sdr(), &answers);
        let main = profile(&config, "auto-intel-sdr");
        assert_eq!(main.options.get("slang").map(String::as_str), Some("ind"));
        assert_eq!(main.options.get("alang").map(String::as_str), Some("jpn"));
        assert_eq!(
            main.options.get("sub-font-size").map(String::as_str),
            Some("48")
        );

        let mut empty = base_answers();
        empty.subtitle_language = String::new();
        empty.audio_language = Some("  ".into());
        empty.sub_font_size = Some(0);
        let config = build(&hw_intel_sdr(), &empty);
        let main = profile(&config, "auto-intel-sdr");
        assert!(!main.options.contains_key("slang"));
        assert!(!main.options.contains_key("alang"));
        assert!(!main.options.contains_key("sub-font-size"));
    }

    #[test]
    fn audio_presets_are_distinct() {
        let hw = hw_intel_sdr();

        let mut laptop = base_answers();
        laptop.audio_device = AudioKind::Laptop;
        let laptop_conf = build(&hw, &laptop);
        let laptop_main = profile(&laptop_conf, "auto-intel-sdr");
        assert_eq!(
            laptop_main
                .options
                .get("audio-channels")
                .map(String::as_str),
            Some("stereo")
        );
        assert!(!laptop_main.options.contains_key("audio-exclusive"));

        let mut headphones = base_answers();
        headphones.audio_device = AudioKind::Headphones;
        let hp = build(&hw, &headphones);
        let hp_main = profile(&hp, "auto-intel-sdr");
        assert_eq!(
            hp_main.options.get("audio-channels").map(String::as_str),
            Some("stereo")
        );
        assert_eq!(
            hp_main.options.get("audio-exclusive").map(String::as_str),
            Some("yes")
        );

        let mut theater = base_answers();
        theater.audio_device = AudioKind::HomeTheater;
        let ht = build(&hw, &theater);
        let ht_main = profile(&ht, "auto-intel-sdr");
        assert_eq!(
            ht_main.options.get("audio-channels").map(String::as_str),
            Some("auto")
        );
        assert_eq!(
            ht_main.options.get("audio-exclusive").map(String::as_str),
            Some("yes")
        );
    }

    #[test]
    fn display_choice_changes_the_hdr_target_when_screen_is_unknown() {
        let mut hw = hw_intel_sdr();
        let mut hdr = hw.display.clone();
        hdr.width = 3840;
        hdr.hdr_capable = true;
        hdr.edid = "HDRPANEL".into();
        hw.displays = vec![hw.display.clone(), hdr];

        let mut answers = base_answers();
        answers.screen = ScreenKind::Unknown;

        let first = crate::commands::select_display(hw.clone(), Some(0));
        assert_eq!(build(&first, &answers).profiles[0].id, "auto-intel-sdr");

        let second = crate::commands::select_display(hw, Some(1));
        assert_eq!(build(&second, &answers).profiles[0].id, "auto-hdr-display");
    }

    #[test]
    #[ignore = "requires mpv installed; run manually"]
    fn preset_and_safe_mode_configs_validate_with_mpv() {
        let hw = hw_intel_sdr();
        let cases = [
            ("simple", Preset::Simple, false),
            ("balanced", Preset::Balanced, false),
            ("quality", Preset::Quality, false),
            ("safe", Preset::Quality, true),
        ];
        for (tag, preset, safe_mode) in cases {
            let mut answers = base_answers();
            answers.preset = preset;
            answers.safe_mode = safe_mode;
            let config = build(&hw, &answers);

            let dir = std::env::temp_dir().join(format!(
                "ff-validate-{tag}-{}-{}",
                std::process::id(),
                std::time::SystemTime::now()
                    .duration_since(std::time::UNIX_EPOCH)
                    .unwrap()
                    .as_nanos()
            ));
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("mpv.conf"), &config.mpv_conf).unwrap();
            std::fs::write(dir.join("input.conf"), &config.input_conf).unwrap();

            let report = crate::generator::validator::validate(&dir.join("mpv.conf"));
            assert!(
                report.ok,
                "{tag} config failed validation: {:?}",
                report.messages
            );
            std::fs::remove_dir_all(&dir).ok();
        }
    }
}
