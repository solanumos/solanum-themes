use std::cell::{Cell, RefCell};
use std::rc::Rc;

use solanum_common::look::gtk;
use solanum_common::look::gtk::pango;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::{Mark, Slide};
use solanum_common::status::Status;
use solanum_common::words::t;
use themes_core::contrast::Fault;
use themes_core::desk::Desk;

use crate::even::Even;
use crate::grid;
use crate::label::{caption, say};
use crate::preview::Preview;
use crate::tile::{LARGE, Tile};

pub const WIDE: i32 = 480;
const APART: i32 = 16;
const BESIDE: i32 = 8;
const MANY: usize = 8;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Change,
    Undo,
    Save,
    Copy,
    Export,
    Apply,
    Remove,
    Faults,
}

type Heard = Rc<dyn Fn(Press)>;

pub struct Pane {
    pub slide: Slide,
    parts: gtk::Box,
    tile: Tile,
    title: gtk::Label,
    state: gtk::Label,
    preview: Preview,
    broken: gtk::Box,
    why: gtk::Label,
    faults: gtk::Box,
    told: gtk::Box,
    mark: Mark,
    count: gtk::Label,
    fix: gtk::Button,
    even: Even,
    change: gtk::Button,
    undo: gtk::Button,
    save: gtk::Button,
    copy: gtk::Button,
    export: gtk::Button,
    apply: gtk::Button,
    remove: gtk::Button,
    seen: RefCell<String>,
    warned: Cell<bool>,
    wide: Cell<i32>,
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

fn state(desk: &Desk, changing: bool) -> String {
    let Some(entry) = desk.on() else {
        return String::new();
    };
    let changes = desk.changes(&entry.name);
    let mut said = Vec::new();
    let stale = changes == 0 && desk.stale();
    if stale {
        said.push(t("In use, but changed since it was applied", &[]));
    } else if desk.current() == entry.name {
        said.push(t("In use", &[]));
    }
    match changes {
        0 => {}
        1 => said.push(t("1 change, not saved", &[])),
        _ => said.push(t("%d changes, not saved", &[&changes])),
    }
    said.push(match (entry.yours, changing, changes) {
        (true, _, 0) if !stale => t("Yours, in %s", &[&entry.place()]),
        (true, ..) => t("Yours", &[]),
        (_, false, _) => t("Came with SolanumOS", &[]),
        (_, _, 0) => t("What you change goes in a copy of your own", &[]),
        (_, _, 1) => t("It goes in a copy of your own", &[]),
        _ => t("They go in a copy of your own", &[]),
    });
    said.join(" · ")
}

fn told(desk: &Desk, changing: bool) -> (String, String) {
    if desk.making() {
        let help = "Pick a background, text and an accent. The rest is worked out from them, \
            and you can change any of it once it's made";
        return (t("A theme from three colours", &[]), t(help, &[]));
    }
    let Some(entry) = desk.on() else {
        return (t("Themes", &[]), String::new());
    };
    (entry.label.clone(), state(desk, changing))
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
        let preview = Preview::new(WIDE, WIDE * 3 / 4);
        let failed = Mark::new(Status::Fail);
        failed.widget().set_valign(gtk::Align::Start);
        let unread = wrapped("body");
        unread.set_text(&t("This theme's file can't be read", &[]));
        let why = wrapped("help");
        let reason = gtk::Box::new(gtk::Orientation::Vertical, 4);
        reason.set_hexpand(true);
        reason.append(&unread);
        reason.append(&why);
        let broken = gtk::Box::new(gtk::Orientation::Horizontal, BESIDE);
        broken.add_css_class("faults");
        broken.append(failed.widget());
        broken.append(&reason);
        let mark = Mark::new(Status::Warn);
        mark.widget().set_valign(gtk::Align::Center);
        let count = caption("", "help");
        count.set_wrap(true);
        count.set_hexpand(true);
        let fix = button("Fix them all", Press::Faults, &heard);
        fix.add_css_class("flat");
        fix.set_halign(gtk::Align::Start);
        fix.set_valign(gtk::Align::Center);
        let told = gtk::Box::new(gtk::Orientation::Horizontal, BESIDE);
        told.append(mark.widget());
        told.append(&count);
        let faults = gtk::Box::new(gtk::Orientation::Horizontal, BESIDE);
        faults.add_css_class("faults");
        faults.append(&told);
        faults.append(&fix);
        let change = button("Change", Press::Change, &heard);
        let undo = button("Undo", Press::Undo, &heard);
        let save = button("Save", Press::Save, &heard);
        let copy = button("Copy", Press::Copy, &heard);
        let export = button("Export", Press::Export, &heard);
        let apply = button("Apply", Press::Apply, &heard);
        apply.add_css_class("main");
        let even = Even::default();
        let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        buttons.set_layout_manager(Some(even.clone()));
        for each in [&change, &undo, &save, &copy, &export, &apply] {
            buttons.append(each);
        }
        let remove = button("Move to the Trash", Press::Remove, &heard);
        remove.add_css_class("flat");
        remove.set_halign(gtk::Align::Start);
        remove.set_valign(gtk::Align::End);
        remove.set_vexpand(true);
        let parts = gtk::Box::new(gtk::Orientation::Vertical, APART);
        parts.add_css_class("pane");
        parts.append(&about);
        parts.append(&preview.area);
        parts.append(&broken);
        parts.append(&faults);
        parts.append(&buttons);
        parts.append(&remove);
        let slide = Slide::new(&parts);
        slide.widget().set_hexpand(true);
        Pane {
            slide,
            parts,
            tile,
            title,
            state,
            preview,
            broken,
            why,
            faults,
            told,
            mark,
            count,
            fix,
            even,
            change,
            undo,
            save,
            copy,
            export,
            apply,
            remove,
            seen: RefCell::default(),
            warned: Cell::new(false),
            wide: Cell::new(WIDE),
        }
    }

