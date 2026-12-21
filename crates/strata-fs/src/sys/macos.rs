// SPDX-License-Identifier: MIT

//! The macOS emulation of Linux's file-system vocabulary. Each item says what it guarantees and
//! where it falls short of Linux; docs/macos-port.md records the probes behind it.

use std::{
    ffi::CStr,
    ops::{BitOr, BitOrAssign},
    os::fd::{AsFd, AsRawFd, BorrowedFd, OwnedFd},
    sync::OnceLock,
};

use rustix::{
    fs::{AtFlags, FileType, Mode, OFlags},
    io::{self, Errno},
    path::Arg,
};

/// `O_RESOLVE_BENEATH` from `<sys/fcntl.h>`, which `libc` does not name yet.
const O_RESOLVE_BENEATH: OFlags = OFlags::from_bits_retain(0x0000_1000);
/// `AT_FDONLY`: `fstatat` reads the descriptor and ignores the path.
const AT_FDONLY: u32 = 0x0400;
/// `O_SEARCH`: a directory opened for lookups only, which needs search permission alone.
const O_SEARCH: OFlags = OFlags::from_bits_retain(libc::O_SEARCH.cast_unsigned());
/// `O_EVTONLY`: a descriptor that reads and writes nothing, the nearest thing to `O_PATH`.
const O_EVTONLY: OFlags = OFlags::from_bits_retain(libc::O_EVTONLY.cast_unsigned());

/// Linux's `O_PATH`, which [`openat`] turns into a pin: `O_SEARCH` for a directory and
/// `O_EVTONLY` for anything else. Passed to the kernel untranslated it is still `O_EVTONLY`.
pub(crate) const O_PATH: OFlags = O_EVTONLY;
/// Linux's `AT_EMPTY_PATH`, which [`statx`] honours as `fstat`.
pub(crate) const AT_EMPTY_PATH: AtFlags = AtFlags::from_bits_retain(AT_FDONLY);
/// macOS has no attribute cache to bypass or force.
pub(crate) const AT_STATX_DONT_SYNC: AtFlags = AtFlags::empty();
/// macOS has no attribute cache to bypass or force.
pub(crate) const AT_STATX_FORCE_SYNC: AtFlags = AtFlags::empty();

/// `f_type` as the mount profiles compare it with Linux's magic numbers: a C `long`, as on
/// 64-bit Linux.
pub(crate) type FsWord = i64;

const FUSE_SUPER_MAGIC: FsWord = 0x6573_5546;
const MSDOS_SUPER_MAGIC: FsWord = 0x4d44;
const EXFAT_SUPER_MAGIC: FsWord = 0x2011_bab0;
const NFS_SUPER_MAGIC: FsWord = 0x6969;
const SMB2_MAGIC_NUMBER: FsWord = 0xfe53_4d42;
const NTFS_SB_MAGIC: FsWord = 0x5346_544e;
/// Linux's HFS+ magic.
pub(crate) const HFSPLUS_SUPER_MAGIC: FsWord = 0x482b;
/// The APFS container superblock's magic, `NXSB`, as Linux's APFS drivers report it.
pub(crate) const APFS_SUPER_MAGIC: FsWord = 0x4253_584e;

/// A device number as the identities store it: `st_dev`'s bits, as `makedev` builds them.
pub(crate) fn device(raw: libc::dev_t) -> u64 {
    u64::from(raw.cast_unsigned())
}

/// The inverse of `major` and `minor` for macOS's 8-bit major, 24-bit minor `dev_t`.
pub(crate) fn makedev(major: u32, minor: u32) -> u64 {
    (u64::from(major) << 24) | u64::from(minor & 0x00ff_ffff)
}

/// The type in a `st_mode` or `stx_mode` value.
pub(crate) fn file_type(mode: u32) -> FileType {
    FileType::from_raw_mode(u16::try_from(mode & 0o170_000).unwrap_or_default())
}

/// Permission bits as `rustix` takes them.
pub(crate) fn mode(bits: u32) -> Mode {
    Mode::from_raw_mode(u16::try_from(bits & 0o7777).unwrap_or_default())
}

/// A `st_mode` value, whose width differs between targets.
pub(crate) fn raw_mode(mode: libc::mode_t) -> u32 {
    u32::from(mode)
}

