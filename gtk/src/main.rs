mod ask;
mod columns;
mod even;
mod front;
mod grid;
mod label;
mod list;
mod notice;
mod pane;
mod preview;
mod row;
mod sheet;
mod side;
mod swatch;
mod tile;
mod values;
mod window;

use std::cell::RefCell;
use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::process::Command;
use std::rc::Rc;

use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gio, glib};
use solanum_common::{log, look, words};
use themes_core::{store, systemd};

use window::Window;

const ID: &str = "org.solanumos.Themes";
const USAGE: &str = "usage: solanum-theme-gtk [THEME]";
const FAILED: i32 = 1;
const REFUSED: i32 = 2;
const READERS: &str = "GTK_A11Y";
const BUS_WAIT: i32 = 3000;

thread_local! {
    static OPEN: RefCell<Option<Rc<Window>>> = const { RefCell::new(None) };
}

fn open() -> Option<Rc<Window>> {
    OPEN.with(|open| open.borrow().clone())
}

fn readers_bus() -> bool {
    let bus = gio::bus_get_sync(gio::BusType::Session, gio::Cancellable::NONE);
    let name = "org.a11y.Bus";
    bus.is_ok_and(|bus| {
        bus.call_sync(
            Some(name),
            "/org/a11y/bus",
            name,
            "GetAddress",
            None,
            None,
            gio::DBusCallFlags::NONE,
            BUS_WAIT,
            gio::Cancellable::NONE,
        )
        .is_ok()
    })
}

fn without_readers() {
    if std::env::var_os(READERS).is_some() || readers_bus() {
        return;
    }
    let again = std::env::current_exe().map(|program| {
        Command::new(program)
            .args(std::env::args_os().skip(1))
            .env(READERS, "none")
            .exec()
    });
    log::warn(format_args!(
        "there's no accessibility bus, and Themes couldn't start without one: {}",
        again.unwrap_or_else(|error| error)
    ));
}

fn named(args: &[OsString]) -> Result<Option<String>, &'static str> {
    match args.get(1..).unwrap_or_default() {
        [] => Ok(None),
        [name] if !name.to_string_lossy().starts_with('-') => {
            Ok(Some(store::slug(&name.to_string_lossy())))
        }
        _ => Err(USAGE),
    }
}

fn show(app: &gtk::Application, name: Option<String>) -> i32 {
    let before = open();
    let Some(window) = before.clone().or_else(|| Window::open(app)) else {
        return FAILED;
    };
    OPEN.with(|open| open.replace(Some(window.clone())));
    window.come(name);
    if before.is_some() {
        front::come();
    }
    0
}

fn main() -> glib::ExitCode {
    systemd::take();
    log::start("solanum-theme-gtk");
    words::start("solanum-themes");
    let args: Vec<OsString> = std::env::args_os().collect();
    if let Err(usage) = named(&args) {
        eprintln!("{usage}");
        return glib::ExitCode::from(REFUSED);
    }
    without_readers();
    glib::set_prgname(Some(ID));
    let app = gtk::Application::builder()
        .application_id(ID)
        .flags(gio::ApplicationFlags::HANDLES_COMMAND_LINE)
        .build();
    look::start(&app, "themes");
    app.connect_command_line(|app, line| show(app, named(&line.arguments()).unwrap_or_default()));
    app.connect_shutdown(|_| OPEN.with(|open| drop(open.take())));
    app.run()
}
