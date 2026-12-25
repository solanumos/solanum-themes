use std::cell::{Cell, RefCell};
use std::collections::HashMap;
use std::rc::Rc;

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, glib, pango};
use solanum_common::look::{Slide, Stops};
use solanum_common::words::t;
use themes_core::desk::Desk;
use themes_core::shelf::Entry;

use crate::columns::{Columns, Group, MOST};
use crate::label::{caption, say};
use crate::tile::{SMALL, Tile};

const APART: i32 = 12;
const FAR: i32 = 10;
const DEEP: usize = 11;
const YOURS: &str = "Yours";
const DARK: &str = "Dark";
const LIGHT: &str = "Light";

type Heard = Rc<dyn Fn(&str)>;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Way {
    Up,
    Down,
    Left,
    Right,
    PageUp,
    PageDown,
    First,
    Last,
}

struct Item {
    root: gtk::Box,
    name: String,
    label: String,
    group: &'static str,
    yours: bool,
    tile: Tile,
    word: gtk::Label,
}

pub struct List {
    pub slide: Slide,
    room: gtk::Box,
    columns: Columns,
    heads: HashMap<&'static str, gtk::Label>,
    foot: gtk::Box,
    items: RefCell<Vec<Item>>,
    picked: RefCell<String>,
    stepping: Cell<bool>,
    heard: Heard,
}

impl Item {
    fn new(entry: &Entry, heard: &Heard) -> Item {
        let tile = Tile::new(SMALL);
        let name = caption(&entry.label, "name");
        name.set_wrap(true);
        name.set_wrap_mode(pango::WrapMode::WordChar);
        let word = caption("", "word");
        let text = gtk::Box::new(gtk::Orientation::Vertical, 0);
        text.set_hexpand(true);
        text.set_valign(gtk::Align::Center);
        text.append(&name);
        text.append(&word);
        let root: gtk::Box = glib::Object::builder()
            .property("css-name", "row")
            .property("accessible-role", gtk::AccessibleRole::ListItem)
            .property("orientation", gtk::Orientation::Horizontal)
            .property("spacing", APART)
            .property("focusable", true)
            .build();
        root.update_property(&[gtk::accessible::Property::Label(&entry.label)]);
        root.append(&tile.area);
        root.append(&text);
        let click = gtk::GestureClick::new();
        let (heard, own) = (heard.clone(), entry.name.clone());
        click.connect_pressed(move |click, _, _, _| {
            if let Some(row) = click.widget() {
                row.grab_focus();
            }
            heard(&own);
        });
        root.add_controller(click);
        Item {
            root,
            name: entry.name.clone(),
            label: entry.label.to_lowercase(),
            group: entry.group(),
            yours: entry.yours,
            tile,
            word,
        }
    }

    fn is(&self, entry: &Entry) -> bool {
        self.name == entry.name && self.group == entry.group()
    }

    fn show(&self, desk: &Desk) {
        self.tile.show(desk.shown(&self.name));
        let word = |on: bool, word: &str| if on { t(word, &[]) } else { String::new() };
        let wrong = desk
            .all()
            .iter()
            .any(|entry| self.is(entry) && entry.wrong.is_some());
        let wrong = word(wrong, "Can't be read");
        let used = word(desk.current() == self.name, "In use");
        let changed = word(desk.changes(&self.name) > 0, "Not saved");
        let first = [&wrong, &changed, &used];
        let first = first.into_iter().find(|word| !word.is_empty());
        say(&self.word, first.map_or("", String::as_str));
        let whose = t(if self.yours { "Yours" } else { "Solanum's" }, &[]);
        let said: Vec<String> = [whose, wrong, used, changed]
            .into_iter()
            .filter(|word| !word.is_empty())
            .collect();
        let said = said.join(". ");
        self.root
            .update_property(&[gtk::accessible::Property::Description(&said)]);
    }

