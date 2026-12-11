use std::fs;
use std::path::Path;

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

fn paint(path: &Path, colour: i64, scheme: i64) -> Option<String> {
    let left = |why: &str| Some(t("%s %s, so it's left as it is", &[&path.display(), &why]));
    let Some(Value::Object(mut prefs)) = json(path) else {
        return left("isn't JSON of an object");
    };
    let Some(theme) = table(&mut prefs, "browser").and_then(|browser| table(browser, "theme"))
    else {
        return left("has a browser.theme that isn't an object");
    };
    let wanted = [("user_color2", colour), ("color_scheme2", scheme)];
    if wanted
        .iter()
        .all(|(key, value)| theme.get(*key) == Some(&Value::from(*value)))
    {
        return None;
    }
    for (key, value) in wanted {
        theme.insert(key.to_string(), Value::from(value));
    }
    let text = Value::Object(prefs).to_string();
    atomic::write(path, text.as_bytes())
        .err()
        .map(|error| t("%s can't be written: %s", &[&path.display(), &error]))
}

fn colour(name: &str) -> Option<(Colour, bool)> {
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
    Some((
        own.unwrap_or(theme.colour("bg")),
        theme.value("mode") == Some("dark"),
    ))
}

pub fn follow() -> Vec<String> {
    let Some((colour, dark)) = colour(&switch::current()) else {
        return Vec::new();
    };
    let rgb = i64::from_str_radix(&colour.to_string()[1..], 16).unwrap_or(0);
    let argb = i64::from((0xFF00_0000 | rgb) as u32 as i32);
    let scheme = if dark { 2 } else { 1 };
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
            problems.extend(paint(&prefs, argb, scheme));
        }
    }
    problems
}
