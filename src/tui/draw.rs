use std::io;

use ratatui::buffer::Buffer;
use ratatui::layout::Rect;
use ratatui::style::{Modifier, Style};
use solanum_common::status::Status;
use solanum_common::theme::{Colour, Theme};
use solanum_common::words::t;
use themes_core::desk::{Desk, Line};
use themes_core::draft::HIGH;
use themes_core::fields::Kind;
use themes_core::keys::{self, Hint};
use themes_core::scene::LEAST;
use themes_core::shelf::Entry;

use super::ink::ink;
use super::{Face, Typing, scene};

const LEFT: u16 = 44;
const WIDEST: u16 = 52;
const TALLEST: u16 = 22;
const LABEL: usize = 16;
const NAME: usize = 20;
const NOTICE: usize = 3;
const APART: usize = 3;
const STRIP: [&str; 10] = [
    "bg", "fg", "fg-2", "accent", "color1", "color2", "color3", "color4", "color5", "color6",
];

enum Item {
    Head(String),
    Theme {
        name: String,
        strip: Vec<Colour>,
        word: String,
    },
    Value {
        line: Box<Line>,
        shown: String,
        whole: bool,
    },
}

fn plain() -> Style {
    Style::new()
}

fn dim() -> Style {
    Style::new().add_modifier(Modifier::DIM)
}

fn bold() -> Style {
    Style::new().add_modifier(Modifier::BOLD)
}

fn turned() -> Style {
    Style::new().add_modifier(Modifier::REVERSED)
}

pub(super) fn cut(text: &str, room: usize) -> String {
    if text.chars().count() <= room {
        return text.to_string();
    }
    let kept: String = text.chars().take(room.saturating_sub(1)).collect();
    format!("{kept}…")
}

fn wrapped(text: &str, room: usize) -> Vec<String> {
    let mut lines = vec![String::new()];
    for word in text.split_whitespace() {
        let last = lines.len() - 1;
        let long = lines[last].chars().count() + 1 + word.chars().count();
        if !lines[last].is_empty() && long > room {
            lines.push(word.to_string());
        } else {
            let gap = if lines[last].is_empty() { "" } else { " " };
            lines[last].push_str(gap);
            lines[last].push_str(word);
        }
    }
    if lines.len() > NOTICE {
        lines.truncate(NOTICE);
        lines[NOTICE - 1].push('…');
    }
    lines.iter().map(|line| cut(line, room)).collect()
}

struct Pen<'a> {
    buffer: &'a mut Buffer,
    area: Rect,
}

