use std::io::{self, Write};
use std::path::Path;
use std::process::ExitCode;

use solanum_background::shown::{self, Pick, Shown};
use solanum_background::{apply, pictures, theme};
use solanum_common::theme::Theme;
use solanum_common::words::t;
use solanum_common::{log, words};

const USAGE: &str = "Usage: solanum-background into FOLDER THEME

into writes the wallpaper's Sway lines into FOLDER as solanum-theme switches
THEME in.
";

fn show(text: &str) -> ExitCode {
    let _ = io::stdout().write_all(text.as_bytes());
    ExitCode::SUCCESS
}

fn misused(error: &str) -> ExitCode {
    if !error.is_empty() {
        eprintln!("{error}");
    }
    eprint!("{}", t(USAGE, &[]));
    ExitCode::from(2)
}

fn finish(problems: &[String]) -> ExitCode {
    for problem in problems {
        eprintln!("{problem}");
    }
    if problems.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn into(folder: &str, name: &str) -> ExitCode {
    let folder = Path::new(folder);
    if !theme::valid(name) || !folder.is_absolute() || !folder.is_dir() {
        return misused("");
    }
    let theme = Theme::load(&folder.join("common/theme.toml")).unwrap_or_default();
    let mut problems = Vec::new();
    if let Some(Shown::Picture(file)) = Shown::read() {
        if pictures::theme_of(&file).is_some_and(|other| other != name) {
            if let Err(error) = Shown::forget() {
                problems.push(t("the wallpaper can't follow the theme: %s", &[&error]));
            }
        }
    }
    let picks = shown::picks();
    let kept: Vec<Pick> = picks
        .iter()
        .filter(|pick| pick.theme.is_empty() || pick.theme == name)
        .cloned()
        .collect();
    if kept.len() != picks.len() {
        if let Err(error) = shown::keep_picks(&kept) {
            problems.push(t(
                "the screens' pictures can't follow the theme: %s",
                &[&error],
            ));
        }
    }
    problems.extend(apply(folder, name, &theme, false));
    finish(&problems)
}

fn main() -> ExitCode {
    log::start("solanum-background");
    words::start("solanum-themes");
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["-h" | "--help"] => show(&t(USAGE, &[])),
        ["into", folder, name] => into(folder, name),
        _ => misused(""),
    }
}
