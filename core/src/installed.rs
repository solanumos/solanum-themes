use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use solanum_common::fs as atomic;
use solanum_common::run::Limit;
use solanum_common::{log, paths};

use crate::draft;
use crate::fields::{self, Kind};
use crate::toolkits::data;

const MOST: u64 = 4 << 20;
const PATIENCE: u64 = 10;
const FAMILIES: usize = 8 << 20;
const NOT_SETS: [&str; 3] = ["default", "hicolor", "locolor"];

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Installed {
    faces: Vec<String>,
    code: Vec<String>,
    icons: Vec<String>,
    pointers: Vec<String>,
}

fn folders() -> [PathBuf; 3] {
    [
        data().join("icons"),
        paths::home().join(".icons"),
        PathBuf::from("/usr/share/icons"),
    ]
}

fn named(key: &str, name: &str) -> bool {
    !name.is_empty()
        && fields::find(key)
            .is_some_and(|field| draft::fitted(field, name).is_ok_and(|fitted| fitted == name))
}

fn has_icons(folder: &Path) -> bool {
    let text = atomic::read_text(&folder.join("index.theme"), MOST).unwrap_or_default();
    let section = text
        .lines()
        .skip_while(|line| line.trim() != "[Icon Theme]")
        .skip(1)
        .take_while(|line| !line.starts_with('['));
    let (mut holds, mut hidden) = (false, false);
    for (key, value) in section.filter_map(|line| line.split_once('=')) {
        match key.trim() {
            "Directories" => holds = !value.trim().is_empty(),
            "Hidden" => hidden = value.trim() == "true",
            _ => {}
        }
    }
    holds && !hidden
}

fn has_pointers(folder: &Path) -> bool {
    folder.join("cursors").is_dir()
}

fn there(key: &str, name: &str, has: fn(&Path) -> bool) -> bool {
    named(key, name) && folders().iter().any(|folder| has(&folder.join(name)))
}

pub fn icons(name: &str) -> bool {
    there("icons", name, |folder| folder.join("index.theme").is_file())
}

pub fn pointer(name: &str) -> bool {
    there("cursor", name, has_pointers)
}

fn sets(key: &str, has: fn(&Path) -> bool) -> Vec<String> {
    let entries = folders()
        .into_iter()
        .filter_map(|folder| fs::read_dir(folder).ok())
        .flatten()
        .flatten();
    let found: BTreeSet<String> = entries
        .filter(|entry| has(&entry.path()))
        .filter_map(|entry| entry.file_name().into_string().ok())
        .filter(|name| named(key, name) && !NOT_SETS.contains(&name.as_str()))
        .collect();
    found.into_iter().collect()
}

fn families(which: &str) -> Vec<String> {
    let asked = ["--format", "%{family[0]}\n", which];
    let output = match Limit::secs(PATIENCE)
        .most(FAMILIES)
        .capture("fc-list", &asked)
    {
        Ok(output) if output.ok() => output,
        Ok(output) => {
            let why = output.errors();
            log::warn(format_args!("fc-list names no fonts: {}", why.trim()));
            return Vec::new();
        }
        Err(error) => {
            log::warn(format_args!("fc-list can't run: {error}"));
            return Vec::new();
        }
    };
    let text = output.text();
    let found: BTreeSet<&str> = text
        .lines()
        .map(str::trim)
        .filter(|name| named("body", name))
        .collect();
    found.into_iter().map(str::to_string).collect()
}

impl Installed {
    pub fn read() -> Installed {
        Installed {
            faces: families(":"),
            code: families(":spacing=100"),
            icons: sets("icons", has_icons),
            pointers: sets("cursor", has_pointers),
        }
    }

    pub fn of(&self, key: &str) -> &[String] {
        match fields::find(key).map(|field| field.kind) {
            Some(Kind::Face) if key == "code" => &self.code,
            Some(Kind::Face) => &self.faces,
            Some(Kind::Icons) => &self.icons,
            Some(Kind::Cursor) => &self.pointers,
            _ => &[],
        }
    }
}
