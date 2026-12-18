//! TCP sockets for `net.tcp` (SPEC E.12), called through its `extern "rt"`
//! block as `aether_rt_tcp_<name>`.
//!
//! On Linux (feature `os`) every socket is non-blocking and registered,
//! edge-triggered, with the event loop's `epoll` instance under a key of
//! its own ([`key`]). An operation that would block returns [`WOULD_BLOCK`];
//! `net.tcp` then waits with `io_event(key).await`, and the loop signals
//! the key when `epoll` says the socket changed. The simulator has no
//! sockets: listening returns [`UNSUPPORTED`].
//!
//! The results, which `net.tcp` turns into `Result`s: a count or a file
//! descriptor when not negative, or one of these.

// The simulator returns only some of them.
#![cfg_attr(not(feature = "os"), allow(dead_code))]

/// The operation would block: wait for the socket's key and try again.
pub const WOULD_BLOCK: i64 = -1;
/// The connection was reset or closed by the other side.
pub const CLOSED: i64 = -2;
/// The port is in use.
pub const ADDRESS_IN_USE: i64 = -3;
/// No sockets here (the simulator).
#[cfg_attr(feature = "os", allow(dead_code))]
pub const UNSUPPORTED: i64 = -4;
/// Anything else.
pub const FAILED: i64 = -5;
/// Nothing listens at the address `connect` was given.
pub const REFUSED: i64 = -6;

/// The IPv4 address `host` names, in network order: a dotted address such
/// as `127.0.0.1`, or `localhost`.
pub fn ipv4(host: &[u8]) -> Option<u32> {
    let host = core::str::from_utf8(host).ok()?;
    let host = if host == "localhost" { "127.0.0.1" } else { host };
    let a: core::net::Ipv4Addr = host.parse().ok()?;
    Some(u32::from_ne_bytes(a.octets()))
}

/// A socket's key, for `io_event`: above the keys the loop uses for its own
/// descriptors.
pub fn key(fd: i32) -> u32 {
    0x1_0000 + fd as u32
}

#[cfg(feature = "os")]
pub mod os {
    use core::ffi::c_void;
    use core::sync::atomic::{AtomicI32, AtomicUsize, Ordering};

    use super::*;

    const AF_INET: i32 = 2;
    const SOCK_STREAM: i32 = 1;
    const SOCK_NONBLOCK: i32 = 0o4000;
    const SOCK_CLOEXEC: i32 = 0o2000000;
    const SOL_SOCKET: i32 = 1;
    const SO_REUSEADDR: i32 = 2;
    const SO_REUSEPORT: i32 = 15;
    const MSG_NOSIGNAL: i32 = 0x4000;
    const EPOLL_CTL_ADD: i32 = 1;
    const EPOLLIN: u32 = 1;
    const EPOLLOUT: u32 = 4;
    const EPOLLRDHUP: u32 = 0x2000;
    const EPOLLET: u32 = 1 << 31;
    const EAGAIN: i32 = 11;
    const EINTR: i32 = 4;
    const EADDRINUSE: i32 = 98;
    const ECONNRESET: i32 = 104;
    const EPIPE: i32 = 32;
    const ECONNABORTED: i32 = 103;
    const ECONNREFUSED: i32 = 111;
    const EINPROGRESS: i32 = 115;
    const SO_ERROR: i32 = 4;

    #[repr(C)]
    struct SockAddrIn {
        family: u16,
        /// In network order.
        port: u16,
        addr: u32,
        zero: [u8; 8],
    }

    /// `struct epoll_event`, packed on x86-64.
    #[repr(C, packed)]
    struct EpollEvent {
        events: u32,
        data: u64,
    }

