use solanum_common::theme::{Colour, Theme, palette};
use solanum_common::words::t;

use crate::{contrast, draft};

pub const KEYS: [&str; 3] = ["bg", "fg", "accent"];
const START: [Colour; 3] = [
    Colour {
        r: 0x00,
        g: 0x29,
        b: 0x41,
    },
    Colour {
        r: 0xB6,
        g: 0xDF,
        b: 0xED,
    },
    Colour {
        r: 0xFD,
        g: 0x6E,
        b: 0x6E,
    },
];

#[derive(Clone, Debug)]
pub struct Making {
    colours: [Colour; 3],
    shown: Theme,
    past: Vec<(usize, Colour)>,
}

fn worked([background, text, accent]: [Colour; 3]) -> Theme {
    palette(background, text, accent)
}

fn at(key: &str) -> Result<usize, String> {
    let at = KEYS.iter().position(|each| *each == key);
    at.ok_or_else(|| t("%s is worked out from the other three", &[&key]))
}

impl Default for Making {
    fn default() -> Making {
        Making {
            colours: START,
            shown: worked(START),
            past: Vec::new(),
        }
    }
}

impl Making {
    pub fn colours(&self) -> [Colour; 3] {
        self.colours
    }

    pub fn theme(&self) -> &Theme {
        &self.shown
    }

    fn put(&mut self, at: usize, colour: Colour) -> Colour {
        let before = std::mem::replace(&mut self.colours[at], colour);
        self.shown = worked(self.colours);
        before
    }

    pub fn set(&mut self, key: &str, text: &str) -> Result<(), String> {
        let at = at(key)?;
        let colour =
            draft::colour(text).ok_or_else(|| t("%s isn't a colour like #RRGGBB", &[&text]))?;
        if colour == self.colours[at] {
            return Ok(());
        }
        let before = self.put(at, colour);
        match self.past.last() {
            Some((last, first)) if *last == at => {
                if *first == colour {
                    self.past.pop();
                }
            }
            _ => self.past.push((at, before)),
        }
        Ok(())
    }

    pub fn undo(&mut self) -> Option<&'static str> {
        let (at, before) = self.past.pop()?;
        self.put(at, before);
        Some(KEYS[at])
    }

    pub fn back(&mut self, key: &str) -> bool {
        let moved = at(key).is_ok_and(|at| self.put(at, START[at]) != START[at]);
        self.past.retain(|(at, _)| KEYS[*at] != key);
        moved
    }

    pub fn changed(&self, key: &str) -> bool {
        at(key).is_ok_and(|at| self.colours[at] != START[at])
    }

    pub fn picked(&self) -> bool {
        self.colours != START
    }

    pub fn fix(&mut self, key: &str) -> bool {
        let fix = contrast::fault(&self.shown, key).and_then(|fault| fault.fix);
        fix.is_some_and(|fix| self.set(key, &fix).is_ok())
    }
}
