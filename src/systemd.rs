use std::env;
use std::os::linux::net::SocketAddrExt;
use std::os::unix::net::{SocketAddr, UnixDatagram};

pub fn ready() {
    let Some(address) = env::var_os("NOTIFY_SOCKET") else {
        return;
    };
    let Ok(socket) = UnixDatagram::unbound() else {
        return;
    };
    let _ = match address.as_encoded_bytes() {
        [b'@', name @ ..] => {
            SocketAddr::from_abstract_name(name).and_then(|to| socket.send_to_addr(b"READY=1", &to))
        }
        [b'/', ..] => socket.send_to(b"READY=1", &address),
        _ => return,
    };
}
