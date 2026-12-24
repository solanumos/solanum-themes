use std::fs;
use std::path::{Path, PathBuf};

use serde_json::{Map, Value};
use solanum_common::fs as atomic;
use solanum_common::theme::Colour;
use solanum_common::words::t;

use crate::toolkits::{config, yours};
use crate::{store, switch};

const HOMES: [&str; 4] = [
    "chromium",
    "google-chrome",
    "BraveSoftware/Brave-Browser",
    "net.imput.helium",
];
const KEYS: [&str; 2] = ["user_color2", "color_scheme2"];

fn record() -> PathBuf {
    switch::state().join(".chromium")
}

fn running(home: &Path) -> bool {
    let Ok(target) = fs::read_link(home.join("SingletonLock")) else {
        return false;
    };
    let target = target.to_string_lossy();
    let pid = target
        .rsplit_once('-')
        .and_then(|(_, pid)| pid.parse().ok());
    pid.is_none_or(switch::alive)
}

fn json(path: &Path) -> Option<Value> {
    serde_json::from_str(&yours(path).ok()?).ok()
}

fn guarded(profile: &Path) -> bool {
    ["Secure Preferences", "Preferences"].iter().any(|name| {
        json(&profile.join(name))
            .is_some_and(|value| value.pointer("/protection/macs/browser/theme").is_some())
    })
}

fn table<'a>(map: &'a mut Map<String, Value>, key: &str) -> Option<&'a mut Map<String, Value>> {
    map.entry(key)
        .or_insert_with(|| Value::Object(Map::new()))
        .as_object_mut()
}

fn paint(path: &Path, wanted: [i64; 2], painted: &mut Map<String, Value>) -> Option<String> {
    let left = |why: &str| Some(t("%s %s, so it's left as it is", &[&path.display(), &why]));
    let text = match yours(path) {
        Ok(text) => text,
        Err(problem) => return Some(problem),
    };
    let Ok(Value::Object(mut prefs)) = serde_json::from_str(&text) else {
        return left("isn't JSON of an object");
    };
    let Some(theme) = table(&mut prefs, "browser").and_then(|browser| table(browser, "theme"))
    else {
        return left("has a browser.theme that isn't an object");
    };
    let place = path.to_string_lossy().into_owned();
    let last = match painted.get(&place).and_then(Value::as_array) {
        Some(last) => last.clone(),
        None => given(theme),
    };
    let mut ours = Vec::new();
    let mut changed = false;
    for (index, (key, value)) in KEYS.into_iter().zip(wanted).enumerate() {
        let before = last.get(index).cloned().unwrap_or_default();
        let value = Value::from(value);
        if theme.get(key).is_none_or(|now| *now == before) {
            changed |= theme.get(key) != Some(&value);
            theme.insert(key.to_string(), value.clone());
            ours.push(value);
        } else {
            ours.push(before);
        }
    }
    if changed {
        let text = Value::Object(prefs).to_string();
        if let Err(error) = atomic::write(path, text.as_bytes()) {
            return Some(t("%s can't be written: %s", &[&path.display(), &error]));
        }
    }
    painted.insert(place, Value::from(ours));
    None
}

fn values(name: &str) -> Option<[i64; 2]> {
    let theme = store::load(name).ok()?;
    let own = store::folder(name)
        .and_then(|folder| atomic::read_text(&folder.join("chromium.theme"), 64).ok())
        .and_then(|text| {
            let parts: Vec<u8> = text
                .trim()
                .split(',')
                .map(|part| part.trim().parse().ok())
                .collect::<Option<_>>()?;
            let [r, g, b] = parts[..] else {
                return None;
            };
            Colour::parse(&format!("#{r:02X}{g:02X}{b:02X}"))
        });
    let colour = own.unwrap_or(theme.colour("bg")).to_string();
    let rgb = i64::from_str_radix(&colour[1..], 16).unwrap_or(0);
    let argb = i64::from((0xFF00_0000 | rgb) as u32 as i32);
    let dark = theme.value("mode") == Some("dark");
    Some([argb, if dark { 2 } else { 1 }])
}

fn given(theme: &Map<String, Value>) -> Vec<Value> {
    let now = KEYS.map(|key| theme.get(key).cloned().unwrap_or_default());
    let mut made = store::names().into_iter().filter_map(|name| values(&name));
    if now[0].is_i64() && made.any(|made| made.map(Value::from) == now) {
        now.to_vec()
    } else {
        Vec::new()
    }
}

pub fn follow() -> Vec<String> {
    let Some(wanted) = values(&switch::current()) else {
        return Vec::new();
    };
    let before: Map<String, Value> = atomic::read_text(&record(), 1 << 20)
        .ok()
        .and_then(|text| serde_json::from_str(&text).ok())
        .unwrap_or_default();
    let mut painted = before.clone();
    let mut problems = Vec::new();
    for home in HOMES.map(|home| config().join(home)) {
        let Ok(entries) = fs::read_dir(&home) else {
            continue;
        };
        if running(&home) {
            continue;
        }
        for entry in entries.flatten() {
            let profile = entry.path();
            let prefs = profile.join("Preferences");
            if !prefs.is_file() {
                continue;
            }
            if guarded(&profile) {
                problems.push(t(
                    "%s guards its theme colours, so it's left as it is",
                    &[&profile.display()],
                ));
                continue;
            }
            problems.extend(paint(&prefs, wanted, &mut painted));
        }
    }
    if painted != before {
        let text = Value::Object(painted).to_string();
        if let Err(error) = atomic::write(&record(), text.as_bytes()) {
            problems.push(t("%s can't be written: %s", &[&record().display(), &error]));
        }
    }
    problems
}
