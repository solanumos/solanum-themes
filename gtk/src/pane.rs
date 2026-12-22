use std::cell::Cell;
use std::rc::Rc;

use solanum_common::look::Mark;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;
use solanum_common::words::t;
use themes_core::desk::{Desk, Line};

use crate::label::caption;
use crate::preview::Preview;

const ROOMY: (i32, i32) = (400, 320);
const TIGHT: (i32, i32) = (280, 260);
const NARROW: i32 = 20;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Press {
    Apply,
    Save,
    Copy,
    Export,
    Undo,
    Remove,
    FixAll,
    Login(bool),
}

type Heard = Rc<dyn Fn(Press)>;

pub struct Pane {
    pub root: gtk::ScrolledWindow,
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
    login: gtk::Box,
    state: gtk::Label,
    follows: gtk::Switch,
    quiet: Rc<Cell<bool>>,
}

fn button(label: &str, press: Press, heard: &Heard) -> gtk::Button {
    let button = gtk::Button::with_label(&t(label, &[]));
    let heard = heard.clone();
    button.connect_clicked(move |_| heard(press));
    button
}

impl Pane {
    pub fn new(heard: impl Fn(Press) + 'static) -> Pane {
        let heard: Heard = Rc::new(heard);
        let preview = Preview::new(ROOMY.0, ROOMY.1, false);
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
        let quiet = Rc::new(Cell::new(false));
        let follows = gtk::Switch::builder().valign(gtk::Align::Center).build();
        let (hears, silent) = (heard.clone(), quiet.clone());
        follows.connect_active_notify(move |switch| {
            if !silent.get() {
                hears(Press::Login(switch.is_active()));
            }
        });
        let words = caption(&t("The login screen follows the theme", &[]), "label");
        words.set_wrap(true);
        words.set_hexpand(true);
        words.set_max_width_chars(NARROW);
        let named = [words.upcast_ref()];
        follows.update_relation(&[gtk::accessible::Relation::LabelledBy(&named)]);
        let login = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        let state = caption("", "word");
        login.append(&words);
        login.append(&state);
        login.append(&follows);
        let parts = gtk::Box::new(gtk::Orientation::Vertical, 16);
        parts.add_css_class("pane");
        parts.append(&preview.area);
        parts.append(&faults);
        parts.append(&buttons);
        parts.append(&login);
        let root = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .overlay_scrolling(false)
            .hexpand(false)
            .child(&parts)
            .build();
        Pane {
            root,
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
            login,
            state,
            follows,
            quiet,
        }
    }

    pub fn show(&self, desk: &Desk) {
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
        let new = on.is_some_and(|entry| changed || desk.current() != entry.name);
        self.apply.set_sensitive(new);
        if held.is_some_and(|each| !each.is_sensitive()) {
            self.copy.grab_focus();
        }
        self.remove.set_visible(yours && !making);
        self.login.set_visible(desk.login().is_some());
        let follows = desk.login() == Some(true);
        let word = if follows { "On" } else { "Off" };
        self.state.set_text(&t(word, &[]));
        self.quiet.set(true);
        self.follows.set_active(follows);
        self.quiet.set(false);
    }

    pub fn turn(&self, narrow: bool) {
        let (wide, high) = if narrow { TIGHT } else { ROOMY };
        self.preview.area.set_content_width(wide);
        self.preview.area.set_content_height(high);
    }
}