impl Pen<'_> {
    fn put(&mut self, x: u16, y: u16, text: &str, style: Style) -> u16 {
        if y >= self.area.height || x >= self.area.width {
            return x;
        }
        let (left, top) = (self.area.x, self.area.y);
        let room = usize::from(self.area.width - x);
        let (end, _) = self
            .buffer
            .set_stringn(left + x, top + y, text, room, style);
        end - left
    }

    fn block(&mut self, x: u16, y: u16, wide: u16, colour: Colour) {
        for at in x..x + wide {
            self.put(at, y, "█", Style::new().fg(ink(colour)));
        }
    }

    fn name(&mut self, y: u16, on: bool, text: &str) -> u16 {
        if on {
            self.put(0, y, ">", plain());
            return self.put(1, y, &format!(" {text} "), turned());
        }
        self.put(2, y, text, plain())
    }

    fn theme(&mut self, y: u16, on: bool, name: &str, strip: &[Colour], word: &str) {
        self.name(y, on, &format!("{:<NAME$}", cut(name, NAME)));
        let start = NAME as u16 + 4;
        for (at, colour) in strip.iter().enumerate() {
            self.block(start + at as u16, y, 1, *colour);
        }
        self.put(start + STRIP.len() as u16 + 1, y, word, dim());
    }

    fn value(&mut self, y: u16, on: bool, line: &Line, shown: &str, whole: bool) {
        let colour = Colour::parse(&line.value).filter(|_| line.field.kind == Kind::Colour);
        self.put(0, y, if on { ">" } else { " " }, plain());
        if let Some(colour) = colour {
            self.block(2, y, 2, colour);
        }
        let changed = if line.changed { "*" } else { "" };
        let label = cut(&t(line.field.label, &[]), LABEL - changed.len());
        let label = format!(" {:<LABEL$} ", format!("{label}{changed}"));
        let mut x = self.put(4, y, &label, if on { turned() } else { plain() });
        x = self.put(x + 1, y, shown, if whole { turned() } else { plain() });
        if let Some(reading) = line.reading {
            x = self.put(x.max(33), y, &format!("{:>6}", reading.shown()), plain());
        }
        if line.fault.is_some() {
            let mark = Status::Warn.square();
            self.put(x + 1, y, mark, bold());
        }
    }

    fn item(&mut self, y: u16, on: bool, item: &Item) {
        match item {
            Item::Head(text) => {
                self.put(2, y, &text.to_uppercase(), dim());
            }
            Item::Theme { name, strip, word } => self.theme(y, on, name, strip, word),
            Item::Value { line, shown, whole } => self.value(y, on, line, shown, *whole),
        }
    }

    fn head(&mut self, title: &str, aside: &str) {
        let x = self.put(0, 0, title, bold());
        if !aside.is_empty() {
            self.put(x, 0, &format!("  ·  {aside}"), dim());
        }
    }

    fn items(&mut self, items: &[Item], on: usize, top: usize, room: usize) {
        for (row, item) in items.iter().enumerate().skip(top).take(room) {
            self.item((row - top) as u16 + 2, row == on, item);
        }
    }

    fn foot(&mut self, said: &[String], hints: &[Hint]) -> u16 {
        let last = self.area.height.saturating_sub(1);
        let foot = last.saturating_sub(said.len() as u16);
        for (row, line) in said.iter().enumerate() {
            self.put(0, foot + row as u16, line, dim());
        }
        self.hints(last, hints);
        foot
    }

    fn scene(&mut self, theme: Option<&Theme>, foot: u16) {
        let wide = self.area.width.saturating_sub(LEFT + 2).min(WIDEST);
        let high = foot.saturating_sub(3).min(TALLEST);
        let fits = i32::from(wide) >= LEAST.0 && i32::from(high) >= LEAST.1;
        if let Some(theme) = theme.filter(|_| fits) {
            let place = Rect::new(self.area.width - wide, 2, wide, high);
            scene::paint(self.buffer, place, theme);
        }
    }

    fn hints(&mut self, y: u16, hints: &[Hint]) {
        let long = |(keys, does): &Hint| keys.chars().count() + does.chars().count() + 1 + APART;
        let (own, last) = hints.split_at(hints.len().saturating_sub(2));
        let mut room = usize::from(self.area.width) + APART;
        room = room.saturating_sub(last.iter().map(long).sum());
        let own = own.iter().filter(|hint| {
            let fits = long(hint) <= room;
            room -= if fits { long(hint) } else { 0 };
            fits
        });
        let shown: Vec<&Hint> = own.chain(last).collect();
        let mut x = 0;
        for (keys, does) in shown {
            x = self.put(x, y, keys, plain());
            x = self.put(x, y, &format!(" {does}"), dim()) + APART as u16;
        }
    }
}

fn word(desk: &Desk, entry: &Entry) -> String {
    let word = match () {
        _ if entry.wrong.is_some() => "Can't be read",
        _ if desk.changes(&entry.name) > 0 => "Not saved",
        _ if desk.current() == entry.name => "In use",
        _ => return String::new(),
    };
    t(word, &[])
}

fn themes(desk: &Desk) -> (Vec<Item>, usize) {
    let mut items = Vec::new();
    let (mut on, mut group) = (0, "");
    let name = desk.on().map(|entry| entry.name.clone());
    for entry in desk.entries() {
        if group != entry.group() {
            group = entry.group();
            items.push(Item::Head(t(group, &[])));
        }
        if name.as_ref() == Some(&entry.name) {
            on = items.len();
        }
        let theme = desk.shown(&entry.name);
        items.push(Item::Theme {
            name: entry.label.clone(),
            strip: theme
                .map(|theme| STRIP.map(|key| theme.colour(key)).to_vec())
                .unwrap_or_default(),
            word: word(desk, entry),
        });
    }
    (items, on)
}

fn shown(line: &Line) -> String {
    let word = line.field.option(&line.value);
    match line.field.kind {
        Kind::Colour | Kind::Size => line.value.clone(),
        Kind::Contrast if line.value == HIGH => format!("[x] {word}"),
        Kind::Contrast => format!("[ ] {word}"),
        _ => format!("‹ {word} ›"),
    }
}

fn values(lines: Vec<Line>, at: usize, typing: Option<&Typing>) -> (Vec<Item>, usize) {
    let mut items = Vec::new();
    let (mut on, mut section) = (0, "");
    for (index, line) in lines.into_iter().enumerate() {
        if line.field.section != section {
            section = line.field.section;
            items.push(Item::Head(t(section, &[])));
        }
        let typing = typing.filter(|_| index == at);
        if index == at {
            on = items.len();
        }
        let shown = match typing {
            Some(Typing { text, whole, .. }) if !whole => format!("{text}_"),
            Some(typing) => typing.text.clone(),
            None => shown(&line),
        };
        items.push(Item::Value {
            line: Box::new(line),
            shown,
            whole: typing.is_some_and(|typing| typing.whole),
        });
    }
    (items, on)
}

