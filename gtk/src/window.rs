mod keys;

use std::cell::{Cell, OnceCell, RefCell};
use std::rc::{Rc, Weak};
use std::time::Duration;

use solanum_common::look::Hints;
use solanum_common::look::gtk;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{gio, glib};
use solanum_common::words::t;
use solanum_common::{log, paths};
use themes_core::desk::{Desk, Leaves};
use themes_core::model::Told;

use crate::ask::{Answer, ask};
use crate::columns::{self, MOST};
use crate::list::later;
use crate::notice::Notice;
use crate::pane::{self, Pane, Press};
use crate::row::Did;
use crate::side::{Moved, Side};
use crate::values::Values;

const WIDE: i32 = 1180;
const HIGH: i32 = 720;
const PANE: i32 = 440;
const ROOMY: i32 = 528;
const STEP: i32 = 40;
const LEAST: i32 = 240;
const AROUND: (f64, f64) = (184.0, 171.0);
const DOTS: f64 = 96.0 * 1024.0;
const DOT: i32 = 8;
const SOON: Duration = Duration::from_millis(300);
const SETTLE: Duration = Duration::from_millis(100);

pub struct Window {
    window: gtk::ApplicationWindow,
    left: gtk::Box,
    hints: Hints,
    side: Side,
    values: OnceCell<Values>,
    pane: Pane,
    notice: Notice,
    desk: RefCell<Desk>,
    wanted: RefCell<Option<String>>,
    last: RefCell<String>,
    from: RefCell<Option<String>>,
    entered: Cell<bool>,
    changing: Cell<bool>,
    showing: Cell<bool>,
    asking: Cell<bool>,
    away: Cell<bool>,
    across: Cell<usize>,
    size: Cell<(i32, i32)>,
    watched: OnceCell<gio::FileMonitor>,
}

fn heard<T: 'static>(window: &Weak<Window>, act: fn(&Rc<Window>, T)) -> impl Fn(T) + use<T> {
    let window = window.clone();
    move |each| {
        let window = window.upgrade().filter(|window| !window.showing.get());
        if let Some(window) = window {
            act(&window, each);
        }
    }
}

impl Window {
    pub fn open(app: &gtk::Application) -> Option<Rc<Window>> {
        let desk = Desk::open(false, |told| {
            glib::idle_add_once(move || {
                if let Some(window) = crate::open() {
                    window.told(told);
                }
            });
        });
        let desk = desk
            .map_err(|error| log::warn(format_args!("the themes' thread can't start: {error}")))
            .ok()?;
        let window = gtk::ApplicationWindow::new(app);
        window.set_title(Some(&t("Themes", &[])));
        window.set_default_size(WIDE, HIGH);
        let window = Rc::new_cyclic(|own| Window {
            window,
            left: gtk::Box::new(gtk::Orientation::Horizontal, 0),
            hints: Hints::new(),
            side: Side::new(heard(own, Window::moved)),
            values: OnceCell::new(),
            pane: Pane::new(heard(own, Window::pressed)),
            notice: Notice::new(),
            desk: RefCell::new(desk),
            wanted: RefCell::default(),
            last: RefCell::default(),
            from: RefCell::default(),
            entered: Cell::new(false),
            changing: Cell::new(false),
            showing: Cell::new(false),
            asking: Cell::new(false),
            away: Cell::new(false),
            across: Cell::new(MOST),
            size: Cell::new((WIDE, HIGH)),
            watched: OnceCell::new(),
        });
        window.lay_out();
        window.listen();
        window.watch();
        window.catch(true);
        window.side.list.wait();
        window.refresh();
        Some(window)
    }

    fn lay_out(&self) {
        self.left.append(&self.side.root);
        self.left.set_hexpand(false);
        let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        body.add_css_class("sides");
        body.set_vexpand(true);
        body.append(&self.left);
        body.append(self.pane.slide.widget());
        let parts = gtk::Box::new(gtk::Orientation::Vertical, 0);
        parts.append(&body);
        parts.append(&self.notice.root);
        parts.append(self.hints.widget());
        let room = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_width(true)
            .hexpand(true)
            .child(&parts)
            .build();
        let whole = gtk::Box::new(gtk::Orientation::Vertical, 0);
        whole.append(&room);
        self.window.set_child(Some(&whole));
    }

    fn values(self: &Rc<Self>) -> &Values {
        self.values.get_or_init(|| {
            let own = Rc::downgrade(self);
            let did = heard(&own, |window, (key, did)| window.did(key, did));
            let values = Values::new(move |key, what| did((key, what)));
            let back = Rc::downgrade(self);
            values.back.connect_clicked(move |_| {
                if let Some(window) = back.upgrade() {
                    window.choose();
                }
            });
            values.turn(self.across.get());
            values.root.set_visible(false);
            self.left.append(&values.root);
            values
        })
    }

