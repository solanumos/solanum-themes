mod act;
mod told;

use std::collections::HashMap;
use std::io;

use solanum_common::status::Status;
use solanum_common::theme::{Colour, Theme};
use solanum_common::words::t;

use crate::contrast::{self, Fault, Reading};
use crate::draft::{self, Draft, HIGH};
use crate::fields::{self, FIELDS, Field, Kind};
use crate::installed::Installed;
use crate::making::{self, Making};
use crate::model::{Ask, Model, Told};
use crate::shelf::{Entry, Shelf};
use crate::store;

pub use act::{Asks, Leaves, Question};

const SHADE: u8 = 4;

#[derive(Clone, Debug)]
pub struct Line {
    pub field: &'static Field,
    pub value: String,
    pub reading: Option<Reading>,
    pub fault: Option<Fault>,
    pub changed: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Notice {
    pub status: Status,
    pub text: String,
}

pub struct Desk {
    pub query: String,
    pub notice: Option<Notice>,
    pub asked: Option<Question>,
    shelf: Shelf,
    installed: Installed,
    at: String,
    before: Option<String>,
    drafts: HashMap<String, Draft>,
    making: Making,
    new: bool,
    working: usize,
    setting: Option<String>,
    next: Option<String>,
    saving: Option<String>,
    applying: bool,
    leaving: bool,
    terminal: bool,
    paint: Option<bool>,
    applied: Option<Notice>,
    model: Model,
}

fn shaded(colour: Colour, by: i32) -> Colour {
    let toward = if by < 0 { Colour::BLACK } else { Colour::WHITE };
    colour.mix(toward, SHADE)
}

fn turned(options: &[String], now: &str, by: i32) -> Option<String> {
    let all: Vec<&str> = options.iter().map(String::as_str).collect();
    let count = i64::try_from(all.len()).ok().filter(|count| *count > 0)?;
    let next = match all.iter().position(|each| *each == now) {
        Some(at) => (at as i64 + i64::from(by)).rem_euclid(count),
        None if by > 0 => 0,
        None => count - 1,
    };
    all.get(next as usize).map(|each| each.to_string())
}

impl Desk {
    pub fn open(terminal: bool, told: impl Fn(Told) + Send + 'static) -> io::Result<Desk> {
        Ok(Desk {
            query: String::new(),
            notice: None,
            asked: None,
            shelf: Shelf::default(),
            installed: Installed::default(),
            at: String::new(),
            before: None,
            drafts: HashMap::new(),
            making: Making::default(),
            new: false,
            working: 0,
            setting: None,
            next: None,
            saving: None,
            applying: false,
            leaving: false,
            terminal,
            paint: None,
            applied: None,
            model: Model::start(told)?,
        })
    }

    pub fn entries(&self) -> Vec<&Entry> {
        let query = self.query.to_lowercase();
        let words: Vec<&str> = query.split_whitespace().collect();
        let found = |entry: &&Entry| {
            let label = entry.label.to_lowercase();
            let group = t(entry.group(), &[]).to_lowercase();
            words
                .iter()
                .all(|word| label.contains(word) || *word == group)
        };
        self.shelf.entries.iter().filter(found).collect()
    }

    pub fn all(&self) -> &[Entry] {
        &self.shelf.entries
    }

    pub fn current(&self) -> &str {
        &self.shelf.current
    }

    pub fn before(&self) -> Option<&Entry> {
        self.shelf.find(self.before.as_deref()?)
    }

    pub fn stale(&self) -> bool {
        self.shelf.stale && self.on().is_some_and(|entry| entry.name == self.current())
    }

    pub fn login(&self) -> Option<bool> {
        self.shelf.login
    }

    pub fn making(&self) -> bool {
        self.new
    }

    pub fn on(&self) -> Option<&Entry> {
        self.shelf.find(&self.at)
    }

    fn settle(&mut self) {
        if self.working == 0 {
            self.notice = None;
        }
    }

    pub fn look_again(&self) {
        self.model.ask(Ask::Read);
    }

    pub fn go(&mut self, name: &str) {
        self.settle();
        self.new = false;
        if self.shelf.find(name).is_some() {
            self.at = name.to_string();
        } else if !self.shelf.entries.is_empty() {
            let text = t("There's no theme %s", &[&store::pretty(name)]);
            self.say(Status::Fail, text);
        }
    }

    pub fn changes(&self, name: &str) -> usize {
        self.drafts.get(name).map_or(0, Draft::changes)
    }

    pub fn changed(&self) -> bool {
        match self.new {
            true => making::KEYS.iter().any(|key| self.making.changed(key)),
            false => self.changes(&self.at) > 0,
        }
    }

    pub fn applies(&self) -> bool {
        let Some(entry) = self.on().filter(|entry| entry.wrong.is_none()) else {
            return false;
        };
        let asked = self.next.as_deref().or(self.setting.as_deref());
        let used = asked.unwrap_or(self.current()) == entry.name;
        !self.new && (!used || self.stale() || self.changed())
    }

    pub fn shown(&self, name: &str) -> Option<&Theme> {
        let entry = self
            .shelf
            .find(name)
            .filter(|entry| entry.wrong.is_none())?;
        let draft = self.drafts.get(name).map(Draft::theme);
        Some(draft.unwrap_or(&entry.shown))
    }

