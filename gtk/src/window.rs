mod keys;

use std::cell::{Cell, RefCell};
use std::rc::{Rc, Weak};

use solanum_common::log;
use solanum_common::look::gtk;
use solanum_common::look::gtk::glib;
use solanum_common::look::gtk::prelude::*;
use solanum_common::words::t;
use themes_core::desk::Desk;
use themes_core::model::Told;

use crate::label::{caption, say};
use crate::preview::Preview;
use crate::row::Did;
use crate::side::{Moved, Side};
use crate::values::Values;

const WIDE: i32 = 1180;
const HIGH: i32 = 720;

pub struct Window {
    window: gtk::ApplicationWindow,
    content: gtk::Box,
    title: gtk::Label,
    help: gtk::Label,
    side: Rc<Side>,
    values: Values,
    preview: Preview,
    desk: RefCell<Desk>,
    wanted: RefCell<Option<String>>,
    entered: Cell<bool>,
    place: Cell<Option<&'static str>>,
    showing: Cell<bool>,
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
                side: Side::new(heard(own, Window::moved)),
                values: Values::new(move |key, what| did((key, what))),
                preview: Preview::new(WIDE / 3, HIGH / 2, false),
                desk: RefCell::new(desk),
                wanted: RefCell::default(),
                entered: Cell::new(false),
                place: Cell::new(None),
                showing: Cell::new(false),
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
        body.append(&self.preview.area);
        self.content.add_css_class("content");
        self.content.set_hexpand(true);
        for part in [
            self.title.upcast_ref(),
            self.help.upcast_ref(),
            body.upcast_ref::<gtk::Widget>(),
        ] {
            self.content.append(part);
        }
        let parts = gtk::Box::new(gtk::Orientation::Horizontal, 0);
        parts.add_css_class("frame");
        parts.append(&self.side.root);
        parts.append(&self.content);
        self.window.set_child(Some(&parts));
    }

    fn listen(self: &Rc<Self>) {
        let window = Rc::downgrade(self);
        self.window.connect_is_active_notify(move |own| {
            let window = window.upgrade().filter(|_| own.is_active());
            window
                .iter()
                .for_each(|window| window.desk.borrow().look_again());
        });
        self.listen_to_keys();
    }

    fn to_side(&self) -> bool {
        self.side.enter()
    }

    fn to_values(&self, key: Option<&str>) -> bool {
        self.values.enter(key)
    }

    pub fn come(self: &Rc<Self>, name: Option<String>) {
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
            self.preview.show(desk.theme());
        }
        self.showing.set(false);
    }

    fn moved(self: &Rc<Self>, moved: Moved) {
        match moved {
            Moved::Picked(name) => self.act(|desk| desk.go(&name)),
            Moved::Entered => {
                self.to_values(self.place.get());
            }
            Moved::Searched(text) => self.act(|desk| desk.query = text),
            Moved::Leave => self.leave(),
        }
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

    fn leave(self: &Rc<Self>) {
        let searched = !self.desk.borrow().query.is_empty();
        if self.side.searching() || (searched && self.side.held()) {
            self.side.search.set_text("");
            self.to_side();
        } else if self.side.held() {
            self.window.close();
        } else {
            self.to_side();
        }
    }
}

fn head(desk: &Desk) -> (String, String) {
    let Some(entry) = desk.on() else {
        return (t("Themes", &[]), String::new());
    };
    let help = match &entry.wrong {
        Some(why) => why.clone(),
        None if entry.yours => t("Yours, in %s", &[&entry.place()]),
        None => t(
            "It came with Solanum and stays as it is: what you change goes in a copy of your own",
            &[],
        ),
    };
    (entry.label.clone(), help)
}