fn scrolled(top: usize, on: usize, count: usize, room: usize) -> usize {
    let first = on.saturating_sub(usize::from(on > 0));
    top.min(first)
        .max((on + 1).saturating_sub(room))
        .min(count.saturating_sub(room))
}

impl Face {
    fn aside(&self) -> String {
        let query = &self.desk.query;
        if self.searching || !query.is_empty() {
            let typed = if self.searching { "_" } else { "" };
            return format!("{} {query}{typed}", t("Search:", &[]));
        }
        let login = match self.desk.login() {
            Some(true) => "The login screen follows the theme",
            Some(false) => "The login screen keeps its own colours",
            None => return String::new(),
        };
        t(login, &[])
    }

    fn title(&self) -> (String, String) {
        if !self.values {
            return (t("Themes", &[]), self.aside());
        }
        if self.desk.making() {
            let help = t("The rest is worked out from them", &[]);
            return (t("A theme from three colours", &[]), help);
        }
        let Some(entry) = self.desk.on() else {
            return Default::default();
        };
        let whose = match entry.yours {
            true => t("Yours, in %s", &[&entry.place()]),
            false => t(
                "It came with SolanumOS, and changes go in your own copy",
                &[],
            ),
        };
        (entry.label.clone(), whose)
    }

    fn below(&self, lines: &[Line]) -> (Option<Status>, String) {
        if let Some(notice) = &self.desk.notice {
            return (Some(notice.status), notice.text.clone());
        }
        if self.values {
            let line = lines.get(self.at);
            let fault = line.and_then(|line| line.fault.as_ref());
            return match (fault, line) {
                (Some(fault), _) => (Some(Status::Warn), fault.text.clone()),
                (_, Some(line)) => (None, t(line.field.help, &[])),
                _ => Default::default(),
            };
        }
        let wrong = self.desk.on().and_then(|entry| entry.wrong.clone());
        if let Some(wrong) = wrong {
            return (Some(Status::Fail), wrong);
        }
        let trouble = self.desk.trouble();
        trouble.map_or_else(Default::default, |text| (Some(Status::Warn), text))
    }

    fn nothing(&self, items: &[Item]) -> Option<String> {
        let query = &self.desk.query;
        let nothing = !self.values && items.is_empty() && !query.is_empty();
        nothing.then(|| t("No theme matches %s", &[query]))
    }

    fn hints(&self, lines: &[Line]) -> Vec<Hint> {
        if self.typing.is_some() {
            return keys::typing();
        }
        if self.searching {
            return keys::searching();
        }
        let mut hints = match self.values {
            true => keys::values(&self.desk, lines.get(self.at)),
            false => keys::themes(&self.desk),
        };
        hints.push(("?", t("keys", &[])));
        let close = !self.values && self.desk.query.is_empty();
        let leave = if close { "close" } else { "go back" };
        hints.push(("Esc", t(leave, &[])));
        hints
    }

    fn said(&self, lines: &[Line], room: usize) -> Vec<String> {
        let (status, text) = self.below(lines);
        let mark = status.map(|status| format!("{} {} ", status.square(), status.caps()));
        wrapped(&format!("{}{text}", mark.unwrap_or_default()), room)
    }

    pub(super) fn draw(&mut self) -> io::Result<()> {
        let size = self.terminal.size()?;
        let lines = self.desk.lines();
        let (title, aside) = self.title();
        let said = self.said(&lines, usize::from(size.width));
        let hints = self.hints(&lines);
        let (items, on) = match self.values {
            true => values(lines, self.at, self.typing.as_ref()),
            false => themes(&self.desk),
        };
        let room = usize::from(size.height).saturating_sub(4 + said.len());
        let room = room.max(1);
        self.top = scrolled(self.top, on, items.len(), room);
        let (top, theme) = (self.top, self.desk.theme());
        let nothing = self.nothing(&items);
        self.terminal.draw(|frame| {
            let area = frame.area();
            let buffer = frame.buffer_mut();
            let mut pen = Pen { buffer, area };
            pen.head(&title, &aside);
            pen.items(&items, on, top, room);
            if let Some(nothing) = &nothing {
                pen.put(2, 2, nothing, dim());
            }
            let foot = pen.foot(&said, &hints);
            pen.scene(theme, foot);
        })?;
        Ok(())
    }
}
