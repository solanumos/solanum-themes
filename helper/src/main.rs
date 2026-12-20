mod login;

use std::process::ExitCode;

use solanum_common::privilege::Helper;
use solanum_common::words::{self, t};

const PAIR: &str = "[a-z][a-z-]{0,31}=(#[0-9A-Fa-f]{6}|[A-Za-z0-9][A-Za-z0-9 ._+-]{0,63})";
const MOST: usize = 16;

fn main() -> ExitCode {
    words::start("solanum-themes");
    Helper::new("themes")
        .verb("login-screen", PAIR, login::paint)
        .takes(0..=MOST)
        .describe(
            &t("Change the login screen's colours", &[]),
            &t(
                "Changing the login screen's colours needs an administrator",
                &[],
            ),
        )
        .serve()
}
