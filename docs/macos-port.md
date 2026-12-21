# macOS port

Strata targets Linux. This page tracks the work to ship it on macOS with the same codebase,
the same Rune interface, and no change to Linux behavior. It is the checkpoint for the port:
each phase lists its exit criteria, and a phase is checked off only when they hold.

Work lands on the `feat/macos-port` branch, behind `cfg(target_os = "macos")` or
`cfg(not(target_os = "linux"))`, so Linux builds and tests stay unchanged.

## Phases

- [ ] **Phase 0: Feasibility spike.** Find out what breaks, and whether Rune and GLib hold up
  on macOS. See [Phase 0 findings](#phase-0-findings).
- [ ] **Phase 1: Compile and launch.** The workspace type-checks on `aarch64-apple-darwin`.
  The preview sandbox fails closed off Linux. Stub adapters report "unsupported". `strata ~/`
  opens a window that browses, copies, moves, and renames local files. CI checks the macOS
  target on every PR.
- [ ] **Phase 2: Native adapters.** Volumes (`getmntinfo`, DiskArbitration), trash and restore
  (`NSFileManager`), the copy engine (`renamex_np`, `clonefile`, `copyfile`), APFS name rules,
  LaunchServices and UTType for Open With, Quick Look thumbnails, `UF_HIDDEN` and bundles,
  `~/Library` paths, system appearance, a Command-based keymap with ⌘⌥⇧⌃ labels, a native menu
  bar and window buttons, and privacy (TCC) guidance. New strings in all 16 languages.
- [ ] **Phase 3: Preview sandbox.** Previews go through Quick Look, AVFoundation, and
  CoreGraphics first. Strata's own parsers run only inside a Seatbelt or XPC sandbox with the
  Linux resource limits. Nothing parses untrusted files in the application process.
- [ ] **Phase 4: Packaging.** A `.app` bundle with bundled or removed dylibs, Developer ID
  signing with the hardened runtime, notarization, a DMG, a Homebrew cask, and a signed
  updater that replaces the `.app`.
- [ ] **Phase 5: Testing and CI.** A macOS CI job for build, clippy, and headless Rust tests,
  plus adapter tests (trash, volumes, APFS clones, case-insensitive conflicts). QA scenarios
  keep running in the Linux container.
- [ ] **Phase 6: macOS polish.** Quick Look on Space, Finder tags, iCloud Drive status,
  Spotlight search, Services, and a Dock menu.

Deferred past the first release: `sftp://` and other GVfs locations, MTP, administrator
access (needs an `SMAppService` helper), the portal file chooser, `FileManager1`, and KDE
Connect.

## Phase 0 findings

Measured on macOS 26 (Apple silicon) with Rust 1.99.1 and Homebrew GLib 2.90, at Rune
`13c3fb5f`.

### Phase 0 checklist

- [x] Install the pinned toolchain and type-check the workspace on darwin.
- [x] Clear the first failure layer so deeper crates are checked.
- [x] Build a Rune window with `strata-kit` and `strata-components` on Metal.
- [x] Run the GLib loop shim under macOS.
- [x] Probe GIO on macOS: content types, hidden files, trash, monitors, default apps.
- [ ] Launch the gallery window and check rendering, input, and text on macOS.
- [ ] Clear the preview sandbox layer (Phase 1's first change) and catalogue `strata-fs`,
  `strata-desktop`, and `strata-app` compile errors.
- [ ] Go or no-go.

### What compiles

| Crate | State on darwin |
| --- | --- |
| Rune (with `x11` and `dbus` on) | Compiles |
| `strata-kit`, `strata-components`, `strata-gallery` | Compile unchanged. The gallery binary links with `metal-backend` |
| `strata-luau`, `strata-plugin-ir`, `strata-qa` | Compile unchanged |
| `strata-core`, `strata-platform`, `strata-test-support` | Compile after five fixes for Linux-only calls (`gettid`, `pipe2`, `memfd_create`, `O_TMPFILE`) |
| `strata-preview` | 57 errors, all in the bubblewrap, `landlock`, and `seccomp` sandbox |
| `strata-fs`, `strata-desktop`, `strata-app` | Not reached yet: they depend on `strata-preview` |

Of the ~816 non-test source files in the three unreached crates, about 96 use Linux-only
interfaces. They cluster in GVfs locations, udev, mountinfo and `/run/media` volumes,
freedesktop D-Bus services, and `O_PATH` and `statx` in the filesystem layer.

The preview helpers' C libraries (`poppler`, `gdk-pixbuf`) build from Homebrew. Phase 3
decides whether macOS keeps them.

### Runtime probes

- **GLib main loop.** `glib_loop` (a helper thread polls the context and wakes Rune through
  `AppHandle::update_if`) passes its test on macOS. The `glib_bridge` test fails only because
  it counts threads through `/proc/self/task`.
- **Content types are UTIs, not MIME types.** GIO reports `public.text`, `com.adobe.pdf`, and
  `dyn.*` for unknown files. Icon names, Open With, and preview routing that key on MIME
  strings need `g_content_type_get_mime_type` or a UTType adapter.
- **Bundles look like folders.** `Foo.app` reports `public.folder`.
- **Hidden files.** Dotfiles are hidden. The `UF_HIDDEN` flag (`chflags hidden`) is not.
- **Trash.** `g_file_trash` moves items to the user's Trash, but `trash://` is not supported,
  so the trash view and restore need a native adapter.
- **Monitors.** Directory monitors report creation and changes.
- **Default apps.** GIO answers for UTIs (`public.plain-text` → TextEdit), never for MIME
  types.
- **Privacy (TCC).** A terminal without Full Disk Access cannot list `~/.Trash`. Strata will
  meet the same denials in Desktop, Documents, Downloads, and removable volumes.

### Tests that fail on macOS

Scoped runs of the crates that compile (`strata-core`, `strata-test-support`, and
`strata-platform`'s `transfer` and `glib_*` tests):

| Test | Failure | Phase |
| --- | --- | --- |
| `storage::tests::config_write_follows_chained_links_…`, `storage::writer::tests::removed_under_config_policy_…` | The config writer's unsafe-link refusal reports `NotFound`, where Linux reports `PermissionDenied` | 1 (config safety) |
| `trusted_command::tests::trusted_command_resolution_…` | No command resolves under the macOS temporary folder, likely `/var` → `/private/var` meeting the trust-root and ownership checks | 1 |
| `transfer::wayland::…` (2 tests) | Need `libwayland-client` | 1 (scope to Linux) |
| `glib_bridge::tests::…` | Counts threads through `/proc/self/task` | 1 (scope to Linux or count another way) |

The stall watchdog's tests decode `/proc` samples and are scoped to Linux.

### Open decisions for the owner

- **GUI tests.** `AGENTS.md` forbids GUI and test runs on the developer's display, and macOS
  has no private headless session. Proposed: macOS runs only Rune's headless tests; windowed
  checks run on a dedicated CI machine.
- **Tracking.** Issues are disabled on this fork, so this page is the checkpoint until
  issues exist upstream.
