use std::ffi::OsStr;
use std::fs::{self, File};
use std::io::{self, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::ExitCode;
use std::thread;
use std::time::{Duration, Instant};

use solanum_background::settings::Settings;
use solanum_background::shown::{self, Pick, Shown};
use solanum_background::{UNIT, apply, lines, moves, pictures, random, screens, stills, theme};
use solanum_common::run::Limit;
use solanum_common::theme::Theme;
use solanum_common::words::t;
use solanum_common::{fs as atomic, log, paths, words};
use solanum_drawn::{STYLES, burst};

const USAGE: &str = "Usage: solanum-background FILE
       solanum-background next
       solanum-background show
       solanum-background draw [STYLE]
       solanum-background keep
       solanum-background colour [COLOUR [COLOUR]]
       solanum-background gradient [COLOUR [COLOUR]]
       solanum-background add [--every] [FILE...]
       solanum-background remove FILE
       solanum-background screen SCREEN FILE|same
       solanum-background logo
       solanum-background life
       solanum-background live [STYLE]
       solanum-background video FILE
       solanum-background off
       solanum-background into FOLDER THEME
       solanum-background --list
       solanum-background --yours
       solanum-background --current
       solanum-background --screens
       solanum-background --frames

Sets the wallpaper. Pictures come from the current theme, from yours for that
theme in ~/.config/solanum/backgrounds/THEME, and from yours for every theme
in ~/.config/solanum/backgrounds itself; pictures= in
~/.config/solanum/wallpaper/wallpaper.conf takes the theme's, yours or both.
A theme switch shows the new theme's pictures in place of yours for the old
one, unless switch=keep keeps yours. FILE shows that picture, and next the
next one along, or one at random with order=shuffle. change=MINUTES moves on
to the next one by itself. show sets it all again, fitted as fit= says: fill,
fit, stretch, centre or tile. --list names the pictures next goes through,
--yours names yours and --current names what is shown.

draw draws one in the theme's colours, in STYLE or in one picked at random:
contours, cubes, tiles, dots, hexagons, triangles, truchet, dither, bauhaus,
burst, sky, sea, planet, orbits, aurora, city, rings, layers, sand or bloom.
keep keeps the drawing in yours for the current theme. colour makes the
wallpaper one colour, the theme's background unless you name another: one like
#1e1e2e, or one of the theme's by name, such as accent. With two it runs from
the first at the top to the second at the bottom, as gradient does, from the
background to the accent unless you name others. A drawing or a colour by name
changes with the theme.

add copies pictures into yours for the current theme, or for every theme with
--every. Without files it opens the file chooser. remove moves one of yours to
the Trash.

screen gives one screen its own picture; same has it show what the others show
again. --screens lists each screen with its own picture and its make and
model.

logo plays the burst's loop, life plays Conway's Game of Life, live plays a
drawing slowly, in STYLE or in one picked at random, and video plays FILE over
and over, without sound. Each rests while a window covers its screen, while
the screen is off or locked, and on battery as battery= says: rest, slow or
play. renderer= says how they draw: auto, gl or cairo; auto draws with cairo,
and plays a video with GL when there's a GPU's render node. off ends it and
goes back to the theme's pictures. --frames prints the burst's frames.

into writes the wallpaper's Sway lines into FOLDER as solanum-theme switches
THEME in.
";

const WAIT: u64 = 60;
const SWITCH: u64 = 120;
const CHOOSING: u64 = 3600;
const THEMES_FOLDER: &str = "themes";

struct Now {
    name: String,
    theme: Theme,
    settings: Settings,
    shown: Option<Shown>,
    picks: Vec<Pick>,
}

impl Now {
    fn read() -> Now {
        Now {
            name: theme::name(),
            theme: Theme::current(),
            settings: Settings::load(),
            shown: Shown::read(),
            picks: shown::picks(),
        }
    }

    fn keep(&self) -> io::Result<()> {
        match &self.shown {
            Some(shown) => shown.write()?,
            None => Shown::forget()?,
        }
        shown::keep_picks(&self.picks)
    }
}

enum Failure {
    Usage(String),
    Said(String),
}

impl From<String> for Failure {
    fn from(text: String) -> Failure {
        Failure::Said(text)
    }
}

fn show(text: &str) -> ExitCode {
    let _ = io::stdout().write_all(text.as_bytes());
    ExitCode::SUCCESS
}

fn failed(error: &str) -> ExitCode {
    eprintln!("{error}");
    ExitCode::FAILURE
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

fn lock() -> io::Result<File> {
    let folder = paths::state().join(THEMES_FOLDER);
    fs::create_dir_all(&folder)?;
    let file = File::options()
        .create(true)
        .append(true)
        .open(folder.join(".lock"))?;
    let started = Instant::now();
    while unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX | libc::LOCK_NB) } != 0 {
        let error = io::Error::last_os_error();
        if !matches!(
            error.kind(),
            io::ErrorKind::WouldBlock | io::ErrorKind::Interrupted
        ) {
            return Err(error);
        }
        if started.elapsed().as_secs() >= WAIT {
            let text = t("a theme switch held it for %d seconds", &[&WAIT]);
            return Err(io::Error::new(io::ErrorKind::TimedOut, text));
        }
        thread::sleep(Duration::from_millis(50));
    }
    Ok(file)
}

