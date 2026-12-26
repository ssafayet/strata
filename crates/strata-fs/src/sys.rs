// SPDX-License-Identifier: MIT

//! Linux's file-system vocabulary on every target.
//!
//! The local operations are race-free through Linux primitives: `O_PATH` pins, `openat2`
//! lookups that stay beneath a folder, and `statx`. Call sites name them through this module.
//! On Linux it re-exports `rustix`; on macOS it emulates each item with the closest kernel
//! primitive, or fails with the error the callers' fallbacks expect (docs/macos-port.md,
//! "Design: file operations on macOS").

#[cfg(target_os = "linux")]
pub(crate) use linux::*;
#[cfg(target_os = "macos")]
pub(crate) use macos::*;

#[cfg(target_os = "macos")]
mod macos;

#[cfg(target_os = "linux")]
mod linux {
    use std::{
        ffi::OsStr,
        os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd},
        path::PathBuf,
    };

    use rustix::{
        fs::{AtFlags, FileType, Mode, OFlags},
        io,
        path::Arg,
    };

    pub(crate) use rustix::fs::{
        FsWord, ResolveFlags, Statx, StatxFlags, makedev, open, openat, openat2, statx,
    };

    pub(crate) const O_PATH: OFlags = OFlags::PATH;
    pub(crate) const AT_EMPTY_PATH: AtFlags = AtFlags::EMPTY_PATH;
    pub(crate) const AT_STATX_DONT_SYNC: AtFlags = AtFlags::STATX_DONT_SYNC;
    pub(crate) const AT_STATX_FORCE_SYNC: AtFlags = AtFlags::STATX_FORCE_SYNC;

    /// A device number as the identities store it.
    pub(crate) fn device(raw: rustix::fs::Dev) -> u64 {
        raw
    }

    /// The type in a `st_mode` or `stx_mode` value.
    pub(crate) fn file_type(mode: u32) -> FileType {
        FileType::from_raw_mode(mode)
    }

    /// Permission bits as `rustix` takes them.
    pub(crate) fn mode(bits: u32) -> Mode {
        Mode::from_raw_mode(bits)
    }

    /// A `st_mode` value, whose width differs between targets.
    pub(crate) fn raw_mode(mode: rustix::fs::RawMode) -> u32 {
        mode
    }

    /// `f_type` and `f_namelen`.
    pub(crate) fn statfs_kind(fd: BorrowedFd<'_>) -> Option<(FsWord, u32)> {
        rustix::fs::fstatfs(fd)
            .ok()
            .map(|stat| (stat.f_type, u32::try_from(stat.f_namelen).unwrap_or(0)))
    }

    /// The path and `(device, inode)` of whatever `fd` names now, if it is open.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn raw_fd_target(fd: std::os::fd::RawFd) -> Option<(PathBuf, (u64, u64))> {
        use std::os::unix::fs::MetadataExt;
        let link = format!("/proc/self/fd/{fd}");
        let path = std::fs::read_link(&link).ok()?;
        let file = std::fs::metadata(&link).ok()?;
        Some((path, (file.dev(), file.ino())))
    }

    /// `f_type` of the filesystem holding `path`.
    #[cfg(any(test, feature = "test-support"))]
    pub(crate) fn fs_kind_at(path: &std::path::Path) -> Option<FsWord> {
        rustix::fs::statfs(path).ok().map(|stat| stat.f_type)
    }

    /// The inode flags (`FS_IOC_GETFLAGS`).
    pub(crate) fn inode_flags(fd: BorrowedFd<'_>) -> io::Result<u32> {
        rustix::fs::ioctl_getflags(fd).map(|flags| flags.bits())
    }

    /// The path a descriptor was opened at.
    pub(crate) fn opened_path(fd: BorrowedFd<'_>) -> std::io::Result<PathBuf> {
        std::fs::read_link(format!("/proc/self/fd/{}", fd.as_raw_fd()))
    }

    pub(crate) fn sync_data(fd: BorrowedFd<'_>) -> io::Result<()> {
        rustix::fs::fdatasync(fd)
    }

    pub(crate) fn sync_fs<Fd: AsFd>(fd: Fd) -> io::Result<()> {
        rustix::fs::syncfs(fd)
    }

    /// Linux hides only by name.
    pub(crate) fn hidden_by_flag(_path: &std::path::Path) -> bool {
        false
    }

    /// `FICLONE`: `target` shares `source`'s blocks.
    pub(crate) fn clone_into(target: BorrowedFd<'_>, source: BorrowedFd<'_>) -> io::Result<()> {
        rustix::fs::ioctl_ficlone(target, source)
    }

    pub(crate) fn copy_file_range(
        source: BorrowedFd<'_>,
        mut source_offset: u64,
        target: BorrowedFd<'_>,
        mut target_offset: u64,
        len: usize,
    ) -> io::Result<usize> {
        rustix::fs::copy_file_range(
            source,
            Some(&mut source_offset),
            target,
            Some(&mut target_offset),
            len,
        )
    }

    pub(crate) fn open_tmpfile(dir: BorrowedFd<'_>, mode: Mode) -> io::Result<OwnedFd> {
        rustix::fs::openat(
            dir,
            ".",
            OFlags::TMPFILE | OFlags::RDWR | OFlags::CLOEXEC,
            mode,
        )
    }

    /// Links an open file at `dir`/`name`, through `/proc` where `AT_EMPTY_PATH` needs a
    /// capability.
    pub(crate) fn link_descriptor(
        fd: BorrowedFd<'_>,
        dir: BorrowedFd<'_>,
        name: &OsStr,
        through_proc: bool,
    ) -> io::Result<()> {
        if through_proc {
            rustix::fs::linkat(
                rustix::fs::CWD,
                format!("/proc/self/fd/{}", fd.as_raw_fd()),
                dir,
                name,
                AtFlags::SYMLINK_FOLLOW,
            )
        } else {
            rustix::fs::linkat(fd, "", dir, name, AtFlags::EMPTY_PATH)
        }
    }

    /// Makes a node that is not a device.
    pub(crate) fn mknodat<Fd: AsFd, P: Arg>(
        dir: Fd,
        path: P,
        kind: FileType,
        permissions: Mode,
    ) -> io::Result<()> {
        rustix::fs::mknodat(dir, path, kind, permissions, 0)
    }

    #[cfg(test)]
    pub(crate) fn mkfifoat<Fd: AsFd, P: Arg>(
        dir: Fd,
        path: P,
        permissions: Mode,
    ) -> io::Result<()> {
        rustix::fs::mkfifoat(dir, path, permissions)
    }
}
