// SPDX-License-Identifier: MIT
//! Ejecting and unmounting macOS volumes with `diskutil`, which syncs them first.

use std::path::Path;

use strata_core::i18n::tr;

#[cfg(test)]
mod tests;

pub(super) fn run(verb: &str, point: &Path) -> Result<(), glib::Error> {
    let output = std::process::Command::new("/usr/sbin/diskutil")
        .arg(verb)
        .arg(point)
        .stdin(std::process::Stdio::null())
        .output()
        .map_err(|error| failure(&error.to_string()))?;
    if output.status.success() {
        return Ok(());
    }
    let said = [output.stdout, output.stderr]
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .join("\n");
    Err(failure(&message(said.trim(), std::process::id())))
}

pub(super) fn stopped() -> glib::Error {
    failure("diskutil stopped")
}

fn failure(detail: &str) -> glib::Error {
    glib::Error::new(gio::IOErrorEnum::Busy, detail)
}

/// What to say when `diskutil` failed with `said`: which program keeps the volume busy, when
/// it names one, else what it said. `own` is Strata's process id.
pub(super) fn message(said: &str, own: u32) -> String {
    match dissenter(said) {
        Some((pid, _)) if pid == own => tr(
            "A file in it is still in use by Strata. Try again when its other operation or search ends.",
        ),
        Some((_, Some(program))) => rust_i18n::t!(
            "A file in it is still open in %{program}. Close it there and try again.",
            program = program_name(program)
        )
        .into_owned(),
        _ if said.is_empty() => "diskutil failed".to_owned(),
        _ => said.to_owned(),
    }
}

/// The process `diskutil` says refused the unmount, as in "dissented by PID 78130 (/bin/sleep)",
/// with its executable when it names one.
fn dissenter(said: &str) -> Option<(u32, Option<&str>)> {
    const MARK: &str = "dissented by PID ";
    let start = said.find(MARK)? + MARK.len();
    let rest = &said[start..];
    let digits = rest
        .find(|c: char| !c.is_ascii_digit())
        .unwrap_or(rest.len());
    let pid = rest[..digits].parse().ok()?;
    let executable = rest[digits..]
        .strip_prefix(" (")
        .and_then(|rest| rest.split_once(')'))
        .map(|(path, _)| path)
        .filter(|path| !path.is_empty());
    Some((pid, executable))
}

/// An app's name for an executable inside its bundle (`/Applications/Preview.app/Contents/MacOS/
/// Preview` is Preview), else the executable's own name.
fn program_name(executable: &str) -> &str {
    let path = Path::new(executable);
    let bundle = path
        .ancestors()
        .filter_map(Path::file_name)
        .filter_map(|name| name.to_str()?.strip_suffix(".app"))
        .last();
    bundle
        .or_else(|| path.file_name()?.to_str())
        .unwrap_or(executable)
}