fn theme_folder() -> Option<PathBuf> {
    let target = fs::read_link(paths::state().join("theme")).ok()?;
    let folder = paths::state().join(&target);
    (target.is_relative() && target.starts_with(THEMES_FOLDER) && folder.is_dir()).then_some(folder)
}

fn last_line(text: &str) -> String {
    text.lines()
        .rev()
        .find(|line| !line.trim().is_empty())
        .unwrap_or("")
        .trim()
        .to_string()
}

fn switch_in(name: &str) -> Vec<String> {
    match Limit::secs(SWITCH).capture("solanum-theme", &["set", name]) {
        Ok(output) if output.ok() => output
            .errors()
            .lines()
            .filter(|line| !line.trim().is_empty())
            .map(str::to_string)
            .collect(),
        Ok(output) => vec![t(
            "the theme wasn't set again for the wallpaper: %s",
            &[&last_line(&output.errors())],
        )],
        Err(error) => vec![t("solanum-theme can't run: %s", &[&error])],
    }
}

fn unit(now: &Now) {
    let verb = if moves(&now.settings, now.shown.as_ref()) {
        "reload-or-restart"
    } else {
        "stop"
    };
    let _ = Limit::secs(10).capture("systemctl", &["--user", "--no-block", verb, UNIT]);
}

fn serially(work: impl FnOnce(&mut Now) -> Result<(), Failure>) -> ExitCode {
    let held = match lock() {
        Ok(file) => file,
        Err(error) => return failed(&t("the wallpaper lock can't be taken: %s", &[&error])),
    };
    let mut now = Now::read();
    let before = (now.shown.clone(), now.picks.clone());
    match work(&mut now) {
        Ok(()) => {}
        Err(Failure::Usage(error)) => return misused(&error),
        Err(Failure::Said(error)) => return failed(&error),
    }
    if (now.shown.clone(), now.picks.clone()) != before {
        if let Err(error) = now.keep() {
            return failed(&t("the wallpaper can't be kept: %s", &[&error]));
        }
    }
    let problems = match theme_folder() {
        Some(folder) => apply(&folder, &now.name, &now.theme, true),
        None => {
            drop(held);
            switch_in(&now.name)
        }
    };
    unit(&now);
    finish(&problems)
}

fn style(word: Option<&str>, from: &[&str]) -> Result<String, Failure> {
    match word {
        Some(word) if STYLES.contains(&word) => Ok(word.to_string()),
        Some(word) => Err(Failure::Usage(t(
            "%s isn't a style: give contours, cubes, tiles, dots, hexagons, triangles, truchet, dither, bauhaus, burst, sky, sea, planet, orbits, aurora, city, rings, layers, sand or bloom",
            &[&word],
        ))),
        None => Ok(from[random() as usize % from.len()].to_string()),
    }
}

