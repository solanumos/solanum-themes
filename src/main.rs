mod store;

use std::io::Write;
use std::process::ExitCode;

use solanum_common::log;

const USAGE: &str = "Usage: solanum-theme list

list names every theme: Solanum's, the ones installed with it and yours in
~/.config/solanum/themes.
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

fn main() -> ExitCode {
    log::start("solanum-theme");
    let args: Vec<String> = std::env::args_os()
        .skip(1)
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect();
    let words: Vec<&str> = args.iter().map(String::as_str).collect();
    match words.as_slice() {
        ["list"] => list(),
        ["-h" | "--help"] => show(USAGE),
        _ => {
            eprint!("{USAGE}");
            ExitCode::from(2)
        }
    }
}
