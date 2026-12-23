use std::cell::Cell;
use std::rc::Rc;

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, glib};
use solanum_common::look::{Slide, Stops};
use solanum_common::words::t;
use themes_core::desk::Desk;
use themes_core::fields::{FIELDS, Field};

use crate::columns::{self, MOST};
use crate::label::caption;
use crate::row::{Did, Row};

const FAR: i32 = 10;

pub struct Values {
    pub root: gtk::Box,
    pub back: gtk::Button,
    slide: Slide,
    list: gtk::ListBox,
    rows: Vec<Rc<Row>>,
    place: Cell<Option<&'static str>>,
}

fn section(row: &gtk::ListBoxRow) -> Option<&'static Field> {
    let at = usize::try_from(row.index()).ok()?;
    FIELDS.get(at)
}

fn stops(slide: &Slide, list: &gtk::ListBox) -> Stops {
    let rows = (0..).map_while(|at| list.row_at_index(at));
    let rows: Vec<gtk::ListBoxRow> = rows.filter(|row| row.get_visible()).collect();
    let within = gtk::StateFlags::FOCUS_WITHIN;
    let held = rows.iter().find(|row| row.state_flags().contains(within));
    let held = held.and_then(|row| slide.span(row));
    let parts = rows
        .into_iter()
        .flat_map(|row| [row.header(), Some(row.upcast())]);
    let at = parts
        .flatten()
        .filter_map(|part| Some(slide.span(&part)?.0));
    Stops {
        at: at.collect(),
        held,
    }
}

impl Values {
    pub fn new(heard: impl Fn(&'static str, Did) + 'static) -> Values {
        let list = gtk::ListBox::new();
        list.add_css_class("rows");
        list.add_css_class("values");
        list.set_selection_mode(gtk::SelectionMode::None);
        list.update_property(&[gtk::accessible::Property::Label(&t("Values", &[]))]);
        let heard: Rc<dyn Fn(&'static str, Did)> = Rc::new(heard);
        let rows: Vec<Rc<Row>> = FIELDS
            .iter()
            .map(|field| Row::new(field, heard.clone()))
            .collect();
        rows.iter().for_each(|row| list.append(&row.root));
        list.set_header_func(|row, before| {
            let mine = section(row).map_or("", |field| field.section);
            let other = before.and_then(section).map_or("", |field| field.section);
            let head = (mine != other).then(|| caption(&t(mine, &[]), "heading"));
            if let Some(head) = head.as_ref().filter(|_| before.is_none()) {
                head.add_css_class("top");
            }
            match head {
                Some(_) => row.add_css_class("first"),
                None => row.remove_css_class("first"),
            }
            row.set_header(head.as_ref());
        });
        let all = rows.clone();
        list.connect_row_activated(move |_, row| {
            let at = usize::try_from(row.index()).ok();
            if let Some(row) = at.and_then(|at| all.get(at)) {
                row.activate();
            }
        });
        let way = match gtk::Widget::default_direction() {
            gtk::TextDirection::Rtl => "\u{200f}‹",
            _ => "‹",
        };
        let back = gtk::Button::with_label(&format!("{way} {}", t("Themes", &[])));
        back.add_css_class("flat");
        back.add_css_class("back");
        back.set_halign(gtk::Align::Start);
        back.update_property(&[gtk::accessible::Property::Label(&t("Themes", &[]))]);
        let slide = Slide::new(&list);
        let own = list.downgrade();
        slide.stop_at(move |slide| {
            let list = own.upgrade();
            list.map_or_else(Stops::default, |list| stops(slide, &list))
        });
        let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
        root.add_css_class("side");
        root.append(&back);
        root.append(slide.widget());
        let values = Values {
            root,
            back,
            slide,
            list,
            rows,
            place: Cell::new(None),
        };
        values.turn(MOST);
        values
    }

    pub fn turn(&self, across: usize) {
        self.root.set_size_request(columns::side(across), -1);
        self.rows.iter().for_each(|row| row.turn(across == 1));
    }

    pub fn show(&self, desk: &Desk) {
        let lines = desk.lines();
        let mut turned = false;
        for row in &self.rows {
            let line = lines.iter().find(|line| line.field == row.field);
            if row.root.get_visible() != line.is_some() {
                row.root.set_visible(line.is_some());
                turned = true;
            }
            if let Some(line) = line {
                row.show(line, desk.options(row.field.key));
            }
        }
        if turned {
            let list = self.list.clone();
            glib::idle_add_local_once(move || list.invalidate_headers());
        }
    }

    fn focus(&self) -> Option<gtk::Widget> {
        self.list.root().and_then(|root| root.focus())
    }

    pub fn held(&self) -> Option<&Rc<Row>> {
        let focus = self.focus()?;
        let on = |row: &&Rc<Row>| focus == row.root || focus.is_ancestor(&row.root);
        self.rows.iter().find(on)
    }

    pub fn typing(&self) -> Option<&Rc<Row>> {
        self.held().filter(|row| row.typing())
    }

    pub fn mark(&self) {
        if let Some(held) = self.held() {
            self.place.set(Some(held.field.key));
        }
        let place = self.place.get();
        for row in &self.rows {
            if Some(row.field.key) == place {
                row.root.add_css_class("on");
            } else {
                row.root.remove_css_class("on");
            }
        }
    }

    fn visible(&self) -> Vec<&Rc<Row>> {
        let rows = self.rows.iter().filter(|row| row.root.get_visible());
        rows.collect()
    }

    pub fn step(&self, by: i32) {
        let rows = self.visible();
        let Some(last) = i32::try_from(rows.len()).ok().map(|count| count - 1) else {
            return;
        };
        let held = self.held().map(|row| row.field.key);
        let now = rows.iter().position(|row| Some(row.field.key) == held);
        let now = now.and_then(|now| i32::try_from(now).ok()).unwrap_or(0);
        let next = now.saturating_add(by).clamp(0, last.max(0));
        self.reach(&rows, next as usize);
    }

    fn reach(&self, rows: &[&Rc<Row>], at: usize) {
        let Some(row) = rows.get(at) else {
            return;
        };
        row.root.grab_focus();
        let span = |at: usize| self.slide.span(&rows.get(at)?.root);
        let Some(own) = span(at) else {
            return;
        };
        let before = at.checked_sub(1).and_then(span);
        let top = before.map_or(0.0, |(top, _)| top);
        let end = span(at + 1).map_or(f64::MAX, |(_, end)| end);
        self.slide.see((top, end), own);
    }

    pub fn keep(&self) {
        let held = self.held().and_then(|row| self.slide.span(&row.root));
        held.into_iter().for_each(|own| self.slide.see(own, own));
    }

    pub fn far(&self, down: bool) {
        self.step(if down { FAR } else { -FAR });
    }

    pub fn start(&self) {
        self.place.set(None);
        self.slide.to(0.0);
    }

    pub fn enter(&self, key: Option<&str>) -> bool {
        let rows = self.visible();
        let key = key.or(self.place.get());
        let wanted = rows.iter().position(|row| Some(row.field.key) == key);
        self.reach(&rows, wanted.unwrap_or(0));
        !rows.is_empty()
    }
}
