use std::fs;
use std::io;
use std::path::Path;

use solanum_common::theme::{Colour, Theme, palette};
use solanum_common::words::t;
use solanum_common::{fs as atomic, paths};

use crate::pack::Folder;
use crate::palette::KEYS;
use crate::{pack, store, switch};

pub fn colour(word: &str) -> Option<Colour> {
    Colour::parse(&format!("#{}", word.strip_prefix('#').unwrap_or(word)))
}

pub fn three(words: &[&str]) -> Option<[Colour; 3]> {
    match words {
        [one, two, three] => Some([colour(one)?, colour(two)?, colour(three)?]),
        _ => None,
    }
}

pub fn fresh(word: &str) -> Result<String, String> {
    let name = store::slug(word);
    if !store::valid(&name) {
        return Err(t(
            "%s can't name a theme; use the letters a to z, digits and dashes",
            &[&word],
        ));
    }
    let taken = store::folders()
        .iter()
        .any(|folder| folder.join(&name).symlink_metadata().is_ok());
    if taken {
        return Err(t(
            "a theme named %s is already there; pick another name",
            &[&store::pretty(&name)],
        ));
    }
    Ok(name)
}

fn unwritten(name: &str, error: &io::Error) -> String {
    let folder = paths::yours("themes").join(name);
    t("%s can't be written: %s", &[&folder.display(), error])
}

fn save(name: &str, text: &str) -> Result<(), String> {
    let file = paths::yours("themes").join(name).join("theme.toml");
    atomic::write(&file, text.as_bytes()).map_err(|error| unwritten(name, &error))
}

fn begun(name: &str, text: &str) -> Result<Folder, String> {
    let folder = Folder::begin().map_err(|error| unwritten(name, &error))?;
    atomic::write(&folder.path().join("theme.toml"), text.as_bytes())
        .map_err(|error| unwritten(name, &error))?;
    Ok(folder)
}

fn settled(name: String, folder: Folder) -> Result<String, String> {
    folder
        .settle(&name)
        .map_err(|error| unwritten(&name, &error))?;
    Ok(name)
}

pub fn made(name: &str) -> String {
    let folder = paths::yours("themes").join(name);
    t("Made %s in %s", &[&store::pretty(name), &folder.display()])
}

pub fn created(word: &str, [background, text, accent]: [Colour; 3]) -> Result<String, String> {
    let name = fresh(word)?;
    let theme = palette(background, text, accent);
    let folder = begun(&name, &store::written(&theme, &[]))?;
    settled(name, folder)
}

pub fn make(word: &str, colours: [Colour; 3]) -> Result<String, String> {
    created(word, colours).map(|name| made(&name))
}

pub fn changes<'a>(words: &[&'a str]) -> Result<Vec<(&'a str, Colour)>, String> {
    let mut found = Vec::new();
    for word in words {
        let change = word.split_once('=').and_then(|(key, value)| {
            let key = KEYS.iter().copied().find(|each| *each == key)?;
            Some((key, colour(value)?))
        });
        let Some(change) = change else {
            return Err(t("%s isn't a change like accent=#FF8800", &[word]));
        };
        found.push(change);
    }
    Ok(found)
}

pub fn changed(source: &Theme, changes: &[(&str, Colour)]) -> Result<Theme, String> {
    let given = |key: &str| {
        changes
            .iter()
            .rev()
            .find(|(each, _)| *each == key)
            .map(|(_, colour)| *colour)
    };
    let before = store::merged(source)?;
    let mut theme = source.clone();
    if let Some(background) = given("bg").filter(|now| now.dark() != before.colour("bg").dark()) {
        let other = if background.dark() {
            Colour::WHITE
        } else {
            Colour::BLACK
        };
        let foreground = given("fg").unwrap_or(other);
        let accent =
            given("accent").unwrap_or_else(|| before.colour("accent").readable(background, 3.0));
        let made = palette(background, foreground, accent);
        theme = Theme::parse(&store::written(&made, &[])).map_err(|error| error.to_string())?;
        for key in source.keys() {
            let value = source.value(key).unwrap_or("");
            if !matches!(key, "mode" | "theme_type") && Colour::parse(value).is_none() {
                theme.set(key, value).map_err(|error| error.to_string())?;
            }
        }
    }
    for (key, colour) in changes {
        theme
            .set(key, &colour.to_string())
            .map_err(|error| error.to_string())?;
    }
    store::merged(&theme)?;
    Ok(theme)
}

fn picture(from: &Path, into: &Path) -> io::Result<()> {
    let file = match from.canonicalize() {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        file => file?,
    };
    if file.starts_with(paths::package("themes")) {
        return atomic::link(&file, into);
    }
    if file.is_file() {
        fs::copy(&file, into)?;
    }
    Ok(())
}