fn next(now: &mut Now) -> Result<(), Failure> {
    let found = pictures::list(&now.name, now.settings.whose);
    if found.is_empty() {
        return Err(Failure::Said(t(
            "the current theme has no pictures; draw one instead: solanum-background draw",
            &[],
        )));
    }
    let current = match &now.shown {
        Some(Shown::Picture(path)) => Some(path.clone()),
        None => found.first().cloned(),
        _ => None,
    };
    let at = current.and_then(|current| found.iter().position(|file| *file == current));
    let chosen = if now.settings.shuffle && found.len() > 1 {
        let others: Vec<&PathBuf> = found
            .iter()
            .enumerate()
            .filter(|(index, _)| Some(*index) != at)
            .map(|(_, file)| file)
            .collect();
        others[random() as usize % others.len()].clone()
    } else {
        found[at.map_or(0, |at| (at + 1) % found.len())].clone()
    };
    now.shown = Some(Shown::Picture(chosen));
    Ok(())
}

fn keep_drawing(now: &mut Now) -> Result<(), Failure> {
    let Some(Shown::Drawn(style, seed)) = now.shown.clone() else {
        return Err(Failure::Said(t(
            "the wallpaper isn't a drawing; draw one first: solanum-background draw",
            &[],
        )));
    };
    let size = screens::largest(&screens::connected());
    let still = stills::drawn(&style, seed, &theme::colours(&now.theme), size)?;
    let data = atomic::read(&still, 1 << 30)
        .map_err(|error| t("%s can't be read: %s", &[&still.display(), &error]))?;
    let folder = pictures::yours(Some(&now.name));
    let kept = pictures::store(&folder, &data, &format!("{style}-{seed:08x}"), "png").map_err(
        |error| {
            t(
                "the drawing can't be kept in %s: %s",
                &[&folder.display(), &error],
            )
        },
    )?;
    println!("{}", kept.display());
    now.shown = Some(Shown::Picture(kept));
    Ok(())
}

fn plain(now: &mut Now, words: &[&str], defaults: &[&str]) -> Result<(), Failure> {
    let rest = &defaults[words.len().min(defaults.len())..];
    let chosen: Vec<&str> = words.iter().chain(rest).copied().collect();
    for word in &chosen {
        if !shown::shade_word(word) || theme::shade(&now.theme, word).is_none() {
            return Err(Failure::Usage(t(
                "%s isn't a colour: give one like #1e1e2e, or one of the theme's by name, such as accent",
                &[word],
            )));
        }
    }
    now.shown = Some(match chosen.as_slice() {
        [only] => Shown::Colour(only.to_string()),
        [top, bottom, ..] => Shown::Gradient(top.to_string(), bottom.to_string()),
        [] => return Err(Failure::Usage(String::new())),
    });
    Ok(())
}

fn video(now: &mut Now, word: &str) -> Result<(), Failure> {
    let file =
        fs::canonicalize(word).map_err(|error| t("%s can't be found: %s", &[&word, &error]))?;
    if !file.is_file() || !shown::storable(&file) {
        return Err(Failure::Said(t("%s isn't a video file", &[&word])));
    }
    stills::video(&file)?;
    now.shown = Some(Shown::Video(file));
    Ok(())
}

fn off(now: &mut Now) -> Result<(), Failure> {
    if !now.shown.as_ref().is_some_and(Shown::moves) {
        println!(
            "{}",
            t("Nothing moves on the wallpaper, so it's already off", &[])
        );
        return Ok(());
    }
    now.shown = None;
    Ok(())
}

fn remove(now: &mut Now, word: &str) -> Result<(), Failure> {
    let file =
        std::path::absolute(word).map_err(|error| t("%s can't be found: %s", &[&word, &error]))?;
    let yours = [pictures::yours(Some(&now.name)), pictures::yours(None)];
    let inside = file
        .parent()
        .is_some_and(|folder| yours.iter().any(|own| own == folder));
    if !inside || !file.is_file() {
        return Err(Failure::Said(t(
            "%s isn't one of your pictures; only those in %s can be removed here",
            &[&file.display(), &yours[1].display()],
        )));
    }
    atomic::trash(&file)
        .map_err(|error| t("%s can't go to the Trash: %s", &[&file.display(), &error]))?;
    println!("{}", t("Moved %s to the Trash", &[&file.display()]));
    now.picks.retain(|pick| pick.file != file);
    if now.shown == Some(Shown::Picture(file)) {
        now.shown = None;
    }
    Ok(())
}

