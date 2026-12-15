use std::fs;
use std::path::{Path, PathBuf};

use solanum_common::words::t;
use solanum_common::{fs as atomic, paths};

use crate::toolkits::{config, linked, ours, yours};

const IMPORT: &str = "@import url(\"solanum.css\");";
const NAME: &str = "toolkit.legacyUserProfileCustomizations.stylesheets";
const PREF: &str = "user_pref(\"toolkit.legacyUserProfileCustomizations.stylesheets\", true);";

fn profiles() -> Vec<PathBuf> {
    let homes = [
        paths::home().join(".mozilla/firefox"),
        config().join("mozilla/firefox"),
        paths::home().join(".librewolf"),
    ];
    let mut found = Vec::new();
    for home in homes {
        let Ok(entries) = fs::read_dir(&home) else {
            continue;
        };
        for entry in entries.flatten() {
            if entry.path().join("prefs.js").is_file() {
                found.push(entry.path());
            }
        }
    }
    found.sort();
    found
}

fn rewrite(path: &Path, change: impl Fn(&mut Vec<String>)) -> Option<String> {
    let text = match yours(path) {
        Ok(text) => text,
        Err(problem) => return Some(problem),
    };
    let ending = if text.contains("\r\n") { "\r\n" } else { "\n" };
    let before: Vec<String> = text.lines().map(str::to_string).collect();
    let mut lines = before.clone();
    change(&mut lines);
    if lines == before {
        return None;
    }
    let mut data = lines.join(ending);
    if !data.is_empty() {
        data.push_str(ending);
    }
    let written = match path.parent() {
        Some(folder) => {
            fs::create_dir_all(folder).and_then(|()| atomic::write(path, data.as_bytes()))
        }
        None => atomic::write(path, data.as_bytes()),
    };
    written
        .err()
        .map(|error| t("%s can't be written: %s", &[&path.display(), &error]))
}

pub fn follow(on: bool) -> Vec<String> {
    let mut problems = Vec::new();
    for profile in profiles() {
        let style = profile.join("chrome/solanum.css");
        let sheet = profile.join("chrome/userChrome.css");
        let prefs = profile.join("user.js");
        if !on {
            if ours(&style) {
                let _ = fs::remove_file(&style);
            }
            problems.extend(rewrite(&sheet, |lines| lines.retain(|line| line != IMPORT)));
            problems.extend(rewrite(&prefs, |lines| lines.retain(|line| line != PREF)));
            for file in [&sheet, &prefs] {
                let plain = fs::symlink_metadata(file).is_ok_and(|info| info.is_file());
                if plain && yours(file).is_ok_and(|text| text.trim().is_empty()) {
                    let _ = fs::remove_file(file);
                }
            }
            let _ = fs::remove_dir(profile.join("chrome"));
            continue;
        }
        problems.extend(linked("firefox.css", &style));
        problems.extend(rewrite(&sheet, |lines| {
            if !lines.iter().any(|line| line == IMPORT) {
                lines.insert(0, IMPORT.to_string());
            }
        }));
        problems.extend(rewrite(&prefs, |lines| {
            let theirs = lines.iter().any(|line| {
                line != PREF && line.contains(NAME) && !line.trim_start().starts_with("//")
            });
            if theirs {
                lines.retain(|line| line != PREF);
            } else if !lines.iter().any(|line| line == PREF) {
                lines.push(PREF.to_string());
            }
        }));
    }
    problems
}
