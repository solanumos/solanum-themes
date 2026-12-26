use std::cell::{Cell, RefCell};
use std::collections::{BTreeSet, HashSet};
use std::path::PathBuf;
use std::process::ExitCode;
use std::rc::Rc;
use std::time::Duration;

use solanum_background::settings::Settings;
use solanum_background::{shown, theme};
use solanum_common::look::{self, Layer, gtk};
use solanum_common::sway::Sway;
use solanum_common::theme::Theme;
use solanum_common::words::t;
use solanum_common::{log, paths};
use solanum_drawn::{Colours, Live};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};

use crate::cells::Cells;
use crate::rest::{self, Rest};
use crate::video::Player;

const ID: &str = "org.solanumos.Wallpaper";
const LOOK: Duration = Duration::from_secs(2);
const SELDOM: Duration = Duration::from_secs(30);
const SETTLE: Duration = Duration::from_secs(1);
const SWAP: Duration = Duration::from_secs(1);

pub enum Moving {
    Live(String, u32),
    Video(PathBuf),
}

struct View {
    screen: String,
    window: gtk::Window,
    cells: Option<Cells>,
    live: RefCell<Option<Live>>,
    size: (usize, usize),
    scale: f64,
    timer: RefCell<Option<glib::SourceId>>,
}

impl View {
    fn halt(&self) {
        if let Some(timer) = self.timer.take() {
            timer.remove();
        }
    }

    fn draw(&self) {
        if let (Some(cells), Some(live)) = (&self.cells, &*self.live.borrow()) {
            cells.show(live.frame(), self.scale);
        }
    }
}

struct Wallpaper {
    app: glib::WeakRef<gtk::Application>,
    moving: Moving,
    settings: Settings,
    colours: RefCell<Colours>,
    views: RefCell<Vec<Rc<View>>>,
    rest: RefCell<Rest>,
    player: Option<Player>,
    sway: RefCell<Option<Sway>>,
    backgrounds: RefCell<BTreeSet<u32>>,
    raising: RefCell<Option<glib::SourceId>>,
    looking: RefCell<Option<glib::SourceId>>,
    seldom: Cell<bool>,
    kept: RefCell<Vec<glib::Object>>,
}

impl Wallpaper {
    fn view(
        &self,
        app: &gtk::Application,
        monitor: &gdk::Monitor,
        screen: String,
        before: Option<&View>,
    ) -> Rc<View> {
        let window = gtk::Window::new();
        window.set_application(Some(app));
        look::layer(&window, Layer::Background, Some(monitor));
        let scale = monitor.scale().max(0.25);
        let geometry = monitor.geometry();
        let width = (f64::from(geometry.width()) * scale).round().max(1.0) as usize;
        let height = (f64::from(geometry.height()) * scale).round().max(1.0) as usize;
        let size = (width, height);
        let mut live = None;
        let mut cells = None;
        match &self.moving {
            Moving::Live(kind, seed) => {
                live = before
                    .filter(|before| before.size == size)
                    .and_then(|before| before.live.take())
                    .or_else(|| Live::new(kind, &self.colours.borrow(), *seed, width, height));
                let drawn = Cells::default();
                window.set_child(Some(&drawn));
                cells = Some(drawn);
            }
            Moving::Video(_) => {
                if let Some(player) = &self.player {
                    let picture = gtk::Picture::for_paintable(&player.paintable);
                    picture.set_content_fit(gtk::ContentFit::Cover);
                    window.set_child(Some(&picture));
                }
            }
        }
        let view = Rc::new(View {
            screen,
            window,
            cells,
            live: RefCell::new(live),
            size,
            scale,
            timer: RefCell::default(),
        });
        view.draw();
        view.window.present();
        view
    }

