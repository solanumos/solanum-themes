use std::fs::{self, File};
use std::io;
use std::os::fd::AsRawFd;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use solanum_common::run::Limit;
use solanum_common::words::t;
use solanum_common::{fs as atomic, paths};

use crate::apps::installed;
use crate::jsonc;
use crate::store;
use crate::toolkits::{config, yours};

const TEMPLATE: &str = include_str!("vscode.json");
const KEY: &str = "workbench.colorTheme";
const PREFIX: &str = "Solanum ";
const DATE: u16 = (40 << 9) | (1 << 5) | 1;
const MANIFEST: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<PackageManifest Version="2.0.0" xmlns="http://schemas.microsoft.com/developer/vsx-schema/2011">
  <Metadata>
    <Identity Language="en-US" Id="themes" Version="VERSION" Publisher="solanum"/>
    <DisplayName>Solanum themes</DisplayName>
    <Description xml:space="preserve">The colours of every Solanum theme</Description>
    <Categories>Themes</Categories>
    <Properties>
      <Property Id="Microsoft.VisualStudio.Code.Engine" Value="^1.70.0"/>
    </Properties>
  </Metadata>
  <Installation>
    <InstallationTarget Id="Microsoft.VisualStudio.Code"/>
  </Installation>
  <Dependencies/>
  <Assets>
    <Asset Type="Microsoft.VisualStudio.Code.Manifest" Path="extension/package.json" Addressable="true"/>
  </Assets>
</PackageManifest>
"#;
const TYPES: &str = r#"<?xml version="1.0" encoding="utf-8"?>
<Types xmlns="http://schemas.openxmlformats.org/package/2006/content-types">
  <Default Extension=".json" ContentType="application/json"/>
  <Default Extension=".vsixmanifest" ContentType="text/xml"/>
</Types>
"#;

struct Editor {
    command: &'static str,
    settings: &'static str,
    extensions: &'static str,
}

const EDITORS: [Editor; 2] = [
    Editor {
        command: "code",
        settings: "Code/User/settings.json",
        extensions: ".vscode/extensions",
    },
    Editor {
        command: "codium",
        settings: "VSCodium/User/settings.json",
        extensions: ".vscode-oss/extensions",
    },
];

impl Editor {
    fn holds(&self) -> bool {
        fs::read_dir(paths::home().join(self.extensions)).is_ok_and(|entries| {
            entries.flatten().any(|entry| {
                entry
                    .file_name()
                    .to_string_lossy()
                    .starts_with("solanum.themes-")
            })
        })
    }
}

struct Made {
    label: String,
    dark: bool,
    file: String,
    data: String,
}

impl Made {
    fn ui(&self) -> &'static str {
        if self.dark { "vs-dark" } else { "vs" }
    }
}

fn label(name: &str) -> String {
    let pretty = store::pretty(name);
    let unique = name
        .strip_prefix("solanum-")
        .is_some_and(|rest| store::folder(rest).is_none());
    if unique {
        pretty
    } else {
        format!("{PREFIX}{pretty}")
    }
}

fn editors() -> Vec<&'static Editor> {
    EDITORS
        .iter()
        .filter(|editor| installed(editor.command))
        .collect()
}

fn made() -> (Vec<Made>, Vec<String>) {
    let mut found = Vec::new();
    let mut problems = Vec::new();
    for name in store::names() {
        let filled = store::load(&name).and_then(|theme| {
            let data = theme.fill(TEMPLATE).map_err(|error| error.to_string())?;
            serde_json::from_str::<Value>(&data).map_err(|error| error.to_string())?;
            Ok((theme.value("mode") != Some("light"), data))
        });
        match filled {
            Ok((dark, data)) => found.push(Made {
                label: label(&name),
                dark,
                file: format!("{name}.json"),
                data,
            }),
            Err(error) => problems.push(t(
                "%s is left out of VS Code's themes: %s",
                &[&store::pretty(&name), &error],
            )),
        }
    }
    (found, problems)
}

fn sum(themes: &[Made]) -> String {
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    for theme in themes {
        for part in [&theme.label, theme.ui(), &theme.file, &theme.data] {
            for byte in part.bytes().chain([0]) {
                hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
            }
        }
    }
    format!("{hash:016x}")
}

