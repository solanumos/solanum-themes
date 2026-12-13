use std::cell::RefCell;
use std::collections::HashSet;
use std::process::ExitCode;
use std::rc::Rc;

use solanum_background::{shown, theme};
use solanum_common::look::{self, Layer, gtk, layer_shell};
use solanum_common::theme::Theme;
use solanum_drawn::{Colours, Live};

use gtk::prelude::*;
use gtk::{gdk, gio, glib};
use layer_shell::LayerShell;

use crate::cells::Cells;

const ID: &str = "org.solanumos.Wallpaper";

pub enum Moving {
    Live(String, u32),
}

struct View {
    window: gtk::Window,
    cells: Option<Cells>,
    live: RefCell<Option<Live>>,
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
    moving: Moving,
    colours: RefCell<Colours>,
    views: RefCell<Vec<Rc<View>>>,
}

impl Wallpaper {
    fn view(&self, app: &gtk::Application, monitor: &gdk::Monitor) -> Rc<View> {
        let window = gtk::Window::new();
        window.set_application(Some(app));
        look::layer(&window, Layer::Background, Some(monitor));
        window.set_layer(layer_shell::Layer::Bottom);
        let scale = monitor.scale().max(0.25);
        let geometry = monitor.geometry();
        let width = (f64::from(geometry.width()) * scale).round().max(1.0) as usize;
        let height = (f64::from(geometry.height()) * scale).round().max(1.0) as usize;
        let Moving::Live(kind, seed) = &self.moving;
        let live = Live::new(kind, &self.colours.borrow(), *seed, width, height);
        let drawn = Cells::default();
        window.set_child(Some(&drawn));
        let cells = Some(drawn);
        let view = Rc::new(View {
            window,
            cells,
            live: RefCell::new(live),
            scale,
            timer: RefCell::default(),
        });
        view.draw();
        view.window.present();
        view
    }

    fn place(self: &Rc<Self>, app: &gtk::Application) {
        for view in self.views.take() {
            view.halt();
            view.window.destroy();
        }
        let own: HashSet<String> = shown::picks_for(&theme::name())
            .into_iter()
            .map(|pick| pick.screen)
            .collect();
        let Some(display) = gdk::Display::default() else {
            return;
        };
        let mut views = Vec::new();
        for monitor in display.monitors().iter::<gdk::Monitor>().flatten() {
            let screen = monitor
                .connector()
                .map(|name| name.to_string())
                .unwrap_or_default();
            if !own.contains(&screen) {
                views.push(self.view(app, &monitor));
            }
        }
        self.views.replace(views);
        self.settle();
    }

    fn arm(self: &Rc<Self>, view: &Rc<View>) {
        if view.timer.borrow().is_some() {
            return;
        }
        let Some(wait) = view.live.borrow().as_ref().map(Live::wait) else {
            return;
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
            wallpaper.arm(&view);
        });
        view.timer.replace(Some(timer));
    }

    fn settle(self: &Rc<Self>) {
        for view in self.views.borrow().iter() {
            self.arm(view);
        }
    }
}

fn start(app: &gtk::Application, moving: Moving) {
    let wallpaper = Rc::new(Wallpaper {
        moving,
        colours: RefCell::new(theme::colours(&Theme::current())),
        views: RefCell::default(),
    });
    wallpaper.place(app);
    if let Some(display) = gdk::Display::default() {
        let weak = Rc::downgrade(&wallpaper);
        let held = app.downgrade();
        display.monitors().connect_items_changed(move |_, _, _, _| {
            if let (Some(wallpaper), Some(app)) = (weak.upgrade(), held.upgrade()) {
                wallpaper.place(&app);
            }
        });
    }
    std::mem::forget(wallpaper);
}

pub fn run(moving: Moving) -> ExitCode {
    let app = gtk::Application::builder()
        .application_id(ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    look::start(&app, "wallpaper");
    let waiting = RefCell::new(Some(moving));
    app.connect_activate(move |app| {
        if let Some(moving) = waiting.take() {
            std::mem::forget(app.hold());
            start(app, moving);
        }
    });
    if app.run_with_args::<&str>(&[]) == glib::ExitCode::SUCCESS {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
