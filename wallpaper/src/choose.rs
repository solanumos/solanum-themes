use std::io::{self, Write};
use std::os::unix::ffi::OsStrExt;
use std::process::ExitCode;

use solanum_common::look::{self, gtk};
use solanum_common::words::t;

use gtk::prelude::*;
use gtk::{gio, glib};

const ID: &str = "org.solanumos.Wallpaper.Choose";
const KINDS: [&str; 3] = ["image/jpeg", "image/png", "image/webp"];

fn print(files: &gio::ListModel) {
    let mut out = io::stdout().lock();
    for file in files.iter::<gio::File>().flatten() {
        if let Some(path) = file.path() {
            let _ = out.write_all(path.as_os_str().as_bytes());
            let _ = out.write_all(&[0]);
        }
    }
    let _ = out.flush();
}

pub fn run() -> ExitCode {
    let app = gtk::Application::builder()
        .application_id(ID)
        .flags(gio::ApplicationFlags::NON_UNIQUE)
        .build();
    look::start(&app, "wallpaper");
    app.connect_activate(|app| {
        let held = app.hold();
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&t("Pictures", &[])));
        for kind in KINDS {
            filter.add_mime_type(kind);
        }
        let filters = gio::ListStore::new::<gtk::FileFilter>();
        filters.append(&filter);
        let dialog = gtk::FileDialog::builder()
            .title(t("Add pictures to your wallpapers", &[]))
            .modal(true)
            .filters(&filters)
            .default_filter(&filter)
            .build();
        dialog.open_multiple(
            None::<&gtk::Window>,
            None::<&gio::Cancellable>,
            move |chosen| {
                if let Ok(files) = chosen {
                    print(&files);
                }
                drop(held);
            },
        );
    });
    if app.run_with_args::<&str>(&[]) == glib::ExitCode::SUCCESS {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}
