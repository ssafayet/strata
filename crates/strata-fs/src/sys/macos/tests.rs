// SPDX-License-Identifier: MIT

use std::{
    ffi::OsStr,
    os::{
        fd::{AsFd, OwnedFd},
        unix::fs::PermissionsExt,
    },
};

use rustix::{
    fs::{AtFlags, FileType, Mode, OFlags},
    io::Errno,
};

use super::{
    AT_EMPTY_PATH, O_PATH, ResolveFlags, StatxFlags, inode_flags, mknodat, openat, openat2,
    opened_path, statx,
};

const PIN: OFlags = O_PATH.union(OFlags::CLOEXEC);
const BENEATH: ResolveFlags = ResolveFlags::BENEATH
    .union(ResolveFlags::NO_SYMLINKS)
    .union(ResolveFlags::NO_MAGICLINKS);

/// A temporary folder holding `inner/file`, `inner/link -> file` and `escape -> ..`.
fn fixture() -> (tempfile::TempDir, OwnedFd) {
    let root = tempfile::tempdir().expect("temporary folder");
    std::fs::create_dir(root.path().join("inner")).expect("inner");
    std::fs::write(root.path().join("inner/file"), b"data").expect("file");
    std::os::unix::fs::symlink("file", root.path().join("inner/link")).expect("link");
    std::os::unix::fs::symlink("..", root.path().join("escape")).expect("escape");
    let dir = rustix::fs::open(root.path(), PIN | OFlags::DIRECTORY, Mode::empty()).expect("pin");
    (root, dir)
}

fn open_beneath(dir: &OwnedFd, path: &str, resolve: ResolveFlags) -> Result<OwnedFd, Errno> {
    openat2(
        dir,
        path,
        OFlags::RDONLY | OFlags::CLOEXEC,
        Mode::empty(),
        resolve,
    )
}

#[test]
fn beneath_lookups_refuse_escapes_as_linux_does() {
    let (_root, dir) = fixture();
    let inner = ResolveFlags::BENEATH;
    assert!(open_beneath(&dir, "inner/file", inner).is_ok());
    assert!(open_beneath(&dir, "inner/../inner/file", inner).is_ok());
    for escape in ["..", "inner/../..", "escape/x", "/etc/hosts"] {
        assert_eq!(
            open_beneath(&dir, escape, inner).err(),
            Some(Errno::XDEV),
            "{escape} leaves the folder"
        );
    }
}

#[test]
fn no_symlinks_refuses_every_symlink_on_the_path() {
    let (_root, dir) = fixture();
    assert!(open_beneath(&dir, "inner/file", BENEATH).is_ok());
    assert!(open_beneath(&dir, "inner/link", ResolveFlags::BENEATH).is_ok());
    assert_eq!(
        open_beneath(&dir, "inner/link", BENEATH).err(),
        Some(Errno::LOOP)
    );
}

#[test]
fn no_xdev_refuses_an_entry_on_another_volume() {
    let root = rustix::fs::open("/", PIN | OFlags::DIRECTORY, Mode::empty()).expect("/");
    let devices = openat2(
        &root,
        "dev",
        PIN | OFlags::DIRECTORY,
        Mode::empty(),
        ResolveFlags::NO_XDEV,
    );
    assert_eq!(devices.err(), Some(Errno::XDEV));
    assert!(
        openat2(
            &root,
            "dev",
            PIN | OFlags::DIRECTORY,
            Mode::empty(),
            ResolveFlags::IN_ROOT,
        )
        .is_ok(),
        "IN_ROOT resolves from /"
    );
    let (_root, dir) = fixture();
    let in_root = openat2(
        &dir,
        "inner",
        PIN | OFlags::DIRECTORY,
        Mode::empty(),
        ResolveFlags::IN_ROOT,
    );
    assert_eq!(
        in_root.err(),
        Some(Errno::NOSYS),
        "IN_ROOT below / is refused"
    );
}

#[test]
fn pins_hold_entries_that_cannot_be_read_or_would_block() {
    let (root, dir) = fixture();
    let search_only = root.path().join("search-only");
    std::fs::create_dir(&search_only).expect("folder");
    std::fs::set_permissions(&search_only, std::fs::Permissions::from_mode(0o100)).expect("chmod");
    mknodat(
        dir.as_fd(),
        OsStr::new("fifo"),
        FileType::Fifo,
        Mode::from(0o600),
    )
    .expect("fifo");
    std::os::unix::fs::symlink("missing", root.path().join("dangling")).expect("dangling");

    let kind =
        |fd: &OwnedFd| FileType::from_raw_mode(rustix::fs::fstat(fd).expect("fstat").st_mode);
    let folder = openat(&dir, "search-only", PIN | OFlags::DIRECTORY, Mode::empty());
    assert_eq!(folder.as_ref().map(kind), Ok(FileType::Directory));
    let undeclared = openat(&dir, "search-only", PIN, Mode::empty());
    assert_eq!(undeclared.as_ref().map(kind), Ok(FileType::Directory));
    let fifo = openat(&dir, "fifo", PIN | OFlags::NOFOLLOW, Mode::empty());
    assert_eq!(fifo.as_ref().map(kind), Ok(FileType::Fifo));
    let link = openat(&dir, "dangling", PIN | OFlags::NOFOLLOW, Mode::empty());
    assert_eq!(link.as_ref().map(kind), Ok(FileType::Symlink));
    let followed = openat(&dir, "inner/link", PIN, Mode::empty());
    assert_eq!(followed.as_ref().map(kind), Ok(FileType::RegularFile));
    std::fs::set_permissions(&search_only, std::fs::Permissions::from_mode(0o700)).expect("chmod");
}

