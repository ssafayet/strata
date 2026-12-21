// SPDX-License-Identifier: MIT

//! macOS's mount table. `getfsstat` reports the mounts, written as `/proc/self/mountinfo`
//! lines so that one parser reads both systems. macOS offers no descriptor that wakes on a
//! mount change, so the table is read again every [`POLL_INTERVAL`].

#[cfg(test)]
mod tests;

use std::{
    io::{ErrorKind, Read, Write},
    os::unix::{ffi::OsStrExt, net::UnixStream},
    sync::Arc,
    time::Duration,
};

use rustix::{
    event::{PollFd, PollFlags, Timespec, poll},
    io::Errno,
};

use super::{SETTLE, Source, Wake};

const POLL_INTERVAL: Duration = Duration::from_secs(2);
/// `MNT_RDONLY`, `MNT_LOCAL` and `MNT_NOWAIT` from `<sys/mount.h>`.
const MNT_RDONLY: u32 = 0x0000_0001;
const MNT_LOCAL: u32 = 0x0000_1000;
/// `MNT_DONTBROWSE`: a mount Finder does not show, such as the system's own volumes.
const MNT_DONTBROWSE: u32 = 0x0010_0000;
const MNT_NOWAIT: libc::c_int = 2;

pub(super) struct Mounted {
    asked: UnixStream,
    waker: Arc<UnixStream>,
    last: Vec<u8>,
}

impl Mounted {
    pub(super) fn open() -> std::io::Result<Self> {
        let (asked, waker) = UnixStream::pair()?;
        asked.set_nonblocking(true)?;
        waker.set_nonblocking(true)?;
        Ok(Self {
            asked,
            waker: Arc::new(waker),
            last: Vec::new(),
        })
    }

    fn drain(&mut self) {
        let mut bytes = [0; 64];
        while matches!(self.asked.read(&mut bytes), Ok(read) if read > 0) {}
    }
}

impl Source for Mounted {
    fn read(&mut self) -> Vec<u8> {
        let text = mountinfo().unwrap_or_else(|error| {
            tracing::warn!(%error, "could not read the mount table");
            Vec::new()
        });
        self.last.clone_from(&text);
        text
    }

    fn wait(&mut self) -> Option<Wake> {
        let interval = Timespec::try_from(POLL_INTERVAL).ok()?;
        loop {
            let mut fds = [PollFd::new(&self.asked, PollFlags::IN)];
            match poll(&mut fds, Some(&interval)) {
                Ok(0) => {
                    if mountinfo().is_ok_and(|text| text != self.last) {
                        return Some(Wake::Changed);
                    }
                }
                Ok(_) => {
                    self.drain();
                    return Some(Wake::Asked);
                }
                Err(Errno::INTR) => {}
                Err(error) => {
                    tracing::warn!(%error, "could not wait for mount changes");
                    return None;
                }
            }
        }
    }

    fn settle(&mut self) {
        std::thread::sleep(SETTLE);
    }

    fn waker(&self) -> Box<dyn Fn() + Send + Sync> {
        let waker = self.waker.clone();
        Box::new(move || {
            if let Err(error) = (&*waker).write(&[1])
                && error.kind() != ErrorKind::WouldBlock
            {
                tracing::warn!(%error, "could not ask for the mount table");
            }
        })
    }
}

/// The mounted filesystems as mountinfo lines.
pub(in crate::adapters::volume) fn mountinfo() -> std::io::Result<Vec<u8>> {
    let mut text = Vec::with_capacity(4 * 1024);
    for (index, mount) in mounts()?.iter().enumerate() {
        mountinfo_line(&mut text, index + 1, mount);
    }
    Ok(text)
}

