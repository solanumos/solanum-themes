use solanum_common::paths;
use solanum_common::theme::Theme;

use crate::{login, own, store, switch};

#[derive(Clone, Debug)]
pub struct Entry {
    pub name: String,
    pub label: String,
    pub yours: bool,
    pub file: Theme,
    pub shown: Theme,
    pub wrong: Option<String>,
}

#[derive(Clone, Debug, Default)]
pub struct Shelf {
    pub entries: Vec<Entry>,
    pub current: String,
    pub stale: bool,
    pub login: Option<bool>,
}

const GROUPS: [&str; 3] = ["Yours", "Dark", "Light"];
const HOUSE: &str = "solanum-";

fn bare(name: &str, why: String) -> String {
    match store::folder(name) {
        Some(folder) => why.replace(&format!("{}/", folder.display()), ""),
        None => why,
    }
}

impl Entry {
    fn read(name: String) -> Entry {
        let read = store::read(&name)
            .and_then(|file| store::merged(&file).map(|shown| (file, shown, None)));
        let (file, shown, wrong) =
            read.unwrap_or_else(|why| (Theme::default(), Theme::default(), Some(bare(&name, why))));
        Entry {
            label: store::pretty(&name),
            yours: own::yours(&name),
            name,
            file,
            shown,
            wrong,
        }
    }

    pub fn group(&self) -> &'static str {
        let [yours, dark, light] = GROUPS;
        match self.shown.value("mode") {
            _ if self.yours => yours,
            Some("light") => light,
            _ => dark,
        }
    }

    fn house(&self) -> bool {
        !self.yours && self.name.starts_with(HOUSE)
    }

    fn stale(&self) -> bool {
        let same = |worn: Theme| worn.to_string() == self.shown.to_string();
        self.wrong.is_none() && !switch::worn().is_none_or(same)
    }

    pub fn place(&self) -> String {
        let folder = store::folder(&self.name).unwrap_or_default();
        match folder.strip_prefix(paths::home()) {
            Ok(rest) => format!("~/{}", rest.display()),
            Err(_) => folder.display().to_string(),
        }
    }
}

impl Shelf {
    pub fn read() -> Shelf {
        let mut entries: Vec<Entry> = store::names().into_iter().map(Entry::read).collect();
        entries.sort_by_key(|entry| {
            let group = GROUPS.iter().position(|group| *group == entry.group());
            (group, !entry.house())
        });
        let current = switch::current();
        let on = entries.iter().find(|entry| entry.name == current);
        Shelf {
            stale: on.is_some_and(Entry::stale),
            current,
            login: login::here().then(login::follows),
            entries,
        }
    }

    pub fn find(&self, name: &str) -> Option<&Entry> {
        self.entries.iter().find(|entry| entry.name == name)
    }
}
