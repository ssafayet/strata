// SPDX-License-Identifier: MIT

use std::path::PathBuf;

use strata_core::model::Location;

use super::{answer, mounts, script, share_and_folder};

#[test]
fn an_address_mounts_its_share_and_leads_to_the_folder_inside() {
    let cases: &[(&str, Option<(&str, &str)>)] = &[
        ("smb://nas/media", Some(("smb://nas/media", ""))),
        (
            "smb://ana@nas.local/media/Films/2024/",
            Some(("smb://ana@nas.local/media", "Films/2024")),
        ),
        (
            "SMB://nas/media/My%20Films?x=1#top",
            Some(("smb://nas/media", "My Films")),
        ),
        (
            "afp://mac.local/Public/a",
            Some(("afp://mac.local/Public", "a")),
        ),
        // Without a share, macOS asks which one.
        ("smb://nas", Some(("smb://nas", ""))),
        ("smb://nas/", Some(("smb://nas", ""))),
        (
            "nfs://srv/exports/home/ana",
            Some(("nfs://srv/exports/home/ana", "")),
        ),
        // WebDAV mounts as HTTP, the whole address, as FTP does.
        (
            "davs://cloud.example/remote.php/dav/files/ana",
            Some(("https://cloud.example/remote.php/dav/files/ana", "")),
        ),
        ("dav://intranet/docs", Some(("http://intranet/docs", ""))),
        (
            "ftp://mirror.example/pub",
            Some(("ftp://mirror.example/pub", "")),
        ),
        // GVfs's other schemes are not macOS's.
        ("sftp://host/home", None),
        // A folder that would climb out of the share, or name a slash, leads nowhere.
        ("smb://nas/media/../etc", None),
        ("smb://nas/media/a%2Fb", None),
        ("smb:///media", None),
    ];
    for (uri, want) in cases {
        let want = want.map(|(share, folder)| (share.to_owned(), PathBuf::from(folder)));
        assert_eq!(share_and_folder(uri), want, "{uri}");
    }
    assert!(mounts(&Location::uri("smb://nas/media")));
    assert!(mounts(&Location::uri("AFP://mac/Public")));
    assert!(mounts(&Location::uri("davs://cloud.example/dav")));
    assert!(!mounts(&Location::uri("sftp://host/home")));
    assert!(!mounts(&Location::local("/Volumes/media")));
}

#[test]
fn the_script_quotes_the_address_and_osascript_answers_become_mount_points_or_errors() {
    assert_eq!(
        script(r#"smb://nas/a"b\c"#),
        "POSIX path of (mount volume \"smb://nas/a\\\"b\\\\c\")\n"
    );
    assert_eq!(
        answer(true, "/Volumes/media/\n", "").expect("a mount point"),
        PathBuf::from("/Volumes/media")
    );
    let cancelled =
        answer(false, "", "0:52: execution error: User canceled. (-128)\n").expect_err("cancelled");
    assert!(cancelled.matches(gio::IOErrorEnum::Cancelled));
    let refused = answer(
        false,
        "",
        "0:52: execution error: The server “nas” may not exist or it is unavailable at this time. (-5014)\n",
    )
    .expect_err("refused");
    assert!(refused.matches(gio::IOErrorEnum::Failed));
    assert_eq!(
        refused.message(),
        "The server “nas” may not exist or it is unavailable at this time."
    );
}