    fn pick(&self, picked: bool) {
        let state = gtk::StateFlags::SELECTED;
        if picked {
            self.root.set_state_flags(state, false);
        } else {
            self.root.unset_state_flags(state);
        }
        self.root
            .update_state(&[gtk::accessible::State::Selected(Some(picked))]);
    }

    fn shown(&self) -> bool {
        self.root.get_visible()
    }

    fn begins(&self, words: &str) -> bool {
        format!(" {}", self.label).contains(&format!(" {words}"))
    }
}

pub fn carry(child: &gtk::Box, to: &gtk::Box) {
    let from = child.parent().and_downcast::<gtk::Box>();
    if from.as_ref() == Some(to) {
        return;
    }
    if let Some(from) = from {
        from.remove(child);
    }
    to.append(child);
}

pub fn later(widget: &gtk::Box, act: impl Fn() + 'static) {
    let frames = Cell::new(0);
    widget.add_tick_callback(move |_, _| {
        frames.set(frames.get() + 1);
        if frames.get() < 2 {
            return glib::ControlFlow::Continue;
        }
        act();
        glib::ControlFlow::Break
    });
}

impl List {
    pub fn new(foot: &gtk::Box, heard: impl Fn(&str) + 'static) -> Rc<List> {
        let columns = Columns::default();
        let room: gtk::Box = glib::Object::builder()
            .property("accessible-role", gtk::AccessibleRole::List)
            .property("halign", gtk::Align::Start)
            .property("valign", gtk::Align::Start)
            .property("focusable", true)
            .build();
        room.add_css_class("themes");
        room.set_layout_manager(Some(columns.clone()));
        room.update_property(&[gtk::accessible::Property::Label(&t("Themes", &[]))]);
        let heads = [YOURS, DARK, LIGHT].map(|group| (group, caption(&t(group, &[]), "heading")));
        let list = Rc::new(List {
            slide: Slide::quiet(&room),
            room,
            columns,
            heads: HashMap::from(heads),
            foot: foot.clone(),
            items: RefCell::default(),
            picked: RefCell::default(),
            stepping: Cell::new(false),
            heard: Rc::new(heard),
        });
        let weak = Rc::downgrade(&list);
        list.slide.stop_at(move |slide| {
            let list = weak.upgrade();
            list.map_or_else(Stops::default, |list| list.stops(slide))
        });
        let weak = Rc::downgrade(&list);
        let along = list.slide.view().vadjustment();
        along.connect_value_changed(move |_| {
            weak.upgrade().iter().for_each(|list| list.moved());
        });
        list
    }

    fn stops(&self, slide: &Slide) -> Stops {
        let rows = self.rows();
        let held = self.on(&rows).and_then(|on| slide.span(&rows[on].1));
        let rows = rows.into_iter().map(|(_, row)| row.upcast::<gtk::Widget>());
        let heads = self.heads.values().filter(|head| head.get_visible());
        let parts = rows.chain(heads.map(|head| head.clone().upcast()));
        let at = parts.filter_map(|part| Some(slide.span(&part)?.0));
        Stops {
            at: at.collect(),
            held,
        }
    }

    fn moved(&self) {
        let items = self.items.borrow();
        items.iter().for_each(|item| item.tile.moved());
    }

    pub fn scaled(&self) {
        let items = self.items.borrow();
        items.iter().for_each(|item| item.tile.scaled());
    }

    fn broad(&self) -> bool {
        self.columns.across() == MOST
    }

    pub fn turn(&self, across: usize) {
        self.columns.turn(across);
        self.picked.take();
        if self.broad() {
            self.foot.set_visible(false);
            carry(&self.foot, &self.room);
        }
    }

    fn order(&self) -> [&'static str; 3] {
        match self.broad() {
            true => [DARK, LIGHT, YOURS],
            false => [YOURS, DARK, LIGHT],
        }
    }

