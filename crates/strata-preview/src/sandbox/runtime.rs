// SPDX-License-Identifier: MIT

use std::{
    ffi::OsString,
    path::{Component, Path},
    sync::OnceLock,
};

#[cfg(test)]
mod tests;

const PATH_VARIABLE: &str = "STRATA_SANDBOX_PATH";
const ROOT_VARIABLE: &str = "STRATA_SANDBOX_ROOT";
pub(super) const PRLIMIT_VARIABLE: &str = "STRATA_SANDBOX_PRLIMIT";
const GDK_PIXBUF_MODULE_FILE_VARIABLE: &str = "STRATA_SANDBOX_GDK_PIXBUF_MODULE_FILE";

#[cfg(not(target_os = "macos"))]
const ALLOWED_RUNTIME_ROOTS: &[&str] = &["/usr", "/nix/store", "/gnu/store"];
/// Homebrew's prefixes, where macOS gets FFmpeg and the other tools Linux gets from `/usr`.
#[cfg(target_os = "macos")]
const ALLOWED_RUNTIME_ROOTS: &[&str] = &["/opt/homebrew", "/usr/local", "/opt/local"];

#[cfg(not(target_os = "macos"))]
const DEFAULT_PATH: &str = "/usr/bin";
#[cfg(not(target_os = "macos"))]
const DEFAULT_ROOT: &str = "/usr";
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const DEFAULT_PATH: &str = "/opt/homebrew/bin:/usr/bin:/bin";
#[cfg(all(target_os = "macos", target_arch = "aarch64"))]
const DEFAULT_ROOT: &str = "/opt/homebrew";
#[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
const DEFAULT_PATH: &str = "/usr/local/bin:/usr/bin:/bin";
#[cfg(all(target_os = "macos", not(target_arch = "aarch64")))]
const DEFAULT_ROOT: &str = "/usr/local";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Runtime {
    pub(crate) path: String,
    pub(crate) root: String,
    pub prlimit: String,
    pub(crate) gdk_pixbuf_module_file: Option<String>,
}

impl Runtime {
    fn embedded() -> Self {
        Self {
            path: option_env!("STRATA_SANDBOX_PATH")
                .unwrap_or(DEFAULT_PATH)
                .to_owned(),
            root: option_env!("STRATA_SANDBOX_ROOT")
                .unwrap_or(DEFAULT_ROOT)
                .to_owned(),
            prlimit: option_env!("STRATA_SANDBOX_PRLIMIT")
                .unwrap_or("/usr/bin/prlimit")
                .to_owned(),
            gdk_pixbuf_module_file: option_env!("STRATA_SANDBOX_GDK_PIXBUF_MODULE_FILE")
                .map(str::to_owned),
        }
    }

    pub fn tool_directories(&self) -> impl Iterator<Item = &Path> {
        self.path
            .split(':')
            .filter(|directory| !directory.is_empty())
            .map(Path::new)
    }
}

/// macOS has no `prlimit`: Strata's own `--sandbox-limits` sets a helper's limits there.
pub(crate) const USES_PRLIMIT: bool = !cfg!(target_os = "macos");

/// The `prlimit` helpers run under, or `None` where Strata sets their limits itself.
pub fn limiter_path() -> Option<std::path::PathBuf> {
    USES_PRLIMIT.then(|| std::path::PathBuf::from(&current().prlimit))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ConfigurationProblem {
    PrlimitMissing { path: String },
    RootMissing { path: String },
}

pub(crate) fn configuration_problem(
    runtime: &Runtime,
    needs_prlimit: bool,
) -> Option<ConfigurationProblem> {
    if needs_prlimit && USES_PRLIMIT && !Path::new(&runtime.prlimit).is_file() {
        return Some(ConfigurationProblem::PrlimitMissing {
            path: runtime.prlimit.clone(),
        });
    }
    if !Path::new(&runtime.root).is_dir() {
        return Some(ConfigurationProblem::RootMissing {
            path: runtime.root.clone(),
        });
    }
    None
}

pub fn current() -> &'static Runtime {
    static RUNTIME: OnceLock<Runtime> = OnceLock::new();
    RUNTIME.get_or_init(|| resolve(|name| std::env::var_os(name)))
}

fn resolve(lookup: impl Fn(&str) -> Option<OsString>) -> Runtime {
    let mut runtime = Runtime::embedded();
    if let Some(path) = override_value(&lookup, PATH_VARIABLE, is_search_path) {
        runtime.path = path;
    }
    if let Some(root) = override_value(&lookup, ROOT_VARIABLE, is_allowed_root) {
        runtime.root = root;
    }
    if let Some(prlimit) = override_value(&lookup, PRLIMIT_VARIABLE, is_plain_absolute_path) {
        runtime.prlimit = prlimit;
    }
    if let Some(loaders) = override_value(
        &lookup,
        GDK_PIXBUF_MODULE_FILE_VARIABLE,
        is_plain_absolute_path,
    ) {
        runtime.gdk_pixbuf_module_file = Some(loaders);
    }
    runtime
}

fn override_value(
    lookup: &impl Fn(&str) -> Option<OsString>,
    variable: &str,
    accepts: fn(&str) -> bool,
) -> Option<String> {
    let value = lookup(variable)?;
    match value.into_string() {
        Ok(value) if accepts(&value) => Some(value),
        Ok(value) => {
            tracing::warn!(
                variable,
                value,
                "ignoring an invalid launch-time sandbox override"
            );
            None
        }
        Err(_) => {
            tracing::warn!(
                variable,
                "ignoring a launch-time sandbox override that is not valid UTF-8"
            );
            None
        }
    }
}

fn is_search_path(value: &str) -> bool {
    !value.is_empty() && value.split(':').all(is_plain_absolute_path)
}

fn is_allowed_root(value: &str) -> bool {
    is_plain_absolute_path(value)
        && ALLOWED_RUNTIME_ROOTS
            .iter()
            .any(|allowed| Path::new(value).starts_with(allowed))
}

/// Absolute, with no `..` component that could escape the root prefix check.
fn is_plain_absolute_path(value: &str) -> bool {
    let path = Path::new(value);
    path.is_absolute()
        && !value.contains('\0')
        && path
            .components()
            .all(|component| matches!(component, Component::RootDir | Component::Normal(_)))
}
