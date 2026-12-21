use std::error::Error;
use std::fs;
use std::io::{self, ErrorKind};
use std::path::Path;

use solanum_common::fs as atomic;
use solanum_common::privilege::Call;
use solanum_common::theme::Colour;
use solanum_common::words::t;

const THEME: &str = "/usr/share/sddm/themes/solanum/theme.conf";
const OVER: &str = "/usr/share/sddm/themes/solanum/theme.conf.user";
const SECTION: &str = "[General]";
const MOST: u64 = 64 << 10;

type Pair<'a> = (&'a str, &'a str);

fn pair(line: &str) -> Option<Pair<'_>> {
    let (key, value) = line.split_once('=')?;
    Some((key.trim(), value.trim()))
}

fn has(pairs: &[Pair], key: &str) -> bool {
    pairs.iter().any(|(each, _)| *each == key)
}

fn check(known: &[Pair], given: &[Pair]) -> Result<(), String> {
    for (at, (key, value)) in given.iter().enumerate() {
        let Some((_, own)) = known.iter().find(|(each, _)| each == key) else {
            return Err(t("the login screen has no %s", &[key]));
        };
        if Colour::parse(own).is_some() != Colour::parse(value).is_some() {
            return Err(t("the login screen's %s can't be %s", &[key, value]));
        }
        if has(&given[..at], key) {
            return Err(t("%s is there twice", &[key]));
        }
    }
    Ok(())
}

fn painted(before: &str, known: &[Pair], given: &[Pair]) -> String {
    let mut own: Vec<String> = given
        .iter()
        .map(|(key, value)| format!("{key}={value}"))
        .collect();
    let mut others = Vec::new();
    let mut general = true;
    for line in before
        .lines()
        .map(str::trim)
        .filter(|line| !line.is_empty())
    {
        if line.starts_with('[') {
            general = line == SECTION;
        }
        let ours = general && pair(line).is_some_and(|(key, _)| has(known, key));
        match general {
            _ if ours || line == SECTION => {}
            true => own.push(line.to_string()),
            false => others.push(line.to_string()),
        }
    }
    if !own.is_empty() {
        own.insert(0, SECTION.to_string());
    }
    own.extend(others);
    own.iter().flat_map(|line| [line.as_str(), "\n"]).collect()
}

fn read(path: &str) -> io::Result<Option<String>> {
    match atomic::read_text(Path::new(path), MOST) {
        Ok(text) => Ok(Some(text)),
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(error),
    }
}

pub fn paint(call: &Call) -> Result<(), Box<dyn Error>> {
    let given: Vec<Pair> = call.args.iter().filter_map(|arg| pair(arg)).collect();
    let Some(theme) = read(THEME)? else {
        let missing = t(
            "there's no %s, so the login screen isn't Solanum's",
            &[&THEME],
        );
        return if given.is_empty() {
            Ok(())
        } else {
            Err(missing.into())
        };
    };
    let known: Vec<Pair> = theme.lines().filter_map(pair).collect();
    check(&known, &given)?;
    let before = read(OVER)?;
    let text = painted(before.as_deref().unwrap_or_default(), &known, &given);
    if !text.is_empty() {
        atomic::install(Path::new(OVER), text.as_bytes(), 0o644)?;
    } else if before.is_some() {
        fs::remove_file(OVER)?;
    }
    Ok(())
}