fn picture(now: &Now, word: &str) -> Result<PathBuf, Failure> {
    let listed = std::path::absolute(word)
        .ok()
        .filter(|path| pictures::list(&now.name, now.settings.whose).contains(path));
    match listed {
        Some(file) => Ok(file),
        None => Ok(pictures::resolve(word)?),
    }
}

fn screen(now: &mut Now, name: &str, word: &str) -> Result<(), Failure> {
    if !shown::screen_name(name) {
        return Err(Failure::Usage(t("%s isn't a screen's name", &[&name])));
    }
    let file = if word == "same" {
        None
    } else {
        Some(picture(now, word)?)
    };
    now.picks.retain(|pick| pick.screen != name);
    if let Some(file) = file {
        let own = pictures::theme_of(&file).is_some_and(|theme| theme == now.name);
        now.picks.push(Pick {
            screen: name.to_string(),
            theme: if own { now.name.clone() } else { String::new() },
            file,
        });
    }
    Ok(())
}

fn choose() -> Result<Vec<PathBuf>, String> {
    let output = Limit::secs(CHOOSING)
        .capture("solanum-wallpaper", &["choose"])
        .map_err(|error| t("the file chooser can't open: %s", &[&error]))?;
    if !output.ok() {
        return Err(t(
            "the file chooser can't open: %s",
            &[&last_line(&output.errors())],
        ));
    }
    Ok(output
        .stdout
        .split(|byte| *byte == 0)
        .filter(|part| !part.is_empty())
        .map(|part| PathBuf::from(OsStr::from_bytes(part)))
        .collect())
}

