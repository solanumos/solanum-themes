use std::cell::{Cell, RefCell};
use std::rc::Rc;

use solanum_common::look::Mark;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, glib, pango};
use solanum_common::status::Status;
use solanum_common::theme::Colour;
use solanum_common::words::t;
use themes_core::desk::Line;
use themes_core::draft::HIGH;
use themes_core::fields::{Field, Kind};

use crate::label::{caption, say};
use crate::swatch::{self, Swatch};

const MANY: usize = 12;
const HEX: i32 = 7;
const FIGURES: i32 = 5;
const LETTERS: i32 = 15;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Did {
    Typed(String),
    Kept(String),
    Chose(String),
    Fixed,
}

type Heard = Rc<dyn Fn(&'static str, Did)>;

enum Control {
    Entry(gtk::Entry),
    Switch(gtk::Switch),
    Choice(gtk::DropDown),
}

pub struct Row {
    pub root: gtk::ListBoxRow,
    pub field: &'static Field,
    grid: gtk::Grid,
    text: gtk::Box,
    value: gtk::Box,
    says: gtk::Box,
    swatch: Swatch,
    changed: gtk::Label,
    help: gtk::Label,
    marks: [Mark; 2],
    reading: gtk::Label,
    state: gtk::Label,
    fix: gtk::Button,
    offer: Swatch,
    words: gtk::Label,
    control: Control,
    options: RefCell<Vec<String>>,
    before: RefCell<String>,
    open: Cell<bool>,
    narrow: Cell<bool>,
    quiet: Cell<bool>,
    heard: Heard,
}

fn control(field: &Field) -> Control {
    let entry = |wide: i32| {
        let entry = gtk::Entry::builder()
            .width_chars(wide)
            .max_width_chars(wide)
            .build();
        Control::Entry(entry)
    };
    match field.kind {
        Kind::Colour => entry(HEX),
        Kind::Size => entry(FIGURES),
        Kind::Contrast => Control::Switch(gtk::Switch::builder().focusable(false).build()),
        _ => Control::Choice(menu()),
    }
}

fn shown() -> gtk::SignalListItemFactory {
    let factory = gtk::SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let label = caption("", "choice");
        label.set_ellipsize(pango::EllipsizeMode::End);
        label.set_max_width_chars(LETTERS);
        if let Some(item) = item.downcast_ref::<gtk::ListItem>() {
            item.set_child(Some(&label));
        }
    });
    factory.connect_bind(|_, item| {
        let Some(item) = item.downcast_ref::<gtk::ListItem>() else {
            return;
        };
        let words = item.item().and_downcast::<gtk::StringObject>();
        let label = item.child().and_downcast::<gtk::Label>();
        if let Some((words, label)) = words.zip(label) {
            label.set_text(&words.string());
        }
    });
    factory
}

fn menu() -> gtk::DropDown {
    let menu = gtk::DropDown::from_strings(&[]);
    menu.set_list_factory(menu.factory().as_ref());
    menu.set_factory(Some(&shown()));
    menu
}

impl Control {
    fn widget(&self) -> &gtk::Widget {
        match self {
            Control::Entry(entry) => entry.upcast_ref(),
            Control::Switch(switch) => switch.upcast_ref(),
            Control::Choice(menu) => menu.upcast_ref(),
        }
    }
}

fn searched(menu: &gtk::DropDown, many: bool) {
    if menu.enables_search() == many {
        return;
    }
    let kind = gtk::StringObject::static_type();
    let words = gtk::PropertyExpression::new(kind, gtk::Expression::NONE, "string");
    menu.set_expression(Some(words));
    menu.set_search_match_mode(gtk::StringFilterMatchMode::Substring);
    menu.set_enable_search(many);
}

