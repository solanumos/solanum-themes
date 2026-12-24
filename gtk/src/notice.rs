use solanum_common::look::Mark;
use solanum_common::look::gtk;
use solanum_common::look::gtk::pango::EllipsizeMode;
use solanum_common::look::gtk::prelude::*;
use solanum_common::status::Status;
use themes_core::desk::Notice as Said;

const LINES: i32 = 3;

pub struct Notice {
    pub root: gtk::Box,
    mark: Mark,
    words: gtk::Label,
}

impl Notice {
    pub fn new() -> Notice {
        let root = gtk::Box::new(gtk::Orientation::Horizontal, 16);
        root.add_css_class("notice");
        root.set_visible(false);
        let words = gtk::Label::new(None);
        words.set_xalign(0.0);
        words.set_wrap(true);
        words.set_hexpand(true);
        words.set_lines(LINES);
        words.set_ellipsize(EllipsizeMode::End);
        let mark = Mark::new(Status::NotRun);
        mark.widget().set_valign(gtk::Align::Center);
        root.append(mark.widget());
        root.append(&words);
        Notice { root, mark, words }
    }

    pub fn show(&self, said: Option<&Said>) {
        self.root.set_visible(said.is_some());
        let Some(Said { status, text }) = said else {
            self.words.set_text("");
            return;
        };
        self.mark.set(*status);
        match status {
            Status::Fail => self.root.add_css_class("inverted"),
            _ => self.root.remove_css_class("inverted"),
        }
        if self.words.text() != *text {
            self.words.set_text(text);
            self.words.set_tooltip_text(Some(text));
            self.root
                .announce(text, gtk::AccessibleAnnouncementPriority::High);
        }
    }
}
