// SPDX-License-Identifier: MIT

use std::ffi::OsString;

use rustix::process::Resource;

use super::parse;

fn arguments(text: &[&str]) -> Vec<OsString> {
    text.iter().map(OsString::from).collect()
}

#[test]
fn prlimit_arguments_become_limits_and_the_program_follows_the_separator() {
    let given = arguments(&[
        "--as=2147483648",
        "--cpu=10",
        "--fsize=512",
        "--core=0",
        "--",
        "ffmpeg",
        "-v",
    ]);
    let (limits, program) = parse(&given).expect("valid limits");
    assert_eq!(
        limits,
        [
            (Resource::Cpu, 10),
            (Resource::Fsize, 512),
            (Resource::Core, 0)
        ]
    );
    assert_eq!(program, arguments(&["ffmpeg", "-v"]));
}

#[test]
fn unknown_or_malformed_limits_and_a_missing_separator_are_refused() {
    for given in [
        &["--nofile=4", "--", "true"][..],
        &["--cpu=ten", "--", "true"],
        &["cpu=10", "--", "true"],
        &["--cpu=10", "true"],
    ] {
        assert!(parse(&arguments(given)).is_err(), "{given:?}");
    }
}
