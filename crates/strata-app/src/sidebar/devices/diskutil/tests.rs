// SPDX-License-Identifier: MIT

use super::message;

const OWN: u32 = 4242;

#[test]
fn a_refused_eject_names_the_program_that_keeps_the_volume_busy() {
    let busy = |program: &str| {
        format!(
            "Volume Backup on disk30s1 failed to unmount: dissented by PID 78130 ({program})\n\
             Dissenter parent PPID 78093 (/bin/zsh)"
        )
    };
    let open_in = |program: &str| {
        format!("A file in it is still open in {program}. Close it there and try again.")
    };
    let cases = [
        (busy("/bin/sleep"), open_in("sleep")),
        // The app that holds the file, not its helper inside the bundle.
        (
            busy("/Applications/Xcode.app/Contents/Developer/Applications/Simulator.app/Contents/MacOS/Simulator"),
            open_in("Xcode"),
        ),
        (busy("/Applications/Preview.app/Contents/MacOS/Preview"), open_in("Preview")),
        (
            format!("Unmount was dissented by PID {OWN} (/Applications/Strata.app/Contents/MacOS/strata)"),
            "A file in it is still in use by Strata. Try again when its other operation or search ends."
                .to_owned(),
        ),
        // Without a program to name, diskutil's own words.
        (
            "Unmount was dissented by PID 12".to_owned(),
            "Unmount was dissented by PID 12".to_owned(),
        ),
        ("Volume not found".to_owned(), "Volume not found".to_owned()),
        (String::new(), "diskutil failed".to_owned()),
    ];
    for (said, want) in cases {
        assert_eq!(message(&said, OWN), want, "{said}");
    }
}
