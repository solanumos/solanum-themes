use solanum_common::words::t;

use crate::desk::{Desk, Line};
use crate::fields::Kind;

pub type Hint = (&'static str, String);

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
    let changed = desk.changes(&entry.name) > 0;
    let save = changed.then(|| hint("s", "save"));
    let apply = (changed || desk.current() != entry.name).then(|| hint("a", "apply"));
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
        hints.push(hint("Delete", "to the Trash"));
    }
    hints.extend([hint("n", "new"), hint("i", "import"), hint("/", "search")]);
    hints.extend(desk.login().map(|_| hint("l", "login screen")));
    hints
}

pub fn values(desk: &Desk, line: Option<&Line>) -> Vec<Hint> {
    let moves = hint("Up Down", "move");
    let Some(line) = line else {
        return vec![moves];
    };
    let (enter, across) = match line.field.kind {
        Kind::Colour => ("type", "darker, lighter"),
        Kind::Size => ("type", "smaller, larger"),
        Kind::Contrast => ("turn on or off", "turn on or off"),
        Kind::Mode => ("choose", "change"),
        Kind::Face | Kind::Icons | Kind::Cursor => ("choose", "the next one"),
    };
    let mut hints = vec![hint("Enter", enter)];
    let fix = line.fault.as_ref().and_then(|fault| fault.fix.as_ref());
    if let Some(fix) = fix {
        let fix = line.field.option(fix);
        hints.push(("Space", t("use %s", &[&fix])));
    }
    hints.extend(both(desk));
    if line.changed {
        hints.push(hint("Delete", "put back"));
    }
    hints.extend([hint("Left Right", across), moves]);
    hints
}

pub fn searching() -> Vec<Hint> {
    vec![hint("Enter", "the first one"), hint("Esc", "clear")]
}

pub fn typing() -> Vec<Hint> {
    vec![hint("Enter", "keep"), hint("Esc", "put back")]
}
