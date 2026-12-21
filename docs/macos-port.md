# macOS port

Strata targets Linux. This page tracks the work to ship it on macOS with the same codebase,
the same Rune interface, and no change to Linux behavior. It is the checkpoint for the port:
each phase lists its exit criteria, and a phase is checked off only when they hold.

Work lands on the `feat/macos-port` branch, behind `cfg(target_os = "macos")` or
`cfg(not(target_os = "linux"))`, so Linux builds and tests stay unchanged.

## Phases

- [ ] **Phase 0: Feasibility spike.** Find out what breaks, and whether Rune and GLib hold up
  on macOS. See [Phase 0 findings](#phase-0-findings).
- [ ] **Phase 1: Compile and launch.** Done so far: the core, platform, and Rune crates
  compile, and the preview sandbox fails closed. Next: a macOS `FsOps` for `strata-fs`.
  Exit criteria: the workspace type-checks on `aarch64-apple-darwin`.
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
- [x] Render the gallery on Metal offscreen (`strata-gallery --snap`) and open its window.
  Text, Lucide icons, theme colors, and dark mode render; 60 frames at 60 fps with none over
  budget. Interactive input is still to be checked by hand.
- [x] Clear the preview sandbox layer (Phase 1's first change) and catalogue `strata-fs`.
- [ ] Catalogue `strata-desktop` and `strata-app`, which wait on `strata-fs`.
- [ ] Go or no-go. So far every finding points to go: the blockers are the expected Linux
  adapters, not Rune or GLib.

### What compiles

| Crate | State on darwin |
| --- | --- |
| Rune (with `x11` and `dbus` on) | Compiles |
| `strata-kit`, `strata-components`, `strata-gallery` | Compile unchanged. The gallery binary links with `metal-backend` |
| `strata-luau`, `strata-plugin-ir`, `strata-qa` | Compile unchanged |
| `strata-core`, `strata-platform`, `strata-test-support` | Compile after five fixes for Linux-only calls (`gettid`, `pipe2`, `memfd_create`, `O_TMPFILE`) |
| `strata-preview` | Compiles. The sandbox fails closed off Linux (see [Preview sandbox off Linux](#preview-sandbox-off-linux)) |
| `strata-fs` | 126 errors (154 with tests), about 90% in `adapters/local_operations` |
| `strata-desktop`, `strata-app` | Not reached yet: they depend on `strata-fs` |

Of the ~816 non-test source files in the three unreached crates, about 96 use Linux-only
interfaces. They cluster in GVfs locations, udev, mountinfo and `/run/media` volumes,
freedesktop D-Bus services, and `O_PATH` and `statx` in the filesystem layer.

`strata-fs`'s errors come from the primitives its race-free file operations are built on:
`O_PATH` and `AT_EMPTY_PATH` handle opens, `statx`, `openat2` with `RESOLVE_BENEATH`, and
`mode_t` being `u16` on macOS. A long tail follows: `copy_file_range`, `FICLONE`, `eventfd`,
`name_to_handle_at`, `syncfs`, `statfs` fields, and Linux-only `gio_unix` mount items. Most
calls already go through the `FsOps` seam (`fs_ops.rs`, 38 errors) and `native_fs.rs`
(18), so a macOS `FsOps` is the next change.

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

### Preview sandbox off Linux

Bubblewrap is Strata's only confinement for native parsers. `sandbox::bubblewrap()` is now the
one place every helper launch looks it up. Off Linux it refuses with "This system has no
preview sandbox, so no thumbnails or previews can be shown.", so no parser runs unconfined.
The browser worker pool, its namespace setup, and the worker half of its wire protocol
compile only on Linux; elsewhere `browser::run` refuses and the pool reports no worker
support. Secret staging (`memfd`), document images (`openat2`), and pidfd waits have the
same Linux-only split. `sandbox::tests::without_a_sandbox_every_native_parser_refuses` checks
the refusal on macOS.

Known rough edges until Phase 2 and 3:

- Settings → Diagnostics will report Landlock as unavailable rather than naming macOS.
- An archive listing shows the generic archive failure, not the sandbox message.
- UnRAR takes a wide-string archive path off Linux; the helper converts it, untested until
  a macOS sandbox runs the helper.

### Tests that fail on macOS

Scoped runs of the crates that compile (`strata-core`, `strata-test-support`, and
`strata-platform`'s `transfer` and `glib_*` tests):

| Test | Failure | Phase |
| --- | --- | --- |
| `storage::tests::config_write_follows_chained_links_…`, `storage::writer::tests::removed_under_config_policy_…` | The config writer's unsafe-link refusal reports `NotFound`, where Linux reports `PermissionDenied` | 1 (config safety) |
| `trusted_command::tests::trusted_command_resolution_…` | No command resolves under the macOS temporary folder, likely `/var` → `/private/var` meeting the trust-root and ownership checks | 1 |
| `transfer::wayland::…` (2 tests) | Need `libwayland-client` | 1 (scope to Linux) |
| `glib_bridge::tests::…` | Counts threads through `/proc/self/task` | 1 (scope to Linux or count another way) |
| `services::preview::tests::byte_sniffing_…` | A PNG named `photo.txt` sniffs as unsupported, not image: content types are UTIs | 2 (content types) |

The stall watchdog's tests decode `/proc` samples and are scoped to Linux. In
`strata-preview`, the tests that start real renderers, drive the worker pool, open document
images, build a password's bubblewrap command, or decode through FFmpeg under `prlimit` are
scoped to Linux too; 60 of its 61 remaining tests pass on macOS.

### Open decisions for the owner

- **GUI tests.** `AGENTS.md` forbids GUI and test runs on the developer's display, and macOS
  has no private headless session. Proposed: macOS runs only Rune's headless tests; windowed
  checks run on a dedicated CI machine.
- **Tracking.** Issues are disabled on this fork, so this page is the checkpoint until
  issues exist upstream.
