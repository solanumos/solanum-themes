use std::fs;
use std::io;
use std::os::unix::fs::PermissionsExt;

use solanum_common::words::t;
use solanum_common::{fs as atomic, paths};

use crate::apps::installed;
use crate::toolkits::{config, relinked};

const SETTING: &str = "\n  \"theme\": \"Solanum\"";

fn present() -> bool {
    let own = paths::home().join(".local/zed.app/bin/zed");
    installed("zed")
        || installed("zeditor")
        || fs::metadata(own).is_ok_and(|info| info.permissions().mode() & 0o111 != 0)
}

fn skip(bytes: &[u8], mut at: usize) -> usize {
    loop {
        while bytes.get(at).is_some_and(u8::is_ascii_whitespace) {
            at += 1;
        }
        let rest = &bytes[at.min(bytes.len())..];
        if rest.starts_with(b"//") {
            at += rest
                .iter()
                .position(|&byte| byte == b'\n')
                .unwrap_or(rest.len());
        } else if rest.starts_with(b"/*") {
            let end = rest[2..].windows(2).position(|pair| pair == b"*/");
            at += end.map_or(rest.len(), |end| end + 4);
        } else {
            return at;
        }
    }
}

fn string(bytes: &[u8], mut at: usize) -> usize {
    at += 1;
    while let Some(&byte) = bytes.get(at) {
        match byte {
            b'\\' => at += 2,
            b'"' => return at + 1,
            _ => at += 1,
        }
    }
    bytes.len()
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
    let text = match atomic::read_text(&path, 1 << 20) {
        Ok(text) => text,
        Err(error) if error.kind() == io::ErrorKind::NotFound => String::new(),
        Err(error) => return Some(t("%s can't be read: %s", &[&path.display(), &error])),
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

pub fn follow() -> Vec<String> {
    if !present() {
        return Vec::new();
    }
    let mut problems = Vec::new();
    problems.extend(relinked(
        "zed.json",
        &config().join("zed/themes/solanum.json"),
    ));
    problems.extend(settings());
    problems
}
