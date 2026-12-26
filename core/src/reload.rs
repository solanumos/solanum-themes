use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::Duration;

use solanum_common::paths;
use solanum_common::run::{Limit, Output};
use solanum_common::words::t;

const SECONDS: u64 = 5;
const GRACE: Duration = Duration::from_secs(1);

fn files() -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(paths::reload_d()) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            let named = path.file_name().is_some_and(|name| {
                name.as_encoded_bytes()
                    .iter()
                    .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'))
            });
            path.is_file() && named
        })
        .collect();
    found.sort();
    found
}

pub(crate) fn reason(output: &Output, seconds: u64) -> String {
    if output.timed_out {
        return t("it took longer than %d seconds", &[&seconds]);
    }
    let errors = output.errors();
    let said = errors.lines().rev().find(|line| !line.trim().is_empty());
    match (output.code, output.signal, said) {
        (Some(code), _, Some(said)) => t("it ended with status %d: %s", &[&code, &said.trim()]),
        (Some(code), _, None) => t("it ended with status %d", &[&code]),
        (None, Some(signal), _) => t("signal %d stopped it", &[&signal]),
        _ => t("it printed more than it may", &[]),
    }
}

fn one(path: &Path) -> Option<String> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    let program = path.to_string_lossy();
    let limit = Limit::secs(SECONDS).grace(GRACE);
    match limit.capture(&program, &[] as &[&str]) {
        Ok(output) if output.ok() => None,
        Ok(output) => Some(t(
            "reload.d/%s didn't reload: %s",
            &[&name, &reason(&output, SECONDS)],
        )),
        Err(error) => Some(t("reload.d/%s can't run: %s", &[&name, &error])),
    }
}

pub fn all() -> Vec<String> {
    thread::scope(|scope| {
        let running: Vec<_> = files()
            .into_iter()
            .map(|path| scope.spawn(move || one(&path)))
            .collect();
        running
            .into_iter()
            .filter_map(|handle| handle.join().ok().flatten())
            .collect()
    })
}
