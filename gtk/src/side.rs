use std::rc::Rc;

use solanum_common::look;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, pango};
use solanum_common::words::t;
use themes_core::desk::Desk;

use crate::columns::{self, MOST};
use crate::label::{caption, say};
use crate::list::{List, carry};

const SEARCH: i32 = 255;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Moved {
    Picked(String),
    Searched(String),
    New,
    Import,
}

type Heard = Rc<dyn Fn(Moved)>;

pub struct Side {
    pub root: gtk::Box,
    pub search: gtk::SearchEntry,
    pub more: gtk::Box,
    pub list: Rc<List>,
    foot: gtk::Box,
    empty: gtk::Label,
}

fn search() -> gtk::SearchEntry {
    let search = look::search();
    search.set_width_chars(8);
    search.set_max_width_chars(8);
    search.set_size_request(SEARCH, -1);
    search.set_halign(gtk::Align::Start);
    search
}

fn buttons(heard: &Heard) -> gtk::Box {
    let buttons = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    buttons.add_css_class("more");
    buttons.set_homogeneous(true);
    for (word, moved) in [("New", Moved::New), ("Import", Moved::Import)] {
        let button = gtk::Button::with_label(&t(word, &[]));
        button.add_css_class("flat");
        button.set_hexpand(true);
        let heard = heard.clone();
        button.connect_clicked(move |_| heard(moved.clone()));
        buttons.append(&button);
    }
    buttons
}

impl Side {
    pub fn new(heard: impl Fn(Moved) + 'static) -> Side {
        let heard: Heard = Rc::new(heard);
        let search = search();
        let hears = heard.clone();
        search.connect_changed(move |search| {
            hears(Moved::Searched(search.text().trim().to_string()));
        });
        let more = buttons(&heard);
        let list = List::new(&more, move |name| heard(Moved::Picked(name.to_string())));
        let empty = caption("", "help");
        empty.set_wrap(true);
        empty.set_wrap_mode(pango::WrapMode::WordChar);
        empty.set_visible(false);
        let foot = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        foot.add_css_class("foot");
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("side");
        root.append(&search);
        root.append(&empty);
        root.append(list.slide.widget());
        root.append(&foot);
        let side = Side {
            root,
            search,
            more,
            list,
            foot,
            empty,
        };
        side.turn(MOST);
        side
    }

    pub fn turn(&self, across: usize) {
        self.root.set_size_request(columns::side(across), -1);
        self.foot.set_visible(across < MOST);
        if across < MOST {
            carry(&self.more, &self.foot);
            self.more.set_visible(true);
        }
        self.list.turn(across);
    }

    pub fn show(&self, desk: &Desk) {
        self.list.show(desk);
        let nothing = !desk.all().is_empty() && desk.entries().is_empty();
        let nothing = nothing.then(|| {
            t(
                "No theme matches %s. Press Esc to clear the search",
                &[&desk.query],
            )
        });
        say(&self.empty, &nothing.unwrap_or_default());
    }

    pub fn searching(&self) -> bool {
        let focus = self.search.root().and_then(|root| root.focus());
        focus.is_some_and(|focus| focus.is_ancestor(&self.search))
    }
}
