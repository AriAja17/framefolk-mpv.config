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

fn load_rules() -> Value {
    let text = std::fs::read_to_string("docs/canonical/rules.yaml")
        .unwrap_or_else(|_| FALLBACK_RULES.to_string());
    serde_json::from_str(&text).unwrap_or_else(|_| serde_json::from_str(FALLBACK_RULES).unwrap())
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
            _ => true,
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
        if let Some(desc) = rule.get("description").and_then(Value::as_str) {
            primary_description = desc.to_string();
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