fn described(version: &str, themes: &[Made]) -> String {
    let listed: Vec<Value> = themes
        .iter()
        .map(|theme| {
            json!({
                "label": theme.label,
                "uiTheme": theme.ui(),
                "path": format!("./themes/{}", theme.file),
            })
        })
        .collect();
    let described = json!({
        "name": "themes",
        "displayName": "Solanum themes",
        "description": "The colours of every Solanum theme",
        "publisher": "solanum",
        "version": version,
        "engines": { "vscode": "^1.70.0" },
        "categories": ["Themes"],
        "contributes": { "themes": listed },
    });
    serde_json::to_string_pretty(&described).unwrap_or_default()
}

fn crc(data: &[u8]) -> u32 {
    let mut crc = !0u32;
    for &byte in data {
        crc ^= u32::from(byte);
        for _ in 0..8 {
            crc = (crc >> 1) ^ (0xEDB8_8320 & 0u32.wrapping_sub(crc & 1));
        }
    }
    !crc
}

fn zipped(files: &[(String, Vec<u8>)]) -> Option<Vec<u8>> {
    let mut out = Vec::new();
    let mut central = Vec::new();
    for (name, data) in files {
        let offset = u32::try_from(out.len()).ok()?;
        let size = u32::try_from(data.len()).ok()?;
        let length = u16::try_from(name.len()).ok()?;
        let sum = crc(data);
        let entry = |out: &mut Vec<u8>| {
            for half in [20, 0, 0, 0, DATE] {
                out.extend(half.to_le_bytes());
            }
            for word in [sum, size, size] {
                out.extend(word.to_le_bytes());
            }
            out.extend(length.to_le_bytes());
            out.extend(0u16.to_le_bytes());
        };
        out.extend(0x0403_4b50u32.to_le_bytes());
        entry(&mut out);
        out.extend(name.as_bytes());
        out.extend(data);
        central.extend(0x0201_4b50u32.to_le_bytes());
        central.extend(20u16.to_le_bytes());
        entry(&mut central);
        for half in [0u16, 0, 0] {
            central.extend(half.to_le_bytes());
        }
        for word in [0u32, offset] {
            central.extend(word.to_le_bytes());
        }
        central.extend(name.as_bytes());
    }
    let start = u32::try_from(out.len()).ok()?;
    let count = u16::try_from(files.len()).ok()?;
    let length = u32::try_from(central.len()).ok()?;
    out.extend(&central);
    out.extend(0x0605_4b50u32.to_le_bytes());
    for half in [0, 0, count, count] {
        out.extend(half.to_le_bytes());
    }
    for word in [length, start] {
        out.extend(word.to_le_bytes());
    }
    out.extend(0u16.to_le_bytes());
    Some(out)
}

fn vsix(themes: &[Made]) -> io::Result<Vec<u8>> {
    let seconds = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |time| time.as_secs());
    let version = format!("1.0.{seconds}");
    let mut files = vec![
        ("[Content_Types].xml".to_string(), TYPES.as_bytes().to_vec()),
        (
            "extension.vsixmanifest".to_string(),
            MANIFEST.replace("VERSION", &version).into_bytes(),
        ),
        (
            "extension/package.json".to_string(),
            described(&version, themes).into_bytes(),
        ),
    ];
    files.extend(themes.iter().map(|theme| {
        (
            format!("extension/themes/{}", theme.file),
            theme.data.clone().into_bytes(),
        )
    }));
    zipped(&files).ok_or_else(|| {
        io::Error::new(
            io::ErrorKind::InvalidData,
            t("the extension is too big", &[]),
        )
    })
}

fn place() -> PathBuf {
    paths::state().join("editors")
}

fn lock(folder: &Path) -> io::Result<File> {
    fs::create_dir_all(folder)?;
    let file = File::options()
        .create(true)
        .append(true)
        .open(folder.join(".lock"))?;
    if unsafe { libc::flock(file.as_raw_fd(), libc::LOCK_EX) } != 0 {
        return Err(io::Error::last_os_error());
    }
    Ok(file)
}

