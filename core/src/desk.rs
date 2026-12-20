mod act;
mod told;

use std::collections::HashMap;
use std::io;

use solanum_common::status::Status;
use solanum_common::theme::{Colour, Theme};

use crate::contrast::{self, Fault, Reading};
use crate::draft::{self, Draft, HIGH};
use crate::fields::{self, FIELDS, Field, Kind};
use crate::installed::Installed;
use crate::making::{self, Making};
use crate::model::{Model, Told};
use crate::shelf::{Entry, Shelf};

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
    drafts: HashMap<String, Draft>,
    making: Making,
    new: bool,
    working: usize,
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
            drafts: HashMap::new(),
            making: Making::default(),
            new: false,
            working: 0,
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
            words.iter().all(|word| label.contains(word))
        };
        self.shelf.entries.iter().filter(found).collect()
    }

    pub fn current(&self) -> &str {
        &self.shelf.current
    }

    pub fn login(&self) -> Option<bool> {
        self.shelf.login
    }

    pub fn working(&self) -> bool {
        self.working > 0
    }

    pub fn making(&self) -> bool {
        self.new
    }

    pub fn on(&self) -> Option<&Entry> {
        self.shelf.find(&self.at)
    }

    pub fn go(&mut self, name: &str) {
        self.new = false;
        if self.shelf.find(name).is_some() {
            self.at = name.to_string();
        }
    }

    pub fn changes(&self, name: &str) -> usize {
        self.drafts.get(name).map_or(0, Draft::changes)
    }

    pub fn shown(&self, name: &str) -> Option<&Theme> {
        let draft = self.drafts.get(name).map(Draft::theme);
        draft.or_else(|| self.shelf.find(name).map(|entry| &entry.shown))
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

    pub fn faults(&self) -> usize {
        let faulty = |line: &Line| line.fault.is_some();
        self.lines().iter().filter(|line| faulty(line)).count()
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

    pub fn set(&mut self, key: &str, text: &str) -> Result<(), String> {
        if self.new {
            return self.making.set(key, text);
        }
        self.draft().map_or(Ok(()), |draft| draft.set(key, text))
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
            let _ = self.set(key, &next);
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

    pub fn typed(&mut self, key: &str, text: &str) -> bool {
        let colour = fields::find(key).is_some_and(|field| field.kind == Kind::Colour);
        let whole = text.trim().trim_start_matches('#').len() == 6;
        (!colour || whole && draft::colour(text).is_some()) && self.set(key, text).is_ok()
    }
}
