//! `sounds` of the user config: off, the built-in tone or the path of an audio file (#724).

use serde_json::Value;

use crate::settings::{SoundSetting, Sounds};

/// An invalid entry warns and keeps the default (off).
pub(crate) fn resolve_sounds(value: &Value, warnings: &mut Vec<String>) -> Sounds {
    let mut sounds = Sounds::default();
    let Some(obj) = value.as_object() else {
        warnings.push("sounds must be an object".into());
        return sounds;
    };
    for (key, slot) in [("blocked", &mut sounds.blocked), ("done", &mut sounds.done)] {
        match obj.get(key) {
            None => {}
            Some(Value::Bool(false)) => {}
            Some(Value::Bool(true)) => *slot = SoundSetting::Builtin,
            Some(Value::String(p)) if !p.trim().is_empty() => {
                *slot = SoundSetting::File(p.trim().to_owned());
            }
            Some(other) => warnings.push(format!(
                "sounds.{key} {other} must be true, false or the path of an audio file"
            )),
        }
    }
    sounds
}