    fn listen(self: &Rc<Self>) {
        let window = Rc::downgrade(self);
        self.window.connect_close_request(move |_| {
            let stays = window.upgrade().is_some_and(|window| window.stays());
            glib::Propagation::from(stays)
        });
        let window = Rc::downgrade(self);
        self.window.connect_focus_widget_notify(move |_| {
            window.upgrade().iter().for_each(|window| window.hint());
        });
        let window = Rc::downgrade(self);
        self.window.connect_is_active_notify(move |own| {
            let window = window.upgrade().filter(|_| own.is_active());
            window
                .iter()
                .for_each(|window| window.desk.borrow().look_again());
        });
        let window = Rc::downgrade(self);
        self.window.connect_realize(move |own| {
            let Some(surface) = own.surface() else {
                return;
            };
            let scaled = window.clone();
            surface.connect_scale_notify(move |_| {
                scaled.upgrade().iter().for_each(|window| {
                    window.side.list.scaled();
                    window.pane.scaled();
                });
            });
            let window = window.clone();
            surface.connect_layout(move |_, wide, high| {
                let window = window.clone();
                glib::idle_add_local_once(move || {
                    let window = window.upgrade();
                    window.iter().for_each(|window| window.turn(wide, high));
                });
            });
        });
        let window = Rc::downgrade(self);
        let along = self.pane.slide.view().vadjustment();
        along.connect_value_changed(move |_| {
            window
                .upgrade()
                .iter()
                .for_each(|window| window.pane.moved());
        });
        let window = Rc::downgrade(self);
        let settings = self.window.settings();
        settings.connect_gtk_xft_dpi_notify(move |_| {
            let window = window.clone();
            glib::idle_add_local_once(move || {
                window.upgrade().iter().for_each(|window| window.fit());
            });
        });
        self.listen_to_keys();
    }

    fn watch(self: &Rc<Self>) {
        let state = gio::File::for_path(paths::state());
        let flags = gio::FileMonitorFlags::WATCH_MOVES;
        let Ok(watched) = state.monitor_directory(flags, gio::Cancellable::NONE) else {
            return;
        };
        let theme = |file: &gio::File| file.basename().is_some_and(|name| name.ends_with("theme"));
        let (window, waiting) = (Rc::downgrade(self), Rc::new(Cell::new(false)));
        watched.connect_changed(move |_, file, other, _| {
            if !(theme(file) || other.is_some_and(theme)) || waiting.replace(true) {
                return;
            }
            let (window, waiting) = (window.clone(), waiting.clone());
            glib::timeout_add_local_once(SETTLE, move || {
                waiting.set(false);
                let window = window.upgrade();
                window
                    .iter()
                    .for_each(|window| window.desk.borrow().look_again());
            });
        });
        self.watched.get_or_init(|| watched);
    }

    fn turn(self: &Rc<Self>, wide: i32, high: i32) {
        if self.size.replace((wide, high)) != (wide, high) {
            let window = Rc::downgrade(self);
            later(&self.left, move || {
                window.upgrade().iter().for_each(|window| window.in_sight());
            });
        }
        let fits = |across: &usize| columns::side(*across) + PANE <= wide;
        let across = (1..=MOST).rev().find(fits).unwrap_or(1);
        if self.across.replace(across) != across {
            self.class("narrow", across == 1);
            self.side.turn(across);
            if let Some(values) = self.values.get() {
                values.turn(across);
            }
            self.refresh();
        }
        self.fit();
    }

    fn in_sight(self: &Rc<Self>) {
        if self.changing.get() {
            self.values().keep();
        } else {
            self.side.list.reveal(false);
        }
    }

    fn fit(&self) {
        let (wide, high) = self.size.get();
        let side = self.left.measure(gtk::Orientation::Horizontal, -1).0;
        let room = wide - side;
        let edges = if room < ROOMY { STEP } else { STEP + 8 };
        let steps = |size: i32, most: i32| (size / STEP * STEP).clamp(LEAST, most);
        let column = steps(room - edges, pane::WIDE);
        let tall = high - self.around();
        let preview = steps(tall * 8 / 5, column);
        let tall = tall.clamp(preview * 5 / 8, preview * 4 / 5) / DOT * DOT;
        self.pane
            .turn(column, room - edges - column, (preview, tall));
        self.class("tight", room < ROOMY);
    }

    fn around(&self) -> i32 {
        let dots = f64::from(self.window.settings().gtk_xft_dpi());
        let text = if dots > 0.0 { dots / DOTS } else { 1.0 };
        (AROUND.0 + AROUND.1 * text) as i32
    }