    fn buttons(&self) -> [&gtk::Button; MANY] {
        [
            &self.fix,
            &self.change,
            &self.undo,
            &self.save,
            &self.copy,
            &self.export,
            &self.apply,
            &self.remove,
        ]
    }

    fn trouble(&self, desk: &Desk, changing: bool) -> bool {
        let told = changing || desk.on().is_some_and(|entry| entry.yours);
        let trouble = desk.trouble().filter(|_| told);
        let name = desk.on().map(|entry| entry.name.as_str());
        let name = name.filter(|_| changing).unwrap_or_default().to_string();
        if self.seen.replace(name.clone()) != name {
            self.warned.set(false);
        }
        let warned = trouble.is_some() || (changing && self.warned.get());
        self.warned.set(warned);
        self.faults.set_visible(warned);
        let status = match trouble {
            Some(_) => Status::Warn,
            None => Status::Pass,
        };
        if self.mark.status() != status {
            self.mark.set(status);
        }
        let fine = || t("Every colour can be read", &[]);
        self.count.set_text(&trouble.clone().unwrap_or_else(fine));
        let fixed = |fault: &Fault| !changing || fault.fix.is_some();
        let faults = desk.lines().into_iter().filter_map(|line| line.fault);
        let many = faults.filter(fixed).count();
        let word = match (changing, many) {
            (true, 1) => "Fix it",
            (true, _) => "Fix them all",
            (false, 1) => "Show it",
            (false, _) => "Show them",
        };
        self.fix.set_label(&t(word, &[]));
        trouble.is_some() && many > 0
    }

    fn fold(&self) {
        let wide = |part: &gtk::Widget| part.measure(gtk::Orientation::Horizontal, -1).1;
        let whole = wide(self.told.upcast_ref()) + BESIDE + wide(self.fix.upcast_ref());
        self.faults.set_orientation(match whole > self.wide.get() {
            true => gtk::Orientation::Vertical,
            false => gtk::Orientation::Horizontal,
        });
    }

    pub fn show(&self, desk: &Desk, changing: bool) -> bool {
        let (title, said) = told(desk, changing);
        self.title.set_text(&title);
        say(&self.state, &said);
        self.tile.show(desk.theme());
        self.preview.show(desk.theme());
        self.preview.area.set_visible(desk.theme().is_some());
        let wrong = desk.on().and_then(|entry| entry.wrong.as_deref());
        let wrong = wrong.filter(|_| !desk.making());
        self.why.set_text(wrong.unwrap_or_default());
        self.broken.set_visible(wrong.is_some());
        let (making, changed) = (desk.making(), desk.changed());
        let yours = !making && desk.on().is_some_and(|entry| entry.yours);
        let used = desk.on().is_some_and(|entry| desk.current() == entry.name);
        let fine = !making && desk.on().is_some_and(|entry| entry.wrong.is_none());
        let word = match (making, yours) {
            (true, _) => "Make it",
            (false, true) => "Save",
            (false, false) => "Save a copy",
        };
        self.save.set_label(&t(word, &[]));
        if making {
            self.save.add_css_class("main");
        } else {
            self.save.remove_css_class("main");
        }
        self.even.places(if changing && !making { 3 } else { 2 });
        let lost = self.put([
            self.trouble(desk, changing),
            fine && !changing,
            changing && changed,
            changing && (making || changed),
            changing && fine && (yours || !changed),
            changing && fine && !changed,
            desk.applies(),
            yours && !used,
        ]);
        self.fold();
        lost
    }

    fn put(&self, shown: [bool; MANY]) -> bool {
        let buttons = self.buttons();
        let held = buttons.iter().position(|button| button.has_focus());
        for (button, _) in buttons.iter().zip(shown).filter(|(_, shown)| *shown) {
            button.set_visible(true);
        }
        let lost = held.filter(|held| !shown[*held]);
        let left = (0..MANY).filter(|at| shown[*at]);
        let near = lost.and_then(|held| left.min_by_key(|at| at.abs_diff(held)));
        if let Some(near) = near {
            buttons[near].grab_focus();
        }
        for (button, _) in buttons.iter().zip(shown).filter(|(_, shown)| !*shown) {
            button.set_visible(false);
        }
        lost.is_some() && near.is_none()
    }

    pub fn turn(&self, column: i32, spare: i32, (wide, high): (i32, i32)) {
        self.preview.turn(wide, high);
        self.parts.set_margin_end(spare.max(0));
        self.wide.set(column);
        self.fold();
    }

    pub fn moved(&self) {
        if grid::scale(&self.tile.area).fract() > 0.0 {
            self.scaled();
        }
    }

    pub fn scaled(&self) {
        self.tile.scaled();
        self.preview.scaled();
    }
}
