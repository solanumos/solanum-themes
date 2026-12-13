use std::collections::HashSet;
use std::ffi::OsStr;
use std::fs;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::time::{Duration, SystemTime};

use solanum_common::fs as atomic;
use solanum_common::run::Limit;
use solanum_common::theme::Colour;
use solanum_common::words::t;
use solanum_drawn::{Colours, Live, seed};

use crate::theme;

const VIDEO: u64 = 60;
const STALE: Duration = Duration::from_secs(3600);

pub fn folder() -> PathBuf {
    crate::folder().join("stills")
}

fn links() -> PathBuf {
    crate::folder().join("links")
}

fn hash(bytes: &[u8]) -> u64 {
    bytes.iter().fold(0xcbf2_9ce4_8422_2325, |hash: u64, byte| {
        (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3)
    })
}

fn kept(name: &str, make: impl FnOnce() -> Result<Vec<u8>, String>) -> Result<PathBuf, String> {
    let path = folder().join(name);
    if path.is_file() {
        return Ok(path);
    }
    let failed = |error: String| t("the still %s can't be made: %s", &[&name, &error]);
    let data = make().map_err(failed)?;
    fs::create_dir_all(folder())
        .and_then(|()| atomic::write(&path, &data))
        .map_err(|error| failed(error.to_string()))?;
    Ok(path)
}

pub fn drawn(
    style: &str,
    seed: u32,
    colours: &Colours,
    (width, height): (usize, usize),
) -> Result<PathBuf, String> {
    let name = format!(
        "drawn-{style}-{seed:08x}-{:08x}-{width}x{height}.png",
        colours.key()
    );
    kept(&name, || {
        solanum_drawn::draw(style, colours, seed, width, height).png()
    })
}

pub fn live(
    kind: &str,
    seed: u32,
    colours: &Colours,
    (width, height): (usize, usize),
) -> Result<PathBuf, String> {
    let name = format!(
        "live-{kind}-{seed:08x}-{:08x}-{width}x{height}.png",
        colours.key()
    );
    kept(&name, || {
        Live::new(kind, colours, seed, width, height)
            .ok_or_else(|| t("%s doesn't move", &[&kind]))?
            .still()
            .png()
    })
}

pub fn gradient(
    top: Colour,
    bottom: Colour,
    (width, height): (usize, usize),
) -> Result<PathBuf, String> {
    let ends = format!("{}-{}", &theme::hex(top)[1..], &theme::hex(bottom)[1..]);
    let name = format!("gradient-{ends}-{width}x{height}.png");
    kept(&name, || {
        let (top, bottom) = (theme::rgb(top), theme::rgb(bottom));
        solanum_drawn::gradient(top, bottom, seed(&ends), width, height).png()
    })
}

pub fn video(file: &Path) -> Result<PathBuf, String> {
    let info = fs::metadata(file)
        .map_err(|error| t("%s can't be read: %s", &[&file.display(), &error]))?;
    let mut key = file.as_os_str().as_encoded_bytes().to_vec();
    key.extend(info.len().to_le_bytes());
    key.extend(info.mtime().to_le_bytes());
    key.extend(info.mtime_nsec().to_le_bytes());
    let name = format!("video-{:016x}.png", hash(&key));
    let path = folder().join(&name);
    if path.is_file() {
        return Ok(path);
    }
    let failed = |error: String| t("%s can't be played: %s", &[&file.display(), &error]);
    fs::create_dir_all(folder()).map_err(|error| failed(error.to_string()))?;
    let partial = folder().join(format!(".{name}.{}", std::process::id()));
    let args = [OsStr::new("still"), file.as_os_str(), partial.as_os_str()];
    let output = Limit::secs(VIDEO)
        .capture("solanum-wallpaper", &args)
        .map_err(|error| failed(error.to_string()))?;
    let made = output.ok() && crate::pictures::kind(&partial) == Some("png");
    let moved = made && fs::rename(&partial, &path).is_ok();
    if !moved {
        let _ = fs::remove_file(&partial);
        let said = output.errors();
        let said = said
            .lines()
            .rev()
            .find(|line| !line.trim().is_empty())
            .unwrap_or("");
        return Err(failed(if said.is_empty() {
            t("no picture came out of it", &[])
        } else {
            said.trim().to_string()
        }));
    }
    Ok(path)
}

pub fn plain(path: &Path) -> bool {
    path.is_absolute()
        && path
            .as_os_str()
            .as_encoded_bytes()
            .iter()
            .all(|byte| byte.is_ascii_alphanumeric() || b"._/+,@=-".contains(byte))
}

pub fn safe(path: &Path) -> Result<PathBuf, String> {
    if plain(path) {
        return Ok(path.to_path_buf());
    }
    let extension = path
        .extension()
        .and_then(|extension| extension.to_str())
        .filter(|extension| extension.bytes().all(|byte| byte.is_ascii_alphanumeric()))
        .map(|extension| format!(".{}", extension.to_ascii_lowercase()))
        .unwrap_or_default();
    let link = links().join(format!(
        "{:016x}{extension}",
        hash(path.as_os_str().as_encoded_bytes())
    ));
    if !plain(&link) {
        return Err(t(
            "%s can't be shown: Sway can't take the characters in %s",
            &[&path.display(), &crate::folder().display()],
        ));
    }
    fs::create_dir_all(links())
        .and_then(|()| atomic::link(path, &link))
        .map_err(|error| {
            t(
                "%s can't be linked for Sway: %s",
                &[&path.display(), &error],
            )
        })?;
    Ok(link)
}

fn stale(path: &Path) -> bool {
    fs::symlink_metadata(path)
        .and_then(|info| info.modified())
        .ok()
        .and_then(|modified| SystemTime::now().duration_since(modified).ok())
        .is_some_and(|age| age > STALE)
}

pub fn tidy(used: &HashSet<PathBuf>) {
    for folder in [folder(), links()] {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            let partial = entry.file_name().as_encoded_bytes().starts_with(b".");
            if used.contains(&path) || (partial && !stale(&path)) {
                continue;
            }
            let _ = fs::remove_file(&path);
        }
    }
}