    fn class(&self, class: &str, on: bool) {
        if on {
            self.window.add_css_class(class);
        } else {
            self.window.remove_css_class(class);
        }
    }

    fn part(self: &Rc<Self>, changing: bool) {
        if self.changing.replace(changing) == changing {
            return;
        }
        if changing {
            self.values().root.set_visible(true);
            self.side.root.set_visible(false);
        } else {
            self.side.root.set_visible(true);
            self.values().root.set_visible(false);
        }
        self.catch(!changing);
        self.fit();
    }

    fn catch(&self, letters: bool) {
        let from = letters.then_some(&self.window);
        self.side.search.set_key_capture_widget(from);
    }

    fn choose(self: &Rc<Self>) {
        self.desk.borrow_mut().leave_new();
        self.part(false);
        self.refresh();
        self.side.list.enter();
    }

    fn change(self: &Rc<Self>) {
        let again = {
            let desk = self.desk.borrow();
            if desk.lines().is_empty() {
                return;
            }
            let on = desk.on().filter(|_| !desk.making());
            on.is_some_and(|entry| entry.name == *self.last.borrow())
        };
        if !again {
            self.values().start();
        }
        self.part(true);
        self.refresh();
        self.values().enter(None);
    }

    fn show_fault(self: &Rc<Self>) {
        let lines = self.desk.borrow().lines();
        let first = lines.iter().find(|line| line.fault.is_some());
        self.change();
        if let Some(line) = first {
            self.values().enter(Some(line.field.key));
        }
    }

    pub fn come(self: &Rc<Self>, name: Option<String>) {
        self.desk.borrow_mut().stay();
        self.away.set(false);
        if let Some(name) = &name {
            self.part(false);
            self.act(|desk| desk.go(name));
            self.unhide();
            self.side.list.enter();
        }
        self.wanted.replace(name);
        self.window.present();
    }

    fn told(self: &Rc<Self>, told: Told) {
        let shelf = matches!(told, Told::Shelf(_));
        let moved = {
            let mut desk = self.desk.borrow_mut();
            let on = |desk: &Desk| desk.on().map(|entry| entry.name.clone());
            let before = on(&desk);
            desk.told(told);
            let wanted = self.wanted.borrow_mut().take_if(|_| shelf);
            if let Some(name) = wanted {
                desk.go(&name);
            }
            before.is_some() && before != on(&desk) && !desk.making()
        };
        if moved && shelf && self.changing.get() {
            self.choose();
        } else {
            let typing = self.values.get().and_then(Values::typing);
            if let Some(row) = typing.filter(|_| moved) {
                row.close();
            }
            self.refresh();
        }
        if moved {
            self.unhide();
            if !self.changing.get() && !self.side.searching() {
                self.side.list.enter();
            }
        }
        if shelf && !self.entered.replace(true) {
            let typed = std::mem::take(&mut self.desk.borrow_mut().query);
            if !typed.is_empty() {
                self.search(typed);
            }
            self.ready();
        }
        let (over, leaving) = {
            let desk = self.desk.borrow();
            (desk.gone(), desk.leaving())
        };
        if over {
            self.window.destroy();
        } else if !leaving && self.away.take() {
            self.window.present();
        }
    }

    fn ready(self: &Rc<Self>) {
        let window = Rc::downgrade(self);
        glib::timeout_add_local_once(SOON, move || {
            window.upgrade().iter().for_each(|window| {
                window.values();
            });
        });
    }

    fn act<R>(self: &Rc<Self>, act: impl FnOnce(&mut Desk) -> R) -> R {
        let done = act(&mut self.desk.borrow_mut());
        self.refresh();
        done
    }

    fn refresh(self: &Rc<Self>) {
        if self.showing.replace(true) {
            return;
        }
        let changing = self.changing.get();
        let lost = {
            let desk = self.desk.borrow();
            self.side.show(&desk);
            if changing {
                self.values().show(&desk);
                let on = desk.on().filter(|_| !desk.making());
                self.last
                    .replace(on.map(|entry| entry.name.clone()).unwrap_or_default());
            }
            self.notice.show(desk.notice.as_ref());
            self.pane.show(&desk, changing)
        };
        self.showing.set(false);
        if lost {
            self.settle();
        }
        self.hint();
        self.ask();
    }

    fn settle(self: &Rc<Self>) -> bool {
        match self.changing.get() {
            true => self.values().enter(None),
            false => self.side.list.enter(),
        }
    }

