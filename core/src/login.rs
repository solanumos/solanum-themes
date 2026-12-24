use std::env;
use std::os::unix::process::parent_id;
use std::path::Path;
use std::time::Duration;

use solanum_common::config::{self, Conf};
use solanum_common::events::Kind;
use solanum_common::privilege::{self, DISMISSED, NOT_ALLOWED, Root};
use solanum_common::words::t;
use solanum_common::{fs as atomic, run};

const THEME: &str = "/usr/share/sddm/themes/solanum/theme.conf";
const KEY: &str = "login";
const HELPER: &str = "themes";
const VERB: &str = "login-screen";
const MOST: u64 = 64 << 10;
const PATIENCE: Duration = Duration::from_secs(10 * 60);

fn conf() -> Conf {
    Conf::load("themes", "follow.conf")
}

pub fn here() -> bool {
    Path::new(THEME).is_file()
}

pub fn follows() -> bool {
    here() && conf().yes(KEY).unwrap_or(false)
}

fn pairs() -> Result<Vec<String>, String> {
    let path = config::find("lock", "sddm.conf")
        .ok_or_else(|| t("The login screen's colours aren't in the theme", &[]))?;
    let text = atomic::read_text(&path, MOST)
        .map_err(|error| t("%s can't be read: %s", &[&path.display(), &error]))?;
    let lines = text.lines().map(str::trim);
    Ok(lines
        .filter(|line| line.contains('=') && !line.starts_with(['#', ';']))
        .map(str::to_string)
        .collect())
}

pub fn root(on: bool) -> Result<Root, String> {
    let pairs = if on { pairs()? } else { Vec::new() };
    let args: Vec<&str> = pairs.iter().map(String::as_str).collect();
    let root = privilege::root(HELPER).verb(VERB, &args);
    Ok(root.within(PATIENCE))
}

pub fn why(code: Option<i32>, said: String) -> String {
    match code {
        Some(DISMISSED | NOT_ALLOWED) => t(
            "No administrator allowed it, so the login screen stays as it is",
            &[],
        ),
        _ => t("The login screen didn't change: %s", &[&said]),
    }
}

pub fn paint(on: bool) -> Result<(), String> {
    let mut events = root(on)?
        .run()
        .map_err(|error| why(None, error.to_string()))?;
    let failed = events.by_ref().filter(|event| event.kind == Kind::Fail);
    let said: Vec<String> = failed.map(|event| event.text).collect();
    let ending = events.end();
    if ending.ok() {
        return Ok(());
    }
    let said = match said.last() {
        Some(text) => text.clone(),
        None => ending.to_string(),
    };
    Err(why(ending.code, said))
}

pub fn remember(on: bool) -> Result<(), String> {
    conf()
        .set(KEY, if on { "yes" } else { "no" })
        .map_err(|error| t("follow.conf can't be written: %s", &[&error]))
}

pub(crate) fn elsewhere() -> String {
    let text = "The login screen isn't Solanum's, so it can't follow the theme";
    t(text, &[])
}

pub fn set(on: bool) -> Result<(), String> {
    if here() {
        paint(on)?;
    } else if on {
        return Err(elsewhere());
    }
    remember(on)
}

fn by_itself() -> bool {
    let unit = env::var("SYSTEMD_EXEC_PID").ok();
    let unit = unit.and_then(|pid| pid.parse::<u32>().ok());
    unit.is_some_and(|unit| unit == parent_id() || unit == std::process::id())
}

pub fn after(here: bool) -> Option<String> {
    if !follows() || by_itself() {
        return None;
    }
    if here {
        return paint(true).err();
    }
    run::detach("solanum-theme", &[VERB, "yes"])
        .err()
        .map(|error| why(None, error.to_string()))
}
