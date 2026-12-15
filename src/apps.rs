use std::env;
use std::ffi::OsString;
use std::fs;
use std::os::unix::fs::{FileTypeExt, MetadataExt, PermissionsExt};
use std::path::{Path, PathBuf};
use std::thread;

use solanum_common::fs as atomic;
use solanum_common::run::Limit;
use solanum_common::words::t;

use crate::toolkits::{config, data, linked, relinked};

const NEOVIM: &str =
    "execute(\"if get(g:, 'colors_name', '') ==# 'solanum' | colorscheme solanum | endif\")";

pub fn installed(program: &str) -> bool {
    let path =
        env::var_os("PATH").unwrap_or_else(|| OsString::from("/usr/local/bin:/usr/bin:/bin"));
    env::split_paths(&path).any(|folder| {
        fs::metadata(folder.join(program))
            .is_ok_and(|info| info.is_file() && info.permissions().mode() & 0o111 != 0)
    })
}

pub fn package(path: &Path) -> Option<String> {
    let path = path.to_str()?;
    let output = Limit::secs(10)
        .english()
        .capture("dpkg-query", &["-S", path])
        .ok()
        .filter(|output| output.ok())?;
    output.text().lines().find_map(|line| {
        let owners = line.strip_suffix(path)?.strip_suffix(": ")?;
        (!owners.starts_with("diversion by ")).then(|| owners.to_string())
    })
}

fn takes(process: &Path, signal: libc::c_int) -> bool {
    let status = fs::read_to_string(process.join("status")).unwrap_or_default();
    let bit = 1u64 << (signal - 1);
    status.lines().any(|line| {
        let mask = line
            .strip_prefix("SigBlk:")
            .or_else(|| line.strip_prefix("SigCgt:"));
        mask.and_then(|mask| u64::from_str_radix(mask.trim(), 16).ok())
            .is_some_and(|mask| mask & bit != 0)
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
        if name.trim_end() == program && takes(&entry.path(), signal) {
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

fn lazyvim() -> bool {
    atomic::read_text(&config().join("nvim/lua/config/lazy.lua"), 1 << 20)
        .is_ok_and(|text| text.contains("LazyVim/LazyVim"))
}

fn neovim() -> Vec<String> {
    let mut problems = Vec::new();
    problems.extend(linked(
        "nvim.lua",
        &data().join("nvim/site/colors/solanum.lua"),
    ));
    if lazyvim() {
        problems.extend(linked(
            "neovim.lua",
            &config().join("nvim/lua/plugins/solanum.lua"),
        ));
    }
    problems
}

pub fn nudge() {
    if !installed("nvim") {
        return;
    }
    let Some(runtime) = env::var_os("XDG_RUNTIME_DIR").map(PathBuf::from) else {
        return;
    };
    let Ok(entries) = fs::read_dir(runtime) else {
        return;
    };
    let sockets: Vec<String> = entries
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().starts_with("nvim."))
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_socket()))
        .map(|entry| entry.path().to_string_lossy().into_owned())
        .collect();
    thread::scope(|scope| {
        for socket in &sockets {
            let asked = ["--server", socket.as_str(), "--remote-expr", NEOVIM];
            scope.spawn(move || Limit::secs(3).capture("nvim", &asked));
        }
    });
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
    if installed("nvim") {
        problems.extend(neovim());
    }
    if installed("alacritty") {
        problems.extend(relinked(
            "alacritty.toml",
            &config().join("alacritty/alacritty.toml"),
        ));
    }
    problems
}
