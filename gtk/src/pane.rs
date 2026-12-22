use std::rc::Rc;

use solanum_common::look::Mark;
use solanum_common::look::gtk;
use solanum_common::look::gtk::pango;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;
use solanum_common::words::t;
use themes_core::desk::{Desk, Line};

use crate::label::{caption, say};
use crate::preview::Preview;
use crate::tile::{LARGE, Tile};

const ROOMY: (i32, i32) = (400, 320);
const TIGHT: (i32, i32) = (280, 260);
const NARROW: i32 = 20;
const APART: i32 = 16;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Apply,
    Save,
    Copy,
    Export,
    Undo,
    Remove,
    FixAll,
}

type Heard = Rc<dyn Fn(Press)>;

pub struct Pane {
    pub root: gtk::ScrolledWindow,
    tile: Tile,
    title: gtk::Label,
    state: gtk::Label,
    preview: Preview,
    faults: gtk::Box,
    count: gtk::Label,
    fix: gtk::Button,
    apply: gtk::Button,
    save: gtk::Button,
    copy: gtk::Button,
    export: gtk::Button,
    undo: gtk::Button,
    remove: gtk::Button,
}

fn button(label: &str, press: Press, heard: &Heard) -> gtk::Button {
    let button = gtk::Button::with_label(&t(label, &[]));
    let heard = heard.clone();
    button.connect_clicked(move |_| heard(press));
    button
}

fn wrapped(class: &str) -> gtk::Label {
    let label = caption("", class);
    label.set_wrap(true);
    label.set_wrap_mode(pango::WrapMode::WordChar);
    label
}

fn state(desk: &Desk) -> String {
    let Some(entry) = desk.on() else {
        return String::new();
    };
    let changes = desk.changes(&entry.name);
    let mut said = Vec::new();
    if desk.current() == entry.name {
        said.push(t("In use", &[]));
    }
    match changes {
        0 => {}
        1 => said.push(t("1 change, not saved", &[])),
        _ => said.push(t("%d changes, not saved", &[&changes])),
    }
    said.push(match (entry.yours, changes) {
        (true, 0) => t("Yours, in %s", &[&entry.place()]),
        (true, _) => t("Yours", &[]),
        (_, 0) => t("What you change goes in a copy of your own", &[]),
        (_, 1) => t("It goes in a copy of your own", &[]),
        _ => t("They go in a copy of your own", &[]),
    });
    said.join(" · ")
}

fn told(desk: &Desk) -> (String, String) {
    if desk.making() {
        let help = "Pick a background, text and an accent. The rest is worked out from them, \
            and you can change any of it once it's made";
        return (t("A theme from three colours", &[]), t(help, &[]));
    }
    let Some(entry) = desk.on() else {
        return (t("Themes", &[]), String::new());
    };
    let said = match &entry.wrong {
        Some(why) => why.clone(),
        None => state(desk),
    };
    (entry.label.clone(), said)
}

impl Pane {
    pub fn new(heard: impl Fn(Press) + 'static) -> Pane {
        let heard: Heard = Rc::new(heard);
        let tile = Tile::new(LARGE);
        tile.area.set_valign(gtk::Align::Start);
        let (title, state) = (wrapped("title"), wrapped("help"));
        let words = gtk::Box::new(gtk::Orientation::Vertical, 4);
        words.set_valign(gtk::Align::Center);
        words.set_hexpand(true);
        words.append(&title);
        words.append(&state);
        let about = gtk::Box::new(gtk::Orientation::Horizontal, APART);
        about.append(&tile.area);
        about.append(&words);
        let preview = Preview::new(ROOMY.0, ROOMY.1);
        let mark = Mark::new(Status::Warn);
        mark.widget().set_valign(gtk::Align::Center);
        let count = caption("", "help");
        count.set_wrap(true);
        count.set_hexpand(true);
        count.set_max_width_chars(NARROW);
        let fix = button("Fix them all", Press::FixAll, &heard);
        let faults = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        faults.append(mark.widget());
        faults.append(&count);
        faults.append(&fix);
        let apply = button("Apply", Press::Apply, &heard);
        apply.add_css_class("main");
        let save = button("Save", Press::Save, &heard);
        let undo = button("Undo", Press::Undo, &heard);
        let copy = button("Copy", Press::Copy, &heard);
        let export = button("Export", Press::Export, &heard);
        let remove = button("Move to the Trash", Press::Remove, &heard);
        remove.set_halign(gtk::Align::Start);
        let buttons = gtk::Grid::builder()
            .column_spacing(8)
            .row_spacing(8)
            .build();
        for (at, each) in [&undo, &save, &apply, &copy, &export].iter().enumerate() {
            each.set_hexpand(true);
            buttons.attach(*each, at as i32 % 3, at as i32 / 3, 1, 1);
        }
        buttons.attach(&remove, 0, 2, 3, 1);
        let parts = gtk::Box::new(gtk::Orientation::Vertical, APART);
        parts.add_css_class("pane");
        parts.append(&about);
        parts.append(&preview.area);
        parts.append(&faults);
        parts.append(&buttons);
        let root = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .overlay_scrolling(false)
            .hexpand(false)
            .child(&parts)
            .build();
        Pane {
            root,
            tile,
            title,
            state,
            preview,
            faults,
            count,
            fix,
            apply,
            save,
            copy,
            export,
            undo,
            remove,
        }
    }

    pub fn show(&self, desk: &Desk) {
        let (title, said) = told(desk);
        self.title.set_text(&title);
        say(&self.state, &said);
        self.tile.show(desk.theme());
        self.preview.show(desk.theme());
        self.preview.area.set_visible(desk.theme().is_some());
        let trouble = desk.trouble();
        self.faults.set_visible(trouble.is_some());
        self.count.set_text(&trouble.unwrap_or_default());
        let fixes = |line: &Line| line.fault.as_ref().is_some_and(|fault| fault.fix.is_some());
        self.fix.set_visible(desk.lines().iter().any(fixes));
        let making = desk.making();
        let on = desk.on().filter(|entry| !making && entry.wrong.is_none());
        let changed = on.is_some_and(|entry| desk.changes(&entry.name) > 0);
        let yours = desk.on().is_some_and(|entry| entry.yours);
        let word = match (making, yours) {
            (true, _) => "Make it",
            (false, true) => "Save",
            (false, false) => "Save a copy",
        };
        let held = [&self.undo, &self.save, &self.apply]
            .into_iter()
            .find(|each| each.has_focus());
        self.save.set_label(&t(word, &[]));
        self.save.set_sensitive(making || changed);
        self.undo.set_sensitive(making || changed);
        for each in [&self.copy, &self.export] {
            each.set_sensitive(on.is_some());
        }
        self.apply.set_sensitive(desk.applies());
        if held.is_some_and(|each| !each.is_sensitive()) {
            self.copy.grab_focus();
        }
        self.remove.set_visible(yours && !making);
    }

    pub fn turn(&self, narrow: bool) {
        let (wide, high) = if narrow { TIGHT } else { ROOMY };
        self.preview.turn(wide, high);
    }

    pub fn scaled(&self) {
        self.tile.scaled();
        self.preview.scaled();
    }
}
