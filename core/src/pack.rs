use std::fs::{self, DirBuilder, File, Permissions};
use std::io::{self, Read, Write};
use std::os::unix::fs::{DirBuilderExt, OpenOptionsExt, PermissionsExt};
use std::path::{Path, PathBuf};

use solanum_background::pictures;
use solanum_common::fs as atomic;
use solanum_common::paths;
use solanum_common::theme::Theme;
use solanum_common::words::t;
use tar::{Archive, Builder, Entry, EntryType, Header};

use crate::{own, store, switch};

const LARGEST: u64 = 256 << 20;
const PICTURE: u64 = 64 << 20;
const TEXT: u64 = 16 << 10;
const MANY: usize = 100;
const LONGEST: usize = 128;
const SHOWN: usize = 80;
const THEME: &str = "theme.toml";
pub(crate) const EXTRAS: [&str; 2] = ["btop.theme", "chromium.theme"];
const PREVIEW: &str = "preview.jpg";
const PICTURES: &str = "backgrounds";
const TAKING: &str = ".taking-";

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Taken {
    pub name: String,
    pub left: Vec<String>,
}

pub(crate) struct Folder(PathBuf);

impl Folder {
    pub(crate) fn begin() -> io::Result<Folder> {
        let root = paths::yours("themes");
        fs::create_dir_all(&root)?;
        for entry in fs::read_dir(&root)?.flatten() {
            let file = entry.file_name();
            let pid = file.to_str().and_then(|file| file.strip_prefix(TAKING));
            let pid = pid.and_then(|pid| pid.parse().ok());
            if pid.is_some_and(|pid| !switch::alive(pid)) {
                let _ = fs::remove_dir_all(entry.path());
            }
        }
        let folder = root.join(format!("{TAKING}{}", std::process::id()));
        DirBuilder::new().mode(0o700).create(&folder)?;
        Ok(Folder(folder))
    }

    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    pub(crate) fn settle(self, name: &str) -> io::Result<()> {
        fs::set_permissions(&self.0, Permissions::from_mode(0o755))?;
        fs::rename(&self.0, paths::yours("themes").join(name))
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn failed(error: io::Error) -> String {
    error.to_string()
}

fn header(size: u64) -> Header {
    let mut header = Header::new_gnu();
    header.set_entry_type(EntryType::Regular);
    header.set_size(size);
    header.set_mode(0o644);
    header
}

fn fits(file: &str, size: u64) -> Result<u64, String> {
    let most = if [PREVIEW, PICTURES]
        .iter()
        .any(|part| file.starts_with(part))
    {
        PICTURE
    } else {
        TEXT
    };
    if size > most {
        return Err(t("%s is bigger than %d KB", &[&file, &(most >> 10)]));
    }
    Ok(size)
}

fn files(folder: &Path) -> Vec<(String, PathBuf)> {
    let texts = EXTRAS
        .iter()
        .map(|file| (file.to_string(), folder.join(file)));
    let mut files: Vec<(String, PathBuf)> = texts.filter(|(_, path)| path.is_file()).collect();
    let preview = (PREVIEW.to_string(), folder.join(PREVIEW));
    let pictures = pictures::images(&folder.join(PICTURES)).into_iter();
    let pictures = pictures.filter_map(|path| {
        let file = path.file_name()?.to_str()?;
        Some((format!("{PICTURES}/{file}"), path))
    });
    let pictures = std::iter::once(preview).chain(pictures);
    files.extend(pictures.filter(|(_, path)| pictures::kind(path).is_some()));
    files
}

fn pack(name: &str, folder: &Path, into: File) -> Result<File, String> {
    let mut into = Builder::new(into);
    let toml = match atomic::read(&folder.join(THEME), TEXT) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            store::read(name)?.to_string().into_bytes()
        }
        read => read.map_err(failed)?,
    };
    let mut put = |file: &str, size: u64, data: &mut dyn Read| {
        let path = format!("{name}/{file}");
        parts(&path)?;
        let mut header = header(fits(file, size)?);
        into.append_data(&mut header, path, data).map_err(failed)
    };
    put(THEME, toml.len() as u64, &mut toml.as_slice())?;
    let files = files(folder);
    if files.len() >= MANY {
        return Err(t("it has more than %d files", &[&MANY]));
    }
    for (file, path) in files {
        let opened = File::open(path).map_err(failed)?;
        let size = opened.metadata().map_err(failed)?.len();
        put(&file, size, &mut opened.take(size))?;
    }
    let mut file = into.into_inner().map_err(failed)?;
    file.flush().map_err(failed)?;
    file.sync_all().map_err(failed)?;
    if file.metadata().map_err(failed)?.len() > LARGEST {
        return Err(t("it's bigger than %d MB", &[&(LARGEST >> 20)]));
    }
    Ok(file)
}