/// Linux's `RESOLVE_*` flags for [`openat2`].
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct ResolveFlags(u8);

impl ResolveFlags {
    pub(crate) const BENEATH: Self = Self(1);
    pub(crate) const IN_ROOT: Self = Self(1 << 1);
    pub(crate) const NO_MAGICLINKS: Self = Self(1 << 2);
    pub(crate) const NO_SYMLINKS: Self = Self(1 << 3);
    pub(crate) const NO_XDEV: Self = Self(1 << 4);

    pub(crate) const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }

    pub(crate) const fn union(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOr for ResolveFlags {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

impl BitOrAssign for ResolveFlags {
    fn bitor_assign(&mut self, other: Self) {
        self.0 |= other.0;
    }
}

/// Linux's `STATX_*` mask bits, with Linux's values.
#[derive(Clone, Copy, Debug, Default, Eq, PartialEq)]
pub(crate) struct StatxFlags(u32);

impl StatxFlags {
    pub(crate) const TYPE: Self = Self(0x0001);
    pub(crate) const MODE: Self = Self(0x0002);
    pub(crate) const NLINK: Self = Self(0x0004);
    pub(crate) const UID: Self = Self(0x0008);
    pub(crate) const GID: Self = Self(0x0010);
    pub(crate) const ATIME: Self = Self(0x0020);
    pub(crate) const MTIME: Self = Self(0x0040);
    pub(crate) const CTIME: Self = Self(0x0080);
    pub(crate) const INO: Self = Self(0x0100);
    pub(crate) const SIZE: Self = Self(0x0200);
    pub(crate) const BLOCKS: Self = Self(0x0400);
    pub(crate) const BTIME: Self = Self(0x0800);
    pub(crate) const MNT_ID: Self = Self(0x1000);

    /// What `fstatat` reports. Mount ids do not exist on macOS, and the birth time is left
    /// out: setting a modification time earlier than it moves it back, so it cannot identify
    /// an entry as Linux's can.
    const REPORTED: Self = Self(0x07ff);

    pub(crate) const fn empty() -> Self {
        Self(0)
    }

    pub(crate) const fn from_bits_retain(bits: u32) -> Self {
        Self(bits)
    }

    pub(crate) const fn bits(self) -> u32 {
        self.0
    }

    pub(crate) const fn contains(self, other: Self) -> bool {
        self.0 & other.0 == other.0
    }
}

impl BitOr for StatxFlags {
    type Output = Self;

    fn bitor(self, other: Self) -> Self {
        Self(self.0 | other.0)
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct StatxTimestamp {
    pub tv_sec: i64,
    pub tv_nsec: u32,
}

/// The fields of Linux's `struct statx` that Strata reads, filled from `fstatat`.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Statx {
    pub stx_mask: u32,
    pub stx_mode: u16,
    pub stx_nlink: u32,
    pub stx_uid: u32,
    pub stx_gid: u32,
    pub stx_ino: u64,
    pub stx_size: u64,
    pub stx_blocks: u64,
    pub stx_atime: StatxTimestamp,
    pub stx_btime: StatxTimestamp,
    pub stx_ctime: StatxTimestamp,
    pub stx_mtime: StatxTimestamp,
    pub stx_dev_major: u32,
    pub stx_dev_minor: u32,
    /// Always 0: `stx_mask` never reports `MNT_ID`.
    pub stx_mnt_id: u64,
}

fn timestamp(seconds: libc::time_t, nanoseconds: libc::c_long) -> StatxTimestamp {
    StatxTimestamp {
        tv_sec: seconds,
        tv_nsec: u32::try_from(nanoseconds).unwrap_or_default(),
    }
}

/// `statx` through `fstatat`: every basic field, never a mount id or birth time.
pub(crate) fn statx<Fd: AsFd, P: Arg>(
    dir: Fd,
    path: P,
    flags: AtFlags,
    _mask: StatxFlags,
) -> io::Result<Statx> {
    let dir = dir.as_fd();
    let path = path.into_c_str()?;
    let stat = if flags.contains(AT_EMPTY_PATH) && path.is_empty() {
        stat_directory(dir)?
    } else {
        let follow = flags & (AtFlags::SYMLINK_NOFOLLOW | AtFlags::SYMLINK_FOLLOW);
        rustix::fs::statat(dir, &*path, follow)?
    };
    let dev = device(stat.st_dev);
    Ok(Statx {
        stx_mask: StatxFlags::REPORTED.bits(),
        stx_mode: stat.st_mode,
        stx_nlink: u32::from(stat.st_nlink),
        stx_uid: stat.st_uid,
        stx_gid: stat.st_gid,
        stx_ino: stat.st_ino,
        stx_size: u64::try_from(stat.st_size).unwrap_or_default(),
        stx_blocks: u64::try_from(stat.st_blocks).unwrap_or_default(),
        stx_atime: timestamp(stat.st_atime, stat.st_atime_nsec),
        stx_btime: timestamp(stat.st_birthtime, stat.st_birthtime_nsec),
        stx_ctime: timestamp(stat.st_ctime, stat.st_ctime_nsec),
        stx_mtime: timestamp(stat.st_mtime, stat.st_mtime_nsec),
        stx_dev_major: u32::try_from(dev >> 24).unwrap_or_default(),
        stx_dev_minor: u32::try_from(dev & 0x00ff_ffff).unwrap_or_default(),
        stx_mnt_id: 0,
    })
}

/// `fstat`, which `AT_FDCWD` cannot take: the working directory is then stated as `.`.
fn stat_directory(dir: BorrowedFd<'_>) -> io::Result<rustix::fs::Stat> {
    if dir.as_raw_fd() == libc::AT_FDCWD {
        rustix::fs::statat(dir, c".", AtFlags::empty())
    } else {
        rustix::fs::fstat(dir)
    }
}

pub(crate) fn open<P: Arg>(path: P, flags: OFlags, mode: Mode) -> io::Result<OwnedFd> {
    openat(rustix::fs::CWD, path, flags, mode)
}

/// `openat`, with [`O_PATH`] turned into the pin macOS offers.
pub(crate) fn openat<Fd: AsFd, P: Arg>(
    dir: Fd,
    path: P,
    flags: OFlags,
    mode: Mode,
) -> io::Result<OwnedFd> {
    if flags.contains(O_PATH) {
        pin(dir.as_fd(), &path.into_c_str()?, flags.difference(O_PATH))
    } else {
        rustix::fs::openat(dir, path, flags, mode)
    }
}

/// An `O_PATH` pin. A directory is opened with `O_SEARCH`, so search permission is enough; any
/// other entry with `O_EVTONLY`, which needs read permission, so an unreadable file cannot be
/// pinned. `O_NOFOLLOW` pins a symlink itself, through `O_SYMLINK`, as Linux does. A device is
/// refused: opening one runs its driver, which `O_PATH` never does.
fn pin(dir: BorrowedFd<'_>, path: &CStr, flags: OFlags) -> io::Result<OwnedFd> {
    if flags.contains(OFlags::DIRECTORY) {
        return rustix::fs::openat(dir, path, flags | O_SEARCH, Mode::empty());
    }
    let no_follow = flags.contains(OFlags::NOFOLLOW);
    let kind = file_type(raw_mode(
        rustix::fs::statat(dir, path, lookup_flags(flags, no_follow))?.st_mode,
    ));
    let opened = match kind {
        FileType::Directory => rustix::fs::openat(dir, path, flags | O_SEARCH, Mode::empty()),
        FileType::CharacterDevice | FileType::BlockDevice => return Err(Errno::OPNOTSUPP),
        _ => {
            let mut pin = flags.difference(OFlags::NOFOLLOW) | O_EVTONLY | OFlags::NONBLOCK;
            if no_follow {
                pin |= OFlags::SYMLINK;
            }
            rustix::fs::openat(dir, path, pin, Mode::empty())
        }
    }?;
    let opened_kind = file_type(raw_mode(rustix::fs::fstat(&opened)?.st_mode));
    if matches!(
        opened_kind,
        FileType::CharacterDevice | FileType::BlockDevice
    ) {
        return Err(Errno::OPNOTSUPP);
    }
    Ok(opened)
}

/// The `fstatat` flags that look an entry up as `flags` would open it.
fn lookup_flags(flags: OFlags, no_follow: bool) -> AtFlags {
    /// `AT_SYMLINK_NOFOLLOW_ANY` and `AT_RESOLVE_BENEATH` from `<sys/fcntl.h>`.
    const AT_SYMLINK_NOFOLLOW_ANY: u32 = 0x0800;
    const AT_RESOLVE_BENEATH: u32 = 0x2000;
    let mut at = if no_follow {
        AtFlags::SYMLINK_NOFOLLOW
    } else {
        AtFlags::empty()
    };
    if flags.contains(OFlags::NOFOLLOW_ANY) && !no_follow {
        at |= AtFlags::from_bits_retain(AT_SYMLINK_NOFOLLOW_ANY);
    }
    if flags.contains(O_RESOLVE_BENEATH) {
        at |= AtFlags::from_bits_retain(AT_RESOLVE_BENEATH);
    }
    at
}

/// `openat2`. `BENEATH` is `O_RESOLVE_BENEATH`, and `NO_SYMLINKS` is `O_NOFOLLOW_ANY`. macOS
/// has no magic links. `NO_XDEV` compares the opened entry's device with the folder's, which
/// catches a final component on another volume but not a path that leaves and comes back.
/// `IN_ROOT` is only supported from `/`, where it is plain resolution. An escape fails with
/// `EXDEV`, as on Linux, not macOS's `ENOTCAPABLE`.
pub(crate) fn openat2<Fd: AsFd, P: Arg>(
    dir: Fd,
    path: P,
    flags: OFlags,
    mode: Mode,
    resolve: ResolveFlags,
) -> io::Result<OwnedFd> {
    let dir = dir.as_fd();
    let mut flags = flags;
    if resolve.contains(ResolveFlags::IN_ROOT) && !is_filesystem_root(dir)? {
        return Err(Errno::NOSYS);
    }
    if resolve.contains(ResolveFlags::BENEATH) {
        if !beneath_enforced() {
            return Err(Errno::NOSYS);
        }
        flags |= O_RESOLVE_BENEATH;
    }
    if resolve.contains(ResolveFlags::NO_SYMLINKS) {
        flags |= OFlags::NOFOLLOW_ANY;
    }
    let opened = openat(dir, path, flags, mode).map_err(|error| {
        if error.raw_os_error() == libc::ENOTCAPABLE {
            Errno::XDEV
        } else {
            error
        }
    })?;
    if resolve.contains(ResolveFlags::NO_XDEV)
        && rustix::fs::fstat(&opened)?.st_dev != stat_directory(dir)?.st_dev
    {
        return Err(Errno::XDEV);
    }
    Ok(opened)
}

fn is_filesystem_root(dir: BorrowedFd<'_>) -> io::Result<bool> {
    let here = stat_directory(dir)?;
    let root = rustix::fs::stat(c"/")?;
    Ok((here.st_dev, here.st_ino) == (root.st_dev, root.st_ino))
}

/// Whether this kernel refuses `..` beneath a folder. `O_RESOLVE_BENEATH` reuses the value of
/// an old internal flag, so a kernel without it could ignore it and resolve outside the folder.
fn beneath_enforced() -> bool {
    static ENFORCED: OnceLock<bool> = OnceLock::new();
    *ENFORCED.get_or_init(|| {
        let flags = OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC;
        let escaped = rustix::fs::open(c"/usr", flags, Mode::empty()).and_then(|usr| {
            rustix::fs::openat(&usr, c"..", flags | O_RESOLVE_BENEATH, Mode::empty())
        });
        let enforced = escaped.is_err();
        if !enforced {
            tracing::error!("this kernel ignores O_RESOLVE_BENEATH; refusing beneath lookups");
        }
        enforced
    })
}

/// `f_type` and the longest name, with the network and removable filesystems Strata tells
/// apart reported as their Linux magic numbers.
pub(crate) fn statfs_kind(fd: BorrowedFd<'_>) -> Option<(FsWord, u32)> {
    let stat = rustix::fs::fstatfs(fd).ok()?;
    let name_max = pathconf(fd, libc::_PC_NAME_MAX)
        .and_then(|max| u32::try_from(max).ok())
        .unwrap_or(0);
    Some((fs_kind(&stat), name_max))
}

/// `f_type` of the filesystem holding `path`.
#[cfg(any(test, feature = "test-support"))]
pub(crate) fn fs_kind_at(path: &std::path::Path) -> Option<FsWord> {
    rustix::fs::statfs(path).ok().map(|stat| fs_kind(&stat))
}

fn fs_kind(stat: &libc::statfs) -> FsWord {
    let name: Vec<u8> = stat
        .f_fstypename
        .iter()
        .map(|byte| byte.cast_unsigned())
        .take_while(|byte| *byte != 0)
        .collect();
    match name.as_slice() {
        b"msdos" => MSDOS_SUPER_MAGIC,
        b"exfat" => EXFAT_SUPER_MAGIC,
        b"nfs" => NFS_SUPER_MAGIC,
        b"smbfs" => SMB2_MAGIC_NUMBER,
        b"ntfs" => NTFS_SB_MAGIC,
        b"apfs" => APFS_SUPER_MAGIC,
        b"hfs" => HFSPLUS_SUPER_MAGIC,
        b"macfuse" | b"osxfuse" | b"fusefs" => FUSE_SUPER_MAGIC,
        _ => FsWord::from(stat.f_type),
    }
}

/// Whether the entry carries `UF_HIDDEN`, which Finder hides it for (`chflags hidden`), as
/// `~/Library` does. The entry itself, not a link's target.
pub(crate) fn hidden_by_flag(path: &std::path::Path) -> bool {
    rustix::fs::statat(rustix::fs::CWD, path, AtFlags::SYMLINK_NOFOLLOW)
        .is_ok_and(|stat| stat.st_flags & libc::UF_HIDDEN != 0)
}

/// Linux's inode flags that Strata reads, from `st_flags` and the volume's case sensitivity.
pub(crate) fn inode_flags(fd: BorrowedFd<'_>) -> io::Result<u32> {
    const FS_IMMUTABLE_FL: u32 = 0x0000_0010;
    const FS_APPEND_FL: u32 = 0x0000_0020;
    const FS_CASEFOLD_FL: u32 = 0x4000_0000;
    let stat = rustix::fs::fstat(fd)?;
    let mut flags = 0;
    if stat.st_flags & (libc::UF_IMMUTABLE | libc::SF_IMMUTABLE) != 0 {
        flags |= FS_IMMUTABLE_FL;
    }
    if stat.st_flags & (libc::UF_APPEND | libc::SF_APPEND) != 0 {
        flags |= FS_APPEND_FL;
    }
    if pathconf(fd, libc::_PC_CASE_SENSITIVE) == Some(0) {
        flags |= FS_CASEFOLD_FL;
    }
    Ok(flags)
}

#[expect(unsafe_code, reason = "rustix has no fpathconf")]
fn pathconf(fd: BorrowedFd<'_>, name: libc::c_int) -> Option<libc::c_long> {
    // SAFETY: fpathconf reads a descriptor the borrow keeps open; no pointers are involved.
    let value = unsafe { libc::fpathconf(fd.as_raw_fd(), name) };
    (value >= 0).then_some(value)
}

/// The path a descriptor was opened at, as `/proc/self/fd/N` gives it on Linux.
pub(crate) fn opened_path(fd: BorrowedFd<'_>) -> std::io::Result<std::path::PathBuf> {
    use std::os::unix::ffi::OsStringExt;
    let path = rustix::fs::getpath(fd)?;
    Ok(std::ffi::OsString::from_vec(path.into_bytes()).into())
}

/// The path and `(device, inode)` of whatever `fd` names now, if it is open.
#[cfg(any(test, feature = "test-support"))]
#[expect(unsafe_code, reason = "`fd` may be closed, so it cannot be borrowed")]
pub(crate) fn raw_fd_target(fd: std::os::fd::RawFd) -> Option<(std::path::PathBuf, (u64, u64))> {
    use std::os::unix::ffi::OsStrExt;
    let mut path = [0_u8; libc::PATH_MAX as usize];
    // SAFETY: F_GETPATH writes at most MAXPATHLEN bytes into `path`, which holds PATH_MAX; an
    // fd that is not open fails with EBADF.
    if unsafe { libc::fcntl(fd, libc::F_GETPATH, path.as_mut_ptr()) } == -1 {
        return None;
    }
    // SAFETY: `stat` is plain data, for which all zeroes is a valid value.
    let mut stat = unsafe { std::mem::zeroed::<libc::stat>() };
    // SAFETY: `stat` is a valid `struct stat` the call fills; an fd that is not open fails.
    if unsafe { libc::fstat(fd, &raw mut stat) } == -1 {
        return None;
    }
    let path = CStr::from_bytes_until_nul(&path).ok()?;
    let path = std::path::PathBuf::from(std::ffi::OsStr::from_bytes(path.to_bytes()));
    Some((path, (device(stat.st_dev), stat.st_ino)))
}

/// `fdatasync`. `F_FULLFSYNC` also flushes the drive's write cache, which `fsync` does not on
/// macOS.
pub(crate) fn sync_data(fd: BorrowedFd<'_>) -> io::Result<()> {
    rustix::fs::fcntl_fullfsync(fd)
}

/// `syncfs`. macOS has none; `F_FULLFSYNC` flushes the drive the descriptor's volume is on.
pub(crate) fn sync_fs<Fd: AsFd>(fd: Fd) -> io::Result<()> {
    rustix::fs::fcntl_fullfsync(fd)
}

/// Cloning into an open file. macOS clones by name only (`clonefileat`), so copies read and
/// write.
pub(crate) fn clone_into(_target: BorrowedFd<'_>, _source: BorrowedFd<'_>) -> io::Result<()> {
    Err(Errno::OPNOTSUPP)
}

/// `copy_file_range`, which macOS lacks: `ENOSYS` makes copies read and write.
pub(crate) fn copy_file_range(
    _source: BorrowedFd<'_>,
    _source_offset: u64,
    _target: BorrowedFd<'_>,
    _target_offset: u64,
    _len: usize,
) -> io::Result<usize> {
    Err(Errno::NOSYS)
}

/// `O_TMPFILE`, which macOS lacks: copies stage under a named temporary file.
pub(crate) fn open_tmpfile(_dir: BorrowedFd<'_>, _mode: Mode) -> io::Result<OwnedFd> {
    Err(Errno::OPNOTSUPP)
}

/// Linking an open file into a folder, which macOS cannot do.
pub(crate) fn link_descriptor(
    _fd: BorrowedFd<'_>,
    _dir: BorrowedFd<'_>,
    _name: &std::ffi::OsStr,
    _through_proc: bool,
) -> io::Result<()> {
    Err(Errno::OPNOTSUPP)
}

/// Makes a node that is not a device: a regular file through an exclusive create, a FIFO
/// through `mkfifoat`, and anything else through `mknodat`.
#[expect(unsafe_code, reason = "rustix has no mknodat or mkfifoat on macOS")]
pub(crate) fn mknodat<Fd: AsFd, P: Arg>(
    dir: Fd,
    path: P,
    kind: FileType,
    permissions: Mode,
) -> io::Result<()> {
    let dir = dir.as_fd();
    let path = path.into_c_str()?;
    if kind == FileType::RegularFile {
        let flags =
            OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::NOFOLLOW | OFlags::CLOEXEC;
        return rustix::fs::openat(dir, &*path, flags, permissions).map(drop);
    }
    let bits = permissions.as_raw_mode();
    let result = if kind == FileType::Fifo {
        // SAFETY: `path` is NUL-terminated and outlives the call, which keeps no pointer.
        unsafe { libc::mkfifoat(dir.as_raw_fd(), path.as_ptr(), bits) }
    } else {
        let mode = kind.as_raw_mode() | bits;
        // SAFETY: as above; a device number of 0 makes no device.
        unsafe { libc::mknodat(dir.as_raw_fd(), path.as_ptr(), mode, 0) }
    };
    if result == 0 {
        Ok(())
    } else {
        Err(Errno::from_io_error(&std::io::Error::last_os_error()).unwrap_or(Errno::IO))
    }
}

#[cfg(test)]
pub(crate) fn mkfifoat<Fd: AsFd, P: Arg>(dir: Fd, path: P, permissions: Mode) -> io::Result<()> {
    mknodat(dir, path, FileType::Fifo, permissions)
}

#[cfg(test)]
mod tests;
