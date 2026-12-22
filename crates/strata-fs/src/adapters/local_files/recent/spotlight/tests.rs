// SPDX-License-Identifier: MIT

use std::path::PathBuf;

use super::parse;

#[test]
fn spotlight_answers_become_recent_files_newest_first() {
    let output = b"/Users/ana/a.png   kMDItemLastUsedDate = 2026-12-18 05:11:47 +0000\0\
/Users/ana/b c (1).pdf   kMDItemLastUsedDate = 2026-12-18 08:15:13 +0000\0\
/Users/ana/no date.txt   kMDItemLastUsedDate = (null)\0\
relative.txt   kMDItemLastUsedDate = 2026-12-18 08:15:13 +0000\0\
/Users/ana/x   kMDItemLastUsedDate = .txt   kMDItemLastUsedDate = 2026-12-01 00:00:00 +0000\0";
    assert_eq!(
        parse(output),
        vec![
            (PathBuf::from("/Users/ana/b c (1).pdf"), 1_797_581_713),
            (PathBuf::from("/Users/ana/a.png"), 1_797_570_707),
            // A name that holds the marker keeps it: the date is the last one.
            (
                PathBuf::from("/Users/ana/x   kMDItemLastUsedDate = .txt"),
                1_796_083_200
            ),
        ]
    );
    assert!(parse(b"").is_empty());
}