pub fn export(word: &str, to: &Path, over: bool) -> Result<PathBuf, String> {
    let name = store::slug(word);
    store::load(&name)?;
    let folder = store::folder(&name).unwrap_or_default();
    let to = if to.is_dir() {
        to.join(format!("{name}.tar"))
    } else {
        to.to_path_buf()
    };
    if to.symlink_metadata().is_ok() && !(over && to.is_file()) {
        return Err(t("%s is already there", &[&to.display()]));
    }
    let file = to.file_name().unwrap_or_default().to_string_lossy();
    let partial = to.with_file_name(format!(".{file}.{}.part", std::process::id()));
    let written = File::create_new(&partial)
        .map_err(failed)
        .and_then(|file| pack(&name, &folder, file))
        .and_then(|_| fs::rename(&partial, &to).map_err(failed));
    if let Err(error) = written {
        let _ = fs::remove_file(&partial);
        return Err(t("%s can't be written: %s", &[&to.display(), &error]));
    }
    Ok(to)
}

fn shown(path: &str) -> String {
    let short: String = path.chars().take(SHOWN).collect();
    let more = if short.len() < path.len() { "…" } else { "" };
    format!("{}{more}", short.escape_debug())
}

fn odd(path: &str) -> String {
    t("it holds %s, which can't be in a theme", &[&shown(path)])
}

fn parts(path: &str) -> Result<Vec<&str>, String> {
    let fine = |part: &&str| {
        !part.is_empty()
            && !part.starts_with('.')
            && part.len() <= LONGEST
            && !part.chars().any(char::is_control)
    };
    let parts: Vec<&str> = path.split('/').collect();
    if parts.iter().all(fine) && (1..=3).contains(&parts.len()) {
        Ok(parts)
    } else {
        Err(odd(path))
    }
}

fn path(entry: &Entry<impl Read>, long: Option<Vec<u8>>) -> Result<String, String> {
    let name = long.unwrap_or_else(|| entry.path_bytes().into_owned());
    let path =
        String::from_utf8(name).map_err(|error| odd(&String::from_utf8_lossy(error.as_bytes())))?;
    let trimmed = path.strip_suffix('/');
    let trimmed = trimmed.filter(|_| entry.header().entry_type().is_dir());
    Ok(trimmed.map(str::to_string).unwrap_or(path))
}

fn aside(entry: &Entry<impl Read>) -> bool {
    let kind = entry.header().entry_type();
    kind.is_gnu_longname() || kind.is_pax_local_extensions() || kind.is_pax_global_extensions()
}

fn long(entry: &mut Entry<impl Read>) -> Result<Option<Vec<u8>>, String> {
    if entry.size() > TEXT {
        return Err(t("it holds a name that's too long", &[]));
    }
    let kind = entry.header().entry_type();
    if kind.is_pax_global_extensions() {
        return Ok(None);
    }
    if kind.is_gnu_longname() {
        let mut name = Vec::new();
        entry.read_to_end(&mut name).map_err(strange)?;
        if name.last() == Some(&0) {
            name.pop();
        }
        return Ok(Some(name));
    }
    let records = entry.pax_extensions().map_err(strange)?;
    let records = records.into_iter().flatten().flatten();
    let path = records
        .filter(|record| record.key_bytes() == b"path")
        .last();
    Ok(path.map(|record| record.value_bytes().to_vec()))
}

fn walk<R: Read>(
    archive: &mut Archive<R>,
    mut each: impl FnMut(&mut Entry<R>, &str) -> Result<bool, String>,
) -> Result<(), String> {
    let (mut name, mut seen) = (None, 0);
    for entry in archive.entries().map_err(strange)?.raw(true) {
        let mut entry = entry.map_err(strange)?;
        if aside(&entry) {
            name = long(&mut entry)?.or(name);
            continue;
        }
        seen += 1;
        if seen > MANY {
            return Err(t("it holds more than %d files", &[&MANY]));
        }
        let path = path(&entry, name.take())?;
        if !each(&mut entry, &path)? {
            break;
        }
    }
    Ok(())
}

struct Taking {
    folder: Folder,
    from: String,
    left: Vec<String>,
}

impl Taking {
    fn begin() -> io::Result<Taking> {
        Ok(Taking {
            folder: Folder::begin()?,
            from: String::new(),
            left: Vec::new(),
        })
    }

