use std::cell::{Cell, RefCell};
use std::rc::Rc;

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, glib, pango};
use solanum_common::look::{self, SIDE};
use solanum_common::words::t;
use themes_core::desk::Desk;
use themes_core::shelf::Entry;

use crate::label::{caption, say};
use crate::tile::{SMALL, Tile};

const FAR: i32 = 10;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Moved {
    Picked(String),
    Entered,
    Searched(String),
    Leave,
    New,
    Import,
}

type Heard = Rc<dyn Fn(Moved)>;

struct Item {
    root: gtk::ListBoxRow,
    name: String,
    yours: bool,
    group: &'static str,
    tile: Tile,
    word: gtk::Label,
}

pub struct Side {
    pub root: gtk::Box,
    pub search: gtk::SearchEntry,
    pub foot: gtk::Box,
    list: gtk::ListBox,
    empty: gtk::Label,
    items: RefCell<Vec<Item>>,
    quiet: Cell<bool>,
    heard: Heard,
}

impl Item {
    fn new(entry: &Entry) -> Item {
        let tile = Tile::new(SMALL);
        let name = caption(&entry.label, "page");
        name.set_ellipsize(pango::EllipsizeMode::End);
        let word = caption("", "word");
        let text = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        text.append(&name);
        text.append(&word);
        let line = gtk::Box::new(gtk::Orientation::Horizontal, 12);
        line.append(&tile.area);
        line.append(&text);
        let root = gtk::ListBoxRow::new();
        root.set_child(Some(&line));
        root.update_property(&[gtk::accessible::Property::Label(&entry.label)]);
        Item {
            root,
            name: entry.name.clone(),
            yours: entry.yours,
            group: entry.group(),
            tile,
            word,
        }
    }

    fn is(&self, entry: &Entry) -> bool {
        self.name == entry.name && self.group == entry.group()
    }

    fn show(&self, desk: &Desk) {
        self.tile.show(desk.shown(&self.name));
        let used = desk.current() == self.name;
        let changed = desk.changes(&self.name) > 0;
        let word = |on: bool, word: &str| if on { t(word, &[]) } else { String::new() };
        let (used, changed) = (word(used, "In use"), word(changed, "Not saved"));
        say(
            &self.word,
            if changed.is_empty() { &used } else { &changed },
        );
        let whose = t(if self.yours { "Yours" } else { "Solanum's" }, &[]);
        let said: Vec<String> = [whose, used, changed]
            .into_iter()
            .filter(|word| !word.is_empty())
            .collect();
        let said = said.join(". ");
        self.root
            .update_property(&[gtk::accessible::Property::Description(&said)]);
    }
}

fn reveal(row: &gtk::ListBoxRow) {
    let frames = Cell::new(0);
    row.add_tick_callback(move |row, _| {
        frames.set(frames.get() + 1);
        if frames.get() < 2 {
            return glib::ControlFlow::Continue;
        }
        let view = row.ancestor(gtk::Viewport::static_type());
        if let Some(view) = view.and_downcast::<gtk::Viewport>() {
            view.scroll_to(row, None);
        }
        glib::ControlFlow::Break
    });
}

fn search() -> gtk::SearchEntry {
    let search = look::search();
    search.set_width_chars(8);
    search.set_max_width_chars(8);
    search
}

