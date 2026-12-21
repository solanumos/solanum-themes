use std::io;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use solanum_common::words::t;
use themes_core::desk::Line;
use themes_core::fields::Kind;
use themes_core::keys::SHEET;

use super::{Face, Typing};

const FAR: isize = 10;
const HELD: KeyModifiers = KeyModifiers::CONTROL
    .union(KeyModifiers::ALT)
    .union(KeyModifiers::SUPER);

fn moved(code: KeyCode) -> Option<isize> {
    Some(match code {
        KeyCode::Up | KeyCode::BackTab => -1,
        KeyCode::Down | KeyCode::Tab => 1,
        KeyCode::PageUp => -FAR,
        KeyCode::PageDown => FAR,
        KeyCode::Home => isize::MIN,
        KeyCode::End => isize::MAX,
        _ => return None,
    })
}

fn stepped(now: usize, by: isize, count: usize) -> usize {
    now.saturating_add_signed(by).min(count.saturating_sub(1))
}

impl Face {
    fn line(&self) -> Option<Line> {
        self.desk.lines().into_iter().nth(self.at)
    }

    fn go(&mut self, by: isize) {
        let entries = self.desk.entries();
        let on = self.desk.on().map(|entry| entry.name.as_str());
        let now = entries
            .iter()
            .position(|entry| Some(entry.name.as_str()) == on);
        let next = now.map_or(0, |now| stepped(now, by, entries.len()));
        let name = entries.get(next).map(|entry| entry.name.clone());
        if let Some(name) = name {
            self.desk.go(&name);
        }
    }

    fn open_values(&mut self) {
        if self.desk.on().is_some_and(|entry| entry.wrong.is_none()) {
            self.values = true;
        }
    }

    fn start_new(&mut self) {
        self.desk.start_new();
        self.values = true;
        self.at = 0;
    }

    fn sheet(&mut self) -> io::Result<()> {
        let lines: Vec<String> = SHEET
            .iter()
            .map(|(keys, does)| format!("{keys:<12} {}", t(does, &[])))
            .collect();
        self.kit(|screen| screen.view(&t("Keys", &[]), &lines))
    }

    fn letter(&mut self, letter: char) -> io::Result<()> {
        match letter.to_ascii_lowercase() {
            'a' => self.desk.apply(),
            's' => self.desk.save(),
            'c' => self.desk.copy(),
            'e' => self.desk.export(),
            'i' => self.desk.import(),
            'n' => self.start_new(),
            'f' => {
                self.desk.fix_all();
            }
            'u' => self.undo(),
            'l' => self.desk.turn_login(),
            '/' => {
                self.back();
                self.searching = true;
                self.from = self.desk.on().map(|entry| entry.name.clone());
            }
            '?' => return self.sheet(),
            _ => {}
        }
        Ok(())
    }

    fn undo(&mut self) {
        let undone = self.desk.undo();
        let lines = self.desk.lines();
        let at = lines.iter().position(|line| Some(line.field.key) == undone);
        self.at = at.unwrap_or(self.at);
    }

    fn back(&mut self) {
        self.values = false;
        self.desk.leave_new();
    }

