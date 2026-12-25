mod apps;
mod chromium;
pub mod contrast;
pub mod desk;
pub mod draft;
pub mod fields;
mod firefox;
mod ini;
pub mod installed;
mod jsonc;
mod kde;
pub mod keys;
mod legacy;
pub mod login;
mod making;
pub mod model;
pub mod own;
pub mod pack;
pub mod palette;
mod pointer;
mod reload;
pub mod scene;
pub mod shelf;
mod slow;
pub mod store;
pub mod switch;
pub mod systemd;
mod toolkits;
mod vscode;
mod zed;

use std::thread;
use std::time::Duration;

use solanum_common::words::t;

const TURNS: usize = 4;
const APART: Duration = Duration::from_secs(1);

type Say<'a> = &'a dyn Fn(&str);

fn held(waits: Say) -> Result<std::fs::File, String> {
    switch::lock(waits).map_err(|error| t("the theme lock can't be taken: %s", &[&error]))
}

pub fn set(word: &str, waits: Say) -> Result<Vec<String>, String> {
    let name = store::slug(word);
    let theme = store::load(&name)?;
    let number =
        switch::want().map_err(|error| t("the switch can't be asked for: %s", &[&error]))?;
    let _held = held(waits)?;
    if switch::overtaken(number) {
        return Ok(Vec::new());
    }
    let applied = switch::apply(&name, &theme);
    switch::done(number);
    let mut problems = applied?;
    problems.extend(slow::later());
    Ok(problems)
}

pub fn follow(waits: Say, say: Say) -> Result<(), String> {
    for _ in 0..TURNS {
        let problems = held(waits).and_then(|_held| switch::follow())?;
        problems.iter().for_each(|problem| say(problem));
        if !switch::behind() {
            break;
        }
        thread::sleep(APART);
    }
    apps::nudge();
    if slow::editors() {
        vscode::refresh().iter().for_each(|problem| say(problem));
    }
    Ok(())
}
