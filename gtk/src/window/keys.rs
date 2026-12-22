use std::rc::Rc;

use solanum_common::look::gtk::gdk::{Key, ModifierType};
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, glib};
use solanum_common::words::t;
use themes_core::desk::Desk;
use themes_core::fields::Kind;
use themes_core::keys::{self, Hint};

use super::Window;
use crate::row::Row;
use crate::sheet;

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

impl Window {
    pub(super) fn listen_to_keys(self: &Rc<Self>) {
        let keys = gtk::EventControllerKey::new();
        keys.set_propagation_phase(gtk::PropagationPhase::Capture);
        let window = Rc::downgrade(self);
        keys.connect_key_pressed(move |_, key, _, held| {
            let window = window.upgrade();
            glib::Propagation::from(window.is_some_and(|window| window.key(key, held)))
        });
        self.window.add_controller(keys);
    }

    fn focus(&self) -> Option<gtk::Widget> {
        gtk::prelude::RootExt::focus(&self.window)
    }

    fn key(self: &Rc<Self>, key: Key, held: ModifierType) -> bool {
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
        if let Some(row) = self.values.typing() {
            return self.typing(row, key);
        }
        if self.side.searching() {
            return down(key) == Some(1) && self.to_side();
        }
        let others = ModifierType::CONTROL_MASK | ModifierType::ALT_MASK | ModifierType::SUPER_MASK;
        if held.intersects(others) {
            return false;
        }
        let pressed = focus.is_some_and(|focus| focus.is::<gtk::Button>());
        match key {
            _ if self.values.held().is_some() && self.value_key(key) => true,
            _ if self.side.held() && self.theme_key(key) => true,
            Key::Return | Key::KP_Enter | Key::space if pressed => false,
            _ => self.letter(key),
        }
    }

    fn typing(self: &Rc<Self>, row: &Rc<Row>, key: Key) -> bool {
        let by = down(key);
        match key {
            Key::Escape => row.restore(),
            Key::Return | Key::KP_Enter => self.keep(row),
            _ if by.is_some() => {
                self.keep(row);
                if !row.typing() {
                    self.values.step(by.unwrap_or(0));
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
        let Some(row) = self.values.held().cloned() else {
            return false;
        };
        let name = row.field.key;
        self.place.set(Some(name));
        match key {
            Key::Page_Up | Key::KP_Page_Up => self.values.far(false),
            Key::Page_Down | Key::KP_Page_Down => self.values.far(true),
            Key::Home | Key::KP_Home => self.values.step(i32::MIN),
            Key::End | Key::KP_End => self.values.step(i32::MAX),
            Key::Return | Key::KP_Enter => row.activate(),
            Key::space if row.field.kind == Kind::Contrast => row.activate(),
            Key::space => {
                self.act(|desk| desk.fix(name));
            }
            Key::Delete | Key::KP_Delete | Key::BackSpace => {
                self.act(|desk| desk.back(name));
            }
            Key::numbersign if row.field.kind == Kind::Colour => row.start("#"),
            _ => match (down(key), across(key)) {
                (Some(by), _) => self.values.step(by),
                (_, Some(by)) => self.act(|desk| desk.step(name, by)),
                _ => return false,
            },
        }
        true
    }

    fn theme_key(self: &Rc<Self>, key: Key) -> bool {
        match key {
            Key::Page_Up | Key::KP_Page_Up => self.side.far(false),
            Key::Page_Down | Key::KP_Page_Down => self.side.far(true),
            Key::Home | Key::KP_Home => self.side.step(i32::MIN),
            Key::End | Key::KP_End => self.side.step(i32::MAX),
            Key::Return | Key::KP_Enter | Key::Right | Key::KP_Right => {
                self.to_values(self.place.get());
            }
            Key::Delete | Key::KP_Delete => self.act(Desk::remove),
            _ => match down(key) {
                Some(by) => self.side.step(by),
                None => return false,
            },
        }
        true
    }

    fn letter(self: &Rc<Self>, key: Key) -> bool {
        match key.to_lower() {
            Key::a => self.act(Desk::apply),
            Key::s => self.act(Desk::save),
            Key::c => self.act(Desk::copy),
            Key::e => self.act(Desk::export),
            Key::i => self.act(Desk::import),
            Key::n => self.start_new(),
            Key::f => {
                self.act(Desk::fix_all);
            }
            Key::u => self.undo(),
            Key::l => self.act(Desk::turn_login),
            Key::slash => {
                self.to_side();
                self.side.search.grab_focus();
            }
            Key::question => sheet::open(&self.window),
            Key::Escape => self.leave(),
            _ => return false,
        }
        true
    }

    fn undo(self: &Rc<Self>) {
        let undone = self.act(Desk::undo);
        if undone.is_some() && self.values.held().is_some() {
            self.to_values(undone);
        }
    }

    fn tab(&self, back: bool) -> bool {
        let direction = if back {
            gtk::DirectionType::TabBackward
        } else {
            gtk::DirectionType::TabForward
        };
        self.window.set_focus_visible(true);
        let focus = self.focus();
        let (pane, foot) = (&self.pane.root, &self.side.foot);
        let within =
            |part: &gtk::Widget| focus.as_ref().is_some_and(|focus| focus.is_ancestor(part));
        let now = match () {
            _ if self.values.held().is_some() => 1,
            _ if within(pane.upcast_ref()) => 2,
            _ if within(foot.upcast_ref()) => 3,
            _ => 0,
        };
        let step = |zone: usize| match zone {
            0 => self.to_side(),
            1 => self.to_values(self.place.get()),
            2 => pane.child_focus(direction),
            _ => foot.is_mapped() && foot.child_focus(direction),
        };
        if now > 1 && step(now) {
            return true;
        }
        let next = |by: usize| if back { now + ZONES - by } else { now + by } % ZONES;
        (1..=ZONES).any(|by| step(next(by)))
    }

    pub(super) fn hint(&self) {
        let Ok(desk) = self.desk.try_borrow() else {
            return;
        };
        let hints: Vec<Hint> = match self.values.held() {
            Some(row) if row.typing() => keys::typing(),
            Some(row) => {
                let lines = desk.lines();
                let line = lines.iter().find(|line| line.field == row.field);
                keys::values(&desk, line)
            }
            None if self.side.searching() => keys::searching(),
            None if self.side.held() => keys::themes(&desk),
            None => vec![("Enter", t("press", &[]))],
        };
        let typing = self
            .focus()
            .is_some_and(|focus| focus.is::<gtk::Editable>());
        let mut always: Vec<Hint> = Vec::new();
        if !typing {
            let close = self.side.held() && !desk.making() && desk.query.is_empty();
            always.push(("Tab", t("next", &[])));
            always.push(("?", t("keys", &[])));
            always.push(("Esc", t(if close { "close" } else { "go back" }, &[])));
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
