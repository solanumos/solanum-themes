use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use solanum_common::words::t;
use solanum_common::{fs as atomic, paths};

use crate::toolkits::{config, linked, ours};

const IMPORT: &str = "@import url(\"solanum.css\");";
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
    let text = match atomic::read_text(path, 1 << 20) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Some(t("%s can't be read: %s", &[&path.display(), &error])),
    };
    let before: Vec<String> = text.lines().map(str::to_string).collect();
    let mut lines = before.clone();
    change(&mut lines);
    if lines == before {
        return None;
    }
    let mut data = lines.join("\n");
    if !data.is_empty() {
        data.push('\n');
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
        if !on {
            if ours(&style) {
                let _ = fs::remove_file(&style);
            }
            problems.extend(rewrite(&sheet, |lines| lines.retain(|line| line != IMPORT)));
            continue;
        }
        problems.extend(linked("firefox.css", &style));
        problems.extend(rewrite(&sheet, |lines| {
            if !lines.iter().any(|line| line == IMPORT) {
                lines.insert(0, IMPORT.to_string());
            }
        }));
        problems.extend(rewrite(&profile.join("user.js"), |lines| {
            if !lines.iter().any(|line| line == PREF) {
                lines.push(PREF.to_string());
            }
        }));
    }
    problems
}
