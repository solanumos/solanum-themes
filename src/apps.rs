use std::env;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::{MetadataExt, PermissionsExt};

use solanum_common::fs as atomic;
use solanum_common::words::t;

use crate::toolkits::{config, linked, relinked};

pub fn installed(program: &str) -> bool {
    let path =
        env::var_os("PATH").unwrap_or_else(|| OsString::from("/usr/local/bin:/usr/bin:/bin"));
    env::split_paths(&path).any(|folder| {
        fs::metadata(folder.join(program))
            .is_ok_and(|info| info.is_file() && info.permissions().mode() & 0o111 != 0)
    })
}

pub fn signal(program: &str, signal: libc::c_int) {
    let owner = unsafe { libc::geteuid() };
    let Ok(entries) = fs::read_dir("/proc") else {
        return;
    };
    for entry in entries.flatten() {
        let Ok(pid) = entry.file_name().to_string_lossy().parse::<libc::pid_t>() else {
            continue;
        };
        if !fs::metadata(entry.path()).is_ok_and(|info| info.uid() == owner) {
            continue;
        }
        let name = fs::read_to_string(entry.path().join("comm")).unwrap_or_default();
        if name.trim_end() == program {
            unsafe {
                libc::kill(pid, signal);
            }
        }
    }
}

fn btop() -> Vec<String> {
    let mut problems = Vec::new();
    problems.extend(linked(
        "btop.theme",
        &config().join("btop/themes/solanum.theme"),
    ));
    let settings = config().join("btop/btop.conf");
    if !settings.exists() {
        if let Err(error) = atomic::write(&settings, b"color_theme = \"solanum\"\n") {
            problems.push(t("%s can't be written: %s", &[&settings.display(), &error]));
        }
    }
    signal("btop", libc::SIGUSR2);
    problems
}

pub fn follow() -> Vec<String> {
    let mut problems = Vec::new();
    if installed("btop") {
        problems.extend(btop());
    }
    if installed("fastfetch") {
        problems.extend(linked(
            "fastfetch.jsonc",
            &config().join("fastfetch/config.jsonc"),
        ));
    }
    if installed("foot") {
        problems.extend(linked("foot.ini", &config().join("foot/foot.ini")));
    }
    if installed("alacritty") {
        problems.extend(relinked(
            "alacritty.toml",
            &config().join("alacritty/alacritty.toml"),
        ));
    }
    problems
}
