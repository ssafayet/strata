// SPDX-License-Identifier: MIT

use std::path::Path;

use super::{escape, mountinfo};
use crate::adapters::volume::MountTable;

#[test]
fn the_root_volume_is_listed_with_the_device_its_files_report() {
    let table = MountTable::parse(mountinfo().expect("getfsstat lists the mounts"));
    let root = table.mount_for(Path::new("/")).expect("/ is mounted");
    let device = crate::sys::device(rustix::fs::stat("/").expect("stat /").st_dev);
    assert_eq!(root.mount_point, Path::new("/"));
    assert_eq!(
        (u64::from(root.device.0) << 24) | u64::from(root.device.1),
        device
    );
    let system = table
        .mount_for(Path::new("/System/Volumes/Data/private"))
        .expect("the data volume is mounted");
    assert_eq!(system.mount_point, Path::new("/System/Volumes/Data"));
}

#[test]
fn awkward_mount_points_survive_the_mountinfo_escape() {
    let point = "/Volumes/My Disk\\ \t\n";
    let mut text = b"1 0 1:2 / ".to_vec();
    escape(&mut text, point.as_bytes());
    text.extend_from_slice(b" rw - apfs /dev/disk9s1 rw\n");
    let table = MountTable::parse(&text);
    let inside = Path::new(point).join("folder");
    let mount = table
        .mount_for(&inside)
        .expect("the escaped mount is found");
    assert_eq!(mount.mount_point, Path::new(point));
    assert_eq!(mount.fs_type, "apfs");
}
