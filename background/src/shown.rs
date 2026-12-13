use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use solanum_common::fs as atomic;
use solanum_common::theme::Colour;
use solanum_drawn::STYLES;

const MOST: u64 = 1 << 16;

#[derive(Clone, Debug, PartialEq)]
pub enum Shown {
    Picture(PathBuf),
    Colour(String),
    Gradient(String, String),
    Drawn(String, u32),
    Live(String, u32),
    Video(PathBuf),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Pick {
    pub screen: String,
    pub theme: String,
    pub file: PathBuf,
}

fn file(name: &str) -> PathBuf {
    crate::folder().join(name)
}

pub fn shade_word(word: &str) -> bool {
    Colour::parse(word).is_some()
        || (!word.is_empty()
            && word.len() <= 64
            && word
                .bytes()
                .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-')))
}

pub fn live_kind(kind: &str) -> bool {
    kind == "life" || STYLES.contains(&kind)
}

pub fn screen_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'.' | b'_' | b'-'))
}

pub fn storable(path: &Path) -> bool {
    let text = path.as_os_str().as_encoded_bytes();
    path.is_absolute()
        && !text
            .iter()
            .any(|byte| matches!(byte, b'\t' | b'\n' | b'\r'))
}

fn absolute(text: &str) -> Option<PathBuf> {
    let path = PathBuf::from(text);
    storable(&path).then_some(path)
}

fn number(text: &str) -> Option<u32> {
    u32::from_str_radix(text, 16).ok()
}

impl Shown {
    pub fn parse(line: &str) -> Option<Shown> {
        let fields: Vec<&str> = line.split('\t').collect();
        match fields.as_slice() {
            ["picture", path] => absolute(path).map(Shown::Picture),
            ["colour", shade] if shade_word(shade) => Some(Shown::Colour(shade.to_string())),
            ["gradient", top, bottom] if shade_word(top) && shade_word(bottom) => {
                Some(Shown::Gradient(top.to_string(), bottom.to_string()))
            }
            ["drawn", style, seed] if STYLES.contains(style) => {
                Some(Shown::Drawn(style.to_string(), number(seed)?))
            }
            ["live", kind, seed] if live_kind(kind) => {
                Some(Shown::Live(kind.to_string(), number(seed)?))
            }
            ["video", path] => absolute(path).map(Shown::Video),
            _ => None,
        }
    }

    pub fn read() -> Option<Shown> {
        let text = atomic::read_text(&file("shown"), MOST).ok()?;
        Shown::parse(text.lines().next()?)
    }

    pub fn text(&self) -> String {
        match self {
            Shown::Picture(path) => format!("picture\t{}", path.display()),
            Shown::Colour(shade) => format!("colour\t{shade}"),
            Shown::Gradient(top, bottom) => format!("gradient\t{top}\t{bottom}"),
            Shown::Drawn(style, seed) => format!("drawn\t{style}\t{seed:08x}"),
            Shown::Live(kind, seed) => format!("live\t{kind}\t{seed:08x}"),
            Shown::Video(path) => format!("video\t{}", path.display()),
        }
    }

    pub fn write(&self) -> io::Result<()> {
        fs::create_dir_all(crate::folder())?;
        atomic::write(&file("shown"), format!("{}\n", self.text()).as_bytes())
    }

    pub fn forget() -> io::Result<()> {
        match fs::remove_file(file("shown")) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        }
    }

    pub fn moves(&self) -> bool {
        matches!(self, Shown::Live(..) | Shown::Video(..))
    }
}

pub fn picks() -> Vec<Pick> {
    let Ok(text) = atomic::read_text(&file("screens"), MOST) else {
        return Vec::new();
    };
    text.lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split('\t').collect();
            let [screen, theme, path] = fields.as_slice() else {
                return None;
            };
            let file = absolute(path)?;
            screen_name(screen).then(|| Pick {
                screen: screen.to_string(),
                theme: theme.to_string(),
                file,
            })
        })
        .collect()
}

pub fn picks_for(name: &str) -> Vec<Pick> {
    picks()
        .into_iter()
        .filter(|pick| (pick.theme.is_empty() || pick.theme == name) && pick.file.is_file())
        .collect()
}

pub fn keep_picks(picks: &[Pick]) -> io::Result<()> {
    let path = file("screens");
    if picks.is_empty() {
        return match fs::remove_file(&path) {
            Err(error) if error.kind() != io::ErrorKind::NotFound => Err(error),
            _ => Ok(()),
        };
    }
    let mut text = String::new();
    for pick in picks {
        text.push_str(&format!(
            "{}\t{}\t{}\n",
            pick.screen,
            pick.theme,
            pick.file.display()
        ));
    }
    fs::create_dir_all(crate::folder())?;
    atomic::write(&path, text.as_bytes())
}
