use std::fs;
use std::path::PathBuf;
use std::sync::OnceLock;

use solanum_common::config::Conf;
use solanum_common::words::t;
use solanum_common::{fs as atomic, run};

use crate::{apps, chromium, firefox, switch, vscode, zed};

fn mark() -> PathBuf {
    switch::state().join(".following")
}

pub fn marked() -> bool {
    mark().exists()
}

pub fn editors() -> bool {
    static EDITORS: OnceLock<bool> = OnceLock::new();
    *EDITORS.get_or_init(|| {
        Conf::load("themes", "follow.conf")
            .yes("editors")
            .unwrap_or(true)
    })
}

pub fn now() -> Vec<String> {
    let settings = Conf::load("themes", "follow.conf");
    let browsers = settings.yes("browsers").unwrap_or(true);
    let mut problems = Vec::new();
    if editors() {
        problems.extend(zed::follow());
        problems.extend(vscode::settings(&switch::current()));
    }
    problems.extend(firefox::follow(browsers));
    if browsers {
        problems.extend(chromium::follow());
    }
    let _ = fs::remove_file(mark());
    problems
}

pub fn later() -> Vec<String> {
    if let Err(error) = atomic::write(&mark(), b"") {
        return vec![t("the slow followers can't be marked: %s", &[&error])];
    }
    match run::detach("solanum-theme", &["follow"]) {
        Ok(()) => Vec::new(),
        Err(_) => {
            let problems = now();
            apps::nudge();
            problems
        }
    }
}