    #[cfg(not(windows))]
    unsafe extern "C" {
        fn socket(domain: i32, ty: i32, protocol: i32) -> i32;
        fn setsockopt(fd: i32, level: i32, name: i32, value: *const c_void, len: u32) -> i32;
        fn bind(fd: i32, addr: *const SockAddrIn, len: u32) -> i32;
        fn listen(fd: i32, backlog: i32) -> i32;
        fn accept4(fd: i32, addr: *mut SockAddrIn, len: *mut u32, flags: i32) -> i32;
        fn getsockname(fd: i32, addr: *mut SockAddrIn, len: *mut u32) -> i32;
        fn getpeername(fd: i32, addr: *mut SockAddrIn, len: *mut u32) -> i32;
        fn connect(fd: i32, addr: *const SockAddrIn, len: u32) -> i32;
        fn getsockopt(fd: i32, level: i32, name: i32, value: *mut c_void, len: *mut u32) -> i32;
        fn recv(fd: i32, buf: *mut c_void, len: usize, flags: i32) -> isize;
        fn send(fd: i32, buf: *const c_void, len: usize, flags: i32) -> isize;
        fn close(fd: i32) -> i32;
        fn epoll_ctl(epfd: i32, op: i32, fd: i32, event: *mut EpollEvent) -> i32;
        fn __errno_location() -> *mut i32;
    }
    // Windows (WINDOWS.md, sitting W1): no sockets yet, so every call fails and `net.tcp` reports it; Winsock comes in W2.
    #[cfg(windows)]
    #[allow(clippy::missing_safety_doc, unused_variables)]
    mod win {
        use super::*;
        pub unsafe fn socket(domain: i32, ty: i32, protocol: i32) -> i32 {
            -1
        }
        pub unsafe fn setsockopt(fd: i32, level: i32, name: i32, value: *const c_void, len: u32) -> i32 {
            -1
        }
        pub unsafe fn bind(fd: i32, addr: *const SockAddrIn, len: u32) -> i32 {
            -1
        }
        pub unsafe fn listen(fd: i32, backlog: i32) -> i32 {
            -1
        }
        pub unsafe fn accept4(fd: i32, addr: *mut SockAddrIn, len: *mut u32, flags: i32) -> i32 {
            -1
        }
        pub unsafe fn getsockname(fd: i32, addr: *mut SockAddrIn, len: *mut u32) -> i32 {
            -1
        }
        pub unsafe fn getpeername(fd: i32, addr: *mut SockAddrIn, len: *mut u32) -> i32 {
            -1
        }
        pub unsafe fn connect(fd: i32, addr: *const SockAddrIn, len: u32) -> i32 {
            -1
        }
        pub unsafe fn getsockopt(fd: i32, level: i32, name: i32, value: *mut c_void, len: *mut u32) -> i32 {
            -1
        }
        pub unsafe fn recv(fd: i32, buf: *mut c_void, len: usize, flags: i32) -> isize {
            -1
        }
        pub unsafe fn send(fd: i32, buf: *const c_void, len: usize, flags: i32) -> isize {
            -1
        }
        pub unsafe fn close(fd: i32) -> i32 {
            -1
        }
        pub unsafe fn epoll_ctl(epfd: i32, op: i32, fd: i32, event: *mut EpollEvent) -> i32 {
            -1
        }
        pub unsafe fn __errno_location() -> *mut i32 {
            core::ptr::addr_of_mut!(ERRNO)
        }
    }
    #[cfg(windows)]
    use win::*;
    /// What the Windows stubs report: no such support.
    #[cfg(windows)]
    static mut ERRNO: i32 = 95;

    /// The loop's `epoll` instance, set by the OS platform at start; -1
    /// before then.
    pub static EPOLL: AtomicI32 = AtomicI32::new(-1);
    /// How many sockets are open: while any are, a loop with nothing
    /// scheduled waits for them instead of ending.
    pub static OPEN: AtomicUsize = AtomicUsize::new(0);

    fn errno() -> i32 {
        unsafe { *__errno_location() }
    }

    /// What a failed call's `errno` means to `net.tcp`.
    fn failure() -> i64 {
        match errno() {
            EAGAIN | EINTR => WOULD_BLOCK,
            ECONNRESET | EPIPE | ECONNABORTED => CLOSED,
            ECONNREFUSED => REFUSED,
            EADDRINUSE => ADDRESS_IN_USE,
            _ => FAILED,
        }
    }