fn pictures(from: &Path, into: &Path) -> io::Result<()> {
    let preview = from.join("preview.jpg");
    if preview.is_file() {
        picture(&preview, &into.join("preview.jpg"))?;
    }
    let Ok(entries) = fs::read_dir(from.join("backgrounds")) else {
        return Ok(());
    };
    fs::create_dir_all(into.join("backgrounds"))?;
    for entry in entries.flatten() {
        picture(
            &entry.path(),
            &into.join("backgrounds").join(entry.file_name()),
        )?;
    }
    Ok(())
}

pub fn yours(name: &str) -> bool {
    let own = paths::yours("themes").join(name);
    store::folder(name).as_deref() == Some(own.as_path())
}

fn extras(from: &Path, into: &Path) -> io::Result<()> {
    for file in pack::EXTRAS {
        let extra = from.join(file);
        if extra.is_file() {
            fs::copy(extra, into.join(file))?;
        }
    }
    Ok(())
}

pub fn copied(from: &str, word: &str, theme: &Theme) -> Result<String, String> {
    let name = fresh(word)?;
    let same = store::read(from).is_ok_and(|source| source.colour("bg") == theme.colour("bg"));
    let folder = begun(&name, &theme.to_string())?;
    if let Some(source) = store::folder(from) {
        if same {
            extras(&source, folder.path()).map_err(|error| unwritten(&name, &error))?;
        }
        pictures(&source, folder.path())
            .map_err(|error| t("the pictures can't be linked: %s", &[&error]))?;
    }
    settled(name, folder)
}

pub fn copy(from: &str, word: &str, words: &[&str]) -> Result<String, String> {
    let from = store::slug(from);
    let theme = changed(&store::read(&from)?, &changes(words)?)?;
    copied(&from, word, &theme).map(|name| made(&name))
}

fn mine(name: &str) -> Result<(), String> {
    if yours(name) {
        return Ok(());
    }
    let text = "%s isn't a theme of your own; make your own copy first: solanum-theme copy %s NAME";
    Err(t(text, &[&store::pretty(name), &name]))
}

fn noted(name: &str) -> Result<(), String> {
    let file = paths::yours("themes").join(name).join("theme.toml");
    let loses = |text: String| Theme::parse(&text).map_or(true, |old| old.to_string() != text);
    if !fs::read_to_string(&file).is_ok_and(loses) {
        return Ok(());
    }
    fs::copy(&file, file.with_extension("toml.bak"))
        .map(drop)
        .map_err(|error| t("%s can't be written: %s", &[&file.display(), &error]))
}

fn shipped(file: &str, data: &[u8]) -> bool {
    fs::read_dir(paths::package("themes")).is_ok_and(|entries| {
        let mut entries = entries.flatten();
        entries.any(|entry| fs::read(entry.path().join(file)).is_ok_and(|theirs| theirs == data))
    })
}

fn unborrow(name: &str) -> Result<(), String> {
    for file in pack::EXTRAS {
        let extra = paths::yours("themes").join(name).join(file);
        if fs::read(&extra).is_ok_and(|data| shipped(file, &data)) {
            fs::remove_file(&extra)
                .map_err(|error| t("%s can't be written: %s", &[&extra.display(), &error]))?;
        }
    }
    Ok(())
}

pub fn keep(name: &str, theme: &Theme) -> Result<(), String> {
    mine(name)?;
    noted(name)?;
    let moved = store::read(name).is_ok_and(|old| old.colour("bg") != theme.colour("bg"));
    save(name, &theme.to_string())?;
    if moved { unborrow(name) } else { Ok(()) }
}

pub fn change(word: &str, words: &[&str]) -> Result<String, String> {
    let name = store::slug(word);
    mine(&name)?;
    let theme = changed(&store::read(&name)?, &changes(words)?)?;
    keep(&name, &theme)?;
    Ok(t("Changed %s", &[&store::pretty(&name)]))
}

pub fn remove(word: &str) -> Result<String, String> {
    let name = store::slug(word);
    let label = store::pretty(&name);
    if store::folder(&name).is_none() {
        return Err(t("there's no theme %s", &[&label]));
    }
    if !yours(&name) {
        return Err(t("%s isn't a theme of your own, so it stays", &[&label]));
    }
    if switch::current() == name {
        return Err(t("%s is in use; set another theme first", &[&label]));
    }
    let folder = paths::yours("themes").join(&name);
    atomic::trash(&folder)
        .map_err(|error| t("%s can't be moved to the Trash: %s", &[&label, &error]))?;
    Ok(t("Moved %s to the Trash", &[&label]))
}
