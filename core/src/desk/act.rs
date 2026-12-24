use std::path::{Path, PathBuf};

use solanum_common::paths;
use solanum_common::status::Status;
use solanum_common::theme::Theme;
use solanum_common::words::t;

use super::{Desk, Notice};
use crate::draft::Draft;
use crate::making::Making;
use crate::model::Ask;
use crate::shelf::Entry;
use crate::{login, own, store};

const TRIES: usize = 100;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Asks {
    Name,
    Sure,
    SaveTo,
    OpenFrom,
}

#[derive(Clone, Debug)]
pub(super) enum Then {
    Copy {
        from: String,
        file: Box<Theme>,
        apply: bool,
    },
    Make,
    Export(String),
    Over(String, PathBuf),
    Import,
    ImportAs(PathBuf),
    Remove(String),
    Leave,
}

#[derive(Clone, Debug)]
pub struct Question {
    pub asks: Asks,
    pub text: String,
    pub value: String,
    pub go: String,
    then: Then,
}

pub enum Leaves {
    Now,
    Later,
    Stays,
}

fn question(asks: Asks, text: &str, value: &str, then: Then) -> Question {
    let go = match then {
        Then::Remove(_) => "Move to the Trash",
        Then::Leave => "Close without saving",
        Then::Over(..) => "Write over it",
        Then::Copy { apply: true, .. } => "Save and apply",
        Then::Copy { apply: false, .. } => "Save the copy",
        Then::Make => "Make it",
        Then::Import | Then::ImportAs(_) => "Import",
        Then::Export(_) => "Export",
    };
    Question {
        asks,
        text: text.to_string(),
        value: value.to_string(),
        go: t(go, &[]),
        then,
    }
}

pub(super) fn sentence(text: &str) -> String {
    let word = text.split(' ').next().unwrap_or_default();
    let plain = |letter: char| letter.is_alphabetic() || letter == '\'';
    if !word.chars().all(plain) {
        return text.to_string();
    }
    let mut letters = text.chars();
    let first = letters.next().into_iter().flat_map(char::to_uppercase);
    first.chain(letters).collect()
}

fn free(label: &str) -> String {
    let names = std::iter::once(label.to_string())
        .chain((2..TRIES).map(|number| format!("{label} {number}")));
    let mut names = names.filter(|name| own::fresh(name).is_ok());
    names.next().unwrap_or_default()
}

fn place(text: &str) -> PathBuf {
    let text = text.trim();
    match text.strip_prefix("~/") {
        Some(rest) => paths::home().join(rest),
        None => paths::home().join(text),
    }
}

impl Desk {
    pub(super) fn say(&mut self, status: Status, text: String) {
        self.notice = Some(Notice { status, text });
    }

    fn work(&mut self, doing: String, ask: Ask) {
        self.say(Status::Running, doing);
        self.working += 1;
        self.model.ask(ask);
    }

    fn busy(&mut self) -> bool {
        let busy = self.working > 0;
        if busy {
            let text = t("Still busy with the last thing you asked for", &[]);
            self.say(Status::Running, text);
        }
        busy
    }

    fn usable(&mut self) -> Option<Entry> {
        if self.new {
            self.say(Status::Warn, t("Make this theme first", &[]));
            return None;
        }
        let entry = self.on().cloned()?;
        match entry.wrong.clone() {
            Some(why) => {
                self.say(Status::Fail, why);
                None
            }
            None => Some(entry),
        }
    }

    fn name(&mut self, entry: &Entry, apply: bool) {
        let own = t("My %s", &[&entry.label]);
        let value = free(if entry.yours { &entry.label } else { &own });
        let text = match entry.yours {
            true => "Name the copy of %s",
            false => "Name your own copy\n%s stays as it is",
        };
        let text = t(text, &[&entry.label]);
        let draft = self.drafts.get(&entry.name).map(Draft::file);
        let then = Then::Copy {
            from: entry.name.clone(),
            file: Box::new(draft.unwrap_or(&entry.file).clone()),
            apply,
        };
        self.asked = Some(question(Asks::Name, &text, &value, then));
    }

    pub fn apply(&mut self) {
        let Some(entry) = self.usable() else {
            return;
        };
        let changed = self.changes(&entry.name) > 0;
        if (changed || self.setting.is_none()) && self.busy() {
            return;
        }
        if changed && !entry.yours {
            return self.name(&entry, true);
        }
        if changed {
            self.applying = true;
            return self.put(&entry);
        }
        self.set_in(&entry.name);
    }