fn add(words: &[&str]) -> ExitCode {
    let (every, words) = match words {
        ["--every", rest @ ..] => (true, rest),
        rest => (false, rest),
    };
    let name = theme::name();
    let folder = pictures::yours((!every).then_some(name.as_str()));
    let files = if words.is_empty() {
        match choose() {
            Ok(files) => files,
            Err(error) => return failed(&error),
        }
    } else {
        words.iter().map(PathBuf::from).collect()
    };
    let mut added = 0;
    let mut left = 0;
    for file in &files {
        match pictures::add(&folder, file) {
            Ok(kept) => {
                println!("{}", kept.display());
                added += 1;
            }
            Err(error) => {
                eprintln!("{}", t("Left out %s: %s.", &[&file.display(), &error]));
                left += 1;
            }
        }
    }
    if added > 0 || left == 0 {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

fn listed(files: &[PathBuf]) -> ExitCode {
    let mut text = String::new();
    for file in files {
        text.push_str(&file.display().to_string());
        text.push('\n');
    }
    show(&text)
}

fn current() -> ExitCode {
    let conf = paths::state().join("theme/desktop").join(lines::FILE);
    let text = atomic::read_text(&conf, 1 << 16).unwrap_or_default();
    match text.lines().find_map(lines::shown_file) {
        Some(file) => show(&format!("{file}\n")),
        None => ExitCode::FAILURE,
    }
}

fn list_screens() -> ExitCode {
    let picks = shown::picks_for(&theme::name());
    let mut named: Vec<(String, String)> = screens::connected()
        .into_iter()
        .map(|screen| (screen.name, screen.about))
        .collect();
    for pick in &picks {
        if !named.iter().any(|(name, _)| *name == pick.screen) {
            named.push((pick.screen.clone(), String::new()));
        }
    }
    let mut text = String::new();
    for (name, about) in named {
        let own = picks
            .iter()
            .find(|pick| pick.screen == name)
            .map(|pick| pick.file.display().to_string())
            .unwrap_or_default();
        text.push_str(&format!("{name}\t{own}\t{about}\n"));
    }
    show(&text)
}

fn carried(file: &Path, name: &str) -> Option<PathBuf> {
    let there = theme::folder_of(name)?
        .join("backgrounds")
        .join(file.file_name()?);
    (file.canonicalize().ok()? == there.canonicalize().ok()?).then_some(there)
}

fn into(folder: &str, name: &str) -> ExitCode {
    let folder = Path::new(folder);
    if !theme::valid(name) || !folder.is_absolute() || !folder.is_dir() {
        return misused("");
    }
    let theme = Theme::load(&folder.join("common/theme.toml")).unwrap_or_default();
    let keep = Settings::load().keep;
    let mut problems = Vec::new();
    if let Some(Shown::Picture(file)) = Shown::read() {
        let elsewhere = pictures::theme_of(&file).is_some_and(|other| other != name);
        if elsewhere && !(keep && pictures::own(&file)) {
            let followed = match carried(&file, name) {
                Some(there) => Shown::Picture(there).write(),
                None => Shown::forget(),
            };
            if let Err(error) = followed {
                problems.push(t("the wallpaper can't follow the theme: %s", &[&error]));
            }
        }
    }
    let picks = shown::picks();
    let kept: Vec<Pick> = picks
        .iter()
        .filter_map(|pick| {
            if pick.theme.is_empty() {
                return Some(pick.clone());
            }
            let there = carried(&pick.file, name);
            let stays =
                pick.theme == name || there.is_some() || (keep && pictures::own(&pick.file));
            stays.then(|| Pick {
                theme: name.to_string(),
                file: there.unwrap_or_else(|| pick.file.clone()),
                ..pick.clone()
            })
        })
        .collect();
    if kept != picks {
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
    let still: Vec<&str> = STYLES
        .iter()
        .copied()
        .filter(|name| *name != "burst")
        .collect();
    match words.as_slice() {
        ["-h" | "--help"] => show(&t(USAGE, &[])),
        ["--list"] => {
            let name = theme::name();
            listed(&pictures::list(&name, Settings::load().whose))
        }
        ["--yours"] => listed(&pictures::mine(&theme::name())),
        ["--current"] => current(),
        ["--screens"] => list_screens(),
        ["--frames"] => show(burst::flipbook()),
        ["into", folder, name] => into(folder, name),
        ["add", rest @ ..] => add(rest),
        ["next"] => serially(next),
        ["draw"] => serially(|now| {
            now.shown = Some(Shown::Drawn(style(None, &STYLES)?, random()));
            Ok(())
        }),
        ["draw", word] => serially(|now| {
            now.shown = Some(Shown::Drawn(style(Some(word), &STYLES)?, random()));
            Ok(())
        }),
        ["keep"] => serially(keep_drawing),
        ["colour", rest @ ..] if rest.len() <= 2 => {
            serially(|now| plain(now, rest, &["background"]))
        }
        ["gradient", rest @ ..] if rest.len() <= 2 => {
            serially(|now| plain(now, rest, &["background", "accent"]))
        }
        ["logo"] => serially(|now| {
            now.shown = Some(Shown::Live(String::from("burst"), 0));
            Ok(())
        }),
        ["life"] => serially(|now| {
            now.shown = Some(Shown::Live(String::from("life"), random()));
            Ok(())
        }),
        ["live"] => serially(|now| {
            now.shown = Some(Shown::Live(style(None, &still)?, random()));
            Ok(())
        }),
        ["live", word] => serially(|now| {
            now.shown = Some(Shown::Live(style(Some(word), &still)?, random()));
            Ok(())
        }),
        ["video", file] => serially(|now| video(now, file)),
        ["off"] => serially(off),
        ["remove", file] => serially(|now| remove(now, file)),
        ["screen", name, file] => serially(|now| screen(now, name, file)),
        ["show"] => serially(|_| Ok(())),
        [file] if !file.starts_with('-') && !file.is_empty() => serially(|now| {
            now.shown = Some(Shown::Picture(picture(now, file)?));
            Ok(())
        }),
        _ => misused(""),
    }
}