fn marked(path: &Path, sum: &str) -> bool {
    atomic::read_text(path, 64).is_ok_and(|have| have.trim() == sum)
}

pub fn refresh() -> Vec<String> {
    let editors = editors();
    if editors.is_empty() {
        return Vec::new();
    }
    let folder = place();
    let _held = match lock(&folder) {
        Ok(file) => file,
        Err(error) => return vec![t("VS Code's themes can't be made: %s", &[&error])],
    };
    let (themes, mut problems) = made();
    if themes.is_empty() {
        return problems;
    }
    let sum = sum(&themes);
    let pack = folder.join("solanum-themes.vsix");
    let stamp = folder.join("vsix.sum");
    if !(pack.is_file() && marked(&stamp, &sum)) {
        let written = vsix(&themes)
            .and_then(|data| atomic::write(&pack, &data))
            .and_then(|()| atomic::write(&stamp, format!("{sum}\n").as_bytes()));
        if let Err(error) = written {
            problems.push(t("%s can't be written: %s", &[&pack.display(), &error]));
            return problems;
        }
    }
    let file = pack.to_string_lossy();
    for editor in editors {
        let mark = folder.join(format!("{}.sum", editor.command));
        let wanted = if editor.holds() {
            !marked(&mark, &sum)
        } else {
            !mark.exists()
        };
        if !wanted {
            continue;
        }
        let asked = ["--install-extension", file.as_ref(), "--force"];
        let taken = Limit::secs(60)
            .capture(editor.command, &asked)
            .is_ok_and(|output| output.ok());
        if !taken {
            problems.push(t("%s didn't take the Solanum themes", &[&editor.command]));
        } else if let Err(error) = atomic::write(&mark, format!("{sum}\n").as_bytes()) {
            problems.push(t("%s can't be written: %s", &[&mark.display(), &error]));
        }
    }
    problems
}

fn quoted(text: &str) -> String {
    serde_json::to_string(text).unwrap_or_default()
}

fn chosen(text: &str, label: &str) -> Option<String> {
    let pair = format!("{}: {}", quoted(KEY), quoted(label));
    if text.trim().is_empty() {
        return Some(format!("{{\n    {pair}\n}}\n"));
    }
    let (open, found) = jsonc::members(text)?;
    let Some(member) = found.iter().rev().find(|member| member.name == KEY) else {
        let line = jsonc::line(text);
        let end = if found.is_empty() { line } else { "," };
        return Some(format!(
            "{}{line}    {pair}{end}{}",
            &text[..=open],
            &text[open + 1..]
        ));
    };
    let value = member.text.as_deref()?;
    let ours = value.is_empty() || value.starts_with(PREFIX);
    (ours && value != label).then(|| {
        format!(
            "{}{}{}",
            &text[..member.start],
            quoted(label),
            &text[member.end..]
        )
    })
}

pub fn settings(name: &str) -> Vec<String> {
    let label = label(name);
    let mut problems = Vec::new();
    for editor in editors() {
        let path = config().join(editor.settings);
        let text = match yours(&path) {
            Ok(text) => text,
            Err(problem) => {
                problems.push(problem);
                continue;
            }
        };
        let (bom, body) = text
            .strip_prefix('\u{feff}')
            .map_or(("", text.as_str()), |body| ("\u{feff}", body));
        if !body.trim().is_empty() && jsonc::members(body).is_none() {
            let only = jsonc::skip(body.as_bytes(), 0) == body.len();
            let why = if only {
                "holds only comments"
            } else {
                "isn't JSON of an object"
            };
            problems.push(t("%s %s, so it's left as it is", &[&path.display(), &why]));
            continue;
        }
        let Some(changed) = chosen(body, &label) else {
            continue;
        };
        let written = path
            .parent()
            .map_or(Ok(()), fs::create_dir_all)
            .and_then(|()| atomic::write(&path, format!("{bom}{changed}").as_bytes()));
        if let Err(error) = written {
            problems.push(t("%s can't be written: %s", &[&path.display(), &error]));
        }
    }
    problems
}