    fn fill(&self, desk: &Desk) {
        let of = |group| {
            desk.all()
                .iter()
                .filter(move |entry| entry.group() == group)
        };
        let all: Vec<&Entry> = self.order().into_iter().flat_map(of).collect();
        let same = {
            let items = self.items.borrow();
            let mut pairs = items.iter().zip(&all);
            items.len() == all.len() && pairs.all(|(item, entry)| item.is(entry))
        };
        if same {
            return;
        }
        let before = self.items.take().into_iter();
        let (mut kept, gone): (Vec<Item>, Vec<Item>) =
            before.partition(|item| all.iter().any(|entry| item.is(entry)));
        gone.iter().for_each(|item| self.room.remove(&item.root));
        let items: Vec<Item> = all
            .iter()
            .map(|entry| match kept.iter().position(|item| item.is(entry)) {
                Some(at) => kept.swap_remove(at),
                None => Item::new(entry, &self.heard),
            })
            .collect();
        let mut last: Option<gtk::Widget> = None;
        let mut place = |widget: &gtk::Widget| {
            widget.insert_after(&self.room, last.as_ref());
            last = Some(widget.clone());
        };
        for group in self.order() {
            self.heads
                .get(group)
                .iter()
                .for_each(|head| place(head.upcast_ref()));
            let own = items.iter().filter(|item| item.group == group);
            own.for_each(|item| place(item.root.upcast_ref()));
        }
        self.items.replace(items);
    }

    fn group(&self, group: &'static str, foot: bool) -> Option<Group> {
        let items = self.items.borrow();
        let own = |of: &'static str| items.iter().filter(move |item| item.group == of);
        let rows: Vec<gtk::Widget> = own(group)
            .filter(|item| item.shown())
            .map(|item| item.root.clone().upcast())
            .collect();
        let head = self.heads.get(group)?;
        head.set_visible(foot || !rows.is_empty());
        if !head.get_visible() {
            return None;
        }
        let across = self.columns.across();
        let dark = own(DARK).count();
        let lead = if dark > DEEP { MOST - 1 } else { 1 };
        let (first, across, deep) = match (self.broad(), group) {
            (true, DARK) => (0, lead, DEEP.max(dark.div_ceil(lead))),
            (true, _) => (lead, 1, rows.len()),
            (false, _) => (0, across, rows.len().div_ceil(across)),
        };
        Some(Group {
            head: head.clone().upcast(),
            rows,
            foot: foot.then(|| self.foot.clone().upcast()),
            first,
            across,
            deep,
        })
    }

    fn arrange(&self, desk: &Desk) -> bool {
        let found = desk.entries();
        for item in self.items.borrow().iter() {
            let found = found.iter().any(|entry| entry.name == item.name);
            item.root.set_visible(found);
        }
        let foot = self.broad() && desk.query.is_empty();
        if self.broad() {
            self.foot.set_visible(foot);
        }
        let groups = self.order().into_iter();
        let groups = groups.filter_map(|group| self.group(group, foot && group == YOURS));
        self.columns.put(groups.collect())
    }

    pub fn show(self: &Rc<Self>, desk: &Desk) {
        let held = self.held();
        self.fill(desk);
        let turned = self.arrange(desk);
        let items = self.items.borrow();
        items.iter().for_each(|item| item.show(desk));
        let on = desk.on().filter(|_| !desk.making());
        let name = on.map(|entry| entry.name.clone()).unwrap_or_default();
        items.iter().for_each(|item| item.pick(item.name == name));
        let moved = self.picked.replace(name) != *self.picked.borrow();
        drop(items);
        if held {
            self.enter();
        }
        let waits = self.items.borrow().is_empty();
        self.room.set_focusable(waits);
        let stepped = self.stepping.get();
        if turned {
            let weak = Rc::downgrade(self);
            later(&self.room, move || {
                weak.upgrade().iter().for_each(|list| list.reveal(stepped));
            });
        } else if moved {
            self.reveal(stepped);
        }
    }