impl Row {
    pub fn new(field: &'static Field, heard: Heard) -> Rc<Row> {
        let label = t(field.label, &[]);
        let (name, changed) = (caption(&label, "label"), caption("", "word"));
        name.set_wrap(true);
        let help = caption("", "help");
        help.set_wrap(true);
        let marks = [Status::Warn; 2].map(Mark::new);
        let reading = caption("", "detail");
        let title = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        title.append(&name);
        title.append(&reading);
        title.append(marks[0].widget());
        title.append(&changed);
        let says = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        says.add_css_class("says");
        marks[1].widget().set_valign(gtk::Align::Start);
        says.append(marks[1].widget());
        says.append(&help);
        let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
        text.set_hexpand(true);
        text.append(&title);
        text.append(&says);
        let state = caption("", "word");
        state.set_visible(field.kind == Kind::Contrast);
        let control = control(field);
        control.widget().set_valign(gtk::Align::Center);
        let swatch = Swatch::new(swatch::SIZE);
        swatch.area.set_visible(field.kind == Kind::Colour);
        let value = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        value.set_halign(gtk::Align::End);
        value.set_valign(gtk::Align::Center);
        value.append(&state);
        value.append(&swatch.area);
        value.append(control.widget());
        let (offer, words) = (Swatch::new(swatch::SMALL), caption("", "offer"));
        let offered = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        offered.append(&offer.area);
        offered.append(&words);
        let fix = gtk::Button::builder()
            .halign(gtk::Align::End)
            .valign(gtk::Align::Start)
            .focusable(false)
            .child(&offered)
            .build();
        fix.add_css_class("name");
        fix.add_css_class("offer");
        let root = gtk::ListBoxRow::new();
        if field.kind == Kind::Colour {
            root.add_css_class("colour");
        }
        let grid = gtk::Grid::builder().column_spacing(16).build();
        grid.attach(&text, 0, 0, 1, 2);
        grid.attach(&value, 1, 0, 1, 1);
        grid.attach(&fix, 1, 1, 1, 1);
        root.set_child(Some(&grid));
        root.update_property(&[gtk::accessible::Property::Label(&label)]);
        let named = [name.upcast_ref()];
        let named = [gtk::accessible::Relation::LabelledBy(&named)];
        control.widget().update_relation(&named);
        let row = Rc::new(Row {
            root,
            field,
            grid,
            text,
            value,
            says,
            swatch,
            changed,
            help,
            marks,
            reading,
            state,
            fix,
            offer,
            words,
            control,
            options: RefCell::default(),
            before: RefCell::default(),
            open: Cell::new(false),
            narrow: Cell::new(false),
            quiet: Cell::new(false),
            heard,
        });
        row.listen();
        row
    }

    pub fn turn(&self, narrow: bool) {
        if self.narrow.replace(narrow) == narrow {
            return;
        }
        self.grid.set_column_spacing(if narrow { 8 } else { 16 });
        if narrow {
            self.text.remove(&self.says);
            self.grid.attach(&self.says, 0, 1, 2, 1);
        } else {
            self.grid.remove(&self.says);
            self.text.append(&self.says);
        }
    }

    fn arrange(&self, fault: bool) {
        let narrow = self.narrow.get();
        self.text.set_valign(match fault && !narrow {
            true => gtk::Align::Start,
            false => gtk::Align::Center,
        });
        let [text, value, fix] = match (narrow, fault) {
            (true, _) => [[0, 0, 1, 1], [1, 0, 1, 1], [0, 2, 2, 1]],
            (_, false) => [[0, 0, 1, 2], [1, 0, 1, 2], [1, 2, 1, 1]],
            (_, true) => [[0, 0, 1, 2], [1, 0, 1, 1], [1, 1, 1, 1]],
        };
        self.place(&self.text, text);
        self.place(&self.value, value);
        self.place(&self.fix, fix);
    }

    fn place(&self, part: &impl IsA<gtk::Widget>, [column, row, wide, high]: [i32; 4]) {
        let lays = self.grid.layout_manager();
        let place = lays.map(|lays| lays.layout_child(part));
        if let Some(place) = place.and_downcast::<gtk::GridLayoutChild>() {
            place.set_column(column);
            place.set_row(row);
            place.set_column_span(wide);
            place.set_row_span(high);
        }
    }

    fn hear(&self, did: Did) {
        if !self.quiet.get() {
            (self.heard)(self.field.key, did);
        }
    }

    fn listen(self: &Rc<Self>) {
        let row = Rc::downgrade(self);
        self.fix.connect_clicked(move |_| {
            row.upgrade().iter().for_each(|row| row.hear(Did::Fixed));
        });
        let row = Rc::downgrade(self);
        match &self.control {
            Control::Entry(entry) => {
                entry.connect_changed(move |entry| {
                    if let Some(row) = row.upgrade() {
                        row.hear(Did::Typed(entry.text().to_string()));
                    }
                });
                let focus = gtk::EventControllerFocus::new();
                let row = Rc::downgrade(self);
                focus.connect_enter(move |_| {
                    let row = row.upgrade();
                    if let Some(row) = row.filter(|row| !row.open.replace(true)) {
                        row.before.replace(row.text());
                    }
                });
                let row = Rc::downgrade(self);
                focus.connect_leave(move |_| {
                    if let Some(row) = row.upgrade() {
                        row.hear(Did::Kept(row.text()));
                    }
                });
                entry.add_controller(focus);
            }
            Control::Switch(switch) => {
                switch.connect_active_notify(move |switch| {
                    let value = if switch.is_active() { HIGH } else { "" };
                    if let Some(row) = row.upgrade() {
                        row.hear(Did::Chose(value.to_string()));
                    }
                });
            }
            Control::Choice(menu) => {
                menu.connect_selected_notify(move |menu| {
                    let Some(row) = row.upgrade() else {
                        return;
                    };
                    let value = row.options.borrow().get(menu.selected() as usize).cloned();
                    if let Some(value) = value {
                        row.hear(Did::Chose(value));
                    }
                });
                self.return_from(menu);
            }
        }
    }