    pub fn theme(&self) -> Option<&Theme> {
        if self.new {
            Some(self.making.theme())
        } else {
            self.shown(&self.at)
        }
    }

    pub fn options(&self, key: &str) -> Vec<String> {
        let Some(field) = fields::find(key) else {
            return Vec::new();
        };
        let mut options = match field.kind {
            Kind::Mode => return ["dark", "light"].map(String::from).to_vec(),
            Kind::Contrast => return ["", HIGH].map(String::from).to_vec(),
            _ => self.installed.of(key).to_vec(),
        };
        let saved = self.on().and_then(|entry| entry.shown.value(key));
        let now = self.theme().and_then(|theme| theme.value(key));
        for value in [saved, now].into_iter().flatten() {
            if !options.iter().any(|each| each == value) {
                options.insert(0, value.to_string());
            }
        }
        if matches!(field.kind, Kind::Icons | Kind::Cursor) {
            options.insert(0, String::new());
        }
        options
    }

    fn line(&self, theme: &Theme, field: &'static Field) -> Line {
        let key = field.key;
        let draft = self.drafts.get(&self.at);
        let changed = match draft.filter(|_| !self.new) {
            Some(draft) => draft.changed(key),
            None => self.new && self.making.changed(key),
        };
        let value = theme.value(key).unwrap_or_default().to_string();
        Line {
            field,
            value: match field.kind {
                Kind::Colour => theme.colour(key).to_string(),
                _ => value,
            },
            reading: contrast::reading(theme, key),
            fault: contrast::fault(theme, key),
            changed,
        }
    }

    pub fn lines(&self) -> Vec<Line> {
        let wrong = !self.new && self.on().is_none_or(|entry| entry.wrong.is_some());
        let Some(theme) = self.theme().filter(|_| !wrong) else {
            return Vec::new();
        };
        let shown = |field: &&Field| !self.new || making::KEYS.contains(&field.key);
        let fields = FIELDS.iter().filter(shown);
        fields.map(|field| self.line(theme, field)).collect()
    }

    pub fn trouble(&self) -> Option<String> {
        let faults: Vec<Fault> = self
            .lines()
            .into_iter()
            .filter_map(|line| line.fault)
            .collect();
        let faint = faults.iter().filter(|fault| fault.key != "mode").count();
        let first = faults.first()?;
        Some(match faint {
            0 => first.text.clone(),
            1 => t("1 colour is hard to read", &[]),
            _ => t("%d colours are hard to read", &[&faint]),
        })
    }

    fn draft(&mut self) -> Option<&mut Draft> {
        let entry = self
            .shelf
            .find(&self.at)
            .filter(|entry| entry.wrong.is_none())?;
        if !self.drafts.contains_key(&self.at) {
            let draft = Draft::new(entry.file.clone()).ok()?;
            self.drafts.insert(self.at.clone(), draft);
        }
        self.drafts.get_mut(&self.at)
    }

    fn set(&mut self, key: &str, text: &str) -> Result<(), String> {
        self.settle();
        if self.new {
            return self.making.set(key, text);
        }
        self.draft().map_or(Ok(()), |draft| draft.set(key, text))
    }

    pub fn keep(&mut self, key: &str, text: &str) -> bool {
        match self.set(key, text) {
            Ok(()) => true,
            Err(why) => {
                self.say(Status::Fail, why);
                false
            }
        }
    }

    pub fn typed(&mut self, key: &str, text: &str) -> bool {
        let colour = fields::find(key).is_some_and(|field| field.kind == Kind::Colour);
        let whole = text.trim().trim_start_matches('#').len() == 6;
        (!colour || whole && draft::colour(text).is_some()) && self.set(key, text).is_ok()
    }

    pub fn step(&mut self, key: &str, by: i32) {
        let field = fields::find(key);
        let Some((field, theme)) = field.zip(self.theme()) else {
            return;
        };
        let now = theme.value(key).unwrap_or_default();
        let next = match field.kind {
            Kind::Colour => Some(shaded(theme.colour(key), by).to_string()),
            Kind::Size => theme
                .size(key)
                .map(|size| (size + f64::from(by)).to_string()),
            _ => turned(&self.options(key), now, by),
        };
        if let Some(next) = next {
            self.keep(key, &next);
        }
    }

    pub fn back(&mut self, key: &str) -> bool {
        match self.new {
            true => self.making.back(key),
            false => self.draft().is_some_and(|draft| draft.back(key)),
        }
    }

    pub fn undo(&mut self) -> Option<&'static str> {
        match self.new {
            true => self.making.undo(),
            false => self.draft()?.undo(),
        }
    }

    pub fn fix(&mut self, key: &str) -> bool {
        match self.new {
            true => self.making.fix(key),
            false => self.draft().is_some_and(|draft| draft.fix(key)),
        }
    }

    pub fn fix_all(&mut self) -> usize {
        if !self.new {
            return self.draft().map_or(0, Draft::fix_all);
        }
        let keys = making::KEYS.into_iter();
        keys.filter(|key| self.making.fix(key)).count()
    }
}