    fn search(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.desk.query.clear();
                self.searching = false;
                if let Some(name) = self.from.take() {
                    self.desk.go(&name);
                }
            }
            KeyCode::Enter => self.searching = false,
            KeyCode::Backspace => {
                self.desk.query.pop();
            }
            KeyCode::Char(letter) => self.desk.query.push(letter),
            code => {
                if let Some(by) = moved(code) {
                    self.searching = false;
                    self.go(by);
                }
            }
        }
        let on = self.desk.on().map(|entry| entry.name.clone());
        let entries = self.desk.entries();
        let there = entries.iter().any(|entry| Some(&entry.name) == on.as_ref());
        let first = entries.first().filter(|_| !there);
        if let Some(name) = first.map(|entry| entry.name.clone()) {
            self.desk.go(&name);
        }
    }

    fn start(&mut self, line: &Line, text: &str) {
        self.typing = Some(Typing {
            text: text.to_string(),
            before: line.value.clone(),
            whole: text == line.value,
        });
    }

    fn choose(&mut self, line: &Line) -> io::Result<()> {
        let options = self.desk.options(line.field.key);
        let labels: Vec<String> = options
            .iter()
            .map(|value| line.field.option(value))
            .collect();
        let items: Vec<&str> = labels.iter().map(String::as_str).collect();
        let title = t(line.field.label, &[]);
        let picked = self.kit(|screen| screen.choose(&title, &[], &items))?;
        let at = picked.and_then(|picked| labels.iter().position(|label| *label == picked));
        if let Some(value) = at.and_then(|at| options.get(at)) {
            self.desk.keep(line.field.key, value);
        }
        Ok(())
    }

    fn activate(&mut self, line: &Line) -> io::Result<()> {
        match line.field.kind {
            Kind::Colour | Kind::Size => self.start(line, &line.value),
            Kind::Contrast => self.desk.step(line.field.key, 1),
            _ => return self.choose(line),
        }
        Ok(())
    }

    fn keep(&mut self, line: &Line) -> bool {
        let Some(typing) = &self.typing else {
            return true;
        };
        let kept = self.desk.keep(line.field.key, &typing.text);
        if kept {
            self.typing = None;
        }
        kept
    }

    fn typed(&mut self, key: KeyEvent, line: &Line) {
        let Some(typing) = &mut self.typing else {
            return;
        };
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        match key.code {
            KeyCode::Esc => {
                typing.text = typing.before.clone();
                self.keep(line);
                return;
            }
            KeyCode::Enter => {
                self.keep(line);
                return;
            }
            KeyCode::Char('u') if control => typing.text.clear(),
            KeyCode::Backspace => {
                typing.text.pop();
            }
            KeyCode::Char(letter) if !control => {
                if typing.whole {
                    typing.text.clear();
                }
                typing.text.push(letter);
            }
            code => {
                let by = moved(code);
                if let Some(by) = by.filter(|_| self.keep(line)) {
                    self.at = stepped(self.at, by, self.desk.lines().len());
                }
                return;
            }
        }
        typing.whole = false;
        self.desk.typed(line.field.key, &typing.text);
    }

    fn value_key(&mut self, key: KeyEvent, line: &Line) -> io::Result<()> {
        let name = line.field.key;
        match key.code {
            KeyCode::Enter => return self.activate(line),
            KeyCode::Left => self.desk.step(name, -1),
            KeyCode::Right => self.desk.step(name, 1),
            KeyCode::Char(' ') if line.field.kind == Kind::Contrast => self.desk.step(name, 1),
            KeyCode::Char(' ') => {
                self.desk.fix(name);
            }
            KeyCode::Delete | KeyCode::Backspace => {
                self.desk.back(name);
            }
            KeyCode::Char('#') if line.field.kind == Kind::Colour => self.start(line, "#"),
            KeyCode::Esc => self.back(),
            KeyCode::Char(letter) => return self.letter(letter),
            code => {
                let count = self.desk.lines().len();
                self.at = moved(code).map_or(self.at, |by| stepped(self.at, by, count));
            }
        }
        Ok(())
    }

    fn leave(&mut self) {
        let leaves = self.desk.leave();
        self.leaves(leaves);
    }

    fn theme_key(&mut self, key: KeyEvent) -> io::Result<()> {
        match key.code {
            KeyCode::Enter | KeyCode::Right => self.open_values(),
            KeyCode::Delete => self.desk.remove(),
            KeyCode::Esc if !self.desk.query.is_empty() => self.desk.query.clear(),
            KeyCode::Esc => self.leave(),
            KeyCode::Char(letter) => return self.letter(letter),
            code => {
                if let Some(by) = moved(code) {
                    self.go(by);
                }
            }
        }
        Ok(())
    }

    pub(super) fn key(&mut self, key: KeyEvent) -> io::Result<()> {
        let control = key.modifiers.contains(KeyModifiers::CONTROL);
        if control && key.code == KeyCode::Char('c') {
            self.leave();
            return Ok(());
        }
        let letter = matches!(key.code, KeyCode::Char(_));
        let held = letter && key.modifiers.intersects(HELD);
        match self.line().filter(|_| self.values) {
            Some(line) if self.typing.is_some() => self.typed(key, &line),
            _ if held => {}
            _ if self.searching => self.search(key),
            Some(line) => return self.value_key(key, &line),
            None => return self.theme_key(key),
        }
        Ok(())
    }
}
