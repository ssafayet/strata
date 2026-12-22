// SPDX-License-Identifier: MIT
//! Seatbelt profiles that confine preview helpers on macOS, as bubblewrap does on Linux.
//!
//! A helper may read the system's libraries and fonts, the runtime its tools come from, Strata's
//! own executable, and the one file it was given; it may write only into its private output.
//! Everything else, the network included, is denied.

use std::{
    collections::BTreeSet,
    path::{Path, PathBuf},
    process::Command,
};

#[cfg(test)]
mod tests;

/// On the sealed system volume, so nothing short of an OS update replaces it.
pub(crate) const SANDBOX_EXEC: &str = "/usr/bin/sandbox-exec";

/// What every program loads: the dyld cache, system libraries and frameworks, ICU data, the
/// time zone database, system fonts, and the system shell's selection.
const SYSTEM_TREES: [&str; 9] = [
    "/usr/lib",
    "/usr/share",
    "/System",
    "/Library/Apple",
    "/Library/Fonts",
    "/private/var/db/dyld",
    "/private/var/db/timezone",
    "/private/etc",
    // `/bin/sh` runs the shell this link names.
    "/private/var/select",
];

/// Where `xcode-select` records the active developer directory. `/usr/bin/git` and the other
/// developer tools in `/usr/bin` are stubs that run the real tool from there.
const DEVELOPER_DIRECTORY_LINK: &str = "/private/var/db/xcode_select_link";
const COMMAND_LINE_TOOLS: &str = "/Library/Developer/CommandLineTools";

/// Links at the root to `/private`, which paths such as the temporary folder pass through.
const ROOT_LINKS: [&str; 3] = ["/var", "/tmp", "/etc"];

const DEVICES: [&str; 5] = [
    "/dev/null",
    "/dev/zero",
    "/dev/random",
    "/dev/urandom",
    "/dev/stdout",
];

/// The paths one confined helper may use.
#[derive(Clone, Debug, Default)]
pub(crate) struct Profile {
    executables: Vec<PathBuf>,
    reads: Vec<PathBuf>,
    read_trees: Vec<PathBuf>,
    run_trees: Vec<PathBuf>,
    write_trees: Vec<PathBuf>,
}

impl Profile {
    /// A profile that runs `executable` and reads the runtime its tools come from.
    pub(crate) fn new(executable: &Path) -> Self {
        let mut profile = Self::default();
        profile.executables.push(canonical(executable));
        if let Some(contents) = bundle_contents(executable) {
            profile.read_trees.push(canonical(&contents));
        }
        let runtime = super::runtime::current();
        profile.run_trees.push(canonical(Path::new(&runtime.root)));
        profile
            .run_trees
            .extend(runtime.tool_directories().map(canonical));
        profile.reads.push(PathBuf::from(DEVELOPER_DIRECTORY_LINK));
        profile.run_trees.push(PathBuf::from(COMMAND_LINE_TOOLS));
        if let Ok(developer) = std::fs::read_link(DEVELOPER_DIRECTORY_LINK) {
            profile.run_trees.push(canonical(&developer));
        }
        profile.run_trees.dedup();
        profile
    }

    /// Lets the helper read one file.
    pub(crate) fn read(mut self, path: &Path) -> Self {
        self.reads.push(canonical(path));
        self
    }

    /// Lets the helper read `path`, and everything under it when it is a directory.
    pub(crate) fn read_tree(mut self, path: &Path) -> Self {
        self.read_trees.push(canonical(path));
        self
    }

    /// Lets the helper read, create, and replace files under `directory`.
    pub(crate) fn write_tree(mut self, directory: &Path) -> Self {
        self.write_trees.push(canonical(directory));
        self
    }