    fn copy(&self, entry: &mut Entry<impl Read>, file: &str) -> Result<(), String> {
        let size = fits(file, entry.size())?;
        let path = self.folder.0.join(file);
        fs::create_dir_all(path.parent().unwrap_or(&path)).map_err(failed)?;
        let mut into = File::create_new(&path).map_err(|error| match error.kind() {
            io::ErrorKind::AlreadyExists => t("it holds %s twice", &[&file]),
            _ => failed(error),
        })?;
        if io::copy(entry, &mut into).map_err(failed)? != size {
            return Err(t("it ends in the middle of %s", &[&file]));
        }
        into.sync_all().map_err(failed)
    }

    fn picture(&self, entry: &mut Entry<impl Read>, file: &str) -> Result<(), String> {
        self.copy(entry, file)?;
        match pictures::kind(&self.folder.0.join(file)) {
            Some(_) => Ok(()),
            None => Err(t("%s in it isn't a picture", &[&file])),
        }
    }

    fn take(&mut self, entry: &mut Entry<impl Read>, path: &str) -> Result<(), String> {
        let kind = entry.header().entry_type();
        if !kind.is_file() && !kind.is_dir() {
            let path = shown(path);
            return Err(t("%s in it is a link or a device, not a file", &[&path]));
        }
        let parts = parts(path)?;
        if self.from.is_empty() {
            self.from = parts[0].to_string();
        }
        if parts[0] != self.from {
            return Err(odd(path));
        }
        match parts[1..] {
            _ if kind.is_dir() => Ok(()),
            [] => Err(t("it holds %s outside the theme's folder", &[&path])),
            [THEME] => self.copy(entry, THEME),
            [file] if EXTRAS.contains(&file) => self.copy(entry, file),
            [PREVIEW] => self.picture(entry, PREVIEW),
            [PICTURES, file] if pictures::named(Path::new(file)) => {
                self.picture(entry, &format!("{PICTURES}/{file}"))
            }
            _ => {
                self.left.push(parts[1..].join("/"));
                Ok(())
            }
        }
    }

    fn text(&self, file: &str) -> Result<Option<String>, String> {
        match atomic::read(&self.folder.0.join(file), TEXT) {
            Ok(data) => String::from_utf8(data)
                .map(Some)
                .map_err(|_| t("%s in it isn't UTF-8", &[&file])),
            Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(None),
            Err(error) => Err(failed(error)),
        }
    }

    fn check(&self) -> Result<(), String> {
        let toml = self.text(THEME)?;
        let toml = toml.ok_or_else(|| t("it holds no %s", &[&THEME]))?;
        let theme = Theme::parse(&toml).map_err(|error| error.to_string())?;
        if theme.value("bg").is_none() || theme.value("fg").is_none() {
            return Err(t("its %s has no background or no text colour", &[&THEME]));
        }
        let theme = store::merged(&theme)?;
        for file in EXTRAS {
            let filled = self.text(file)?.map(|text| theme.fill(&text));
            if let Some(Err(error)) = filled {
                return Err(t("its %s can't be filled: %s", &[&file, &error]));
            }
        }
        Ok(())
    }

    fn finish(self, word: Option<&str>) -> Result<Taken, String> {
        let name = own::fresh(word.unwrap_or(&self.from))?;
        self.folder.settle(&name).map_err(failed)?;
        Ok(Taken {
            name,
            left: self.left,
        })
    }
}

fn open(from: &Path) -> Result<Archive<impl Read>, String> {
    let file = File::options()
        .read(true)
        .custom_flags(libc::O_NONBLOCK)
        .open(from)
        .map_err(failed)?;
    let info = file.metadata().map_err(failed)?;
    if !info.is_file() {
        return Err(t("it isn't a file", &[]));
    }
    if info.len() > LARGEST {
        return Err(t("it's bigger than %d MB", &[&(LARGEST >> 20)]));
    }
    Ok(Archive::new(file.take(LARGEST)))
}

fn strange(_: io::Error) -> String {
    t("it isn't a SolanumOS theme", &[])
}

fn taken(from: &Path, word: Option<&str>) -> Result<Taken, String> {
    let mut archive = open(from)?;
    let mut taking = Taking::begin().map_err(failed)?;
    walk(&mut archive, |entry, path| {
        taking.take(entry, path).map(|()| true)
    })?;
    taking.check()?;
    taking.finish(word)
}

pub fn import(from: &Path, word: Option<&str>) -> Result<Taken, String> {
    let file = from.file_name().unwrap_or(from.as_os_str());
    let file = file.to_string_lossy();
    taken(from, word).map_err(|error| t("%s can't be imported: %s", &[&file, &error]))
}

pub fn named(from: &Path) -> Option<String> {
    let mut name = None;
    let mut archive = open(from).ok()?;
    let first = walk(&mut archive, |entry, path| {
        let parts = parts(path)?;
        if parts.len() > 1 || entry.header().entry_type().is_dir() {
            name = Some(store::slug(parts[0]));
        }
        Ok(false)
    });
    first.ok().and(name)
}
