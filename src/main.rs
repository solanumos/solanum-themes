mod tui;

use std::env;
use std::io::{IsTerminal, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode};

use solanum_common::log;
use solanum_common::tui::usable;
use solanum_common::words::{self, t};
use themes_core::{login, own, pack, palette, store, switch, systemd};

const USAGE: &str = "Usage: solanum-theme [--tui [THEME]]
       solanum-theme set THEME
       solanum-theme list
       solanum-theme current
       solanum-theme make NAME BACKGROUND FOREGROUND ACCENT
       solanum-theme copy THEME NAME [KEY=#RRGGBB...]
       solanum-theme change NAME KEY=#RRGGBB...
       solanum-theme remove NAME
       solanum-theme export THEME FILE
       solanum-theme import FILE [NAME]
       solanum-theme palette THEME [KEY=#RRGGBB...]
       solanum-theme palette BACKGROUND FOREGROUND ACCENT
       solanum-theme follow
       solanum-theme login-screen [yes|no]

With no words it opens the themes in their window, or in the terminal when
there's no desktop; --tui opens them in the terminal either way. There you try
a theme's colours, faces and sizes on a drawn desktop, and change your own. In
the window Enter applies a theme and Space changes it; ? shows every key.

set gives every program the theme's colours; when several switches wait, only
the last one asked for runs. list names every theme: Solanum's, the ones
installed with it and yours in ~/.config/solanum/themes. current names the
theme in use. make makes a theme of your own from three colours like #RRGGBB:
the rest are worked out, and dark or light follows from the background. copy
makes your own copy of a theme with any colours changed, and change changes
one of yours, set again if it's in use. KEY is bg, fg, fg-2, raise, line, dim,
accent or color0 to color15. palette prints a theme's colours as JSON, each
with its contrast, and the fixes that would make faint text readable. follow,
at login and when a package brings new templates, finishes a switch that was
cut short, fills the theme again for templates that changed and gives the
theme to Zed, VS Code and VSCodium unless editors=no, which leaves them as
they are, and to Firefox and closed Chromium, Chrome, Brave and Helium
profiles unless browsers=no, both in ~/.config/solanum/themes/follow.conf.
After a switch, follow runs apart, so set doesn't wait for it. Neovim follows
through LazyVim, or with colorscheme solanum in a config of your own. VS Code
and VSCodium follow through one extension, Solanum themes, unless you picked a
theme of your own in them; uninstall the extension and it isn't put back.

remove moves a theme of yours to the Trash, unless it's in use. export puts a
theme's folder in one file, and import takes such a file in as one of yours,
once it's checked: it holds a theme.toml with good values, pictures and
nothing that leads out of its folder. login-screen yes gives the login screen
your theme's colours and faces, now and each time you set a theme, and asks
for an administrator's password each time; no puts its own back.";
const WINDOW: &str = "/usr/bin/solanum-theme-gtk";

fn show(text: &str) -> ExitCode {
    let _ = std::io::stdout().write_all(text.as_bytes());
    ExitCode::SUCCESS
}

fn list() -> ExitCode {
    let mut out = String::new();
    for name in store::names() {
        out.push_str(&store::pretty(&name));
        out.push('\n');
    }
    show(&out)
}

fn failed(error: &str) -> ExitCode {
    eprintln!("{error}");
    ExitCode::FAILURE
}

fn palette(words: &[&str]) -> ExitCode {
    if let Some([background, foreground, accent]) = own::three(words) {
        let theme = solanum_common::theme::palette(background, foreground, accent);
        return show(&palette::json("", &theme));
    }
    let [word, rest @ ..] = words else {
        return failed(USAGE);
    };
    let name = store::slug(word);
    let theme = store::read(&name)
        .and_then(|source| own::changed(&source, &own::changes(rest)?))
        .and_then(|theme| store::merged(&theme));
    match theme {
        Ok(theme) => show(&palette::json(&name, &theme)),
        Err(error) => failed(&error),
    }
}

fn made(done: Result<String, String>) -> ExitCode {
    match done {
        Ok(text) => show(&format!("{text}\n")),
        Err(error) => failed(&error),
    }
}

fn make(name: &str, words: &[&str]) -> ExitCode {
    match own::three(words) {
        Some(colours) => made(own::make(name, colours)),
        None => failed(&t(
            "%s aren't three colours like #RRGGBB",
            &[&words.join(" ")],
        )),
    }
}

fn change(word: &str, words: &[&str]) -> ExitCode {
    let done = own::change(word, words);
    let again = done.is_ok() && switch::current() == store::slug(word);
    let code = made(done);
    if again { set(word) } else { code }
}

fn export(word: &str, file: &str) -> ExitCode {
    let label = store::pretty(&store::slug(word));
    let to = pack::export(word, Path::new(file), false);
    made(to.map(|to| t("Wrote %s to %s", &[&label, &to.display()])))
}

fn import(file: &str, word: Option<&str>) -> ExitCode {
    let taken = pack::import(Path::new(file), word);
    let left = taken.as_ref().map(|taken| taken.left.as_slice());
    for file in left.unwrap_or_default() {
        eprintln!("{}", t("Left out %s, which a theme can't bring", &[file]));
    }
    made(taken.map(|taken| own::made(&taken.name)))
}

fn waits(text: &str) {
    eprintln!("{text}");
}

fn login_screen(on: bool) -> ExitCode {
    match login::set(on) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => failed(&error),
    }
}

fn set(word: &str) -> ExitCode {
    match themes_core::set(word, &waits) {
        Ok(problems) => {
            let terminal = std::io::stdin().is_terminal();
            for problem in problems.into_iter().chain(login::after(terminal)) {
                eprintln!("{problem}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => failed(&error),
    }
}

fn follow() -> ExitCode {
    let told = std::io::stderr().is_terminal();
    let say = |text: &str| {
        if told {
            eprintln!("{text}");
        } else {
            log::warn(text);
        }
    };
    match themes_core::follow(&waits, &say) {
        Ok(()) => ExitCode::SUCCESS,
        Err(error) => {
            say(&error);
            ExitCode::FAILURE
        }
    }
}

fn current() -> ExitCode {
    show(&format!("{}\n", store::pretty(&switch::current())))
}

fn usage() -> ExitCode {
    eprint!("{USAGE}");
    ExitCode::from(2)
}

fn open() -> ExitCode {
    let display = env::var_os("WAYLAND_DISPLAY").is_some();
    if display && Path::new(WINDOW).exists() {
        let error = Command::new(WINDOW).exec();
        return failed(&t("%s didn't start: %s", &[&WINDOW, &error]));
    }
    if usable() { tui::open(None) } else { usage() }
}

fn main() -> ExitCode {
    systemd::take();
    log::start("solanum-theme");
    words::start("solanum-themes");
    let args: Vec<String> = env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["set", name] => set(name),
        ["list"] => list(),
        ["current"] => current(),
        ["follow"] => follow(),
        ["login-screen"] => show(if login::follows() { "yes\n" } else { "no\n" }),
        ["login-screen", "yes"] => login_screen(true),
        ["login-screen", "no"] => login_screen(false),
        ["palette", rest @ ..] if !rest.is_empty() => palette(rest),
        ["make", name, rest @ ..] if rest.len() == 3 => make(name, rest),
        ["copy", from, name, rest @ ..] => made(own::copy(from, name, rest)),
        ["change", name, rest @ ..] if !rest.is_empty() => change(name, rest),
        ["remove", name] => made(own::remove(name)),
        ["export", name, file] => export(name, file),
        ["import", file, rest @ ..] if rest.len() <= 1 => import(file, rest.first().copied()),
        [] => open(),
        ["--tui"] => tui::open(None),
        ["--tui", name] => tui::open(Some(store::slug(name))),
        ["-h" | "--help"] => show(USAGE),
        _ => usage(),
    }
}
