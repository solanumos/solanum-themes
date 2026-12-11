use std::fs;
use std::path::PathBuf;

use solanum_common::theme::{Colour, palette};
use solanum_common::words::t;
use solanum_common::{fs as atomic, paths};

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
