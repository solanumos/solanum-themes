use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;

use serde_json::Value;
use solanum_common::words::t;
use solanum_common::{fs as atomic, paths};

use crate::apps::installed;
use crate::jsonc::{line, skip, string};
use crate::toolkits::{config, filled, ours, yours};

const SETTING: &str = "  \"theme\": \"Solanum\"";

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
        format!("{{\n{SETTING}\n}}\n")
    } else {
        let at = unset(&text)?;
        let bytes = text.as_bytes();
        let line = line(&text);
        let end = if bytes.get(skip(bytes, at)) == Some(&b'}') {
            line
        } else {
            ","
        };
        format!("{}{line}{SETTING}{end}{}", &text[..at], &text[at..])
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

fn sum(data: &[u8]) -> String {
    let hash = data.iter().fold(0xcbf2_9ce4_8422_2325_u64, |hash, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    });
    format!("{hash:016x}\n")
}

fn made(data: &[u8]) -> bool {
    serde_json::from_slice::<Value>(data)
        .is_ok_and(|theme| theme["name"] == "Solanum" && theme["author"] == "Solanum")
}

fn theme() -> Option<String> {
    let data = match atomic::read(&filled("zed.json"), 1 << 20) {
        Ok(data) => data,
        Err(error) => return Some(t("Zed's theme can't be read: %s", &[&error])),
    };
    let folder = config().join("zed/themes");
    let path = folder.join("solanum.json");
    let mark = paths::state().join("editors/zed.sum");
    let link = fs::symlink_metadata(&path).is_ok_and(|info| info.is_symlink());
    let now = atomic::read(&path, 1 << 20);
    if !link && now.as_ref().is_ok_and(|now| *now == data) {
        return None;
    }
    let last = atomic::read_text(&mark, 64).ok();
    let free = ours(&path)
        || match &now {
            Ok(now) => last.map_or_else(|| made(now), |last| last == sum(now)),
            Err(error) => error.kind() == io::ErrorKind::NotFound && !link,
        };
    if !free {
        return None;
    }
    let written = fs::create_dir_all(&folder).and_then(|()| atomic::install(&path, &data, 0o644));
    if let Err(error) = written {
        return Some(t("%s can't be written: %s", &[&path.display(), &error]));
    }
    mark.parent()
        .map_or(Ok(()), fs::create_dir_all)
        .and_then(|()| atomic::write(&mark, sum(&data).as_bytes()))
        .err()
        .map(|error| t("%s can't be written: %s", &[&mark.display(), &error]))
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
