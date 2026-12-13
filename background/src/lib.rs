pub mod pictures;
pub mod settings;
pub mod shown;
pub mod stills;
pub mod theme;

use std::path::PathBuf;

use solanum_common::paths;

pub fn folder() -> PathBuf {
    paths::state().join("wallpaper")
}
