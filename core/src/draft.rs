use solanum_common::theme::{Colour, Theme};
use solanum_common::words::t;

use crate::contrast;
use crate::fields::{self, FIELDS, Field, Kind};
use crate::own;
use crate::store::{self, SIZES};

pub const HIGH: &str = "high";
const LONGEST: usize = 64;

type Before = (&'static str, Option<String>);

#[derive(Clone, Debug)]
pub struct Draft {
    saved: Theme,
    file: Theme,
    shown: Theme,
    past: Vec<Vec<Before>>,
}

pub fn colour(text: &str) -> Option<Colour> {
    let text = text.trim();
    let digits = text.strip_prefix('#').unwrap_or(text);
    if digits.len() == 3 && digits.is_ascii() {
        let doubled: String = digits.chars().flat_map(|digit| [digit, digit]).collect();
        return own::colour(&doubled);
    }
    own::colour(digits)
}

fn size(text: &str) -> Option<String> {
    let size = text.trim().parse::<f64>().ok()?;
    let halves = (size * 2.0).fract() == 0.0;
    (halves && SIZES.contains(&size)).then(|| size.to_string())
}

fn name(key: &str, text: &str) -> Result<String, String> {
    let text = text.trim();
    if text.starts_with(|letter: char| !letter.is_ascii_alphanumeric()) {
        return Err(t(
            "%s can't be in a theme: a name starts with a letter or a digit",
            &[&text],
        ));
    }
    let plain = text.len() <= LONGEST
        && Colour::parse(text).is_none()
        && store::wrong(&Theme::default(), key, text).is_none();
    if plain {
        Ok(text.to_string())
    } else {
        Err(t(
            "%s can't be in a theme: a name has letters, digits, spaces and . _ + - only",
            &[&text],
        ))
    }
}

pub fn fitted(field: &Field, text: &str) -> Result<String, String> {
    match field.kind {
        Kind::Colour => colour(text)
            .map(|colour| colour.to_string())
            .ok_or_else(|| t("%s isn't a colour like #RRGGBB", &[&text])),
        Kind::Size => size(text).ok_or_else(|| {
            t(
                "%s isn't a size from %d to %d",
                &[&text, SIZES.start(), SIZES.end()],
            )
        }),
        Kind::Mode if matches!(text, "dark" | "light") => Ok(text.to_string()),
        Kind::Contrast if matches!(text, HIGH | "") => Ok(text.to_string()),
        Kind::Mode | Kind::Contrast => Err(t("%s doesn't take %s", &[&field.label, &text])),
        Kind::Face if text.trim().is_empty() => Err(t("%s needs a name", &[&field.label])),
        Kind::Face | Kind::Icons | Kind::Cursor => name(field.key, text),
    }
}

fn without(theme: &Theme, key: &str) -> Result<Theme, String> {
    let text = theme.to_string();
    let (values, aliases) = text.split_at(text.find("\n[aliases]\n").unwrap_or(text.len()));
    let line = format!("{key} = ");
    let mut kept: String = values
        .lines()
        .filter(|each| !each.starts_with(&line))
        .flat_map(|each| [each, "\n"])
        .collect();
    kept.push_str(aliases);
    Theme::parse(&kept).map_err(|error| error.to_string())
}

fn with(theme: &Theme, key: &str, value: Option<&str>) -> Result<Theme, String> {
    let Some(value) = value.filter(|value| !value.is_empty()) else {
        return without(theme, key);
    };
    let mut theme = theme.clone();
    theme.set(key, value).map_err(|error| error.to_string())?;
    Ok(theme)
}

impl Draft {
    pub fn new(file: Theme) -> Result<Draft, String> {
        Ok(Draft {
            shown: store::merged(&file)?,
            saved: file.clone(),
            file,
            past: Vec::new(),
        })
    }

    pub fn file(&self) -> &Theme {
        &self.file
    }

    pub fn stands_on(&self, file: &Theme) -> bool {
        self.saved.to_string() == file.to_string()
    }

    pub fn over(&mut self, saved: &Theme) -> Result<(), String> {
        let mut file = saved.clone();
        for field in FIELDS.iter().filter(|field| self.changed(field.key)) {
            file = with(&file, field.key, self.file.value(field.key))?;
        }
        let shown = store::merged(&file)?;
        let before = std::mem::replace(&mut self.saved, saved.clone());
        (self.file, self.shown) = (file, shown);
        for step in &mut self.past {
            step.retain(|(key, _)| self.saved.value(key) != self.file.value(key));
            for (key, first) in step {
                if first.as_deref() == before.value(key) {
                    *first = saved.value(key).map(str::to_string);
                }
            }
        }
        self.past.retain(|step| !step.is_empty());
        Ok(())
    }

    pub fn theme(&self) -> &Theme {
        &self.shown
    }

    pub fn value(&self, key: &str) -> &str {
        self.shown.value(key).unwrap_or_default()
    }

    fn put(&mut self, key: &str, value: Option<&str>) -> Result<(), String> {
        let file = with(&self.file, key, value)?;
        self.shown = store::merged(&file)?;
        self.file = file;
        Ok(())
    }

    fn change(&mut self, key: &str, text: &str) -> Result<Option<Before>, String> {
        let field = fields::find(key).ok_or_else(|| t("a theme has no %s", &[&key]))?;
        let value = fitted(field, text)?;
        let same = match field.kind {
            Kind::Colour => value == self.shown.colour(key).to_string(),
            _ => value == self.value(key),
        };
        if same {
            return Ok(None);
        }
        let before = self.file.value(key).map(str::to_string);
        self.put(key, Some(&value))?;
        Ok(Some((field.key, before)))
    }

    pub fn set(&mut self, key: &str, text: &str) -> Result<(), String> {
        let Some(before) = self.change(key, text)? else {
            return Ok(());
        };
        match self.past.last().map(Vec::as_slice) {
            Some([(last, first)]) if *last == before.0 => {
                if first.as_deref() == self.file.value(key) {
                    self.past.pop();
                }
            }
            _ => self.past.push(vec![before]),
        }
        Ok(())
    }

    pub fn undo(&mut self) -> Option<&'static str> {
        let step = self.past.pop()?;
        for (key, before) in step.iter().rev() {
            self.put(key, before.as_deref()).ok()?;
        }
        step.first().map(|(key, _)| *key)
    }

    pub fn back(&mut self, key: &str) -> bool {
        let saved = self.saved.value(key).map(str::to_string);
        if !self.changed(key) || self.put(key, saved.as_deref()).is_err() {
            return false;
        }
        for step in &mut self.past {
            step.retain(|(each, _)| *each != key);
        }
        self.past.retain(|step| !step.is_empty());
        true
    }

    pub fn changed(&self, key: &str) -> bool {
        self.saved.value(key) != self.file.value(key)
    }

    pub fn changes(&self) -> usize {
        let changed = |field: &&Field| self.changed(field.key);
        FIELDS.iter().filter(changed).count()
    }

    pub fn fix(&mut self, key: &str) -> bool {
        let fix = contrast::fault(&self.shown, key).and_then(|fault| fault.fix);
        fix.is_some_and(|fix| self.set(key, &fix).is_ok())
    }

    pub fn fix_all(&mut self) -> usize {
        let mut step = Vec::new();
        for fault in contrast::faults(&self.shown) {
            let before = fault.fix.map(|fix| self.change(fault.key, &fix));
            step.extend(before.and_then(Result::ok).flatten());
        }
        let count = step.len();
        if count > 0 {
            self.past.push(step);
        }
        count
    }
}
