use std::io::{self, ErrorKind};
use std::net::{Ipv4Addr, TcpListener};

pub const LOCAL: Ipv4Addr = Ipv4Addr::LOCALHOST;

pub fn fnv1a(bytes: &[u8]) -> u32 {
    bytes.iter().fold(0x811c9dc5, |h, &b| {
        (h ^ u32::from(b)).wrapping_mul(0x01000193)
    })
}

pub fn preferred(id: &str) -> u16 {
    43100 + (fnv1a(id.as_bytes()) % 800) as u16
}

/// Hold the reservation until handing the listener to the static server or
/// immediately before spawning a backend that binds its own socket.
pub fn reserve(id: &str) -> io::Result<TcpListener> {
    reserve_from(preferred(id))
}

fn reserve_from(start: u16) -> io::Result<TcpListener> {
    for port in start..=43999 {
        match TcpListener::bind((LOCAL, port)) {
            Err(err) if err.kind() == ErrorKind::AddrInUse => continue,
            result => return result,
        }
    }
    TcpListener::bind((LOCAL, 0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn known_hash_and_range() {
        assert_eq!(fnv1a(b""), 0x811c9dc5);
        assert_eq!(fnv1a(b"hello"), 0x4f9f2cab);
        for i in 0..1000 {
            assert!((43100..43900).contains(&preferred(&i.to_string())));
        }
    }

    #[test]
    fn sticky_collision_uses_next_free_loopback() {
        let id = "collision-test";
        let p = preferred(id);
        let first = TcpListener::bind((LOCAL, p)).unwrap();
        let second = reserve(id).unwrap();
        assert_eq!(second.local_addr().unwrap(), (LOCAL, p + 1).into());
        let third = reserve(id).unwrap();
        assert_eq!(third.local_addr().unwrap(), (LOCAL, p + 2).into());
        drop(first);
        assert_eq!(reserve(id).unwrap().local_addr().unwrap().port(), p);
        println!("occupied {p} -> {} -> {} -> restored {p}", p + 1, p + 2);
    }

    #[test]
    fn exhausted_range_uses_kernel() {
        let _last = TcpListener::bind((LOCAL, 43999)).unwrap();
        let addr = reserve_from(43999).unwrap().local_addr().unwrap();
        assert_eq!(addr.ip(), LOCAL);
        assert_ne!(addr.port(), 0);
        assert_ne!(addr.port(), 43999);
    }
}