impl Side {
    pub fn new(heard: impl Fn(Moved) + 'static) -> Rc<Side> {
        let search = search();
        let list = gtk::ListBox::new();
        list.add_css_class("pages");
        list.update_property(&[gtk::accessible::Property::Label(&t("Themes", &[]))]);
        let empty = caption("", "help");
        empty.set_wrap(true);
        empty.set_visible(false);
        let room = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::Never)
            .overlay_scrolling(false)
            .vexpand(true)
            .child(&list)
            .build();
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 8);
        foot.add_css_class("foot");
        foot.set_homogeneous(true);
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("sidebar");
        root.set_width_request(SIDE);
        root.append(&search);
        root.append(&empty);
        root.append(&room);
        root.append(&foot);
        let side = Rc::new(Side {
            root,
            search,
            foot,
            list,
            empty,
            items: RefCell::default(),
            quiet: Cell::new(false),
            heard: Rc::new(heard),
        });
        for (word, moved) in [("New", Moved::New), ("Import", Moved::Import)] {
            let button = gtk::Button::with_label(&t(word, &[]));
            button.set_hexpand(true);
            let weak = Rc::downgrade(&side);
            button.connect_clicked(move |_| {
                let side = weak.upgrade();
                side.iter().for_each(|side| side.hear(moved.clone()));
            });
            side.foot.append(&button);
        }
        let weak = Rc::downgrade(&side);
        room.vadjustment().connect_value_changed(move |_| {
            weak.upgrade().iter().for_each(|side| side.moved());
        });
        side.listen();
        side
    }

    fn hear(&self, moved: Moved) {
        if !self.quiet.get() {
            (self.heard)(moved);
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

    fn listen(self: &Rc<Self>) {
        let side = Rc::downgrade(self);
        self.list.connect_row_selected(move |_, row| {
            let (Some(side), Some(row)) = (side.upgrade(), row) else {
                return;
            };
            let at = usize::try_from(row.index()).ok();
            let name = at.and_then(|at| Some(side.items.borrow().get(at)?.name.clone()));
            if let Some(name) = name {
                side.hear(Moved::Picked(name));
            }
        });
        let side = Rc::downgrade(self);
        self.list.connect_row_activated(move |_, _| {
            let side = side.upgrade();
            side.iter().for_each(|side| side.hear(Moved::Entered));
        });
        let side = Rc::downgrade(self);
        self.list.set_header_func(move |row, before| {
            let Some(side) = side.upgrade() else {
                return;
            };
            let items = side.items.borrow();
            let group = |row: &gtk::ListBoxRow| {
                let at = usize::try_from(row.index()).ok()?;
                Some(items.get(at)?.group)
            };
            let own = group(row).filter(|own| before.and_then(group) != Some(own));
            let head = own.map(|own| caption(&t(own, &[]), "heading"));
            row.set_header(head.as_ref());
        });
        let side = Rc::downgrade(self);
        self.search.connect_changed(move |search| {
            if let Some(side) = side.upgrade() {
                side.hear(Moved::Searched(search.text().trim().to_string()));
            }
        });
        let side = Rc::downgrade(self);
        self.search.connect_activate(move |_| {
            if let Some(side) = side.upgrade() {
                side.enter();
            }
        });
        let side = Rc::downgrade(self);
        self.search.connect_stop_search(move |_| {
            let side = side.upgrade();
            side.iter().for_each(|side| side.hear(Moved::Leave));
        });
    }

    fn fill(&self, entries: &[&Entry]) {
        let same = {
            let items = self.items.borrow();
            let mut pairs = items.iter().zip(entries);
            items.len() == entries.len() && pairs.all(|(item, entry)| item.is(entry))
        };
        if same {
            return;
        }
        let items: Vec<Item> = entries.iter().map(|entry| Item::new(entry)).collect();
        let held = self.held();
        self.list.remove_all();
        let rows: Vec<gtk::ListBoxRow> = items.iter().map(|item| item.root.clone()).collect();
        self.items.replace(items);
        rows.iter().for_each(|row| self.list.append(row));
        self.list.invalidate_headers();
        if held {
            self.list.grab_focus();
        }
    }

    pub fn show(&self, desk: &Desk) {
        self.quiet.set(true);
        let held = self.held();
        let entries = desk.entries();
        self.fill(&entries);
        let nothing = entries.is_empty() && !desk.query.is_empty();
        let nothing = nothing.then(|| {
            t(
                "No theme matches %s. Press Esc to clear the search",
                &[&desk.query],
            )
        });
        say(&self.empty, &nothing.unwrap_or_default());
        self.items.borrow().iter().for_each(|item| item.show(desk));
        let on = desk.on().filter(|_| !desk.making());
        let row = on.and_then(|entry| self.row(&entry.name));
        let moved = self.list.selected_row() != row;
        self.list.select_row(row.as_ref());
        if let Some(row) = row {
            if moved {
                reveal(&row);
            }
            if held {
                row.grab_focus();
            }
        }
        self.quiet.set(false);
    }

    fn row(&self, name: &str) -> Option<gtk::ListBoxRow> {
        let items = self.items.borrow();
        let item = items.iter().find(|item| item.name == name);
        item.map(|item| item.root.clone())
    }

    pub fn held(&self) -> bool {
        let focus = self.list.root().and_then(|root| root.focus());
        focus.is_some_and(|focus| focus == self.list || focus.is_ancestor(&self.list))
    }

    pub fn searching(&self) -> bool {
        let focus = self.search.root().and_then(|root| root.focus());
        focus.is_some_and(|focus| focus.is_ancestor(&self.search))
    }

    pub fn enter(&self) -> bool {
        let row = self.list.selected_row();
        let Some(row) = row.or_else(|| self.list.row_at_index(0)) else {
            return false;
        };
        self.list.select_row(Some(&row));
        reveal(&row);
        row.grab_focus()
    }

    pub fn step(&self, by: i32) {
        let last = self.items.borrow().len() as i32 - 1;
        let now = self.list.selected_row().map_or(0, |row| row.index());
        let next = now.saturating_add(by).clamp(0, last.max(0));
        if let Some(row) = self.list.row_at_index(next) {
            self.list.select_row(Some(&row));
            row.grab_focus();
        }
    }

    pub fn far(&self, down: bool) {
        self.step(if down { FAR } else { -FAR });
    }
}