    fn place(self: &Rc<Self>) {
        let before = self.views.take();
        for view in &before {
            view.halt();
        }
        if let (Some(app), Some(display)) = (self.app.upgrade(), gdk::Display::default()) {
            let own: HashSet<String> = shown::picks_for(&theme::name())
                .into_iter()
                .map(|pick| pick.screen)
                .collect();
            let mut views = Vec::new();
            for monitor in display.monitors().iter::<gdk::Monitor>().flatten() {
                let screen = monitor
                    .connector()
                    .map(|name| name.to_string())
                    .unwrap_or_default();
                if !own.contains(&screen) {
                    let old = before.iter().find(|view| view.screen == screen);
                    views.push(self.view(&app, &monitor, screen, old.map(Rc::as_ref)));
                }
            }
            self.views.replace(views);
            self.settle();
        }
        glib::timeout_add_local_once(SWAP, move || {
            for view in before {
                view.window.destroy();
            }
        });
    }

    fn above(self: &Rc<Self>, backgrounds: BTreeSet<u32>) {
        let fresh = !backgrounds.is_subset(&self.backgrounds.borrow());
        self.backgrounds.replace(backgrounds);
        if !fresh {
            return;
        }
        if let Some(waiting) = self.raising.take() {
            waiting.remove();
        }
        let weak = Rc::downgrade(self);
        let waiting = glib::timeout_add_local_once(SETTLE, move || {
            if let Some(wallpaper) = weak.upgrade() {
                wallpaper.raising.take();
                wallpaper.place();
            }
        });
        self.raising.replace(Some(waiting));
    }

    fn arm(self: &Rc<Self>, view: &Rc<View>) {
        if view.timer.borrow().is_some() {
            return;
        }
        let Some(wait) = view.live.borrow().as_ref().map(Live::wait) else {
            return;
        };
        let rule = self.settings.battery;
        let wait = if self.rest.borrow().slow(rule) {
            wait * 2
        } else {
            wait
        };
        let wallpaper = Rc::downgrade(self);
        let stepped = Rc::downgrade(view);
        let timer = glib::timeout_add_local_once(wait, move || {
            let (Some(wallpaper), Some(view)) = (wallpaper.upgrade(), stepped.upgrade()) else {
                return;
            };
            view.timer.take();
            if let Some(live) = view.live.borrow_mut().as_mut() {
                live.step();
            }
            view.draw();
            if !wallpaper.rest.borrow().resting(&view.screen, rule) {
                wallpaper.arm(&view);
            }
        });
        view.timer.replace(Some(timer));
    }

    fn settle(self: &Rc<Self>) {
        let rest = self.rest.borrow().clone();
        let rule = self.settings.battery;
        let mut awake = false;
        for view in self.views.borrow().iter() {
            if rest.resting(&view.screen, rule) {
                view.halt();
            } else {
                awake = true;
                self.arm(view);
            }
        }
        if let Some(player) = &self.player {
            player.play(awake, rest.slow(rule));
        }
        let views = self.views.borrow();
        let seldom = views.iter().all(|view| rest.told(&view.screen, rule));
        if self.seldom.replace(seldom) != seldom {
            self.look_in(LOOK);
        }
    }

    fn look_in(self: &Rc<Self>, wait: Duration) {
        let weak = Rc::downgrade(self);
        let next = glib::timeout_add_local_once(wait, move || {
            if let Some(wallpaper) = weak.upgrade() {
                wallpaper.looking.take();
                wallpaper.look(false);
                let seldom = wallpaper.seldom.get();
                wallpaper.look_in(if seldom { SELDOM } else { LOOK });
            }
        });
        if let Some(before) = self.looking.replace(Some(next)) {
            before.remove();
        }
    }

    fn recolour(&self) {
        let colours = theme::colours(&Theme::current());
        if colours == *self.colours.borrow() {
            return;
        }
        for view in self.views.borrow().iter() {
            if let Some(live) = view.live.borrow_mut().as_mut() {
                live.recolour(&colours);
            }
            view.draw();
        }
        self.colours.replace(colours);
    }