    fn ask(self: &Rc<Self>) {
        let asked = self.desk.borrow().asked.clone();
        let Some(question) = asked.filter(|_| !self.asking.replace(true)) else {
            return;
        };
        let window = Rc::downgrade(self);
        ask(&self.window, &question, move |answer| {
            glib::idle_add_local_once(move || {
                if let Some(window) = window.upgrade() {
                    window.answered(answer);
                }
            });
        });
    }

    fn answered(self: &Rc<Self>, answer: Option<Answer>) {
        self.asking.set(false);
        let leaves = {
            let mut desk = self.desk.borrow_mut();
            match answer {
                Some(Answer::File(file)) => {
                    desk.picked(file);
                    Leaves::Stays
                }
                Some(Answer::Text(text)) => desk.answer(Some(text)),
                None => desk.answer(None),
            }
        };
        self.refresh();
        self.leaves(leaves);
    }

    fn leaves(&self, leaves: Leaves) {
        match leaves {
            Leaves::Now => self.window.destroy(),
            Leaves::Later => {
                self.away.set(true);
                self.window.set_visible(false);
            }
            Leaves::Stays => {}
        }
    }

    fn stays(self: &Rc<Self>) -> bool {
        let leaves = self.desk.borrow_mut().leave();
        let stays = !matches!(leaves, Leaves::Now);
        if stays {
            self.refresh();
            self.leaves(leaves);
        }
        stays
    }

    fn moved(self: &Rc<Self>, moved: Moved) {
        match moved {
            Moved::Picked(name) => self.act(|desk| desk.go(&name)),
            Moved::Searched(text) => self.search(text),
            Moved::New => {
                self.desk.borrow_mut().start_new();
                self.change();
            }
            Moved::Import => self.act(Desk::import),
        }
    }

    fn unhide(&self) {
        if !self.side.list.picks() {
            self.side.search.set_text("");
        }
    }

    fn search(self: &Rc<Self>, text: String) {
        let on = {
            let desk = self.desk.borrow();
            desk.on().map(|entry| entry.name.clone())
        };
        if text.is_empty() {
            self.from.take();
        } else if self.desk.borrow().query.is_empty() {
            self.from.replace(on.clone());
        }
        let words = text.to_lowercase();
        self.act(|desk| desk.query = text);
        let best = self.side.list.best(&words);
        let next = best.clone().or_else(|| self.from.borrow().clone());
        if let Some(name) = next.filter(|next| Some(next) != on.as_ref()) {
            self.act(|desk| desk.go(&name));
        }
        let search = &self.side.search;
        if !words.is_empty() && !self.side.searching() {
            search.grab_focus();
            search.set_position(-1);
        }
        if best.is_some_and(|best| Some(best) != on) {
            let desk = self.desk.borrow();
            let label = desk.on().map(|entry| entry.label.as_str());
            search.announce(
                label.unwrap_or_default(),
                gtk::AccessibleAnnouncementPriority::Medium,
            );
        }
    }

    fn pressed(self: &Rc<Self>, press: Press) {
        let act: fn(&mut Desk) = match press {
            Press::Change => return self.change(),
            Press::Apply => Desk::apply,
            Press::Save => Desk::save,
            Press::Copy => Desk::copy,
            Press::Export => Desk::export,
            Press::Remove => Desk::remove,
            Press::Undo => |desk| {
                desk.undo();
            },
            Press::Faults if !self.changing.get() => return self.show_fault(),
            Press::Faults => |desk| {
                desk.fix_all();
            },
        };
        self.act(act);
    }

    fn shown(&self) -> bool {
        let desk = self.desk.borrow();
        let last = self.last.borrow();
        desk.making() || desk.on().is_some_and(|entry| entry.name == *last)
    }

    fn did(self: &Rc<Self>, key: &'static str, did: Did) {
        match did {
            Did::Typed(text) => {
                self.act(|desk| desk.typed(key, &text));
            }
            Did::Chose(value) => {
                self.act(|desk| desk.keep(key, &value));
            }
            Did::Fixed => {
                self.act(|desk| desk.fix(key));
            }
            Did::Kept(_) if !self.shown() => {}
            Did::Kept(text) => {
                if self.window.is_active() {
                    self.desk.borrow_mut().keep(key, &text);
                } else {
                    self.desk.borrow_mut().typed(key, &text);
                }
                let window = Rc::downgrade(self);
                glib::idle_add_local_once(move || {
                    let window = window.upgrade();
                    window.iter().for_each(|window| window.refresh());
                });
            }
        }
    }

    fn leave(self: &Rc<Self>) {
        if self.changing.get() {
            self.choose();
        } else if self.desk.borrow().query.is_empty() {
            self.window.close();
        } else {
            self.side.search.set_text("");
            self.side.list.enter();
        }
    }
}
