use std::io;
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, Sender};
use std::thread::{self, JoinHandle};

use solanum_common::log;
use solanum_common::theme::{Colour, Theme};
use solanum_common::words::t;

use crate::draft::Draft;
use crate::installed::Installed;
use crate::shelf::Shelf;
use crate::{login, own, pack, store, switch};

#[derive(Clone, Debug)]
pub enum Ask {
    Read,
    Save(String, Box<Draft>),
    Copy(String, String, Theme),
    Make(String, [Colour; 3]),
    Apply(String),
    Export(String, PathBuf, bool),
    Import(PathBuf, Option<String>),
    Remove(String),
    Login(bool),
}

#[derive(Clone, Debug)]
pub enum Done {
    Saved(String, bool),
    Copied(String, String),
    Made(String, [Colour; 3]),
    Imported(String, Vec<String>),
    Taken(PathBuf, String, String),
    Applied(String, Vec<String>),
    Wrote(String, PathBuf),
    Removed(String),
    Login(bool),
}

#[derive(Clone, Debug)]
pub enum Told {
    Shelf(Shelf),
    Installed(Installed),
    Done(Result<Done, String>),
    Rest,
}

pub struct Model {
    asks: Option<Sender<Ask>>,
    thread: Option<JoinHandle<()>>,
}

fn apply(name: String) -> Result<Done, String> {
    let problems = crate::set(&name, &|text| log::info(text))?;
    let current = switch::current();
    if current != name {
        let (label, current) = (store::pretty(&name), store::pretty(&current));
        return Err(t("%s gave way to %s, set after it", &[&label, &current]));
    }
    Ok(Done::Applied(name, problems))
}

fn save(name: &str, mut draft: Draft) -> Result<bool, String> {
    let file = store::read(name)?;
    let moved = !draft.stands_on(&file);
    if moved {
        draft.over(&file)?;
    }
    own::keep(name, draft.file()).map(|()| moved)
}

fn there(from: &Path) -> Option<(String, String)> {
    let name = pack::named(from).filter(|name| store::valid(name))?;
    let why = own::fresh(&name).err()?;
    Some((name, why))
}

fn import(from: PathBuf, word: Option<String>) -> Result<Done, String> {
    let there = word.is_none().then(|| there(&from)).flatten();
    if let Some((name, why)) = there {
        return Ok(Done::Taken(from, name, why));
    }
    pack::import(&from, word.as_deref()).map(|taken| Done::Imported(taken.name, taken.left))
}

impl Ask {
    fn work(self) -> Option<Result<Done, String>> {
        Some(match self {
            Ask::Read => return None,
            Ask::Save(name, draft) => save(&name, *draft).map(|moved| Done::Saved(name, moved)),
            Ask::Copy(from, word, theme) => {
                own::copied(&from, &word, &theme).map(|name| Done::Copied(from, name))
            }
            Ask::Make(word, colours) => {
                own::created(&word, colours).map(|name| Done::Made(name, colours))
            }
            Ask::Apply(name) => apply(name),
            Ask::Export(name, to, over) => {
                pack::export(&name, &to, over).map(|to| Done::Wrote(store::pretty(&name), to))
            }
            Ask::Import(from, word) => import(from, word),
            Ask::Remove(name) => own::remove(&name).map(|_| Done::Removed(name)),
            Ask::Login(on) => login::set(on).map(|()| Done::Login(on)),
        })
    }
}

impl Model {
    pub fn start(tell: impl Fn(Told) + Send + 'static) -> io::Result<Model> {
        let (asks, asked) = mpsc::channel::<Ask>();
        let thread = thread::Builder::new()
            .name(String::from("themes"))
            .spawn(move || {
                tell(Told::Shelf(Shelf::read()));
                tell(Told::Installed(Installed::read()));
                for ask in asked {
                    let done = ask.work();
                    tell(Told::Shelf(Shelf::read()));
                    if let Some(done) = done {
                        tell(Told::Done(done));
                        tell(Told::Rest);
                    }
                }
            })?;
        Ok(Model {
            asks: Some(asks),
            thread: Some(thread),
        })
    }

    pub fn ask(&self, ask: Ask) {
        let sent = self.asks.as_ref().map(|asks| asks.send(ask));
        if !matches!(sent, Some(Ok(()))) {
            log::warn(t("The themes' own thread has ended", &[]));
        }
    }
}

impl Drop for Model {
    fn drop(&mut self) {
        self.asks.take();
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}
