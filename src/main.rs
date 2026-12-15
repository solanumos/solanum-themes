mod apps;
mod chromium;
mod firefox;
mod ini;
mod jsonc;
mod kde;
mod legacy;
mod own;
mod palette;
mod reload;
mod slow;
mod store;
mod switch;
mod systemd;
mod toolkits;
mod vscode;
mod zed;

use std::io::{IsTerminal, Write};
use std::process::ExitCode;

use solanum_common::log;
use solanum_common::words::t;

const USAGE: &str = "Usage: solanum-theme set THEME
       solanum-theme list
       solanum-theme current
       solanum-theme make NAME BACKGROUND FOREGROUND ACCENT
       solanum-theme copy THEME NAME [KEY=#RRGGBB...]
       solanum-theme change NAME KEY=#RRGGBB...
       solanum-theme palette THEME [KEY=#RRGGBB...]
       solanum-theme palette BACKGROUND FOREGROUND ACCENT
       solanum-theme follow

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
theme of your own in them; uninstall the extension and it isn't put back.";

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

fn finish(done: Result<Vec<String>, String>) -> ExitCode {
    match done {
        Ok(problems) => {
            for problem in problems {
                eprintln!("{problem}");
            }
            ExitCode::SUCCESS
        }
        Err(error) => failed(&error),
    }
}

fn held() -> Result<std::fs::File, ExitCode> {
    switch::lock().map_err(|error| failed(&t("the theme lock can't be taken: %s", &[&error])))
}

fn set(word: &str) -> ExitCode {
    let name = store::slug(word);
    let theme = match store::load(&name) {
        Ok(theme) => theme,
        Err(error) => return failed(&error),
    };
    let token = match switch::want() {
        Ok(token) => token,
        Err(error) => return failed(&t("the switch can't be asked for: %s", &[&error])),
    };
    let _held = match held() {
        Ok(file) => file,
        Err(code) => return code,
    };
    if switch::overtaken(&token) {
        return ExitCode::SUCCESS;
    }
    let applied = switch::apply(&name, &theme);
    switch::done(&token);
    finish(applied.map(|mut problems| {
        problems.extend(slow::later());
        problems
    }))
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
    let held = switch::lock().map_err(|error| t("the theme lock can't be taken: %s", &[&error]));
    match held.and_then(|_held| switch::follow()) {
        Ok(problems) => {
            problems.iter().for_each(|problem| say(problem));
            if slow::editors() {
                vscode::refresh().iter().for_each(|problem| say(problem));
            }
            ExitCode::SUCCESS
        }
        Err(error) => {
            say(&error);
            ExitCode::FAILURE
        }
    }
}

fn current() -> ExitCode {
    show(&format!("{}\n", store::pretty(&switch::current())))
}

fn main() -> ExitCode {
    systemd::take();
    log::start("solanum-theme");
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["set", name] => set(name),
        ["list"] => list(),
        ["current"] => current(),
        ["follow"] => follow(),
        ["palette", rest @ ..] if !rest.is_empty() => palette(rest),
        ["make", name, rest @ ..] if rest.len() == 3 => make(name, rest),
        ["copy", from, name, rest @ ..] => made(own::copy(from, name, rest)),
        ["change", name, rest @ ..] if !rest.is_empty() => change(name, rest),
        ["-h" | "--help"] => show(USAGE),
        _ => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
