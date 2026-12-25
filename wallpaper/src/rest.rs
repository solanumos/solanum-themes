use std::collections::{BTreeSet, HashSet};
use std::fs;
use std::io::{Read, Write};
use std::os::fd::AsRawFd;
use std::os::unix::fs::MetadataExt;
use std::os::unix::net::UnixStream;
use std::thread;

use solanum_background::settings::Battery;
use solanum_common::look::gtk::{gio, glib};
use solanum_common::sway::ipc::WindowChange;
use solanum_common::sway::{Event, EventType, Fallible, Node, NodeType, Sway};

use gio::prelude::*;

const LOCKERS: [&[u8]; 2] = [b"swaylock", b"solanum-lock"];
const SWAYBG: &[u8] = b"swaybg";

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Rest {
    pub covered: HashSet<String>,
    pub off: HashSet<String>,
    pub locked: bool,
    pub battery: bool,
}

impl Rest {
    pub fn resting(&self, screen: &str, rule: Battery) -> bool {
        self.told(screen, rule) || self.off.contains(screen) || self.locked
    }

    pub fn told(&self, screen: &str, rule: Battery) -> bool {
        self.covered.contains(screen) || (self.battery && rule == Battery::Rest)
    }

    pub fn slow(&self, rule: Battery) -> bool {
        self.battery && rule == Battery::Slow
    }
}

fn full(node: &Node, mode: u8) -> bool {
    node.fullscreen_mode == Some(mode)
        || node
            .nodes
            .iter()
            .chain(&node.floating_nodes)
            .any(|child| full(child, mode))
}

fn busy(workspace: &Node) -> bool {
    !workspace.nodes.is_empty() || workspace.floating_nodes.iter().any(|node| full(node, 1))
}

pub fn off(sway: &mut Sway) -> Option<HashSet<String>> {
    let outputs = sway.outputs().ok()?;
    Some(
        outputs
            .into_iter()
            .filter(|output| output.active && !output.dpms)
            .map(|output| output.name)
            .collect(),
    )
}

pub fn covered(sway: &mut Sway) -> Option<HashSet<String>> {
    let outputs = sway.outputs().ok()?;
    let tree = sway.tree().ok()?;
    let shown: Vec<&Node> = tree
        .nodes
        .iter()
        .filter(|output| output.node_type == NodeType::Output)
        .filter(|output| {
            !output
                .name
                .as_deref()
                .is_some_and(|name| name.starts_with("__"))
        })
        .collect();
    let everywhere = shown.iter().any(|output| full(output, 2));
    let mut covered = HashSet::new();
    for output in outputs.iter().filter(|output| output.active) {
        let visible = shown
            .iter()
            .filter(|node| node.name.as_deref() == Some(output.name.as_str()))
            .flat_map(|node| &node.nodes)
            .find(|workspace| {
                workspace.name.is_some() && workspace.name == output.current_workspace
            });
        if everywhere || visible.is_some_and(busy) {
            covered.insert(output.name.clone());
        }
    }
    Some(covered)
}

#[derive(Default)]
pub struct Seen {
    pub locked: bool,
    pub backgrounds: BTreeSet<u32>,
}

pub fn seen() -> Seen {
    let uid = unsafe { libc::getuid() };
    let mut seen = Seen::default();
    let Ok(entries) = fs::read_dir("/proc") else {
        return seen;
    };
    for entry in entries.flatten() {
        let Some(pid) = entry
            .file_name()
            .to_str()
            .and_then(|name| name.parse::<u32>().ok())
        else {
            continue;
        };
        if !fs::metadata(entry.path()).is_ok_and(|info| info.uid() == uid) {
            continue;
        }
        let Ok(comm) = fs::read(entry.path().join("comm")) else {
            continue;
        };
        let comm = comm.trim_ascii_end();
        seen.locked |= LOCKERS.contains(&comm);
        if comm == SWAYBG {
            seen.backgrounds.insert(pid);
        }
    }
    seen
}

pub fn follow(sway: &Sway, heard: impl Fn() + 'static) -> Fallible<()> {
    let events = sway.events(&[EventType::Window, EventType::Workspace, EventType::Output])?;
    let (reader, mut writer) = UnixStream::pair()?;
    reader.set_nonblocking(true)?;
    thread::Builder::new()
        .name(String::from("wallpaper-events"))
        .spawn(move || {
            for event in events {
                let unseen = matches!(
                    &event,
                    Event::Window(window) if matches!(
                        window.change,
                        WindowChange::Title | WindowChange::Mark | WindowChange::Urgent | WindowChange::Focus
                    )
                );
                if !unseen && writer.write_all(&[1]).is_err() {
                    return;
                }
            }
        })?;
    let condition = glib::IOCondition::IN | glib::IOCondition::HUP;
    glib::unix_fd_add_local(reader.as_raw_fd(), condition, move |_, condition| {
        let mut gone = condition.contains(glib::IOCondition::HUP);
        let mut buffer = [0u8; 256];
        loop {
            match (&reader).read(&mut buffer) {
                Ok(0) => gone = true,
                Ok(_) => continue,
                Err(_) => {}
            }
            break;
        }
        heard();
        if gone {
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    });
    Ok(())
}

fn on_battery(proxy: &gio::DBusProxy) -> bool {
    proxy
        .cached_property("OnBattery")
        .and_then(|value| value.get::<bool>())
        .unwrap_or(false)
}

pub fn battery(heard: impl Fn(bool) + 'static) -> Option<gio::DBusProxy> {
    let proxy = gio::DBusProxy::for_bus_sync(
        gio::BusType::System,
        gio::DBusProxyFlags::NONE,
        None,
        "org.freedesktop.UPower",
        "/org/freedesktop/UPower",
        "org.freedesktop.UPower",
        None::<&gio::Cancellable>,
    )
    .ok()?;
    heard(on_battery(&proxy));
    proxy.connect_local("g-properties-changed", false, move |values| {
        if let Some(proxy) = values
            .first()
            .and_then(|value| value.get::<gio::DBusProxy>().ok())
        {
            heard(on_battery(&proxy));
        }
        None
    });
    Some(proxy)
}
