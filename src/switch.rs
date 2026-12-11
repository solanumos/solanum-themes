use std::fs::{self, File};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{SystemTime, UNIX_EPOCH};

use solanum_common::theme::Theme;
use solanum_common::words::t;
use solanum_common::{fs as atomic, paths};

use crate::{reload, slow, store, toolkits};

const MOST: u64 = 1 << 20;
const DEFAULT: &str = "solanum-dark";

pub fn state() -> PathBuf {
    paths::state().join("themes")
}

pub fn link() -> PathBuf {
    paths::state().join("theme")
}

fn mark(name: &str) -> PathBuf {
    state().join(name)
}

fn pending() -> Option<String> {
    atomic::read_text(&mark(".pending"), 256)
        .map(|text| text.trim().to_string())
        .ok()
        .filter(|name| store::valid(name))
}

pub fn want() -> io::Result<String> {
    fs::create_dir_all(state())?;
    let nanos = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_nanos());
    let token = format!("{}.{nanos}\n", std::process::id());
    atomic::write(&mark(".wanted"), token.as_bytes())?;
    Ok(token)
}

pub fn overtaken(token: &str) -> bool {
    atomic::read_text(&mark(".wanted"), 256).is_ok_and(|text| text != token)
}

pub fn current() -> String {
    atomic::read_text(&link().join("themes/name"), 256)
        .map(|text| text.trim().to_string())
        .ok()
        .filter(|name| store::valid(name))
        .unwrap_or_else(|| DEFAULT.to_string())
}

pub fn lock() -> io::Result<File> {
    fs::create_dir_all(state())?;
    let file = File::options()
        .create(true)
        .append(true)
        .open(state().join(".lock"))?;
    while unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
        let error = io::Error::last_os_error();
        if error.kind() != io::ErrorKind::Interrupted {
            return Err(error);
        }
    }
    Ok(file)
}

fn numbers() -> Vec<u64> {
    let Ok(entries) = fs::read_dir(state()) else {
        return Vec::new();
    };
    entries
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().into_string().ok()?;
            name.bytes()
                .all(|byte| byte.is_ascii_digit())
                .then(|| name.parse().ok())?
        })
        .collect()
}

fn shown() -> Option<u64> {
    let target = fs::read_link(link()).ok()?;
    let name = target.strip_prefix("themes").ok()?.to_str()?;
    name.parse().ok()
}

fn templates() -> Vec<PathBuf> {
    let root = Path::new(paths::SHARE).join("templates");
    let mut found = Vec::new();
    let mut folders = vec![(root.clone(), 0)];
    while let Some((folder, depth)) = folders.pop() {
        let Ok(entries) = fs::read_dir(&folder) else {
            continue;
        };
        for entry in entries.flatten() {
            let path = entry.path();
            match fs::metadata(&path) {
                Ok(info) if info.is_dir() && depth < 8 => folders.push((path, depth + 1)),
                Ok(info) if info.is_file() && depth > 0 => {
                    if let Ok(relative) = path.strip_prefix(&root) {
                        found.push(relative.to_path_buf());
                    }
                }
                _ => {}
            }
        }
    }
    found.sort();
    found
}

fn shipped(file: &Path) -> bool {
    let root = paths::package("themes");
    let Ok(real) = file.canonicalize() else {
        return false;
    };
    file.starts_with(&root)
        && real.starts_with(&root)
        && fs::metadata(&real).is_ok_and(|info| info.uid() == 0 && info.mode() & 0o022 == 0)
}

fn own(folder: Option<&Path>, relative: &Path) -> Option<PathBuf> {
    let name = relative.strip_prefix("themes").ok()?;
    let file = folder?.join(name);
    let brought =
        name == Path::new("btop.theme") || name == Path::new("neovim.lua") && shipped(&file);
    (brought && file.is_file()).then_some(file)
}