    fn focus(&self) -> Option<gtk::Widget> {
        self.room.root().and_then(|root| root.focus())
    }

    pub fn held(&self) -> bool {
        let Some(focus) = self.focus() else {
            return false;
        };
        let items = self.items.borrow();
        focus == self.room || items.iter().any(|item| focus == item.root)
    }

    pub fn wait(&self) {
        self.room.grab_focus();
    }

    fn rows(&self) -> Vec<(String, gtk::Box)> {
        let items = self.items.borrow();
        let shown = items.iter().filter(|item| item.shown());
        shown
            .map(|item| (item.name.clone(), item.root.clone()))
            .collect()
    }

    fn on(&self, rows: &[(String, gtk::Box)]) -> Option<usize> {
        let picked = self.picked.borrow();
        rows.iter().position(|(name, _)| *name == *picked)
    }

    pub fn enter(&self) -> bool {
        let rows = self.rows();
        let row = rows.get(self.on(&rows).unwrap_or(0));
        row.is_some_and(|(_, row)| row.grab_focus())
    }

    pub fn picks(&self) -> bool {
        self.on(&self.rows()).is_some()
    }

    pub fn best(&self, words: &str) -> Option<String> {
        let items = self.items.borrow();
        let shown: Vec<&Item> = items.iter().filter(|item| item.shown()).collect();
        let picked = self.picked.borrow();
        let now = shown.iter().find(|item| item.name == *picked);
        let begins = |item: &&&Item| item.begins(words);
        let best = now
            .filter(begins)
            .or_else(|| shown.iter().find(begins))
            .or(now)
            .or(shown.first())?;
        Some(best.name.clone())
    }

    fn beside(&self, rows: &[(String, gtk::Box)], now: usize, way: Way) -> Option<usize> {
        let place = |row: &gtk::Box| {
            let bounds = row.compute_bounds(&self.room)?;
            Some((bounds.x() as i32, bounds.y() as i32))
        };
        let (x, y) = place(&rows.get(now)?.1)?;
        let beyond = rows.iter().enumerate().filter_map(|(at, (_, row))| {
            let (left, top) = place(row)?;
            let far = if way == Way::Left { x - left } else { left - x };
            (far > 0).then_some((far, (top - y).abs(), at))
        });
        beyond.min().map(|(_, _, at)| at)
    }

    pub fn go(&self, way: Way) {
        let rows = self.rows();
        let Some(last) = rows.len().checked_sub(1) else {
            return;
        };
        let Some(now) = self.on(&rows) else {
            return (self.heard)(&rows[0].0);
        };
        let by = |by: i32| now.saturating_add_signed(by as isize).min(last);
        let next = match way {
            Way::Up => by(-1),
            Way::Down => by(1),
            Way::PageUp => by(-FAR),
            Way::PageDown => by(FAR),
            Way::First => 0,
            Way::Last => last,
            Way::Left | Way::Right => self.beside(&rows, now, way).unwrap_or(now),
        };
        self.stepping.set(true);
        (self.heard)(&rows[next].0);
        self.stepping.set(false);
    }

    fn above(&self, top: f64) -> f64 {
        let heads = self.heads.values().filter(|head| head.get_visible());
        let mut spans = heads.filter_map(|head| self.slide.span(head));
        let own = spans.find(|(_, end)| (end - top).abs() < 1.0);
        own.map_or(top, |(head, _)| head)
    }

    pub fn reveal(&self, stepped: bool) {
        let rows = self.rows();
        let row = self.on(&rows).map(|on| &rows[on].1);
        let Some(own) = row.and_then(|row| self.slide.span(row)) else {
            return;
        };
        let high = own.1 - own.0;
        if stepped {
            self.slide.see((own.0 - high, own.1 + high), own);
        } else if self.slide.touches(own) {
            self.slide.see((self.above(own.0), own.1), own);
        } else {
            self.slide.centre(own);
        }
    }
}
