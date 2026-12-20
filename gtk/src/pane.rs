use std::cell::Cell;
use std::rc::Rc;

use solanum_common::look::Mark;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;
use solanum_common::words::t;
use themes_core::contrast::Fault;
use themes_core::desk::Desk;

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
        let remove = button("Remove", Press::Remove, &heard);
        let buttons = gtk::Grid::builder()
            .column_spacing(8)
            .row_spacing(8)
            .build();
        let rows = [[&apply, &save, &undo], [&copy, &export, &remove]];
        for (row, all) in rows.iter().enumerate() {
            for (column, each) in all.iter().enumerate() {
                each.set_hexpand(true);
                buttons.attach(*each, column as i32, row as i32, 1, 1);
            }
        }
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
        login.append(&words);
        login.append(&follows);
        let parts = gtk::Box::new(gtk::Orientation::Vertical, 16);
        parts.add_css_class("pane");
        parts.append(&preview.area);
        parts.append(&faults);
        parts.append(&buttons);
        parts.append(&login);
        let root = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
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
            follows,
            quiet,
        }
    }

    pub fn show(&self, desk: &Desk) {
        self.preview.show(desk.theme());
        self.preview.area.set_visible(desk.theme().is_some());
        let lines = desk.lines();
        let faults: Vec<&Fault> = lines
            .iter()
            .filter_map(|line| line.fault.as_ref())
            .collect();
        let faint = faults.iter().filter(|fault| fault.key != "mode").count();
        self.faults.set_visible(!faults.is_empty());
        self.fix
            .set_visible(faults.iter().any(|fault| fault.fix.is_some()));
        self.count.set_text(&match (faint, faults.first()) {
            (0, Some(mode)) => mode.text.clone(),
            (1, _) => t("1 colour is hard to read", &[]),
            (count, _) => t("%d colours are hard to read", &[&count]),
        });
        let making = desk.making();
        let on = desk.on().filter(|entry| !making && entry.wrong.is_none());
        let changed = on.is_some_and(|entry| desk.changes(&entry.name) > 0);
        let word = if making { "Make it" } else { "Save" };
        self.save.set_label(&t(word, &[]));
        self.save.set_sensitive(making || changed);
        self.undo.set_sensitive(making || changed);
        for each in [&self.apply, &self.copy, &self.export] {
            each.set_sensitive(on.is_some());
        }
        let yours = desk.on().is_some_and(|entry| entry.yours);
        self.remove.set_sensitive(yours && !making);
        self.login.set_visible(desk.login().is_some());
        self.quiet.set(true);
        self.follows.set_active(desk.login() == Some(true));
        self.quiet.set(false);
    }

    pub fn turn(&self, narrow: bool) {
        let (wide, high) = if narrow { TIGHT } else { ROOMY };
        self.preview.area.set_content_width(wide);
        self.preview.area.set_content_height(high);
    }
}
