// SPDX-License-Identifier: MIT

use std::io::Read;

use super::super::{browser, launcher, stage_secret_anon};

#[test]
fn macos_confines_helpers_with_seatbelt_and_hands_them_secrets_through_a_pipe() {
    assert_eq!(
        launcher().as_deref(),
        Ok(std::path::Path::new("/usr/bin/sandbox-exec"))
    );
    let mut staged = std::fs::File::from(stage_secret_anon(b"swordfish").expect("staged"));
    let mut secret = String::new();
    staged.read_to_string(&mut secret).expect("read to the end");
    assert_eq!(secret, "swordfish");
    // The pooled workers rely on Landlock and seccomp; macOS renders each job on its own.
    assert!(!browser::workers_supported());
}
