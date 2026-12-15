pub mod lines;
pub mod pictures;
pub mod screens;
pub mod settings;
pub mod shown;
pub mod stills;
pub mod theme;

use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use solanum_common::paths;
use solanum_common::theme::Theme;

use settings::Settings;
use shown::Shown;

pub const UNIT: &str = "solanum-wallpaper.service";

pub fn folder() -> PathBuf {
    paths::state().join("wallpaper")
}

pub fn random() -> u32 {
    let mut bytes = [0u8; 4];
    let filled = unsafe { libc::getrandom(bytes.as_mut_ptr().cast(), bytes.len(), 0) };
    if filled == 4 {
        return u32::from_ne_bytes(bytes);
    }
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.subsec_nanos());
    nanos ^ std::process::id().rotate_left(16)
}

pub fn moves(settings: &Settings, shown: Option<&Shown>) -> bool {
    settings.change > 0 || shown.is_some_and(Shown::moves)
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
