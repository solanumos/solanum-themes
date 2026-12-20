use std::path::PathBuf;

use solanum_common::look;
use solanum_common::look::gtk::prelude::*;
use solanum_common::look::gtk::{self, gio, glib};
use solanum_common::paths;
use solanum_common::words::t;
use themes_core::desk::{Asks, Question};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Answer {
    Text(String),
    Over(PathBuf),
}

fn filters() -> gio::ListStore {
    let filters = gio::ListStore::new::<gtk::FileFilter>();
    for (name, pattern) in [("Themes", "*.tar"), ("Every file", "*")] {
        let filter = gtk::FileFilter::new();
        filter.set_name(Some(&t(name, &[])));
        filter.add_pattern(pattern);
        filters.append(&filter);
    }
    filters
}

fn file(
    window: &gtk::ApplicationWindow,
    question: &Question,
    answered: impl FnOnce(Option<PathBuf>) + 'static,
) {
    let dialog = gtk::FileDialog::builder()
        .title(&question.text)
        .initial_folder(&gio::File::for_path(paths::home()))
        .filters(&filters())
        .build();
    let never = gio::Cancellable::NONE;
    let path = move |file: Result<gio::File, glib::Error>| {
        answered(file.ok().and_then(|file| file.path()));
    };
    if question.asks == Asks::SaveTo {
        dialog.set_initial_name(Some(&question.value));
        dialog.save(Some(window), never, path);
    } else {
        dialog.open(Some(window), never, path);
    }
}

pub fn ask(
    window: &gtk::ApplicationWindow,
    question: &Question,
    answered: impl FnOnce(Option<Answer>) + 'static,
) {
    let text = &question.text;
    match question.asks {
        Asks::Name => look::input(window, text, &question.value, move |name| {
            answered(name.map(Answer::Text));
        }),
        Asks::Sure => look::choose(window, text, &[&question.go], move |at| {
            answered(at.map(|_| Answer::Text(String::new())));
        }),
        Asks::OpenFrom => file(window, question, move |path| {
            let path = path.map(|path| path.to_string_lossy().into_owned());
            answered(path.map(Answer::Text));
        }),
        Asks::SaveTo => file(window, question, move |path| {
            answered(path.map(Answer::Over));
        }),
    }
}