    fn look(self: &Rc<Self>, everything: bool) {
        let mut sway = self.sway.borrow_mut();
        if sway.is_none() {
            *sway = Sway::connect().ok();
        }
        let seen = rest::seen();
        let mut rest = self.rest.borrow().clone();
        rest.locked = seen.locked;
        if let Some(sway) = sway.as_mut() {
            if everything {
                if let Some(covered) = rest::covered(sway) {
                    rest.covered = covered;
                }
            }
            if let Some(off) = rest::off(sway) {
                rest.off = off;
            }
        }
        drop(sway);
        if rest != *self.rest.borrow() {
            self.rest.replace(rest);
            self.settle();
        }
        self.above(seen.backgrounds);
    }

    fn keep(&self, object: impl IsA<glib::Object>) {
        self.kept.borrow_mut().push(object.upcast());
    }
}

fn stopped(error: &str) -> ! {
    log::error(t("the video stopped: %s", &[&error]));
    std::process::exit(0)
}

fn start(app: &gtk::Application, moving: Moving, settings: Settings) {
    let player = match &moving {
        Moving::Video(file) => match Player::new(file, |error| stopped(&error)) {
            Ok(player) => Some(player),
            Err(error) => stopped(&error),
        },
        Moving::Live(..) => None,
    };
    let wallpaper = Rc::new(Wallpaper {
        app: app.downgrade(),
        moving,
        settings,
        colours: RefCell::new(theme::colours(&Theme::current())),
        views: RefCell::default(),
        rest: RefCell::default(),
        player,
        sway: RefCell::default(),
        backgrounds: RefCell::default(),
        raising: RefCell::default(),
        looking: RefCell::default(),
        seldom: Cell::new(false),
        kept: RefCell::default(),
    });
    wallpaper.look(true);
    wallpaper.place();
    if let Ok(sway) = Sway::connect() {
        let weak = Rc::downgrade(&wallpaper);
        let heard = rest::follow(&sway, move || {
            if let Some(wallpaper) = weak.upgrade() {
                wallpaper.look(true);
                wallpaper.look_in(LOOK);
            }
        });
        if let Err(error) = heard {
            log::warn(t("Sway's events can't be followed: %s", &[&error]));
        }
    }
    let weak = Rc::downgrade(&wallpaper);
    if let Some(proxy) = rest::battery(move |on| {
        if let Some(wallpaper) = weak.upgrade() {
            if wallpaper.rest.borrow().battery != on {
                wallpaper.rest.borrow_mut().battery = on;
                wallpaper.settle();
            }
        }
    }) {
        wallpaper.keep(proxy);
    }
    wallpaper.look_in(LOOK);
    let link = gio::File::for_path(paths::state().join("theme"));
    match link.monitor_file(
        gio::FileMonitorFlags::WATCH_MOVES,
        None::<&gio::Cancellable>,
    ) {
        Ok(monitor) => {
            let weak = Rc::downgrade(&wallpaper);
            monitor.connect_changed(move |_, _, _, _| {
                if let Some(wallpaper) = weak.upgrade() {
                    wallpaper.recolour();
                }
            });
            wallpaper.keep(monitor);
        }
        Err(error) => log::warn(t("the theme can't be followed: %s", &[&error])),
    }
    if let Some(display) = gdk::Display::default() {
        let weak = Rc::downgrade(&wallpaper);
        display.monitors().connect_items_changed(move |_, _, _, _| {
            if let Some(wallpaper) = weak.upgrade() {
                wallpaper.place();
            }
        });
    }
    std::mem::forget(wallpaper);
}

pub fn run(moving: Moving, settings: Settings) -> ExitCode {
    let app = gtk::Application::builder()
        .application_id(ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    look::start(&app, "wallpaper");
    let waiting = RefCell::new(Some((moving, settings)));
    app.connect_activate(move |app| {
        if let Some((moving, settings)) = waiting.take() {
            std::mem::forget(app.hold());
            start(app, moving, settings);
        }
    });
    if app.run_with_args::<&str>(&[]) == glib::ExitCode::SUCCESS {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
