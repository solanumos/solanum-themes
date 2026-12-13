mod app;
mod cells;
mod choose;
mod rest;
mod video;

use std::ffi::OsString;
use std::os::unix::process::CommandExt;
use std::path::Path;
use std::process::{Command, ExitCode};
use std::sync::atomic::{AtomicBool, Ordering};

use solanum_background::settings::Settings;
use solanum_background::shown::Shown;
use solanum_common::look::gtk::glib;
use solanum_common::words::t;
use solanum_common::{log, run, words};

use app::Moving;

const USAGE: &str = "Usage: solanum-wallpaper
       solanum-wallpaper still VIDEO PICTURE
       solanum-wallpaper choose

Plays the wallpaper solanum-background set when it moves: Life, the burst's
loop, a drawing played slowly or a video, on every screen without a picture of
its own. With change= set, it moves on to the next picture every change=
minutes. It rests while a window covers a screen, while the screen is off or
locked, and on battery as battery= in
~/.config/solanum/wallpaper/wallpaper.conf says. It takes a new theme's
colours as the theme switches. It starts again on SIGHUP. still writes VIDEO's
first frame into PICTURE as a PNG. choose asks for pictures and prints each
one's path.
";

const RENDERER: &str = "GSK_RENDERER";

static DRAWN: AtomicBool = AtomicBool::new(false);

fn again() -> ! {
    let mut args = std::env::args_os();
    let program = args
        .next()
        .unwrap_or_else(|| OsString::from("solanum-wallpaper"));
    let mut command = Command::new(&program);
    command.args(args);
    if DRAWN.load(Ordering::Relaxed) {
        command.env_remove(RENDERER);
    }
    let error = command.exec();
    log::error(t("solanum-wallpaper can't start again: %s", &[&error]));
    std::process::exit(1)
}

fn rotation(minutes: u64) -> ExitCode {
    let seconds = u32::try_from(minutes.saturating_mul(60)).unwrap_or(u32::MAX);
    let main = glib::MainLoop::new(None, false);
    glib::timeout_add_seconds_local(seconds, || {
        if let Err(error) = run::detach("solanum-background", &["next"]) {
            log::warn(t("the next picture can't be shown: %s", &[&error]));
        }
        glib::ControlFlow::Continue
    });
    main.run();
    ExitCode::SUCCESS
}

fn drawn() {
    if std::env::var_os(RENDERER).is_none() {
        unsafe { std::env::set_var(RENDERER, "cairo") };
        DRAWN.store(true, Ordering::Relaxed);
    }
}

fn play() -> ExitCode {
    let shown = Shown::read();
    if matches!(shown, Some(Shown::Live(..))) {
        drawn();
    }
    glib::unix_signal_add_local(libc::SIGHUP, || again());
    let settings = Settings::load();
    match shown {
        Some(Shown::Live(kind, seed)) => app::run(Moving::Live(kind, seed), settings),
        Some(Shown::Video(file)) => app::run(Moving::Video(file), settings),
        _ if settings.change > 0 => rotation(settings.change),
        _ => ExitCode::SUCCESS,
    }
}

fn main() -> ExitCode {
    log::start("solanum-wallpaper");
    words::start("solanum-themes");
    let args: Vec<OsString> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [] => play(),
        [word, file, out] if word == "still" => video::still(Path::new(file), Path::new(out)),
        [word] if word == "choose" => choose::run(),
        [word] if word == "-h" || word == "--help" => {
            print!("{}", t(USAGE, &[]));
            ExitCode::SUCCESS
        }
        _ => {
            eprint!("{}", t(USAGE, &[]));
            ExitCode::from(2)
        }
    }
}
