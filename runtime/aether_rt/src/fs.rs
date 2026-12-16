//! Files for `io.fs` (SPEC E.14), called through its `extern "rt"` block as
//! `aether_rt_fs_<name>`. The simulator and Linux share this: both have the
//! operating system's files, through `std::fs`.
//!
//! A file is a handle, an index into a table of open files. The calls
//! block: a regular file is always "ready" to `epoll`, so there's nothing
//! to wait for, and a read or write of a local file is short. (`io_uring`,
//! which the guide names, could make them asynchronous later; `io.fs`'s
//! functions are already `async`.)
//!
//! The results, as `net`'s: a count or a handle when not negative, or one
//! of these.

use std::fs::{File, OpenOptions};
use std::io::{ErrorKind, Read, Seek, SeekFrom, Write};
use std::sync::Mutex;
use std::vec::Vec;

/// No such file.
pub const NOT_FOUND: i64 = -2;
/// The system refused access.
pub const PERMISSION_DENIED: i64 = -3;
/// Anything else, such as a closed handle.
pub const FAILED: i64 = -5;

/// An open file, and whether it was opened to append.
struct Open {
    file: File,
    appends: bool,
}

/// The open files; a closed one leaves `None`, reused by the next open.
static FILES: Mutex<Vec<Option<Open>>> = Mutex::new(Vec::new());

fn code(e: &std::io::Error) -> i64 {
    match e.kind() {
        ErrorKind::NotFound => NOT_FOUND,
        ErrorKind::PermissionDenied => PERMISSION_DENIED,
        _ => FAILED,
    }
}

/// `f(file)` for handle `h`, or [`FAILED`] if it isn't open.
fn with(h: i32, f: impl FnOnce(&mut File) -> std::io::Result<i64>) -> i64 {
    with_open(h, |o| f(&mut o.file))
}

fn with_open(h: i32, f: impl FnOnce(&mut Open) -> std::io::Result<i64>) -> i64 {
    let Ok(mut files) = FILES.lock() else {
        return FAILED;
    };
    match files.get_mut(h as usize).and_then(Option::as_mut) {
        Some(open) => f(open).unwrap_or_else(|e| code(&e)),
        None => FAILED,
    }
}

fn text<'a>(ptr: *const u8, len: i64) -> &'a [u8] {
    if len <= 0 {
        return &[];
    }
    unsafe { core::slice::from_raw_parts(ptr, len as usize) }
}

fn path<'a>(ptr: *const u8, len: i64) -> Option<&'a str> {
    core::str::from_utf8(text(ptr, len)).ok()
}

/// Opens the file at `path`: `access` 0 reads, 1 writes (creating it, and
/// emptying it if it exists), 2 appends (creating it).
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_fs_open(ptr: *const u8, len: i64, access: u32) -> i32 {
    let Some(path) = path(ptr, len) else {
        return FAILED as i32;
    };
    let mut o = OpenOptions::new();
    match access {
        0 => o.read(true),
        1 => o.read(true).write(true).create(true).truncate(true),
        _ => o.read(true).append(true).create(true),
    };
    let file = match o.open(path) {
        Ok(f) => Open {
            file: f,
            appends: access >= 2,
        },
        Err(e) => return code(&e) as i32,
    };
    let Ok(mut files) = FILES.lock() else {
        return FAILED as i32;
    };
    let h = match files.iter().position(Option::is_none) {
        Some(h) => {
            files[h] = Some(file);
            h
        }
        None => {
            files.push(Some(file));
            files.len() - 1
        }
    };
    h as i32
}

/// Reads from where the last read or write ended into `buf`: the count, 0
/// at the end.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_fs_read(h: i32, buf: *mut u8, len: i64) -> i64 {
    if len <= 0 {
        return 0;
    }
    let buf = unsafe { core::slice::from_raw_parts_mut(buf, len as usize) };
    with(h, |f| f.read(buf).map(|n| n as i64))
}

