use std::io;

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use solanum_common::words::t;
use themes_core::keys::SHEET;

use super::Face;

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
            'c' => self.desk.copy(),
            'e' => self.desk.export(),
            'i' => self.desk.import(),
            'l' => self.desk.turn_login(),
            '/' => self.searching = true,
            '?' => return self.sheet(),
            _ => {}
        }
        Ok(())
    }

    fn search(&mut self, key: KeyEvent) {
        match key.code {
            KeyCode::Esc => {
                self.desk.query.clear();
                self.searching = false;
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

    fn leave(&mut self) {
        let leaves = self.desk.leave();
        self.leaves(leaves);
    }

    fn theme_key(&mut self, key: KeyEvent) -> io::Result<()> {
        match key.code {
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
        match () {
            _ if held => {}
            _ if self.searching => self.search(key),
            _ => return self.theme_key(key),
        }
        Ok(())
    }
}
