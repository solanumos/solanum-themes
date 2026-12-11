use std::path::PathBuf;

use solanum_common::{fs as atomic, paths};

use crate::store;

const DEFAULT: &str = "solanum-dark";

pub fn link() -> PathBuf {
    paths::state().join("theme")
}

pub fn current() -> String {
    atomic::read_text(&link().join("themes/name"), 256)
        .map(|text| text.trim().to_string())
        .ok()
        .filter(|name| store::valid(name))
        .unwrap_or_else(|| DEFAULT.to_string())
}
