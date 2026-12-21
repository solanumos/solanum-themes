use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

use solanum_common::words::t;
use solanum_common::{fs as atomic, paths};

use crate::settings::Whose;
use crate::shown::storable;
use crate::theme;

const EXTENSIONS: [&str; 4] = ["jpg", "jpeg", "png", "webp"];
const LARGEST: u64 = 256 << 20;

pub fn kind(path: &Path) -> Option<&'static str> {
    let mut head = Vec::with_capacity(12);
    File::open(path)
        .ok()?
        .take(12)
        .read_to_end(&mut head)
        .ok()?;
    if head.starts_with(&[0xff, 0xd8, 0xff]) {
        Some("jpg")
    } else if head.starts_with(b"\x89PNG\r\n\x1a\n") {
        Some("png")
    } else if head.len() == 12 && head.starts_with(b"RIFF") && head.ends_with(b"WEBP") {
        Some("webp")
    } else {
        None
    }
}

pub fn named(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| EXTENSIONS.contains(&extension.to_ascii_lowercase().as_str()))
}

pub fn images(folder: &Path) -> Vec<PathBuf> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut found: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| named(path) && storable(path) && path.is_file())
        .collect();
    found.sort();
    found
}

pub fn yours(name: Option<&str>) -> PathBuf {
    let root = paths::yours("backgrounds");
    match name {
        Some(name) => root.join(name),
        None => root,
    }
}

pub fn own(file: &Path) -> bool {
    let root = yours(None);
    file.parent()
        .is_some_and(|folder| folder == root || folder.parent() == Some(root.as_path()))
}

pub fn theirs(name: &str) -> Vec<PathBuf> {
    theme::folder_of(name)
        .map(|folder| images(&folder.join("backgrounds")))
        .unwrap_or_default()
}

pub fn mine(name: &str) -> Vec<PathBuf> {
    let mut found = images(&yours(Some(name)));
    found.extend(images(&yours(None)));
    found
}

pub fn list(name: &str, whose: Whose) -> Vec<PathBuf> {
    match whose {
        Whose::Theme => theirs(name),
        Whose::Mine => {
            let found = mine(name);
            if found.is_empty() {
                theirs(name)
            } else {
                found
            }
        }
        Whose::Both => {
            let mut found = theirs(name);
            found.extend(mine(name));
            found
        }
    }
}

fn plain_name(folder: &Path) -> Option<String> {
    let name = folder.file_name()?.to_str()?;
    theme::valid(name).then(|| name.to_string())
}

pub fn theme_of(file: &Path) -> Option<String> {
    let folder = file.parent()?;
    if folder.file_name().is_some_and(|name| name == "backgrounds") {
        let theme = folder.parent()?;
        if theme::roots()
            .iter()
            .any(|root| theme.parent() == Some(root))
        {
            return plain_name(theme);
        }
    }
    if folder.parent() == Some(yours(None).as_path()) {
        return plain_name(folder);
    }
    None
}

pub fn resolve(word: &str) -> Result<PathBuf, String> {
    let path =
        fs::canonicalize(word).map_err(|error| t("%s can't be found: %s", &[&word, &error]))?;
    if !path.is_file() || kind(&path).is_none() {
        return Err(t(
            "%s isn't a picture: give a JPEG, PNG or WebP file",
            &[&word],
        ));
    }
    if !storable(&path) {
        return Err(t("%s has a tab or a line break in its name", &[&word]));
    }
    Ok(path)
}

fn stem(file: &Path) -> String {
    let stem = file
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let stem: String = stem
        .chars()
        .map(|letter| if letter.is_control() { ' ' } else { letter })
        .collect();
    let stem = stem.trim().trim_start_matches('.').to_string();
    if stem.is_empty() {
        String::from("picture")
    } else {
        stem
    }
}

pub fn add(folder: &Path, file: &Path) -> Result<PathBuf, String> {
    let kind = kind(file).ok_or_else(|| t("it isn't a JPEG, PNG or WebP picture", &[]))?;
    let data = atomic::read(file, LARGEST).map_err(|error| error.to_string())?;
    store(folder, &data, &stem(file), kind)
}

pub fn store(folder: &Path, data: &[u8], stem: &str, kind: &str) -> Result<PathBuf, String> {
    fs::create_dir_all(folder).map_err(|error| error.to_string())?;
    let partial = folder.join(format!(".adding-{}", std::process::id()));
    atomic::write(&partial, data).map_err(|error| error.to_string())?;
    let mut outcome = Err(String::new());
    for number in 1..1000 {
        let name = match number {
            1 => format!("{stem}.{kind}"),
            _ => format!("{stem}-{number}.{kind}"),
        };
        let kept = folder.join(name);
        match fs::hard_link(&partial, &kept) {
            Ok(()) => {
                outcome = Ok(kept);
                break;
            }
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => {
                outcome = Err(error.to_string());
                break;
            }
        }
    }
    let _ = fs::remove_file(&partial);
    outcome.map_err(|error| {
        if error.is_empty() {
            t(
                "%s holds too many pictures named %s",
                &[&folder.display(), &stem],
            )
        } else {
            error
        }
    })
}
