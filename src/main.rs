mod apps;
mod firefox;
mod ini;
mod kde;
mod legacy;
mod palette;
mod reload;
mod slow;
mod store;
mod switch;
mod toolkits;
mod zed;

use std::io::Write;
use std::process::ExitCode;

use solanum_common::log;
use solanum_common::words::t;

const USAGE: &str = "Usage: solanum-theme set THEME
       solanum-theme list
       solanum-theme current
       solanum-theme palette THEME
       solanum-theme follow

set gives every program the theme's colours; when several switches wait, only
the last one asked for runs. list names every theme: Solanum's, the ones
installed with it and yours in ~/.config/solanum/themes. current names the
theme in use. palette prints a theme's colours as JSON, each with its
contrast, and the fixes that would make faint text readable. follow, at
login and when a package brings new templates, finishes a switch that was cut
short, fills the theme again for templates that changed and gives Zed and
Firefox the theme, Firefox unless browsers=no in
~/.config/solanum/themes/follow.conf. After a switch, follow runs apart, so
set doesn't wait for it.
";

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

fn palette(word: &str) -> ExitCode {
    let name = store::slug(word);
    match store::load(&name) {
        Ok(theme) => show(&palette::json(&name, &theme)),
        Err(error) => failed(&error),
    }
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
    finish(switch::apply(&name, &theme).map(|mut problems| {
        problems.extend(slow::later());
        problems
    }))
}

fn follow() -> ExitCode {
    let _held = match held() {
        Ok(file) => file,
        Err(code) => return code,
    };
    finish(switch::follow())
}

fn current() -> ExitCode {
    show(&format!("{}\n", store::pretty(&switch::current())))
}

fn main() -> ExitCode {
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
        ["palette", name] => palette(name),
        ["-h" | "--help"] => show(USAGE),
        _ => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
