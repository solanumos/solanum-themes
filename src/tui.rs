mod draw;
mod ink;
mod keys;
mod scene;

use std::io::{self, Stdout};
use std::process::ExitCode;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

use crossterm::event::{self, Event, KeyEventKind};
use ratatui::Terminal;
use ratatui::backend::CrosstermBackend;
use solanum_common::tui::Screen;
use solanum_common::words::t;
use themes_core::desk::{Asks, Desk, Leaves};
use themes_core::login;
use themes_core::model::Told;

const TICK: Duration = Duration::from_millis(100);

struct Typing {
    text: String,
    before: String,
    whole: bool,
}

struct Face {
    screen: Screen,
    terminal: Terminal<CrosstermBackend<Stdout>>,
    desk: Desk,
    told: Receiver<Told>,
    wanted: Option<String>,
    values: bool,
    at: usize,
    top: usize,
    typing: Option<Typing>,
    searching: bool,
    from: Option<String>,
    changed: bool,
    over: bool,
}

impl Face {
    fn open(wanted: Option<String>) -> io::Result<Face> {
        let (send, told) = mpsc::channel();
        let desk = Desk::open(true, move |told| {
            let _ = send.send(told);
        })?;
        crossterm::style::force_color_output(true);
        Ok(Face {
            screen: Screen::start()?,
            terminal: Terminal::new(CrosstermBackend::new(io::stdout()))?,
            desk,
            told,
            wanted,
            values: false,
            at: 0,
            top: 0,
            typing: None,
            searching: false,
            from: None,
            changed: true,
            over: false,
        })
    }

    fn hear(&mut self) {
        while let Ok(told) = self.told.try_recv() {
            let shelf = matches!(told, Told::Shelf(_));
            self.desk.told(told);
            if let Some(name) = self.wanted.take_if(|_| shelf) {
                self.desk.go(&name);
            }
            self.changed = true;
        }
    }

    fn kit<T>(&mut self, ask: impl FnOnce(&mut Screen) -> io::Result<T>) -> io::Result<T> {
        let before = std::mem::replace(&mut self.screen, Screen::start()?);
        std::mem::forget(before);
        let answer = ask(&mut self.screen);
        self.terminal.clear()?;
        self.changed = true;
        answer
    }

    fn leaves(&mut self, leaves: Leaves) {
        self.over = matches!(leaves, Leaves::Now);
        self.changed = true;
    }

    fn ask(&mut self) -> io::Result<()> {
        let Some(question) = self.desk.asked.clone() else {
            return Ok(());
        };
        let (text, value) = (&question.text, &question.value);
        let answer = match question.asks {
            Asks::Sure => {
                let sure = self.kit(|screen| screen.confirm(text, &[], &question.go))?;
                sure.then(String::new)
            }
            Asks::Name => self.kit(|screen| screen.input(text, value))?,
            Asks::SaveTo | Asks::OpenFrom => {
                self.kit(|screen| screen.input(text, &format!("~/{value}")))?
            }
        };
        let leaves = self.desk.answer(answer);
        self.leaves(leaves);
        Ok(())
    }

    fn paint_login(&mut self, on: bool) -> io::Result<()> {
        let title = t("The login screen follows the theme", &[]);
        let done = match login::root(on) {
            Ok(root) => self.kit(|screen| screen.follow_root(&title, root)),
            Err(why) => Err(io::Error::other(why)),
        };
        match done {
            Ok(ending) if ending.ok() => {
                let kept = login::remember(on);
                match kept {
                    Ok(()) => self.desk.painted(on),
                    Err(why) => self.desk.not_painted(why),
                }
            }
            Ok(ending) => {
                let why = login::why(ending.code, ending.to_string());
                self.desk.not_painted(why);
            }
            Err(error) => {
                let why = login::why(None, error.to_string());
                self.desk.not_painted(why);
            }
        }
        self.desk.look_again();
        Ok(())
    }

    fn turn(&mut self) -> io::Result<()> {
        self.hear();
        if std::mem::take(&mut self.changed) {
            self.draw()?;
        }
        if let Some(on) = self.desk.paints() {
            return self.paint_login(on);
        }
        if self.desk.asked.is_some() {
            return self.ask();
        }
        if !event::poll(TICK)? {
            return Ok(());
        }
        match event::read()? {
            Event::Key(key) if key.kind != KeyEventKind::Release => {
                self.changed = true;
                self.key(key)
            }
            Event::Resize(..) => {
                self.changed = true;
                Ok(())
            }
            _ => Ok(()),
        }
    }

    fn run(&mut self) -> io::Result<()> {
        while !self.over && !self.desk.gone() {
            self.turn()?;
        }
        Ok(())
    }
}

pub fn open(wanted: Option<String>) -> ExitCode {
    let done = Face::open(wanted).and_then(|mut face| face.run());
    match done {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            eprintln!("{}", t("The screen didn't work: %s", &[&error]));
            ExitCode::FAILURE
        }
    }
}
