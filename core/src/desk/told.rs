use solanum_common::status::Status;
use solanum_common::words::t;

use super::act::sentence;
use super::{Desk, Notice};
use crate::making;
use crate::model::{Done, Told};
use crate::shelf::{Entry, Shelf};
use crate::store;

const FEW: usize = 3;

fn few(names: &[String]) -> String {
    let some: Vec<&str> = names.iter().take(FEW).map(String::as_str).collect();
    let some = some.join(", ");
    match names.len().saturating_sub(FEW) {
        0 => some,
        more => t("%s and %d more", &[&some, &more]),
    }
}

fn beside(gone: &str, before: &Shelf, now: &Shelf) -> Option<String> {
    let at = before.entries.iter().position(|entry| entry.name == gone)?;
    let (above, below) = before.entries.split_at(at);
    let group = below.first()?.group();
    let stays = |entry: &&Entry| entry.group() == group && now.find(&entry.name).is_some();
    let next = below.iter().find(stays);
    let near = next.or_else(|| above.iter().rev().find(stays))?;
    Some(near.name.clone())
}

impl Desk {
    pub fn told(&mut self, told: Told) {
        match told {
            Told::Shelf(shelf) => self.shelved(shelf),
            Told::Installed(installed) => self.installed = installed,
            Told::Done(Ok(done)) => self.done(done),
            Told::Done(Err(why)) => {
                self.applying = false;
                self.saving = None;
                self.failed(why);
            }
            Told::Rest => self.rest(),
        }
    }

    fn rest(&mut self) {
        self.working = self.working.saturating_sub(1);
        if self.working == 0 {
            self.setting = None;
            if let Some(next) = self.next.take() {
                return self.set_in(&next);
            }
        }
        let amiss = |notice: &Notice| matches!(notice.status, Status::Fail | Status::Warn);
        if self.notice.as_ref().is_some_and(amiss) {
            self.leaving = false;
        }
    }

    fn shelved(&mut self, shelf: Shelf) {
        let before = std::mem::replace(&mut self.shelf, shelf);
        let name = |entry: &Entry| entry.name.clone();
        if self.shelf.find(&self.at).is_none() {
            let there = || self.shelf.find(&self.shelf.current).map(name);
            let first = || self.shelf.entries.first().map(name);
            let near = beside(&self.at, &before, &self.shelf);
            self.at = near.or_else(there).or_else(first).unwrap_or_default();
        }
        if !before.current.is_empty() && before.current != self.shelf.current {
            self.before = Some(before.current);
        }
        self.catch_up();
        let shelf = &self.shelf;
        self.drafts
            .retain(|name, draft| draft.changes() > 0 && shelf.find(name).is_some());
    }

    fn catch_up(&mut self) {
        let mut moved = Vec::new();
        for (name, draft) in &mut self.drafts {
            let entry = self.shelf.find(name).filter(|entry| entry.wrong.is_none());
            let Some(entry) = entry.filter(|entry| !draft.stands_on(&entry.file)) else {
                continue;
            };
            let other = self.saving.as_ref() != Some(name);
            if draft.over(&entry.file).is_ok() && draft.changes() > 0 && other {
                moved.push(entry.label.clone());
            }
        }
        let text = match moved.as_slice() {
            [] => return,
            [only] => t(
                "The file of %s has changed; your changes are on top of it now",
                &[only],
            ),
            several => t(
                "The files of %d themes have changed; your changes are on top of them now",
                &[&several.len()],
            ),
        };
        self.say(Status::Warn, text);
    }

    fn failed(&mut self, why: String) {
        let why = sentence(&why);
        match self.applied.take() {
            Some(applied) => self.say(Status::Warn, format!("{}. {why}", applied.text)),
            None => self.say(Status::Fail, why),
        }
    }

    fn done(&mut self, done: Done) {
        match done {
            Done::Saved(name, moved) => {
                self.saving = None;
                let text = match moved {
                    true => "%s is saved, on top of what had changed in its file",
                    false => "%s is saved",
                };
                self.say(Status::Pass, t(text, &[&store::pretty(&name)]));
                self.go_on(&name);
            }
            Done::Copied(from, name) => {
                self.carry(&from, &name);
                self.arrived(&name, &[]);
                self.go_on(&name);
            }
            Done::Made(name, colours) => {
                let now = std::mem::take(&mut self.making).colours();
                self.arrived(&name, &[]);
                for (key, (made, now)) in making::KEYS.iter().zip(colours.iter().zip(now)) {
                    if *made != now {
                        self.keep(key, &now.to_string());
                    }
                }
                self.go_on(&name);
            }
            Done::Imported(name, left) => self.arrived(&name, &left),
            Done::Taken(from, name, why) => self.rename(from, &name, &why),
            Done::Applied(name, problems) => self.applied(&name, &problems),
            Done::Wrote(label, to) => {
                let text = t("%s is in %s", &[&label, &to.display()]);
                self.say(Status::Pass, text);
            }
            Done::Removed(name) => {
                let label = store::pretty(&name);
                self.say(Status::Pass, t("%s is in the Trash", &[&label]));
            }
            Done::Login(on) => self.painted(on),
        }
    }

    fn go_on(&mut self, name: &str) {
        if std::mem::take(&mut self.applying) {
            self.set_in(name);
        }
    }

    fn carry(&mut self, from: &str, to: &str) {
        let draft = self.drafts.remove(from).zip(self.shelf.find(to));
        if let Some((mut draft, entry)) = draft {
            if draft.over(&entry.file).is_ok() && draft.changes() > 0 {
                self.drafts.insert(to.to_string(), draft);
            }
        }
    }

    fn arrived(&mut self, name: &str, left: &[String]) {
        self.at = name.to_string();
        self.new = false;
        let label = store::pretty(name);
        if left.is_empty() {
            let text = t("%s is one of your themes now", &[&label]);
            return self.say(Status::Pass, text);
        }
        let text = "%s is one of your themes now, without %s, which a theme can't bring";
        self.say(Status::Warn, t(text, &[&label, &few(left)]));
    }

    fn applied(&mut self, name: &str, problems: &[String]) {
        let label = store::pretty(name);
        let notice = match problems {
            [] => Notice {
                status: Status::Pass,
                text: t("%s is in use", &[&label]),
            },
            _ => Notice {
                status: Status::Warn,
                text: t("%s is in use, but %s", &[&label, &problems.join("; ")]),
            },
        };
        self.notice = Some(notice.clone());
        if self.shelf.login == Some(true) {
            self.applied = Some(notice);
            self.paint_login(true);
        }
    }

    pub fn painted(&mut self, on: bool) {
        if let Some(applied) = self.applied.take() {
            let more = t("The login screen has its colours too", &[]);
            return self.say(applied.status, format!("{}. {more}", applied.text));
        }
        let text = match on {
            true => "The login screen has your theme's colours, and follows it from now on",
            false => "The login screen has its own colours again",
        };
        self.say(Status::Pass, t(text, &[]));
    }

    pub fn not_painted(&mut self, why: String) {
        self.failed(why);
    }
}
