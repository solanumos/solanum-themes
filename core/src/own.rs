use std::fs;
use std::io;
use std::path::{Path, PathBuf};

use solanum_common::theme::{Colour, Theme, palette};
use solanum_common::words::t;
use solanum_common::{fs as atomic, paths};

use crate::palette::KEYS;
use crate::store;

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
            "%s can't name a theme; use letters, digits and dashes",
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

pub fn save(name: &str, text: &str) -> Result<PathBuf, String> {
    let folder = paths::yours("themes").join(name);
    fs::create_dir_all(&folder)
        .and_then(|()| atomic::write(&folder.join("theme.toml"), text.as_bytes()))
        .map_err(|error| t("%s can't be written: %s", &[&folder.display(), &error]))?;
    Ok(folder)
}

pub fn make(word: &str, [background, foreground, accent]: [Colour; 3]) -> Result<String, String> {
    let name = fresh(word)?;
    let theme = palette(background, foreground, accent);
    let folder = save(&name, &store::written(&theme, &[]))?;
    Ok(t(
        "Made %s in %s",
        &[&store::pretty(&name), &folder.display()],
    ))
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
    let file = from.canonicalize()?;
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

pub fn copy(from: &str, word: &str, words: &[&str]) -> Result<String, String> {
    let from = store::slug(from);
    let theme = changed(&store::read(&from)?, &changes(words)?)?;
    let name = fresh(word)?;
    let folder = save(&name, &theme.to_string())?;
    if let Some(source) = store::folder(&from) {
        pictures(&source, &folder)
            .map_err(|error| t("the pictures can't be linked: %s", &[&error]))?;
    }
    Ok(t(
        "Made %s in %s",
        &[&store::pretty(&name), &folder.display()],
    ))
}

pub fn change(word: &str, words: &[&str]) -> Result<String, String> {
    let name = store::slug(word);
    let own = paths::yours("themes").join(&name);
    if store::folder(&name).as_deref() != Some(own.as_path()) {
        let text =
            "%s isn't a theme of your own; make your own copy first: solanum-theme copy %s NAME";
        return Err(t(text, &[&store::pretty(&name), &name]));
    }
    let theme = changed(&store::read(&name)?, &changes(words)?)?;
    save(&name, &theme.to_string())?;
    Ok(t("Changed %s", &[&store::pretty(&name)]))
}