    /// Registers `fd` with the loop, edge-triggered, under its key.
    fn watch(fd: i32) -> bool {
        let mut e = EpollEvent {
            events: EPOLLIN | EPOLLOUT | EPOLLRDHUP | EPOLLET,
            data: key(fd) as u64,
        };
        let ok = unsafe { epoll_ctl(EPOLL.load(Ordering::Relaxed), EPOLL_CTL_ADD, fd, &mut e) } == 0;
        if ok {
            OPEN.fetch_add(1, Ordering::Relaxed);
        }
        ok
    }

    /// Listens on `port` on every IPv4 address; port 0 lets Linux choose
    /// ([`aether_rt_tcp_port`] says which).
    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_listen(port: u32) -> i32 {
        listen_on(port, false)
    }

    /// As [`aether_rt_tcp_listen`], with `SO_REUSEPORT`: other sockets,
    /// such as those of the program's other cores (SPEC E.20), may listen
    /// on the port too, and Linux spreads the connections across them.
    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_listen_reuse_port(port: u32) -> i32 {
        listen_on(port, true)
    }

    fn listen_on(port: u32, reuse_port: bool) -> i32 {
        unsafe {
            let fd = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
            if fd < 0 {
                return FAILED as i32;
            }
            let one: i32 = 1;
            setsockopt(fd, SOL_SOCKET, SO_REUSEADDR, (&one as *const i32).cast(), 4);
            if reuse_port {
                setsockopt(fd, SOL_SOCKET, SO_REUSEPORT, (&one as *const i32).cast(), 4);
            }
            let addr = SockAddrIn {
                family: AF_INET as u16,
                port: (port as u16).to_be(),
                addr: 0,
                zero: [0; 8],
            };
            if bind(fd, &addr, size_of::<SockAddrIn>() as u32) != 0 || listen(fd, 128) != 0 {
                let why = failure();
                close(fd);
                return why as i32;
            }
            if !watch(fd) {
                close(fd);
                return FAILED as i32;
            }
            fd
        }
    }

    /// Starts connecting to `host` (`len` bytes: see [`ipv4`]) on `port`:
    /// the socket, still connecting, or a negative result.
    /// [`aether_rt_tcp_connected`] says when it's done.
    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_connect(host: *const u8, len: i64, port: u32) -> i32 {
        let host = unsafe { core::slice::from_raw_parts(host, len.max(0) as usize) };
        let Some(ip) = ipv4(host) else {
            return FAILED as i32;
        };
        unsafe {
            let fd = socket(AF_INET, SOCK_STREAM | SOCK_NONBLOCK | SOCK_CLOEXEC, 0);
            if fd < 0 {
                return FAILED as i32;
            }
            let addr = SockAddrIn {
                family: AF_INET as u16,
                port: (port as u16).to_be(),
                addr: ip,
                zero: [0; 8],
            };
            if connect(fd, &addr, size_of::<SockAddrIn>() as u32) != 0 && errno() != EINPROGRESS {
                let why = failure();
                close(fd);
                return why as i32;
            }
            if !watch(fd) {
                close(fd);
                return FAILED as i32;
            }
            fd
        }
    }

    /// Whether `fd`'s connection is made: 0 when it is, [`WOULD_BLOCK`]
    /// while it's still being made, or a negative result if it failed.
    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_connected(fd: i32) -> i64 {
        let mut peer = SockAddrIn {
            family: 0,
            port: 0,
            addr: 0,
            zero: [0; 8],
        };
        let mut len = size_of::<SockAddrIn>() as u32;
        if unsafe { getpeername(fd, &mut peer, &mut len) } == 0 {
            return 0;
        }
        let mut err: i32 = 0;
        let mut size = 4u32;
        unsafe { getsockopt(fd, SOL_SOCKET, SO_ERROR, (&mut err as *mut i32).cast(), &mut size) };
        match err {
            0 => WOULD_BLOCK,
            ECONNREFUSED => REFUSED,
            ECONNRESET | ECONNABORTED => CLOSED,
            _ => FAILED,
        }
    }

    /// The port `fd` is bound to.
    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_port(fd: i32) -> u32 {
        let mut addr = SockAddrIn {
            family: 0,
            port: 0,
            addr: 0,
            zero: [0; 8],
        };
        let mut len = size_of::<SockAddrIn>() as u32;
        if unsafe { getsockname(fd, &mut addr, &mut len) } != 0 {
            return 0;
        }
        u16::from_be(addr.port) as u32
    }

