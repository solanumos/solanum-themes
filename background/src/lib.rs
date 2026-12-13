pub mod lines;
pub mod pictures;
pub mod screens;
pub mod settings;
pub mod shown;
pub mod stills;
pub mod theme;

use std::path::{Path, PathBuf};

use solanum_common::paths;
use solanum_common::theme::Theme;

use settings::Settings;
use shown::Shown;

pub fn folder() -> PathBuf {
    paths::state().join("wallpaper")
}

pub fn apply(folder: &Path, name: &str, theme: &Theme, live: bool) -> Vec<String> {
    let screens = screens::connected();
    let wanted = lines::Wanted {
        name,
        theme,
        settings: Settings::load(),
        shown: Shown::read(),
        picks: shown::picks_for(name),
        size: screens::largest(&screens),
    };
    let (lines, mut problems) = lines::plan(&wanted);
    if let Err(error) = lines::write(folder, &lines) {
        problems.push(solanum_common::words::t(
            "the wallpaper can't be written into %s: %s",
            &[&folder.display(), &error],
        ));
        return problems;
    }
    if live {
        problems.extend(lines::send(&lines, &screens));
    }
    stills::tidy(&lines::referenced());
    problems
}
