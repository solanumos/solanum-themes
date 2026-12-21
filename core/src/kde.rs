use std::fs;
use std::path::Path;

use solanum_common::fs as atomic;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::toolkits::{config, data, filled, linked, yours};

const MOST: u64 = 1 << 20;
const LIBRARIES: [&str; 2] = ["libKF5ConfigCore.so.5", "libKF6ConfigCore.so.6"];

fn installed() -> bool {
    let Ok(entries) = fs::read_dir("/usr/lib") else {
        return false;
    };
    entries.flatten().any(|entry| {
        LIBRARIES
            .iter()
            .any(|library| entry.path().join(library).exists())
    })
}

fn colours(header: &str) -> bool {
    header.starts_with("[Colors:") || header.starts_with("[ColorEffects:") || header == "[WM]"
}

pub fn merged(yours: &str, scheme: &str) -> String {
    let mut lines: Vec<&str> = Vec::new();
    let mut header = "";
    for line in yours.lines() {
        if line.starts_with('[') {
            header = line;
        }
        let ours = colours(header) || header == "[General]" && line.starts_with("ColorScheme=");
        if !ours {
            lines.push(line);
        }
    }
    let mut text: Vec<String> = Vec::new();
    let mut general = false;
    for line in lines {
        text.push(line.to_string());
        if line == "[General]" && !general {
            text.push(String::from("ColorScheme=Solanum"));
            general = true;
        }
    }
    while text.last().is_some_and(|line| line.trim().is_empty()) {
        text.pop();
    }
    if !general {
        if !text.is_empty() {
            text.push(String::new());
        }
        text.push(String::from("[General]"));
        text.push(String::from("ColorScheme=Solanum"));
    }
    let mut keep = false;
    for line in scheme.lines() {
        if line.starts_with('[') {
            keep = colours(line);
            if keep {
                text.push(String::new());
            }
        }
        if keep && !line.trim().is_empty() {
            text.push(line.to_string());
        }
    }
    text.join("\n") + "\n"
}

fn tell() {
    for change in ["0", "2"] {
        let _ = Limit::secs(2).capture(
            "gdbus",
            &[
                "emit",
                "--session",
                "--object-path",
                "/KGlobalSettings",
                "--signal",
                "org.kde.KGlobalSettings.notifyChange",
                change,
                "0",
            ],
        );
    }
}

pub fn follow() -> Vec<String> {
    if !installed() {
        return Vec::new();
    }
    let mut problems = Vec::new();
    problems.extend(linked(
        "kde.colors",
        &data().join("color-schemes/Solanum.colors"),
    ));
    let globals = config().join("kdeglobals");
    let yours = match yours(&globals) {
        Ok(text) => text,
        Err(problem) => return vec![problem],
    };
    let scheme = match atomic::read_text(&filled("kde.colors"), MOST) {
        Ok(scheme) => scheme,
        Err(error) => return vec![t("the KDE colours can't be read: %s", &[&error])],
    };
    let mut text = merged(&yours, &scheme);
    if yours.contains("\r\n") {
        text = text.replace('\n', "\r\n");
    }
    if text != yours {
        match write(&globals, &text) {
            Ok(()) => tell(),
            Err(error) => {
                problems.push(t("%s can't be written: %s", &[&globals.display(), &error]))
            }
        }
    }
    problems
}

fn write(path: &Path, text: &str) -> std::io::Result<()> {
    if let Some(folder) = path.parent() {
        fs::create_dir_all(folder)?;
    }
    atomic::write(path, text.as_bytes())
}