    pub fn go_back(&mut self) {
        let before = match self.setting {
            Some(_) => Some(self.shelf.current.clone()),
            None => self.before.clone(),
        };
        let Some(name) = before else {
            let text = t("No other theme was in use since this window opened", &[]);
            return self.say(Status::NotRun, text);
        };
        if self.shelf.find(&name).is_none() {
            let text = t(
                "%s, the theme before, isn't there any more",
                &[&store::pretty(&name)],
            );
            return self.say(Status::Warn, text);
        }
        if self.setting.is_some() || !self.busy() {
            self.go(&name);
            self.set_in(&name);
        }
    }

    pub(super) fn set_in(&mut self, name: &str) {
        let doing = t("Setting %s", &[&store::pretty(name)]);
        let name = name.to_string();
        if let Some(setting) = &self.setting {
            self.next = Some(name).filter(|name| name != setting);
            return self.say(Status::Running, doing);
        }
        self.setting = Some(name.clone());
        self.work(doing, Ask::Apply(name));
    }

    fn put(&mut self, entry: &Entry) {
        if let Some(draft) = self.drafts.get(&entry.name).cloned() {
            let doing = t("Saving %s", &[&entry.label]);
            self.saving = Some(entry.name.clone());
            self.work(doing, Ask::Save(entry.name.clone(), Box::new(draft)));
        }
    }

    pub fn save(&mut self) {
        if self.new {
            return self.make();
        }
        let Some(entry) = self.usable().filter(|_| !self.busy()) else {
            return;
        };
        match (self.changes(&entry.name), entry.yours) {
            (0, _) => self.say(Status::NotRun, t("Nothing has changed", &[])),
            (_, true) => self.put(&entry),
            (_, false) => self.name(&entry, false),
        }
    }

    pub fn copy(&mut self) {
        if let Some(entry) = self.usable().filter(|_| !self.busy()) {
            self.name(&entry, false);
        }
    }

    pub fn start_new(&mut self) {
        self.new = true;
        self.notice = None;
    }

    pub fn leave_new(&mut self) -> bool {
        std::mem::take(&mut self.new)
    }

    fn make(&mut self) {
        if !self.busy() {
            let value = free(&t("My Theme", &[]));
            let text = t("Name your theme", &[]);
            self.asked = Some(question(Asks::Name, &text, &value, Then::Make));
        }
    }

    pub fn export(&mut self) {
        let Some(entry) = self.usable().filter(|_| !self.busy()) else {
            return;
        };
        if self.changes(&entry.name) > 0 {
            let text = t("Save %s first: a file holds what's saved", &[&entry.label]);
            return self.say(Status::Warn, text);
        }
        let value = format!("{}.tar", entry.name);
        let text = t("The file to put %s in", &[&entry.label]);
        let then = Then::Export(entry.name);
        self.asked = Some(question(Asks::SaveTo, &text, &value, then));
    }

    pub fn import(&mut self) {
        if !self.busy() {
            let text = t("The file to import", &[]);
            self.asked = Some(question(Asks::OpenFrom, &text, "", Then::Import));
        }
    }

    pub fn remove(&mut self) {
        let entry = self.on().filter(|_| !self.new).cloned();
        let Some(entry) = entry.filter(|_| !self.busy()) else {
            return;
        };
        if !entry.yours {
            let text = t("%s isn't a theme of your own, so it stays", &[&entry.label]);
            return self.say(Status::Warn, text);
        }
        if self.current() == entry.name {
            let text = t("%s is in use; set another theme first", &[&entry.label]);
            return self.say(Status::Warn, text);
        }
        let text = t("Move %s to the Trash?", &[&entry.label]);
        let then = Then::Remove(entry.name);
        self.asked = Some(question(Asks::Sure, &text, "", then));
    }

    fn follow_login(&mut self, on: bool) {
        if !self.busy() {
            self.paint_login(on);
        }
    }

    pub fn turn_login(&mut self) {
        match self.login() {
            Some(on) => self.follow_login(!on),
            None => self.say(Status::Warn, login::elsewhere()),
        }
    }

