use std::rc::Rc;

use solanum_common::look::gtk::gdk::{Key, KeyEvent, KeyMatch, ModifierType};
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, glib};
use solanum_common::words::t;
use themes_core::desk::Desk;
use themes_core::fields::Kind;
use themes_core::keys::{self, Hint};

use super::Window;
use crate::list::Way;
use crate::row::Row;
use crate::sheet;
use crate::values::Values;

const ZONES: usize = 4;

fn down(key: Key) -> Option<i32> {
    match key {
        Key::Up | Key::KP_Up => Some(-1),
        Key::Down | Key::KP_Down => Some(1),
        _ => None,
    }
}

fn across(key: Key) -> Option<i32> {
    match key {
        Key::Left | Key::KP_Left => Some(-1),
        Key::Right | Key::KP_Right => Some(1),
        _ => None,
    }
}

fn way(key: Key) -> Option<Way> {
    Some(match key {
        Key::Up | Key::KP_Up => Way::Up,
        Key::Down | Key::KP_Down => Way::Down,
        Key::Left | Key::KP_Left => Way::Left,
        Key::Right | Key::KP_Right => Way::Right,
        Key::Page_Up | Key::KP_Page_Up => Way::PageUp,
        Key::Page_Down | Key::KP_Page_Down => Way::PageDown,
        Key::Home | Key::KP_Home => Way::First,
        Key::End | Key::KP_End => Way::Last,
        _ => return None,
    })
}

fn latin(keys: &gtk::EventControllerKey, key: Key) -> Option<Key> {
    let other = key.to_unicode().is_some_and(|letter| !letter.is_ascii());
    let event = keys.current_event().filter(|_| other)?;
    let event = event.downcast::<KeyEvent>().ok()?;
    let control = ModifierType::CONTROL_MASK;
    [Key::z, Key::s]
        .into_iter()
        .find(|each| event.matches(*each, control) != KeyMatch::None)
}

fn enters(key: Key) -> bool {
    matches!(key, Key::Return | Key::KP_Enter | Key::ISO_Enter)
}

impl Window {
    pub(super) fn listen_to_keys(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let window = Rc::downgrade(self);
        keys.connect_key_pressed(move |keys, key, _, held| {
            let window = window.upgrade();
            let key = latin(keys, key).unwrap_or(key);
            glib::Propagation::from(window.is_some_and(|window| window.key(key, held)))
        });
        self.window.add_controller(keys);
    }

    pub(super) fn focus(&self) -> Option<gtk::Widget> {
        gtk::prelude::RootExt::focus(&self.window)
    }

    fn key(self: &Rc<Self>, key: Key, held: ModifierType) -> bool {
        if self.focus().is_none() {
            self.settle();
        }
        let focus = self.focus();
        let popped = |focus: &gtk::Widget| focus.ancestor(gtk::Popover::static_type()).is_some();
        if focus.as_ref().is_some_and(popped) {
            return false;
        }
        match key {
            Key::Tab => return self.tab(held.contains(ModifierType::SHIFT_MASK)),
            Key::ISO_Left_Tab => return self.tab(true),
            _ => {}
        }
        let changing = self.changing.get();
        if let Some(row) = self.values.get().and_then(Values::typing) {
            return self.typing(row, key, held);
        }
        let others = ModifierType::ALT_MASK | ModifierType::SUPER_MASK;
        if held.intersects(others) {
            return false;
        }
        if held.contains(ModifierType::CONTROL_MASK) {
            return !self.side.searching() && self.control(key);
        }
        let pressed = focus.is_some_and(|focus| focus.is::<gtk::Button>());
        match key {
            Key::Escape => self.leave(),
            _ if pressed && (enters(key) || key == Key::space) => return false,
            _ if !changing && self.side.searching() => return self.search_key(key),
            Key::question | Key::Arabic_question_mark => sheet::open(&self.window),
            _ if changing => return self.value_key(key),
            _ => return self.theme_key(key),
        }
        true
    }

    fn control(self: &Rc<Self>, key: Key) -> bool {
        match (key.to_lower(), self.changing.get()) {
            (Key::z, true) => self.undo(),
            (Key::z, false) => {
                self.act(Desk::go_back);
                self.unhide();
                self.side.list.enter();
            }
            (Key::s, true) => self.act(Desk::save),
            _ => return false,
        }
        true
    }

    fn typing(self: &Rc<Self>, row: &Rc<Row>, key: Key, held: ModifierType) -> bool {
        let by = down(key);
        match key {
            Key::Escape => row.restore(),
            _ if enters(key) => self.keep(row),
            _ if by.is_some() => {
                self.keep(row);
                if !row.typing() {
                    self.values().step(by.unwrap_or(0));
                }
            }
            Key::s | Key::S if held.contains(ModifierType::CONTROL_MASK) => {
                self.keep(row);
                if !row.typing() {
                    self.act(Desk::save);
                }
            }
            _ => return false,
        }
        true
    }

    fn keep(self: &Rc<Self>, row: &Rc<Row>) {
        let kept = self.desk.borrow_mut().keep(row.field.key, &row.text());
        if kept {
            row.root.grab_focus();
        }
        self.refresh();
    }

