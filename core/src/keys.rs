use solanum_common::words::t;

use crate::desk::{Desk, Line};
use crate::fields::Kind;

pub type Hint = (&'static str, String);

const LONG: usize = 24;

pub const SHEET: [(&str, &str); 18] = [
    ("Up Down", "Go to the theme or the value above or below"),
    (
        "Enter",
        "Go from a theme to its values, and change the value you're on",
    ),
    (
        "Left Right",
        "Change a value a little: darker, lighter, smaller, larger, the next one",
    ),
    ("#", "Type a colour"),
    (
        "Space",
        "Use the colour that's offered where text is hard to read",
    ),
    ("f", "Use every colour that's offered"),
    (
        "Delete",
        "Put a value back as it was, or move a theme of yours to the Trash",
    ),
    ("u", "Undo the last change"),
    ("s", "Save the changes, in a copy of your own where needed"),
    (
        "a",
        "Apply: save the changes, and give every program the theme",
    ),
    ("c", "Copy the theme"),
    ("n", "Make a theme from three colours"),
    ("e", "Export the theme to a file"),
    ("i", "Import a theme from a file"),
    ("l", "Let the login screen follow the theme, or not"),
    ("/", "Search the themes"),
    ("Esc", "Go back, then close"),
    ("?", "Show this sheet"),
];

pub const WINDOW: [(&str, &str); 12] = [
    ("Up Down", "Go to the theme or the value above or below"),
    (
        "Left Right",
        "Go to the themes beside. On a value: darker, lighter, smaller, larger, the next one",
    ),
    (
        "Enter",
        "Apply the theme. On a value: type it, or choose it from a list",
    ),
    (
        "Space",
        "Change the theme. On a value: use the colour that's offered",
    ),
    ("#", "Type a colour"),
    (
        "Delete",
        "Put a value back as it was, or move a theme of yours to the Trash",
    ),
    (
        "Ctrl Z",
        "Go back to the theme you had before. Among the values: undo the last change",
    ),
    (
        "Ctrl S",
        "Save the changes, in a copy of your own where needed",
    ),
    ("/", "Search the themes. Typing does too"),
    ("Tab", "Go to the next part of the window"),
    ("Esc", "Go back, then close"),
    ("?", "Show this sheet"),
];

fn cut(name: &str) -> String {
    let short: String = name.chars().take(LONG).collect();
    let more = if short.len() < name.len() { "…" } else { "" };
    format!("{}{more}", short.trim_end())
}

fn hint(keys: &'static str, does: &str) -> Hint {
    (keys, t(does, &[]))
}

fn both(desk: &Desk) -> Vec<Hint> {
    if desk.making() {
        return vec![hint("s", "make it")];
    }
    let Some(entry) = desk.on().filter(|entry| entry.wrong.is_none()) else {
        return Vec::new();
    };
    let save = (desk.changes(&entry.name) > 0).then(|| hint("s", "save"));
    let apply = desk.applies().then(|| hint("a", "apply"));
    save.into_iter().chain(apply).collect()
}

pub fn themes(desk: &Desk) -> Vec<Hint> {
    let mut hints = vec![hint("Up Down", "move")];
    if desk.on().is_some_and(|entry| entry.wrong.is_none()) {
        hints.push(hint("Enter", "change"));
        hints.extend(both(desk));
        hints.extend([hint("c", "copy"), hint("e", "export")]);
    }
    if desk.on().is_some_and(|entry| entry.yours) {
        hints.push(hint("Delete", "move to the Trash"));
    }
    hints
}

pub fn choosing(desk: &Desk) -> Vec<Hint> {
    let mut hints = vec![hint("Up Down", "move")];
    let Some(entry) = desk.on() else {
        return hints;
    };
    let used = desk.current() == entry.name;
    if desk.applies() {
        hints.push(hint("Enter", "apply"));
    }
    if entry.wrong.is_none() {
        hints.push(hint("Space", "change"));
    }
    if entry.yours && !used {
        hints.push(hint("Delete", "move to the Trash"));
    }
    if let Some(before) = desk.before().filter(|_| used && !desk.applies()) {
        hints.push(("Ctrl Z", t("back to %s", &[&cut(&before.label)])));
    }
    hints
}

pub fn finding(desk: &Desk, found: bool) -> Vec<Hint> {
    let apply = (found && desk.applies()).then(|| hint("Enter", "apply"));
    let moves = found.then(|| hint("Up Down", "move"));
    let leave = if desk.query.is_empty() {
        "close"
    } else {
        "clear"
    };
    let all = [moves, apply, Some(hint("Esc", leave))];
    all.into_iter().flatten().collect()
}

pub fn changing(line: Option<&Line>) -> Vec<Hint> {
    let moves = hint("Up Down", "move");
    let Some(line) = line else {
        return vec![moves];
    };
    let (enter, across) = match line.field.kind {
        Kind::Colour => ("type", "darker, lighter"),
        Kind::Size => ("type", "smaller, larger"),
        Kind::Contrast => return vec![moves, hint("Space", "turn on or off")],
        Kind::Mode => ("choose", "change"),
        Kind::Face | Kind::Icons | Kind::Cursor => ("choose", "the next one"),
    };
    let mut hints = vec![moves, hint("Left Right", across), hint("Enter", enter)];
    let fix = line.fault.as_ref().and_then(|fault| fault.fix.as_ref());
    if let Some(fix) = fix {
        let fix = line.field.option(fix);
        hints.push(("Space", t("use %s", &[&fix])));
    }
    if line.changed {
        hints.push(hint("Delete", "put back"));
    }
    hints
}

pub fn values(desk: &Desk, line: Option<&Line>) -> Vec<Hint> {
    let mut hints = changing(line);
    if line.is_some() {
        hints.extend(both(desk));
    }
    hints
}

pub fn searching() -> Vec<Hint> {
    vec![hint("Enter", "the first one"), hint("Esc", "clear")]
}

pub fn typing() -> Vec<Hint> {
    vec![hint("Enter", "keep"), hint("Esc", "put back")]
}