/// Reads from byte `offset` into `buf`, and leaves the position after it.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_fs_read_at(h: i32, buf: *mut u8, len: i64, offset: u64) -> i64 {
    if len <= 0 {
        return 0;
    }
    let buf = unsafe { core::slice::from_raw_parts_mut(buf, len as usize) };
    with(h, |f| {
        f.seek(SeekFrom::Start(offset))?;
        f.read(buf).map(|n| n as i64)
    })
}

/// Writes all of `bytes` (at the end, for a file opened to append): the
/// count.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_fs_write(h: i32, bytes: *const u8, len: i64) -> i64 {
    let bytes = text(bytes, len);
    with(h, |f| f.write_all(bytes).map(|()| bytes.len() as i64))
}

/// Writes all of `bytes`, as [`aether_rt_fs_write`], and gives the file's
/// length just after them, or an error code. For a file opened to append
/// that's its position, where `O_APPEND` leaves it: `lseek` costs less
/// than asking for the length with `fstat`, which other files need.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_fs_append(h: i32, bytes: *const u8, len: i64) -> i64 {
    let bytes = text(bytes, len);
    with_open(h, |o| {
        o.file.write_all(bytes)?;
        if o.appends {
            o.file.stream_position().map(|p| p as i64)
        } else {
            o.file.metadata().map(|m| m.len() as i64)
        }
    })
}

/// Writes all of a string: as [`aether_rt_fs_write`].
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_fs_write_str(h: i32, text: *const u8, len: i64) -> i64 {
    aether_rt_fs_write(h, text, len)
}

/// The file's length in bytes.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_fs_size(h: i32) -> i64 {
    with(h, |f| f.metadata().map(|m| m.len() as i64))
}

/// Waits until what was written is on the storage device (`fsync`).
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_fs_sync(h: i32) -> i64 {
    with(h, |f| f.sync_all().map(|()| 0))
}

/// Closes handle `h`.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_fs_close(h: i32) {
    if let Ok(mut files) = FILES.lock()
        && let Some(slot) = files.get_mut(h as usize)
    {
        *slot = None;
    }
}

/// Removes the file at `path`.
#[unsafe(no_mangle)]
pub extern "C" fn aether_rt_fs_remove(ptr: *const u8, len: i64) -> i64 {
    let Some(path) = path(ptr, len) else { return FAILED };
    match std::fs::remove_file(path) {
        Ok(()) => 0,
        Err(e) => code(&e),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_append_read_and_remove() {
        let dir = std::env::temp_dir().join(std::format!("aether-rt-fs-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let p = dir.join("a.txt");
        let p = p.to_str().unwrap();
        let h = aether_rt_fs_open(p.as_ptr(), p.len() as i64, 1);
        assert!(h >= 0);
        assert_eq!(aether_rt_fs_write(h, b"abc".as_ptr(), 3), 3);
        aether_rt_fs_close(h);
        let h = aether_rt_fs_open(p.as_ptr(), p.len() as i64, 2);
        assert_eq!(aether_rt_fs_write(h, b"de".as_ptr(), 2), 2);
        assert_eq!(aether_rt_fs_sync(h), 0);
        assert_eq!(aether_rt_fs_size(h), 5);
        aether_rt_fs_close(h);
        let h = aether_rt_fs_open(p.as_ptr(), p.len() as i64, 0);
        let mut buf = [0u8; 8];
        assert_eq!(aether_rt_fs_read(h, buf.as_mut_ptr(), 8), 5);
        assert_eq!(&buf[..5], b"abcde");
        assert_eq!(aether_rt_fs_read_at(h, buf.as_mut_ptr(), 8, 3), 2);
        assert_eq!(&buf[..2], b"de");
        assert_eq!(aether_rt_fs_write(h, b"x".as_ptr(), 1), FAILED);
        aether_rt_fs_close(h);
        assert_eq!(aether_rt_fs_read(h, buf.as_mut_ptr(), 8), FAILED);
        assert_eq!(aether_rt_fs_remove(p.as_ptr(), p.len() as i64), 0);
        assert_eq!(aether_rt_fs_open(p.as_ptr(), p.len() as i64, 0), NOT_FOUND as i32);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
