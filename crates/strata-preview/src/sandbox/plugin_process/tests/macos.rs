// SPDX-License-Identifier: MIT

use std::path::PathBuf;

use super::super::{host_mounts, to_host};
use super::*;

#[test]
fn paths_inside_the_sandbox_become_host_paths_on_macos() {
    let repo = tempfile::tempdir().expect("repo");
    let git = tempfile::tempdir().expect("git dir");
    let canonical_root = fs::canonicalize(repo.path()).expect("root");
    let canonical_git = fs::canonicalize(git.path()).expect("git");
    let scope = ResolvedMountScope::WorkspaceDir(BoundWorkspaceDir {
        original_root: repo.path().to_path_buf(),
        canonical_root: canonical_root.clone(),
        original_dir: repo.path().to_path_buf(),
        canonical_dir: canonical_root.clone(),
        sandbox_chdir: PathBuf::from(SANDBOX_WORKSPACE_DIR),
        extra_ro_binds: vec![(canonical_git.clone(), PathBuf::from("/workspace/.git"))],
    });
    let mounts = host_mounts(&scope);
    let host = |path: &Path| path.to_string_lossy().into_owned();

    assert_eq!(to_host("/workspace", &mounts), host(&canonical_root));
    assert_eq!(
        to_host("/workspace/src/main.rs", &mounts),
        host(&canonical_root.join("src/main.rs"))
    );
    // The deeper mount wins over the workspace it sits in.
    assert_eq!(
        to_host("/workspace/.git/HEAD", &mounts),
        host(&canonical_git.join("HEAD"))
    );
    assert_eq!(
        to_host("--git-dir=/workspace/.git", &mounts),
        format!("--git-dir={}", host(&canonical_git))
    );
    for unchanged in [
        "/workspaces",
        "status",
        "--porcelain",
        "/etc/hosts",
        "a/b=/workspace",
    ] {
        assert_eq!(to_host(unchanged, &mounts), unchanged);
    }
}