#[expect(unsafe_code, reason = "rustix has no getfsstat")]
fn mounts() -> std::io::Result<Vec<libc::statfs>> {
    loop {
        // SAFETY: a null buffer asks only for the number of mounts.
        let count = unsafe { libc::getfsstat(std::ptr::null_mut(), 0, MNT_NOWAIT) };
        let room = usize::try_from(count).map_err(|_| std::io::Error::last_os_error())? + 4;
        // SAFETY: `statfs` is plain data, for which all zeroes is a valid value.
        let mut buffer = vec![unsafe { std::mem::zeroed::<libc::statfs>() }; room];
        let bytes = libc::c_int::try_from(room * size_of::<libc::statfs>())
            .map_err(|_| std::io::Error::from(ErrorKind::OutOfMemory))?;
        // SAFETY: `buffer` holds `bytes` bytes of `statfs` records, and the call keeps no pointer.
        let filled = unsafe { libc::getfsstat(buffer.as_mut_ptr(), bytes, MNT_NOWAIT) };
        let filled = usize::try_from(filled).map_err(|_| std::io::Error::last_os_error())?;
        // A full buffer may have cut the list short: a mount arrived between the two calls.
        if filled < room {
            buffer.truncate(filled);
            return Ok(buffer);
        }
    }
}

fn mountinfo_line(text: &mut Vec<u8>, id: usize, mount: &libc::statfs) {
    let point = field(&mount.f_mntonname);
    let device = crate::sys::device(volume_device(mount, &point));
    let options = if mount.f_flags & MNT_RDONLY == 0 {
        "rw"
    } else {
        "ro"
    };
    let fs_type = linux_fs_type(&field(&mount.f_fstypename));
    let _ = write!(text, "{id} 0 {}:{} / ", device >> 24, device & 0x00ff_ffff);
    escape(text, &point);
    let _ = write!(text, " {options} - {fs_type} ");
    escape(text, &field(&mount.f_mntfromname));
    let hidden = if mount.f_flags & MNT_DONTBROWSE == 0 {
        ""
    } else {
        ",nobrowse"
    };
    let _ = writeln!(text, " {options}{hidden}");
}

/// The `dev_t` that the volume's files report. An APFS volume group reports its Data volume's
/// for every file, the sealed system volume's included, so a local mount's is read from its
/// mount point. A network mount is not looked up, as an unreachable server would block the
/// lookup; its files report the first word of `f_fsid`.
fn volume_device(mount: &libc::statfs, point: &[u8]) -> libc::dev_t {
    let local = (mount.f_flags & MNT_LOCAL != 0)
        .then(|| rustix::fs::lstat(std::ffi::OsStr::from_bytes(point)).ok())
        .flatten();
    local.map_or_else(|| fsid(mount)[0], |stat| stat.st_dev)
}

#[expect(unsafe_code, reason = "libc keeps fsid_t's words private")]
fn fsid(mount: &libc::statfs) -> [i32; 2] {
    // SAFETY: `fsid_t` is `#[repr(C)] struct { int32_t val[2]; }` in <sys/_types/_fsid_t.h>.
    unsafe { std::mem::transmute::<libc::fsid_t, [i32; 2]>(mount.f_fsid) }
}

fn field(chars: &[libc::c_char]) -> Vec<u8> {
    chars
        .iter()
        .map(|char| char.cast_unsigned())
        .take_while(|byte| *byte != 0)
        .collect()
}

/// The name Linux gives the filesystems whose quirks Strata knows.
fn linux_fs_type(name: &[u8]) -> String {
    match name {
        b"msdos" => "vfat".to_owned(),
        b"smbfs" => "cifs".to_owned(),
        b"macfuse" | b"osxfuse" | b"fusefs" => "fuseblk".to_owned(),
        _ => String::from_utf8_lossy(name).into_owned(),
    }
}

/// Mountinfo's escape: space, tab, newline and backslash as three octal digits.
fn escape(text: &mut Vec<u8>, bytes: &[u8]) {
    for &byte in bytes {
        if matches!(byte, b' ' | b'\t' | b'\n' | b'\\') {
            let _ = write!(text, "\\{byte:03o}");
        } else {
            text.push(byte);
        }
    }
}