    fn value_key(self: &Rc<Self>, key: Key) -> bool {
        let values = self.values();
        let Some(row) = values.held().cloned() else {
            return false;
        };
        let name = row.field.key;
        match key {
            Key::Page_Up | Key::KP_Page_Up => values.far(false),
            Key::Page_Down | Key::KP_Page_Down => values.far(true),
            Key::Home | Key::KP_Home => values.step(i32::MIN),
            Key::End | Key::KP_End => values.step(i32::MAX),
            _ if enters(key) => row.activate(),
            Key::space if row.field.kind == Kind::Contrast => row.activate(),
            Key::space => {
                self.act(|desk| desk.fix(name));
            }
            Key::Delete | Key::KP_Delete | Key::BackSpace => {
                self.act(|desk| desk.back(name));
            }
            Key::numbersign if row.field.kind == Kind::Colour => row.start("#"),
            _ => match (down(key), across(key)) {
                (Some(by), _) => values.step(by),
                (_, Some(by)) => self.act(|desk| desk.step(name, by)),
                _ => return false,
            },
        }
        true
    }

    fn apply(self: &Rc<Self>) {
        if self.side.list.picks() && self.desk.borrow().applies() {
            self.act(Desk::apply);
        }
    }

    fn search_key(self: &Rc<Self>, key: Key) -> bool {
        match way(key) {
            Some(way @ (Way::Up | Way::Down | Way::PageUp | Way::PageDown)) => {
                self.side.list.go(way);
                self.side.list.enter()
            }
            _ if enters(key) => {
                self.apply();
                self.side.list.enter();
                self.side.search.select_region(0, -1);
                true
            }
            _ => false,
        }
    }

    fn theme_key(self: &Rc<Self>, key: Key) -> bool {
        if key == Key::slash {
            return self.side.search.grab_focus();
        }
        if !self.side.list.held() {
            return false;
        }
        match key {
            _ if enters(key) => self.apply(),
            Key::space => self.change(),
            Key::Delete | Key::KP_Delete => self.act(Desk::remove),
            _ => match way(key) {
                Some(way) => self.side.list.go(way),
                None => return false,
            },
        }
        true
    }

    fn undo(self: &Rc<Self>) {
        let undone = self.act(Desk::undo);
        if undone.is_some() && self.values().held().is_some() {
            self.values().enter(undone);
        }
    }

    fn tab(self: &Rc<Self>, back: bool) -> bool {
        let direction = if back {
            gtk::DirectionType::TabBackward
        } else {
            gtk::DirectionType::TabForward
        };
        self.window.set_focus_visible(true);
        let focus = self.focus();
        let within =
            |part: &gtk::Widget| focus.as_ref().is_some_and(|focus| focus.is_ancestor(part));
        let changing = self.changing.get();
        let (pane, more) = (self.pane.slide.widget(), &self.side.more);
        let now = match () {
            _ if within(pane.upcast_ref()) => 1,
            _ if within(more.upcast_ref()) => 2,
            _ if self.side.searching() => 3,
            _ if changing && self.values().back.has_focus() => 2,
            _ => 0,
        };
        let step = |zone: usize| match zone {
            0 => self.settle(),
            1 => pane.child_focus(direction),
            2 if changing => self.values().back.grab_focus(),
            2 => more.is_mapped() && more.child_focus(direction),
            _ => !changing && self.side.search.grab_focus(),
        };
        if matches!(now, 1 | 2) && !(changing && now == 2) && step(now) {
            return true;
        }
        let next = |by: usize| if back { now + ZONES - by } else { now + by } % ZONES;
        (1..=ZONES).any(|by| step(next(by)))
    }

    fn hints(self: &Rc<Self>, desk: &Desk) -> Vec<Hint> {
        if !self.changing.get() {
            return match () {
                _ if self.side.searching() => keys::finding(desk, self.side.list.picks()),
                _ if self.side.list.held() => keys::choosing(desk, self.across.get() > 1),
                _ => vec![("Enter", t("press", &[]))],
            };
        }
        let Some(row) = self.values().held() else {
            return vec![("Enter", t("press", &[]))];
        };
        if row.typing() {
            return keys::typing();
        }
        let lines = desk.lines();
        keys::changing(lines.iter().find(|line| line.field == row.field))
    }

    pub(super) fn hint(self: &Rc<Self>) {
        let Ok(desk) = self.desk.try_borrow() else {
            return;
        };
        let changing = self.changing.get();
        if changing {
            self.values().mark();
        }
        let hints = self.hints(&desk);
        let typing = self
            .focus()
            .is_some_and(|focus| focus.is::<gtk::Editable>());
        let mut always: Vec<Hint> = Vec::new();
        if !typing || self.side.searching() {
            let leave = match () {
                _ if changing => "go back",
                _ if desk.query.is_empty() => "close",
                _ => "clear",
            };
            always.push(("Tab", t("next", &[])));
            if !typing {
                always.push(("?", t("keys", &[])));
            }
            always.push(("Esc", t(leave, &[])));
        }
        fn pairs(hints: &[Hint]) -> Vec<(&str, &str)> {
            hints
                .iter()
                .map(|(keys, word)| (*keys, word.as_str()))
                .collect()
        }
        self.hints.tell(&pairs(&hints), &pairs(&always));
    }
}