fn fill(theme: &Theme, folder: Option<&Path>, into: &Path) -> Result<(), String> {
    let root = Path::new(paths::SHARE).join("templates");
    for relative in templates() {
        let source = own(folder, &relative).unwrap_or_else(|| root.join(&relative));
        let failed = |error: String| t("%s can't be filled: %s", &[&source.display(), &error]);
        let text = atomic::read_text(&source, MOST).map_err(|error| failed(error.to_string()))?;
        let filled = theme
            .fill(&text)
            .map_err(|error| failed(error.to_string()))?;
        let target = into.join(&relative);
        fs::create_dir_all(target.parent().unwrap_or(into))
            .and_then(|()| fs::write(&target, filled))
            .map_err(|error| failed(error.to_string()))?;
    }
    Ok(())
}

fn fingerprint() -> String {
    let root = Path::new(paths::SHARE).join("templates");
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for relative in templates() {
        let data = atomic::read(&root.join(&relative), MOST).unwrap_or_default();
        let name = relative.as_os_str().as_encoded_bytes();
        for byte in name.iter().chain(&[0]).chain(&data).chain(&[0]) {
            hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
        }
    }
    format!("{hash:016x}\n")
}

fn stale() -> bool {
    atomic::read_text(&link().join("themes/filled"), 64).map_or(true, |text| text != fingerprint())
}

fn settle(folder: &Path) -> io::Result<()> {
    let handle = File::open(folder)?;
    if unsafe { libc::syncfs(handle.as_raw_fd()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

pub fn apply(name: &str, theme: &Theme) -> Result<Vec<String>, String> {
    atomic::write(&mark(".pending"), format!("{name}\n").as_bytes())
        .map_err(|error| t("the switch can't be marked: %s", &[&error]))?;
    let before = shown();
    let number = numbers().into_iter().chain(before).max().unwrap_or(0) + 1;
    let into = state().join(number.to_string());
    let failed = |error: io::Error| {
        t(
            "the theme can't be filled into %s: %s",
            &[&into.display(), &error],
        )
    };
    fs::create_dir_all(into.join("themes")).map_err(failed)?;
    if let Err(error) = fill(theme, store::folder(name).as_deref(), &into) {
        let _ = fs::remove_dir_all(&into);
        let _ = fs::remove_file(mark(".pending"));
        return Err(t(
            "%s isn't switched in: %s",
            &[&store::pretty(name), &error],
        ));
    }
    let mut problems = Vec::new();
    fs::write(into.join("themes/name"), format!("{name}\n")).map_err(failed)?;
    fs::write(into.join("themes/filled"), fingerprint()).map_err(failed)?;
    settle(&into).map_err(failed)?;
    let target = Path::new("themes").join(number.to_string());
    atomic::link(&target, &link())
        .map_err(|error| t("the theme link can't change: %s", &[&error]))?;
    thread::scope(|scope| {
        let followed = scope.spawn(|| toolkits::all(theme));
        problems.extend(reload::all());
        problems.extend(followed.join().unwrap_or_default());
    });
    for old in numbers() {
        if old != number && Some(old) != before {
            let _ = fs::remove_dir_all(state().join(old.to_string()));
        }
    }
    let _ = fs::remove_file(mark(".pending"));
    Ok(problems)
}

pub fn follow() -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    if let Some(name) = pending() {
        match store::load(&name) {
            Ok(theme) => problems.extend(apply(&name, &theme)?),
            Err(error) => {
                problems.push(error);
                let _ = fs::remove_file(mark(".pending"));
            }
        }
    } else if shown().is_some() && stale() {
        let name = current();
        let (name, theme) = match store::load(&name) {
            Ok(theme) => (name, theme),
            Err(error) => {
                problems.push(error);
                (DEFAULT.to_string(), store::load(DEFAULT)?)
            }
        };
        problems.extend(apply(&name, &theme)?);
    } else if !slow::marked() {
        if let Ok(theme) = store::load(&current()) {
            problems.extend(toolkits::all(&theme));
        }
    }
    problems.extend(slow::now());
    Ok(problems)
}
