use std::env;
use std::ffi::OsString;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixDatagram};
use std::sync::OnceLock;

static ADDRESS: OnceLock<OsString> = OnceLock::new();

pub fn take() {
    if let Some(address) = env::var_os("NOTIFY_SOCKET") {
        unsafe { env::remove_var("NOTIFY_SOCKET") };
        let _ = ADDRESS.set(address);
    }
}

pub fn ready() {
    let Some(address) = ADDRESS.get() else {
        return;
    };
    let Ok(socket) = UnixDatagram::unbound() else {
        return;
    };
    let _ = match address.as_encoded_bytes() {
        [b'@', name @ ..] => {
            SocketAddr::from_abstract_name(name).and_then(|to| socket.send_to_addr(b"READY=1", &to))
        }
        [b'/', ..] => socket.send_to(b"READY=1", address),
        _ => return,
    };
}
