mod tui;

use std::env;
use std::io::{IsTerminal, Write};
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode};

use solanum_common::tui::usable;
use solanum_common::words::{self, t};
use solanum_common::{log, print};
use themes_core::{login, own, pack, palette, store, switch, systemd};

const PROGRAM: &str = "solanum-theme";
const HELP: &str = "\
solanum-theme: one set of colours, typefaces and sizes for every program

Usage: solanum-theme [COMMAND]

  (no command)            open the themes, in a window or in this terminal
  --tui [THEME]           open them in this terminal, at one of them

Themes
  list                    every one: Solanum's, those installed with it, yours
  current                 the one in use
  set THEME               use one, everywhere

Your own themes
  make NAME BACKGROUND FOREGROUND ACCENT
                          make one from three colours like #RRGGBB; the rest
                          are worked out
  copy THEME NAME [KEY=#RRGGBB...]
                          copy one, with any colours changed
  change NAME KEY=#RRGGBB...
                          change one; KEY is bg, fg, fg-2, raise, line, dim,
                          accent or color0 to color15
  remove NAME             move one to the Trash
  export THEME FILE       put one in a file, pictures too
  import FILE [NAME]      take such a file in, once it's checked

The login screen
  login-screen            whether it wears your theme
  login-screen yes, no    let it, or give it its own colours back; both ask
                          for an administrator's password

For other programs
  palette THEME [KEY=#RRGGBB...]
                          a theme's colours as JSON, and how well each reads
  palette BACKGROUND FOREGROUND ACCENT
                          the same for a theme from three colours
  follow                  finish a switch that was cut short, and give the
                          theme to programs that came since

Your themes are kept in ~/.config/solanum/themes. A follow.conf there with
editors=no or browsers=no leaves Zed, VS Code and VSCodium or the browsers as
they are. Neovim follows through LazyVim, or with colorscheme solanum.";
const WINDOW: &str = "/usr/bin/solanum-theme-gtk";

fn show(text: &str) -> ExitCode {
    let _ = std::io::stdout().write_all(text.as_bytes());
    ExitCode::SUCCESS
}

fn list() -> ExitCode {
    let names = store::names();
    let now = switch::current();
    let mark = |name: &String| match print::lit() && *name == now {
        true => t("in use", &[]).to_uppercase(),
        false => String::new(),
    };
    let rows: Vec<Vec<String>> = names
        .iter()
        .map(|name| vec![store::pretty(name), mark(name)])
        .collect();
    print::columns(0, &rows);
    ExitCode::SUCCESS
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
        return misused(words);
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

fn misused(words: &[&str]) -> ExitCode {
    print::misused(PROGRAM, &t(HELP, &[]), words);
    ExitCode::from(2)
}

fn open() -> ExitCode {
    let display = env::var_os("WAYLAND_DISPLAY").is_some();
    if display && Path::new(WINDOW).exists() {
        let error = Command::new(WINDOW).exec();
        return failed(&t("%s didn't start: %s", &[&WINDOW, &error]));
    }
    if usable() {
        tui::open(None)
    } else {
        misused(&[])
    }
}

fn main() -> ExitCode {
    systemd::take();
    log::start(PROGRAM);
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
        ["-h" | "--help"] => {
            print::help(&t(HELP, &[]));
            ExitCode::SUCCESS
        }
        words => misused(words),
    }
}
