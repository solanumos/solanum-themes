use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use solanum_common::sway::Sway;
use solanum_common::theme::{Colour, Theme};
use solanum_common::words::t;
use solanum_common::{fs as atomic, paths};
use solanum_drawn::seed;

use crate::screens::Screen;
use crate::settings::Settings;
use crate::shown::{Pick, Shown};
use crate::{pictures, stills, theme};

pub const FILE: &str = "wallpaper.conf";
const MOST: u64 = 1 << 16;

#[derive(Clone, Debug, PartialEq)]
pub enum Bg {
    File {
        path: PathBuf,
        mode: &'static str,
        fallback: Option<Colour>,
    },
    Solid(Colour),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Line {
    pub output: String,
    pub bg: Bg,
}

impl Line {
    pub fn text(&self) -> String {
        match &self.bg {
            Bg::File {
                path,
                mode,
                fallback: Some(colour),
            } => format!(
                "output {} bg {} {mode} {}",
                self.output,
                path.display(),
                theme::hex(*colour)
            ),
            Bg::File { path, mode, .. } => {
                format!("output {} bg {} {mode}", self.output, path.display())
            }
            Bg::Solid(colour) => format!(
                "output {} bg {} solid_color",
                self.output,
                theme::hex(*colour)
            ),
        }
    }
}

pub struct Wanted<'a> {
    pub name: &'a str,
    pub theme: &'a Theme,
    pub settings: Settings,
    pub shown: Option<Shown>,
    pub picks: Vec<Pick>,
    pub size: (usize, usize),
}

pub fn plan(wanted: &Wanted) -> (Vec<Line>, Vec<String>) {
    let mut problems = Vec::new();
    let background = wanted.theme.colour("background");
    let colours = theme::colours(wanted.theme);
    let fit = wanted.settings.fit;
    let fallback = matches!(fit, "fit" | "center").then_some(background);
    let picture = |path: &Path, problems: &mut Vec<String>| match stills::safe(path) {
        Ok(path) => Bg::File {
            path,
            mode: fit,
            fallback,
        },
        Err(problem) => {
            problems.push(problem);
            Bg::Solid(background)
        }
    };
    let filled = |made: Result<PathBuf, String>, problems: &mut Vec<String>| match made {
        Ok(path) => Bg::File {
            path,
            mode: "fill",
            fallback: None,
        },
        Err(problem) => {
            problems.push(problem);
            Bg::Solid(background)
        }
    };
    let shade = |word: &str| theme::shade(wanted.theme, word).unwrap_or(background);
    let shared = match &wanted.shown {
        Some(Shown::Picture(path)) if path.is_file() => picture(path, &mut problems),
        Some(Shown::Colour(word)) => Bg::Solid(shade(word)),
        Some(Shown::Gradient(top, bottom)) => filled(
            stills::gradient(shade(top), shade(bottom), wanted.size),
            &mut problems,
        ),
        Some(Shown::Drawn(style, seed)) => filled(
            stills::drawn(style, *seed, &colours, wanted.size),
            &mut problems,
        ),
        Some(Shown::Live(kind, seed)) => filled(
            stills::live(kind, *seed, &colours, wanted.size),
            &mut problems,
        ),
        Some(Shown::Video(path)) => filled(stills::video(path), &mut problems),
        _ => match pictures::list(wanted.name, wanted.settings.whose).first() {
            Some(first) => picture(first, &mut problems),
            None => filled(
                stills::drawn("contours", seed(wanted.name), &colours, wanted.size),
                &mut problems,
            ),
        },
    };
    let mut lines = vec![Line {
        output: String::from("*"),
        bg: shared,
    }];
    for pick in &wanted.picks {
        lines.push(Line {
            output: pick.screen.clone(),
            bg: picture(&pick.file, &mut problems),
        });
    }
    (lines, problems)
}

pub fn text(lines: &[Line]) -> String {
    lines.iter().map(|line| line.text() + "\n").collect()
}

pub fn write(folder: &Path, lines: &[Line]) -> io::Result<()> {
    let desktop = folder.join("desktop");
    fs::create_dir_all(&desktop)?;
    let path = desktop.join(FILE);
    let text = text(lines);
    if atomic::read_text(&path, MOST).is_ok_and(|old| old == text) {
        return Ok(());
    }
    atomic::write(&path, text.as_bytes())
}

pub fn send(lines: &[Line], screens: &[Screen]) -> Vec<String> {
    let Ok(mut sway) = Sway::connect() else {
        return Vec::new();
    };
    let shared = lines.iter().find(|line| line.output == "*");
    let mut commands: Vec<String> = shared.map(Line::text).into_iter().collect();
    for screen in screens {
        let own = lines.iter().find(|line| line.output == screen.name);
        if let Some(line) = own.or(shared) {
            let line = Line {
                output: screen.name.clone(),
                bg: line.bg.clone(),
            };
            commands.push(line.text());
        }
    }
    commands
        .iter()
        .filter_map(|command| {
            sway.run(command)
                .err()
                .map(|error| t("Sway didn't take %s: %s", &[command, &error]))
        })
        .collect()
}

pub fn shown_file(text: &str) -> Option<&str> {
    let fields: Vec<&str> = text.split_whitespace().collect();
    match fields.as_slice() {
        ["output", "*", "bg", file, ..] => Some(file),
        _ => None,
    }
}

pub fn referenced() -> HashSet<PathBuf> {
    let mut used = HashSet::new();
    let Ok(entries) = fs::read_dir(paths::state().join("themes")) else {
        return used;
    };
    for entry in entries.flatten() {
        let conf = entry.path().join("desktop").join(FILE);
        if let Ok(text) = atomic::read_text(&conf, MOST) {
            used.extend(files(&text));
        }
    }
    used
}

fn files(text: &str) -> Vec<PathBuf> {
    text.lines()
        .filter_map(|line| {
            let fields: Vec<&str> = line.split_whitespace().collect();
            match fields.as_slice() {
                ["output", _, "bg", _, "solid_color"] => None,
                ["output", _, "bg", file, ..] => Some(PathBuf::from(file)),
                _ => None,
            }
        })
        .collect()
}

pub fn lost(folder: &Path) -> bool {
    let text = atomic::read_text(&folder.join("desktop").join(FILE), MOST).unwrap_or_default();
    files(&text).iter().any(|file| !file.is_file())
}
