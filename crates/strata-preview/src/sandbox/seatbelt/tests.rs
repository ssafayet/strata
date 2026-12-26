// SPDX-License-Identifier: MIT

use std::{
    fs,
    path::{Path, PathBuf},
};

use super::Profile;

fn real(path: &Path) -> PathBuf {
    path.canonicalize().expect("canonical path")
}

#[test]
fn profiles_deny_by_default_and_name_only_the_given_paths() {
    let dir = tempfile::tempdir().expect("dir");
    let input = dir.path().join("say \"hi\\there\".txt");
    fs::write(&input, b"x").expect("input");
    let profile = Profile::new(Path::new("/bin/cp"))
        .read(&input)
        .render()
        .expect("UTF-8 paths");

    assert!(profile.contains("(deny default)"), "{profile}");
    let escaped = real(&input)
        .to_str()
        .expect("UTF-8")
        .replace('\\', "\\\\")
        .replace('"', "\\\"");
    assert!(
        profile.contains(&format!("(literal \"{escaped}\")")),
        "{profile}"
    );
    assert!(!profile.contains("network"), "{profile}");
    // No output was given, so nothing outside the devices may be written.
    assert!(
        !profile.contains("(allow file-read* file-write* "),
        "{profile}"
    );
    for line in profile
        .lines()
        .filter(|line| line.starts_with("(allow file"))
    {
        assert!(
            line.contains("(literal") || line.contains("(subpath"),
            "{line}"
        );
    }
}

#[test]
fn a_confined_program_reads_only_its_input_and_writes_only_its_output() {
    let dir = tempfile::tempdir().expect("dir");
    let input = dir.path().join("input.txt");
    let private = dir.path().join("private.txt");
    let output = dir.path().join("output");
    for file in [&input, &private] {
        fs::write(file, b"contents").expect("file");
    }
    fs::create_dir(&output).expect("output");
    let profile = Profile::new(Path::new("/bin/cp"))
        .read(&input)
        .write_tree(&output);
    let copy = |from: &Path, to: &Path| {
        profile
            .command(Path::new(super::SANDBOX_EXEC), Path::new("/bin/cp"))
            .expect("command")
            .arg(from)
            .arg(to)
            .status()
            .expect("sandbox-exec runs")
            .success()
    };

    assert!(copy(&input, &output.join("copy")));
    assert_eq!(fs::read(output.join("copy")).expect("copied"), b"contents");
    assert!(
        !copy(&private, &output.join("leak")),
        "read a file it was not given"
    );
    assert!(!output.join("leak").exists());
    assert!(
        !copy(&input, &dir.path().join("escape")),
        "wrote outside its output"
    );
    assert!(!dir.path().join("escape").exists());
}
