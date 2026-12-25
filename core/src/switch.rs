use std::ffi::OsStr;
use std::fs::{self, File};
use std::io;
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use solanum_common::run::Limit;
use solanum_common::theme::Theme;
use solanum_common::words::t;
use solanum_common::{fs as atomic, paths};

use crate::{apps, pointer, reload, slow, store, systemd, toolkits};

const MOST: u64 = 1 << 20;
const DEFAULT: &str = "solanum-dark";
const WORN: &str = "themes/theme.toml";
const WAIT: u64 = 60;
const WALLPAPER: u64 = 30;

pub(crate) fn state() -> PathBuf {
    paths::state().join("themes")
}

pub(crate) fn link() -> PathBuf {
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

fn asked(name: &str) -> Option<(libc::pid_t, u64)> {
    let text = atomic::read_text(&mark(name), 256).ok()?;
    let (pid, number) = text.trim().split_once('.')?;
    Some((pid.parse().ok()?, number.parse().ok()?))
}

fn token(number: u64) -> String {
    format!("{}.{number}\n", std::process::id())
}

pub(crate) fn want() -> io::Result<u64> {
    fs::create_dir_all(state())?;
    let asking = File::options()
        .create(true)
        .append(true)
        .open(mark(".asking"))?;
    if unsafe { libc::flock(asking.as_raw_fd(), libc::LOCK_EX) } != 0 {
        return Err(io::Error::last_os_error());
    }
    let before = [".wanted", ".done"].into_iter().filter_map(asked);
    let number = before.map(|(_, number)| number).max().unwrap_or(0) + 1;
    atomic::write(&mark(".wanted"), token(number).as_bytes())?;
    Ok(number)
}

pub(crate) fn alive(pid: libc::pid_t) -> bool {
    pid > 0
        && (unsafe { libc::kill(pid, 0) } == 0
            || io::Error::last_os_error().raw_os_error() == Some(libc::EPERM))
}

pub(crate) fn overtaken(number: u64) -> bool {
    asked(".done").is_some_and(|(_, done)| done > number)
        || asked(".wanted").is_some_and(|(pid, wanted)| wanted > number && alive(pid))
}

pub(crate) fn done(number: u64) {
    let _ = atomic::write(&mark(".done"), token(number).as_bytes());
}

pub fn current() -> String {
    atomic::read_text(&link().join("themes/name"), 256)
        .map(|text| text.trim().to_string())
        .ok()
        .filter(|name| store::valid(name))
        .unwrap_or_else(|| DEFAULT.to_string())
}

pub fn worn() -> Option<Theme> {
    let file = link().join(WORN);
    file.is_file().then(|| Theme::load(&file).ok()).flatten()
}

pub(crate) fn lock(waits: &dyn Fn(&str)) -> io::Result<File> {
    fs::create_dir_all(state())?;
    let file = File::options()
        .create(true)
        .append(true)
        .open(state().join(".lock"))?;
    let started = Instant::now();
    let mut said = false;
    while unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = io::Error::last_os_error();
        if !matches!(
            error.kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
        ) {
            return Err(error);
        }
        let waited = started.elapsed().as_secs();
        if waited >= WAIT {
            let text = t("another switch held it for %d seconds", &[&WAIT]);
            return Err(io::Error::new(io::ErrorKind::TimedOut, text));
        }
        if waited >= 1 && !said {
            waits(&t("Waiting for another switch to finish", &[]));
            said = true;
        }
        thread::sleep(Duration::from_millis(50));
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
    let plain = fs::symlink_metadata(&file).is_ok_and(|info| info.is_file());
    (brought && plain).then_some(file)
}

pub(crate) fn as_filled(file: &str) -> Option<Vec<u8>> {
    let relative = Path::new("themes").join(file);
    let folder = store::folder(&current());
    let source = own(folder.as_deref(), &relative)
        .unwrap_or_else(|| Path::new(paths::SHARE).join("templates").join(&relative));
    let text = atomic::read_text(&source, MOST).ok()?;
    worn()?.fill(&text).ok().map(String::into_bytes)
}

const START: u64 = 0xcbf2_9ce4_8422_2325;

fn hashed(mut hash: u64, relative: &Path, data: &[u8]) -> u64 {
    let name = relative.as_os_str().as_encoded_bytes();
    for byte in name.iter().chain(&[0]).chain(data).chain(&[0]) {
        hash = (hash ^ u64::from(*byte)).wrapping_mul(0x0100_0000_01b3);
    }
    hash
}

fn unknown(text: &str) -> Option<&str> {
    let standard = Theme::default();
    text.match_indices("{{ ").find_map(|(at, _)| {
        let rest = &text[at + 3..];
        let name = &rest[..rest.find(" }}")?];
        let plain = !name.is_empty()
            && name
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-'));
        (plain && standard.fill(&format!("{{{{ {name} }}}}")).is_err()).then_some(name)
    })
}

fn asks(file: &Path, key: &str) -> String {
    match apps::package(file) {
        Some(package) => t(
            "%s, from %s, asks for %s, which isn't a theme key",
            &[&file.display(), &package, &key],
        ),
        None => t(
            "%s asks for %s, which isn't a theme key",
            &[&file.display(), &key],
        ),
    }
}

fn fill(theme: &Theme, folder: Option<&Path>, into: &Path) -> Result<String, String> {
    let root = Path::new(paths::SHARE).join("templates");
    let mut hash = START;
    for relative in templates() {
        let template = root.join(&relative);
        let source = own(folder, &relative);
        let shown = source.as_deref().unwrap_or(&template).display();
        let failed = |error: String| t("%s can't be filled: %s", &[&shown, &error]);
        let data = atomic::read(&template, MOST).map_err(|error| failed(error.to_string()))?;
        hash = hashed(hash, &relative, &data);
        let text = match &source {
            Some(file) => {
                atomic::read_text(file, MOST).map_err(|error| failed(error.to_string()))?
            }
            None => String::from_utf8_lossy(&data).into_owned(),
        };
        let filled = theme.fill(&text).map_err(|error| match unknown(&text) {
            Some(key) => asks(source.as_deref().unwrap_or(&template), key),
            None => failed(error.to_string()),
        })?;
        let put = |target: PathBuf| {
            fs::create_dir_all(target.parent().unwrap_or(into))
                .and_then(|()| fs::write(&target, &filled))
                .map_err(|error| failed(error.to_string()))
        };
        put(into.join(&relative))?;
        if let Ok(name) = relative.strip_prefix("themes") {
            put(into.join(toolkits::MADE).join(name))?;
        }
    }
    Ok(format!("{hash:016x}\n"))
}

fn fingerprint() -> String {
    let root = Path::new(paths::SHARE).join("templates");
    let hash = templates().iter().fold(START, |hash, relative| {
        let data = atomic::read(&root.join(relative), MOST).unwrap_or_default();
        hashed(hash, relative, &data)
    });
    format!("{hash:016x}\n")
}

fn stale() -> bool {
    atomic::read_text(&link().join("themes/filled"), 64).map_or(true, |text| text != fingerprint())
}

pub(crate) fn behind() -> bool {
    shown().is_some() && stale()
}

fn settle(folder: &Path) -> io::Result<()> {
    let handle = File::open(folder)?;
    if unsafe { libc::syncfs(handle.as_raw_fd()) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(())
}

fn wallpaper(into: &Path, name: &str) -> Vec<String> {
    let args = [OsStr::new("into"), into.as_os_str(), OsStr::new(name)];
    let output = match Limit::secs(WALLPAPER).capture("solanum-background", &args) {
        Ok(output) if output.ok() => return Vec::new(),
        Ok(output) => output,
        Err(error) => return vec![t("the wallpaper can't follow the theme: %s", &[&error])],
    };
    if output.timed_out {
        return vec![t(
            "the wallpaper took longer than %d seconds to follow the theme",
            &[&WALLPAPER],
        )];
    }
    let said: Vec<String> = output
        .errors()
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| line.trim().to_string())
        .collect();
    if said.is_empty() {
        vec![t("the wallpaper didn't follow the theme", &[])]
    } else {
        said
    }
}

pub(crate) fn apply(name: &str, theme: &Theme) -> Result<Vec<String>, String> {
    atomic::write(&mark(".pending"), format!("{name}\n").as_bytes())
        .map_err(|error| t("the switch can't be marked: %s", &[&error]))?;
    let before = shown();
    let number = numbers().into_iter().chain(before).max().unwrap_or(0) + 1;
    let into = state().join(number.to_string());
    let undone = |error: String| {
        let _ = fs::remove_dir_all(&into);
        let _ = fs::remove_file(mark(".pending"));
        error
    };
    let failed = |error: io::Error| {
        undone(t(
            "the theme can't be filled into %s: %s",
            &[&into.display(), &error],
        ))
    };
    fs::create_dir_all(into.join("themes")).map_err(failed)?;
    let filled = fill(theme, store::folder(name).as_deref(), &into).map_err(|error| {
        undone(t(
            "%s isn't switched in: %s",
            &[&store::pretty(name), &error],
        ))
    })?;
    let mut problems = Vec::new();
    fs::write(into.join("themes/name"), format!("{name}\n")).map_err(failed)?;
    fs::write(into.join("themes/filled"), filled).map_err(failed)?;
    fs::write(into.join(WORN), theme.to_string()).map_err(failed)?;
    problems.extend(wallpaper(&into, name));
    pointer::into(&into, theme).map_err(failed)?;
    settle(&into).map_err(failed)?;
    let pointed = before.is_some_and(|before| pointer::had(&state().join(before.to_string())));
    problems.extend(toolkits::keep_typed());
    let target = Path::new("themes").join(number.to_string());
    atomic::link(&target, &link())
        .map_err(|error| undone(t("the theme link can't change: %s", &[&error])))?;
    thread::scope(|scope| {
        let followed = scope.spawn(|| toolkits::all(theme));
        problems.extend(reload::all());
        problems.extend(followed.join().unwrap_or_default());
    });
    problems.extend(pointer::follow(theme, pointed));
    for old in numbers() {
        if old != number && Some(old) != before {
            let _ = fs::remove_dir_all(state().join(old.to_string()));
        }
    }
    let _ = fs::remove_file(mark(".pending"));
    Ok(problems)
}

pub(crate) fn follow() -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    if let Some(name) = pending() {
        match store::load(&name) {
            Ok(theme) => problems.extend(apply(&name, &theme)?),
            Err(error) => {
                problems.push(error);
                let _ = fs::remove_file(mark(".pending"));
            }
        }
    } else if behind() {
        let name = current();
        let (name, theme) = match store::load(&name) {
            Ok(theme) => (name, theme),
            Err(error) => {
                problems.push(error);
                let before = store::folder(&name).and_then(|_| worn());
                match before.and_then(|theme| store::merged(&theme).ok()) {
                    Some(theme) => (name, theme),
                    None => (DEFAULT.to_string(), store::load(DEFAULT)?),
                }
            }
        };
        problems.extend(apply(&name, &theme)?);
    } else if !slow::marked() {
        if let Ok(theme) = store::load(&current()) {
            problems.extend(toolkits::all(&theme));
        }
    }
    if solanum_background::lines::lost(&link()) {
        let name = current();
        if let Ok(theme) = store::load(&name) {
            problems.extend(solanum_background::apply(&link(), &name, &theme, true));
        }
    }
    systemd::ready();
    problems.extend(slow::now());
    Ok(problems)
}
