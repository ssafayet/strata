// SPDX-License-Identifier: MIT
//! `strata --sandbox-limits`: `prlimit` for macOS, which has none.
//!
//! Takes `prlimit`'s own `--cpu=`, `--fsize=`, `--core=`, and `--as=` arguments, sets each as both
//! the soft and the hard limit so the program cannot raise it again, and runs the program in its
//! place. macOS ignores address-space limits, so `--as=` is accepted and left to the parent,
//! which watches the helper's memory instead.

use std::{
    ffi::{OsStr, OsString},
    os::unix::process::CommandExt,
    process::Command,
};

use rustix::process::{Resource, Rlimit, setrlimit};

#[cfg(test)]
mod tests;

/// The argument that starts Strata as the limiter.
pub const FLAG: &str = "--sandbox-limits";

/// A limiter that runs a program under `limits`, each one a `prlimit` argument.
pub fn command(executable: &std::path::Path, limits: &[String]) -> Command {
    let mut command = Command::new(executable);
    command.arg(FLAG).args(limits).arg("--");
    command
}

/// Sets the limits in `arguments`, then replaces this process with the program after `--`.
///
/// Returns only when the arguments are invalid, a limit cannot be set, or the program cannot
/// start.
pub fn run(arguments: &[OsString]) -> String {
    match parse(arguments) {
        Ok((limits, program)) => apply_and_run(&limits, program),
        Err(error) => error,
    }
}

fn apply_and_run(limits: &[(Resource, u64)], program: &[OsString]) -> String {
    for &(resource, value) in limits {
        let limit = Rlimit {
            current: Some(value),
            maximum: Some(value),
        };
        if let Err(error) = setrlimit(resource, limit) {
            return format!("Unable to set a sandbox limit: {error}");
        }
    }
    let Some((program, arguments)) = program.split_first() else {
        return "No program to run under the sandbox limits".to_owned();
    };
    let error = Command::new(program).args(arguments).exec();
    format!("Unable to start the sandboxed program: {error}")
}

type Parsed<'a> = (Vec<(Resource, u64)>, &'a [OsString]);

fn parse(arguments: &[OsString]) -> Result<Parsed<'_>, String> {
    let separator = arguments
        .iter()
        .position(|argument| argument == "--")
        .ok_or_else(|| "Sandbox limits need -- before the program".to_owned())?;
    let mut limits = Vec::new();
    for argument in &arguments[..separator] {
        if let Some(limit) = limit(argument)? {
            limits.push(limit);
        }
    }
    Ok((limits, &arguments[separator + 1..]))
}

fn limit(argument: &OsStr) -> Result<Option<(Resource, u64)>, String> {
    let invalid = || format!("Invalid sandbox limit: {}", argument.to_string_lossy());
    let (name, value) = argument
        .to_str()
        .and_then(|argument| argument.strip_prefix("--"))
        .and_then(|argument| argument.split_once('='))
        .ok_or_else(invalid)?;
    let value = value.parse::<u64>().map_err(|_| invalid())?;
    let resource = match name {
        "cpu" => Resource::Cpu,
        "fsize" => Resource::Fsize,
        "core" => Resource::Core,
        "as" => return Ok(None),
        _ => return Err(invalid()),
    };
    Ok(Some((resource, value)))
}