    /// The profile as Seatbelt's policy language, or `None` if a path is not UTF-8.
    pub(crate) fn render(&self) -> Option<String> {
        let executables = literals(&self.executables)?;
        let reads = literals(&self.reads)?;
        let read_trees = subpaths(self.read_trees.iter().map(PathBuf::as_path))?;
        let run_trees = subpaths(self.run_trees.iter().map(PathBuf::as_path))?;
        let write_trees = subpaths(self.write_trees.iter().map(PathBuf::as_path))?;
        let system = subpaths(SYSTEM_TREES.iter().map(Path::new))?;
        let devices = literals(&DEVICES.map(PathBuf::from))?;
        let ancestors = literals(&self.ancestors())?;
        let rules = [
            rule("process-exec", &[&executables, &run_trees]),
            rule(
                "file-read*",
                &[
                    "(literal \"/\")",
                    &system,
                    &executables,
                    &reads,
                    &read_trees,
                    &run_trees,
                ],
            ),
            rule("file-read-metadata", &[&ancestors]),
            rule("file-read* file-write*", &[&write_trees]),
            rule(
                "file-read* file-write-data",
                &[&devices, "(subpath \"/dev/fd\")"],
            ),
        ];
        Some(format!(
            "(version 1)\n\
             (deny default)\n\
             (allow process-fork)\n\
             (allow sysctl-read)\n\
             (allow signal (target same-sandbox))\n\
             {}",
            rules.concat()
        ))
    }

    /// `launcher` (`sandbox-exec`) running `program` under this profile, with no environment.
    ///
    /// `None` if the profile cannot be written, so the helper never runs unconfined.
    pub(crate) fn command(&self, launcher: &Path, program: &Path) -> Option<Command> {
        let profile = self.render()?;
        let mut command = Command::new(launcher);
        command.arg("-p").arg(profile).arg(program).env_clear();
        Some(command)
    }

    /// Every directory above an allowed path, and the root's links, so the helper can resolve
    /// the path itself.
    fn ancestors(&self) -> Vec<PathBuf> {
        let allowed = self
            .executables
            .iter()
            .chain(&self.reads)
            .chain(&self.read_trees)
            .chain(&self.run_trees)
            .chain(&self.write_trees)
            .map(PathBuf::as_path)
            .chain(SYSTEM_TREES.iter().map(Path::new));
        let mut ancestors: BTreeSet<PathBuf> = ROOT_LINKS.iter().map(PathBuf::from).collect();
        for path in allowed {
            ancestors.extend(path.ancestors().skip(1).map(Path::to_path_buf));
        }
        ancestors.into_iter().collect()
    }
}

/// `Contents` when `executable` sits in an app bundle's `Contents/MacOS`, for its libraries.
fn bundle_contents(executable: &Path) -> Option<PathBuf> {
    let macos = executable.parent()?;
    let contents = macos.parent()?;
    (macos.file_name()? == "MacOS" && contents.file_name()? == "Contents")
        .then(|| contents.to_path_buf())
}

/// Seatbelt matches resolved paths: `/tmp` is `/private/tmp` to it.
fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn quoted(path: &Path) -> Option<String> {
    let text = path.to_str()?;
    let mut quoted = String::with_capacity(text.len() + 2);
    quoted.push('"');
    for character in text.chars() {
        if matches!(character, '"' | '\\') {
            quoted.push('\\');
        }
        quoted.push(character);
    }
    quoted.push('"');
    Some(quoted)
}

/// An `allow` rule, or nothing when it has no filters: a filterless rule would allow everything.
fn rule(operations: &str, filters: &[&str]) -> String {
    let filters: Vec<&str> = filters
        .iter()
        .copied()
        .filter(|filter| !filter.is_empty())
        .collect();
    if filters.is_empty() {
        return String::new();
    }
    format!("(allow {operations} {})\n", filters.join(" "))
}

fn literals(paths: &[PathBuf]) -> Option<String> {
    filters("literal", paths.iter().map(PathBuf::as_path))
}

fn subpaths<'a>(paths: impl Iterator<Item = &'a Path>) -> Option<String> {
    filters("subpath", paths)
}

fn filters<'a>(kind: &str, paths: impl Iterator<Item = &'a Path>) -> Option<String> {
    let mut rendered = Vec::new();
    for path in paths {
        rendered.push(format!("({kind} {})", quoted(path)?));
    }
    Some(rendered.join(" "))
}