    fn return_from(&self, menu: &gtk::DropDown) {
        let mut parts = std::iter::successors(menu.first_child(), |part| part.next_sibling());
        let popover = parts.find_map(|part| part.downcast::<gtk::Popover>().ok());
        let root = self.root.downgrade();
        if let Some(popover) = popover {
            popover.connect_closed(move |_| {
                let root = root.clone();
                glib::idle_add_local_once(move || {
                    if let Some(root) = root.upgrade() {
                        root.grab_focus();
                    }
                });
            });
        }
    }

    pub fn text(&self) -> String {
        match &self.control {
            Control::Entry(entry) => entry.text().to_string(),
            _ => String::new(),
        }
    }

    pub fn typing(&self) -> bool {
        let focus = self.root.root().and_then(|root| root.focus());
        let entry = matches!(self.control, Control::Entry(_));
        entry && focus.is_some_and(|focus| focus.is_ancestor(self.control.widget()))
    }

    pub fn activate(&self) {
        match &self.control {
            Control::Entry(entry) => {
                entry.grab_focus();
                entry.select_region(0, -1);
            }
            Control::Switch(switch) => switch.set_active(!switch.is_active()),
            Control::Choice(menu) => {
                menu.activate();
            }
        }
    }

    pub fn restore(&self) {
        if let Control::Entry(entry) = &self.control {
            entry.set_text(&self.before.borrow());
        }
        self.root.grab_focus();
    }

    pub fn close(&self) {
        self.quiet.set(true);
        self.root.grab_focus();
        self.quiet.set(false);
    }

    pub fn start(&self, text: &str) {
        if let Control::Entry(entry) = &self.control {
            entry.grab_focus();
            entry.set_text(text);
            entry.set_position(-1);
        }
    }

    fn options(&self, menu: &gtk::DropDown, options: Vec<String>) {
        if *self.options.borrow() == options {
            return;
        }
        let labels: Vec<String> = options
            .iter()
            .map(|value| self.field.option(value))
            .collect();
        let labels: Vec<&str> = labels.iter().map(String::as_str).collect();
        searched(menu, options.len() > MANY);
        self.options.replace(options);
        menu.set_model(Some(&gtk::StringList::new(&labels)));
    }

    fn put(&self, line: &Line, options: Vec<String>) {
        match &self.control {
            Control::Entry(entry) if !self.typing() => {
                self.open.set(false);
                entry.set_text(&line.value);
            }
            Control::Entry(_) => {}
            Control::Switch(switch) => {
                switch.set_active(line.value == HIGH);
                let word = if line.value == HIGH { "On" } else { "Off" };
                self.state.set_text(&t(word, &[]));
            }
            Control::Choice(menu) => {
                self.options(menu, options);
                let options = self.options.borrow();
                let at = options.iter().position(|value| *value == line.value);
                let at = at.and_then(|at| u32::try_from(at).ok());
                menu.set_selected(at.unwrap_or(gtk::INVALID_LIST_POSITION));
            }
        }
    }

    pub fn show(&self, line: &Line, options: Vec<String>) {
        self.quiet.set(true);
        self.put(line, options);
        self.quiet.set(false);
        if let Some(colour) = Colour::parse(&line.value) {
            self.swatch.show(colour);
        }
        let changed = if line.changed {
            t("Changed", &[])
        } else {
            String::new()
        };
        let narrow = self.narrow.get();
        say(&self.changed, if narrow { "" } else { &changed });
        let fault = line.fault.as_ref();
        let reading = line
            .reading
            .map(|reading| t("contrast %s", &[&reading.shown()]));
        let reading = reading.filter(|_| !narrow);
        say(&self.reading, &reading.unwrap_or_default());
        for (mark, below) in self.marks.iter().zip([false, true]) {
            mark.widget()
                .set_visible(fault.is_some() && narrow == below);
        }
        let help = Some(t(self.field.help, &[])).filter(|_| !narrow && !self.field.short);
        let help = fault.map(|fault| fault.text.clone()).or(help);
        self.says.set_visible(help.is_some());
        say(&self.help, &help.unwrap_or_default());
        self.arrange(fault.is_some());
        let fix = fault.and_then(|fault| fault.fix.as_deref());
        self.fix.set_visible(fix.is_some());
        if let Some(fix) = fix {
            let colour = Colour::parse(fix);
            self.offer.area.set_visible(colour.is_some());
            if let Some(colour) = colour {
                self.offer.show(colour);
            }
            let fix = self.field.option(fix);
            self.words.set_text(&t("Use %s", &[&fix]));
        }
        self.describe(line);
    }

    fn describe(&self, line: &Line) {
        let mut said = vec![self.field.option(&line.value)];
        let reading = line.reading.map(|reading| reading.shown());
        said.extend(reading.map(|shown| t("contrast %s", &[&shown])));
        if line.changed {
            said.push(t("Changed", &[]));
        }
        said.push(t(self.field.help, &[]));
        said.extend(line.fault.as_ref().map(|fault| fault.text.clone()));
        let said = said.join(". ");
        self.root
            .update_property(&[gtk::accessible::Property::Description(&said)]);
    }
}
