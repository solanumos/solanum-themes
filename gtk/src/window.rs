mod keys;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use solanum_common::log;
use solanum_common::look::Hints;
use solanum_common::look::gtk;
use solanum_common::look::gtk::glib;
use solanum_common::look::gtk::prelude::*;
use solanum_common::words::t;
use themes_core::desk::{Desk, Leaves};
use themes_core::model::Told;

use crate::ask::{Answer, ask};
use crate::label::{caption, say};
use crate::notice::Notice;
use crate::pane::{Pane, Press};
use crate::row::Did;
use crate::side::{Moved, Side};
use crate::values::Values;

const WIDE: i32 = 1180;
const HIGH: i32 = 720;
const ROOMY: i32 = 1000;

pub struct Window {
    window: gtk::ApplicationWindow,
    content: gtk::Box,
    title: gtk::Label,
    help: gtk::Label,
    hints: Hints,
    side: Rc<Side>,
    values: Values,
    pane: Pane,
    notice: Notice,
    desk: RefCell<Desk>,
    wanted: RefCell<Option<String>>,
    entered: Cell<bool>,
    place: Cell<Option<&'static str>>,
    showing: Cell<bool>,
    asking: Cell<bool>,
    narrow: Cell<bool>,
    listing: Cell<bool>,
    away: Cell<bool>,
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
        let window = Rc::new_cyclic(|own| {
            let did = heard(own, |window, (key, did)| window.did(key, did));
            Window {
                window,
                content: gtk::Box::new(gtk::Orientation::Vertical, 0),
                title: caption("", "title"),
                help: caption("", "help"),
                hints: Hints::new(),
                side: Side::new(heard(own, Window::moved)),
                values: Values::new(move |key, what| did((key, what))),
                pane: Pane::new(heard(own, Window::pressed)),
                notice: Notice::new(),
                desk: RefCell::new(desk),
                wanted: RefCell::default(),
                entered: Cell::new(false),
                place: Cell::new(None),
                showing: Cell::new(false),
                asking: Cell::new(false),
                narrow: Cell::new(false),
                listing: Cell::new(true),
                away: Cell::new(false),
            }
        });
        window.lay_out();
        window.listen();
        Some(window)
    }

    fn lay_out(&self) {
        self.help.set_wrap(true);
        let body = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        body.set_vexpand(true);
        body.append(&self.values.root);
        body.append(&self.pane.root);
        self.content.add_css_class("content");
        self.content.set_hexpand(true);
        for part in [
            self.title.upcast_ref(),
            self.help.upcast_ref(),
            body.upcast_ref(),
            self.notice.root.upcast_ref(),
            self.hints.widget().upcast_ref::<gtk::Widget>(),
        ] {
            self.content.append(part);
        }
        let parts = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        parts.add_css_class("frame");
        parts.append(&self.side.root);
        parts.append(&self.content);
        let room = gtk::ScrolledWindow::builder()
            .hscrollbar_policy(gtk::PolicyType::External)
            .vscrollbar_policy(gtk::PolicyType::Never)
            .propagate_natural_width(true)
            .child(&parts)
            .build();
        self.window.set_child(Some(&room));
    }

    fn listen(self: &Rc<Self>) {
        let window = Rc::downgrade(self);
        self.window.connect_close_request(move |_| {
            let stays = window.upgrade().is_some_and(|window| window.stays());
            glib::Propagation::from(stays)
        });
        let window = Rc::downgrade(self);
        self.window.connect_focus_widget_notify(move |_| {
            let window = window.upgrade();
            window.iter().for_each(|window| window.hint());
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
                let window = scaled.upgrade();
                window.iter().for_each(|window| {
                    window.side.scaled();
                    window.pane.scaled();
                });
            });
            let window = window.clone();
            surface.connect_layout(move |_, wide, _| {
                let window = window.clone();
                glib::idle_add_local_once(move || {
                    let window = window.upgrade();
                    window.iter().for_each(|window| window.turn(wide < ROOMY));
                });
            });
        });
        self.listen_to_keys();
    }

    fn turn(&self, narrow: bool) {
        if self.narrow.replace(narrow) == narrow {
            return;
        }
        if narrow {
            self.window.add_css_class("narrow");
        } else {
            self.window.remove_css_class("narrow");
        }
        self.pane.turn(narrow);
        self.part();
    }

    fn part(&self) {
        let (narrow, listing) = (self.narrow.get(), self.listing.get());
        self.side.root.set_hexpand(narrow);
        self.side.root.set_visible(!narrow || listing);
        self.content.set_visible(!narrow || !listing);
    }

    fn to_side(&self) -> bool {
        self.listing.set(true);
        self.part();
        self.side.enter()
    }

    fn to_values(&self, key: Option<&str>) -> bool {
        self.listing.set(false);
        self.part();
        self.values.enter(key)
    }

    pub fn come(self: &Rc<Self>, name: Option<String>) {
        self.desk.borrow_mut().stay();
        self.away.set(false);
        if let Some(name) = &name {
            self.act(|desk| desk.go(name));
            self.to_side();
        }
        self.wanted.replace(name);
        self.window.present();
    }

    fn told(self: &Rc<Self>, told: Told) {
        let shelf = matches!(told, Told::Shelf(_));
        {
            let mut desk = self.desk.borrow_mut();
            desk.told(told);
            let wanted = self.wanted.borrow_mut().take_if(|_| shelf);
            if let Some(name) = wanted {
                desk.go(&name);
            }
        }
        self.refresh();
        if shelf && !self.entered.replace(true) {
            self.to_side();
        }
        let (gone, leaving) = {
            let desk = self.desk.borrow();
            (desk.gone(), desk.leaving())
        };
        if gone {
            self.window.destroy();
        } else if !leaving && self.away.take() {
            self.window.present();
        }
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
        {
            let desk = self.desk.borrow();
            let (title, help) = head(&desk);
            self.title.set_text(&title);
            say(&self.help, &help);
            self.side.show(&desk);
            self.values.show(&desk);
            self.pane.show(&desk);
            self.notice.show(desk.notice.as_ref());
        }
        self.showing.set(false);
        self.hint();
        self.ask();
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
            Moved::Entered if self.narrow.get() => {
                self.to_values(self.place.get());
            }
            Moved::Entered => {}
            Moved::Searched(text) => self.act(|desk| desk.query = text),
            Moved::Leave => self.leave(),
            Moved::New => self.start_new(),
            Moved::Import => self.act(Desk::import),
        }
    }

    fn pressed(self: &Rc<Self>, press: Press) {
        self.act(|desk| match press {
            Press::Apply => desk.apply(),
            Press::Save => desk.save(),
            Press::Copy => desk.copy(),
            Press::Export => desk.export(),
            Press::Remove => desk.remove(),
            Press::Undo => {
                desk.undo();
            }
            Press::FixAll => {
                desk.fix_all();
            }
            Press::Login(on) => desk.follow_login(on),
        });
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

    fn start_new(self: &Rc<Self>) {
        self.act(Desk::start_new);
        self.values.refresh_heads();
        self.to_values(None);
    }

    fn leave(self: &Rc<Self>) {
        let searched = !self.desk.borrow().query.is_empty();
        if self.side.searching() || (searched && self.side.held()) {
            self.side.search.set_text("");
            self.to_side();
        } else if self.desk.borrow_mut().leave_new() {
            self.refresh();
            self.values.refresh_heads();
            self.to_side();
        } else if self.side.held() {
            self.window.close();
        } else {
            self.to_side();
        }
    }
}

fn head(desk: &Desk) -> (String, String) {
    if desk.making() {
        let help = "Pick a background, text and an accent. The rest is worked out from them, \
            and you can change any of it once it's made";
        return (t("A theme from three colours", &[]), t(help, &[]));
    }
    let Some(entry) = desk.on() else {
        return (t("Themes", &[]), String::new());
    };
    if let Some(why) = &entry.wrong {
        return (entry.label.clone(), why.clone());
    }
    let mut help = Vec::new();
    if desk.current() == entry.name {
        help.push(t("In use", &[]));
    }
    if desk.changes(&entry.name) > 0 {
        help.push(t("Not saved", &[]));
    }
    help.push(match entry.yours {
        true => t("Yours, in %s", &[&entry.place()]),
        false => t(
            "Came with SolanumOS, so what you change goes in a copy of your own",
            &[],
        ),
    });
    (entry.label.clone(), help.join(" · "))
}