    pub(super) fn paint_login(&mut self, on: bool) {
        if self.terminal {
            self.paint = Some(on);
            return;
        }
        let doing = t("Waiting for an administrator's password", &[]);
        self.work(doing, Ask::Login(on));
    }

    pub fn paints(&mut self) -> Option<bool> {
        self.paint.take()
    }

    fn wait_to_leave(&mut self) -> Leaves {
        self.leaving = self.working > 0;
        if self.leaving {
            Leaves::Later
        } else {
            Leaves::Now
        }
    }

    pub fn leave(&mut self) -> Leaves {
        let unsaved: Vec<&Entry> = self
            .shelf
            .entries
            .iter()
            .filter(|entry| self.changes(&entry.name) > 0)
            .collect();
        let text = match (unsaved.as_slice(), self.making.picked()) {
            ([], false) => return self.wait_to_leave(),
            ([], true) => t("The theme from three colours isn't made yet", &[]),
            ([only], false) => t("%s has changes that aren't saved", &[&only.label]),
            (several, picked) => t(
                "%d themes have changes that aren't saved",
                &[&(several.len() + usize::from(picked))],
            ),
        };
        self.asked = Some(question(Asks::Sure, &text, "", Then::Leave));
        Leaves::Stays
    }

    pub fn leaving(&self) -> bool {
        self.leaving
    }

    pub fn gone(&self) -> bool {
        self.leaving && self.working == 0 && self.paint.is_none()
    }

    pub fn stay(&mut self) {
        self.leaving = false;
    }

    fn again(&mut self, mut asked: Question, value: &str, why: &str) {
        asked.text = sentence(why);
        asked.value = value.to_string();
        self.asked = Some(asked);
    }

    pub fn answer(&mut self, answer: Option<String>) -> Leaves {
        let Some((asked, answer)) = self.asked.take().zip(answer) else {
            return Leaves::Stays;
        };
        let naming = asked.asks == Asks::Name;
        if let Some(why) = own::fresh(&answer).err().filter(|_| naming) {
            self.again(asked, &answer, &why);
            return Leaves::Stays;
        }
        match asked.then {
            Then::Copy { from, file, apply } => {
                self.applying = apply;
                let doing = t("Making %s", &[&answer]);
                self.work(doing, Ask::Copy(from, answer, *file));
            }
            Then::Make => {
                let doing = t("Making %s", &[&answer]);
                self.work(doing, Ask::Make(answer, self.making.colours()));
            }
            Then::Export(name) => self.export_to(name, &place(&answer)),
            Then::Over(name, to) => self.write(name, to, true),
            Then::Import => self.take_in(place(&answer), None),
            Then::ImportAs(from) => self.take_in(from, Some(answer)),
            Then::Remove(name) => {
                let doing = t("Moving %s to the Trash", &[&store::pretty(&name)]);
                self.work(doing, Ask::Remove(name));
            }
            Then::Leave => {
                self.drafts.clear();
                self.making = Making::default();
                return self.wait_to_leave();
            }
        }
        Leaves::Stays
    }

    fn export_to(&mut self, name: String, to: &Path) {
        if to.is_file() {
            let text = t("%s is already there", &[&to.display()]);
            let then = Then::Over(name, to.to_path_buf());
            self.asked = Some(question(Asks::Sure, &text, "", then));
            return;
        }
        self.write(name, to.to_path_buf(), false);
    }

    pub fn picked(&mut self, file: PathBuf) {
        match self.asked.take().map(|asked| asked.then) {
            Some(Then::Export(name)) => self.write(name, file, true),
            Some(Then::Import) => self.take_in(file, None),
            _ => {}
        }
    }

    fn write(&mut self, name: String, to: PathBuf, over: bool) {
        let doing = t("Writing %s", &[&to.display()]);
        self.work(doing, Ask::Export(name, to, over));
    }

    pub(super) fn rename(&mut self, from: PathBuf, name: &str, why: &str) {
        let value = free(&store::pretty(name));
        let then = Then::ImportAs(from);
        self.notice = None;
        self.asked = Some(question(Asks::Name, &sentence(why), &value, then));
    }

    fn take_in(&mut self, from: PathBuf, word: Option<String>) {
        let doing = t("Checking %s", &[&from.display()]);
        self.work(doing, Ask::Import(from, word));
    }
}
