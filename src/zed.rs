use std::fs;
use std::os::unix::fs::PermissionsExt;

use solanum_common::words::t;
use solanum_common::{fs as atomic, paths};

use crate::apps::installed;
use crate::jsonc::{skip, string};
use crate::toolkits::{config, filled, yours};

const SETTING: &str = "\n  \"theme\": \"Solanum\"";

fn present() -> bool {
    let own = paths::home().join(".local/zed.app/bin/zed");
    installed("zed")
        || installed("zeditor")
        || fs::metadata(own).is_ok_and(|info| info.permissions().mode() & 0o111 != 0)
}

fn unset(text: &str) -> Option<usize> {
    let bytes = text.as_bytes();
    let mut depth = 0usize;
    let mut open = None;
    let mut at = skip(bytes, 0);
    while at < bytes.len() {
        match bytes[at] {
            b'"' => {
                let end = string(bytes, at);
                let key = text.get(at..end) == Some("\"theme\"");
                if depth == 1 && key && bytes.get(skip(bytes, end)) == Some(&b':') {
                    return None;
                }
                at = end;
            }
            b'{' | b'[' => {
                if depth == 0 && bytes[at] == b'{' {
                    open = open.or(Some(at + 1));
                }
                depth += 1;
                at += 1;
            }
            b'}' | b']' => {
                depth = depth.saturating_sub(1);
                at += 1;
            }
            _ => at += 1,
        }
        at = skip(bytes, at);
    }
    open
}

fn settings() -> Option<String> {
    let path = config().join("zed/settings.json");
    let text = match yours(&path) {
        Ok(text) => text,
        Err(problem) => return Some(problem),
    };
    let changed = if text.trim().is_empty() {
        format!("{{{SETTING}\n}}\n")
    } else {
        let at = unset(&text)?;
        let bytes = text.as_bytes();
        let end = if bytes.get(skip(bytes, at)) == Some(&b'}') {
            "\n"
        } else {
            ","
        };
        format!("{}{SETTING}{end}{}", &text[..at], &text[at..])
    };
    let written = match path.parent() {
        Some(folder) => {
            fs::create_dir_all(folder).and_then(|()| atomic::write(&path, changed.as_bytes()))
        }
        None => atomic::write(&path, changed.as_bytes()),
    };
    written
        .err()
        .map(|error| t("%s can't be written: %s", &[&path.display(), &error]))
}

fn theme() -> Option<String> {
    let data = match atomic::read(&filled("zed.json"), 1 << 20) {
        Ok(data) => data,
        Err(error) => return Some(t("Zed's theme can't be read: %s", &[&error])),
    };
    let folder = config().join("zed/themes");
    let path = folder.join("solanum.json");
    if atomic::read(&path, 1 << 20).is_ok_and(|now| now == data) {
        return None;
    }
    fs::create_dir_all(&folder)
        .and_then(|()| atomic::write(&path, &data))
        .err()
        .map(|error| t("%s can't be written: %s", &[&path.display(), &error]))
}

pub fn follow() -> Vec<String> {
    if !present() {
        return Vec::new();
    }
    let mut problems = Vec::new();
    problems.extend(theme());
    problems.extend(settings());
    problems
}