#[test]
fn pins_refuse_devices_whose_drivers_an_open_would_run() {
    let devices = rustix::fs::open("/dev", PIN | OFlags::DIRECTORY, Mode::empty()).expect("/dev");
    for device in ["null", "zero"] {
        assert_eq!(
            openat(&devices, device, PIN, Mode::empty()).err(),
            Some(Errno::OPNOTSUPP),
            "{device}"
        );
    }
}

#[test]
fn statx_reports_the_entry_through_a_pin_or_a_name() {
    let (_root, dir) = fixture();
    let mask = StatxFlags::TYPE | StatxFlags::INO;
    let named = statx(&dir, "inner/file", AtFlags::SYMLINK_NOFOLLOW, mask).expect("named");
    let file = openat(&dir, "inner/file", PIN, Mode::empty()).expect("pin");
    let pinned = statx(&file, "", AT_EMPTY_PATH, mask).expect("pinned");
    assert_eq!((named.stx_ino, named.stx_size), (pinned.stx_ino, 4));
    let reported = StatxFlags::from_bits_retain(pinned.stx_mask);
    assert!(reported.contains(StatxFlags::TYPE | StatxFlags::INO));
    assert!(!reported.contains(StatxFlags::MNT_ID));
    let link = statx(&dir, "inner/link", AtFlags::SYMLINK_NOFOLLOW, mask).expect("link");
    assert_eq!(
        super::file_type(u32::from(link.stx_mode)),
        FileType::Symlink
    );
}

#[test]
fn case_folding_follows_how_the_volume_looks_names_up() {
    let (root, dir) = fixture();
    let folds = root.path().join("INNER").exists();
    let flags = inode_flags(dir.as_fd()).expect("flags");
    assert_eq!(flags & 0x4000_0000 != 0, folds);
}

#[test]
fn opened_path_names_the_pinned_entry() {
    let (root, dir) = fixture();
    let file = openat(&dir, "inner/file", PIN, Mode::empty()).expect("pin");
    let canonical = root.path().canonicalize().expect("canonical");
    assert_eq!(
        opened_path(file.as_fd()).expect("path"),
        canonical.join("inner/file")
    );
}

#[test]
fn regular_nodes_are_created_exclusively() {
    let (_root, dir) = fixture();
    let name = OsStr::new("node");
    mknodat(dir.as_fd(), name, FileType::RegularFile, Mode::from(0o640)).expect("node");
    assert_eq!(
        mknodat(dir.as_fd(), name, FileType::RegularFile, Mode::from(0o640)),
        Err(Errno::EXIST)
    );
}

#[test]
fn birth_times_are_not_reported_because_setting_an_older_mtime_rewrites_them() {
    let (root, dir) = fixture();
    let file = root.path().join("inner/file");
    let born = statx(&dir, "inner/file", AtFlags::empty(), StatxFlags::BTIME).expect("stat");
    assert!(!StatxFlags::from_bits_retain(born.stx_mask).contains(StatxFlags::BTIME));
    let older = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(1_000_000);
    std::fs::File::options()
        .write(true)
        .open(&file)
        .and_then(|file| file.set_modified(older))
        .expect("set the modification time");
    let rewritten = statx(&dir, "inner/file", AtFlags::empty(), StatxFlags::BTIME).expect("stat");
    assert_eq!(rewritten.stx_btime.tv_sec, 1_000_000);
    assert_ne!(rewritten.stx_btime.tv_sec, born.stx_btime.tv_sec);
}

/// The temporary folder is on the startup disk's APFS volume, which swaps two names in place.
#[test]
fn apfs_is_recognised_and_swaps_two_entries() {
    let (root, dir) = fixture();
    assert_eq!(
        super::fs_kind_at(root.path()),
        Some(super::APFS_SUPER_MAGIC)
    );
    std::fs::write(root.path().join("a"), b"first").expect("a");
    std::fs::create_dir(root.path().join("b")).expect("b");
    rustix::fs::renameat_with(&dir, "a", &dir, "b", rustix::fs::RenameFlags::EXCHANGE)
        .expect("APFS swaps the two names");
    assert!(root.path().join("a").is_dir());
    assert_eq!(std::fs::read(root.path().join("b")).expect("b"), b"first");
}

/// `chflags hidden` hides an entry as a leading dot does; a link to it stays shown.
#[test]
fn the_hidden_flag_hides_the_entry_but_not_links_to_it() {
    let (root, _dir) = fixture();
    let file = root.path().join("inner/file");
    assert!(!super::hidden_by_flag(&file));
    let status = std::process::Command::new("chflags")
        .arg("hidden")
        .arg(&file)
        .status()
        .expect("chflags runs");
    assert!(status.success());
    assert!(super::hidden_by_flag(&file));
    assert!(!super::hidden_by_flag(&root.path().join("inner/link")));
}