    /// A connection waiting on listener `fd`, or [`WOULD_BLOCK`].
    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_accept(fd: i32) -> i32 {
        let conn = unsafe {
            accept4(
                fd,
                core::ptr::null_mut(),
                core::ptr::null_mut(),
                SOCK_NONBLOCK | SOCK_CLOEXEC,
            )
        };
        if conn < 0 {
            return match failure() {
                // A connection that went away before it was accepted.
                CLOSED => WOULD_BLOCK as i32,
                why => why as i32,
            };
        }
        if !watch(conn) {
            unsafe { close(conn) };
            return FAILED as i32;
        }
        conn
    }

    /// Reads into `buf`: the count, 0 when the other side has finished
    /// sending, or a negative result.
    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_read(fd: i32, buf: *mut u8, len: i64) -> i64 {
        let n = unsafe { recv(fd, buf.cast(), len as usize, 0) };
        if n < 0 { failure() } else { n as i64 }
    }

    /// Writes from `bytes`: how many were taken, or a negative result.
    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_write(fd: i32, bytes: *const u8, len: i64) -> i64 {
        // `MSG_NOSIGNAL`: a closed connection is an error, not SIGPIPE.
        let n = unsafe { send(fd, bytes.cast(), len as usize, MSG_NOSIGNAL) };
        if n < 0 { failure() } else { n as i64 }
    }

    /// Writes `text` (`len` bytes) from byte `from` on: as
    /// [`aether_rt_tcp_write`].
    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_write_str(fd: i32, text: *const u8, len: i64, from: i64) -> i64 {
        let from = from.clamp(0, len);
        aether_rt_tcp_write(fd, unsafe { text.add(from as usize) }, len - from)
    }

    /// Closes `fd`, which leaves `epoll` with it.
    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_close(fd: i32) {
        if fd >= 0 && unsafe { close(fd) } == 0 {
            OPEN.fetch_sub(1, Ordering::Relaxed);
        }
    }

    /// `fd`'s key, for `io_event`.
    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_key(fd: i32) -> u32 {
        key(fd)
    }
}

/// The simulator: no sockets.
#[cfg(not(feature = "os"))]
mod sim {
    use super::*;

    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_listen(_port: u32) -> i32 {
        UNSUPPORTED as i32
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_listen_reuse_port(_port: u32) -> i32 {
        UNSUPPORTED as i32
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_port(_fd: i32) -> u32 {
        0
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_connect(_host: *const u8, _len: i64, _port: u32) -> i32 {
        UNSUPPORTED as i32
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_connected(_fd: i32) -> i64 {
        UNSUPPORTED
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_accept(_fd: i32) -> i32 {
        UNSUPPORTED as i32
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_read(_fd: i32, _buf: *mut u8, _len: i64) -> i64 {
        UNSUPPORTED
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_write(_fd: i32, _bytes: *const u8, _len: i64) -> i64 {
        UNSUPPORTED
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_write_str(_fd: i32, _text: *const u8, _len: i64, _from: i64) -> i64 {
        UNSUPPORTED
    }

    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_close(_fd: i32) {}

    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_tcp_key(fd: i32) -> u32 {
        key(fd)
    }

    /// `io_event(key).await` on the simulator, which nothing reaches: every
    /// socket call fails first.
    #[unsafe(no_mangle)]
    pub extern "C" fn aether_rt_wait_signal(_key: u32) -> u8 {
        unsafe { crate::state() }.stop = Some("internal error: the simulator has no sockets to wait for");
        1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosts_are_dotted_addresses_or_localhost() {
        assert_eq!(ipv4(b"127.0.0.1"), Some(u32::from_ne_bytes([127, 0, 0, 1])));
        assert_eq!(ipv4(b"localhost"), ipv4(b"127.0.0.1"));
        assert_eq!(ipv4(b"10.1.2.3"), Some(u32::from_ne_bytes([10, 1, 2, 3])));
        assert_eq!(ipv4(b"example.org"), None);
        assert_eq!(ipv4(b"1.2.3"), None);
    }
}
