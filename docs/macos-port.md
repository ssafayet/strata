# macOS port

Strata targets Linux. This page tracks the work to ship it on macOS with the same codebase,
the same Rune interface, and no change to Linux behavior. It is the checkpoint for the port:
each phase lists its exit criteria, and a phase is checked off only when they hold.

Work lands on the `feat/macos-port` branch, behind `cfg(target_os = "macos")` or
`cfg(not(target_os = "linux"))`, so Linux builds and tests stay unchanged.

## Phases

- [ ] **Phase 0: Feasibility spike.** Find out what breaks, and whether Rune and GLib hold up
  on macOS. See [Phase 0 findings](#phase-0-findings).
- [x] **Phase 1: Compile and launch.** The workspace type-checks and passes clippy on
  `aarch64-apple-darwin`. The preview sandbox fails closed off Linux. `strata ~/` browses,
  copies, moves, and renames local files through the `sys` layer
  ([design](#design-file-operations-on-macos)); copy, paste, and drag and drop go through
  NSPasteboard. CI's `macos` job runs clippy, links the binary, and runs
  `scripts/test-macos.sh` on every PR. See [Phases 1 and 2](#phases-1-and-2).
- [x] **Phase 2: Native adapters.** Volumes, the Trash with Restore and undo, APFS and HFS+
  names and swaps, UTType content types, `UF_HIDDEN` and packages, `~/Library` paths, system
  appearance, the Command keymap, the menu bar and window buttons, Terminal, Quick Look
  thumbnails, and privacy guidance, with every string in all 16 languages. Left for later:
  `clonefile` copies. See [Phases 1 and 2](#phases-1-and-2).
- [x] **Phase 3: Preview sandbox.** Seatbelt confines Strata's own helpers as bubblewrap does
  on Linux: archives, documents, spreadsheets, every page of a PDF, 3D models, routes, audio
  and video, media details, RAR extraction, and plugin programs, with Linux's CPU, file-size,
  and memory limits. Quick Look still draws image, camera RAW, PDF, and video thumbnails.
  Pooled workers need Landlock, so each job gets its own sandbox. See
  [macOS](preview-sandbox.md#macos) in the sandbox's documentation.
- [ ] **Phase 4: Packaging.** Done: `scripts/package-macos.sh` builds `Strata.app` with its
  libraries inside, an icon, privacy prompts, and a DMG; it signs ad hoc, or with a
  Developer ID and the hardened runtime, and notarizes when given a notarytool profile. CI's
  `macOS app` workflow builds the DMG on macOS 15. Left: a Developer ID certificate and
  notary credentials for releases, a Homebrew cask, and an updater that replaces the `.app`
  (the app is built with the updater off). See [Packaging](#packaging).
- [ ] **Phase 5: Testing and CI.** A macOS CI job for build, clippy, and headless Rust tests,
  plus adapter tests (trash, volumes, APFS clones, case-insensitive conflicts). QA scenarios
  keep running in the Linux container.
- [ ] **Phase 6: macOS polish.** Quick Look on Space, Finder tags, iCloud Drive status,
  Spotlight search, Services, and a Dock menu.

Deferred past the first release: `sftp://` and other GVfs locations, MTP, administrator
access (needs an `SMAppService` helper), the portal file chooser, `FileManager1`, and KDE
Connect.

## Design: file operations on macOS

`strata-fs` makes its file operations race-free with Linux primitives: descriptors opened with
`O_PATH`, lookups through `openat2` that stay beneath a folder and refuse symlinks, `statx`,
`renameat2`, and `O_TMPFILE`. Most of them go through the `FsOps` trait in
`adapters/local_operations/fs_ops.rs`; the rest are called directly from about 25 files.

### Approach

`strata-fs/src/sys.rs` gives every target the Linux vocabulary those call sites use:
`openat2` and `ResolveFlags`, `statx` and `Statx`, the `O_PATH`-style pin, and the `AtFlags`
it adds. Call sites change only their import path. The macOS side is `sys/macos.rs`, and its
tests in `sys/macos/tests.rs` check each row below that says "tested".

- **On Linux** `sys` re-exports `rustix`, so nothing behaves differently.
- **On macOS** `sys` emulates each item with the closest kernel primitive, verified on
  macOS 26 by probes. Where macOS has no equivalent, it returns the error the existing
  fallbacks already handle, so the callers' Linux-tested fallback paths run.

### Mapping

| Linux | macOS | Verified |
| --- | --- | --- |
| `openat2(RESOLVE_BENEATH)` | `openat` with `O_RESOLVE_BENEATH` | Tested: `..`, absolute paths and escaping symlinks fail |
| `RESOLVE_NO_SYMLINKS` | `O_NOFOLLOW_ANY` | Tested: any symlink in the path fails with `ELOOP` |
| `RESOLVE_NO_MAGICLINKS` | Nothing to do: macOS has no `/proc` magic links | — |
| `RESOLVE_NO_XDEV` | Compare the opened descriptor's device with the folder's | Tested: `/dev` from `/` fails |
| `RESOLVE_IN_ROOT` | Plain resolution, accepted only from `/`, the one place Strata uses it | Tested |
| Escape error `EXDEV` | macOS reports `ENOTCAPABLE`, mapped to `EXDEV` | Tested |
| `O_PATH` on a folder | `O_SEARCH` | Tested: opens execute-only folders, works as an `*at` base |
| `O_PATH` pin of any other entry | `O_EVTONLY` with `O_NONBLOCK`, plus `O_SYMLINK` for `O_NOFOLLOW` | Tested: pins FIFOs and symlinks (dangling too) without blocking; refuses devices |
| `statx` | `fstatat` (`AT_FDONLY` for `AT_EMPTY_PATH`), without a birth time (see below) | Tested |
| Mount id (`stx_mnt_id`) | None: `MountKey::Device` | — |
| `/proc/self/mountinfo` | `getfsstat`, written as mountinfo lines and read again every 2 s | Tested |
| `renameat2` `NOREPLACE`, `EXCHANGE` | `renameatx_np` `RENAME_EXCL`, `RENAME_SWAP` (in `rustix`) | Probed |
| `statfs` `f_type` magic | `f_fstypename` mapped to the Linux magic for msdos, exfat, nfs, smbfs, ntfs and macFUSE | — |
| `FS_CASEFOLD_FL` | Set when `pathconf(_PC_CASE_SENSITIVE)` is 0, as on default APFS | Tested |
| `FS_IMMUTABLE_FL`, `FS_APPEND_FL` | `UF_`/`SF_IMMUTABLE`, `UF_`/`SF_APPEND` from `st_flags` | — |
| `/proc/self/fd/N` paths | `fcntl(F_GETPATH)` | Tested |
| `fdatasync`, `syncfs` | `fcntl(F_FULLFSYNC)`, which also flushes the drive's cache | — |
| `mknodat`, `mkfifoat` | `libc` calls; a regular file is an exclusive create | Tested |
| `CLOCK_BOOTTIME` | `CLOCK_MONOTONIC`, which keeps counting during sleep on macOS | — |

Unsupported on macOS, each with an existing fallback:

- `O_TMPFILE` and linking a descriptor (`AT_EMPTY_PATH`, `/proc/self/fd`): `EOPNOTSUPP`, so
  copies stage under a named temporary file.
- `FICLONE` into an open descriptor: `EOPNOTSUPP`, so copies read and write. Cloning by name
  with `clonefileat` is Phase 2.
- `copy_file_range`: `ENOSYS`, so copies read and write.
- `name_to_handle_at`: `EOPNOTSUPP`; file handles are optional identity.
- `gio_unix::DesktopAppInfo` and `/proc` (which app holds a file): no holders are named until
  Phase 2's process adapter.

### Known gaps

- **Birth times do not identify entries.** Setting a modification time earlier than an entry's
  birth time moves the birth time back, on APFS and HFS+ alike. A copy restores the source's
  older time, so a folder Strata made reported a different birth time a moment later and the
  copy stopped with "changed while the operation was in progress". The emulated `statx`
  therefore never reports `STATX_BTIME`, and identities rest on device, inode, and the ctime
  checks, as on Linux filesystems without birth times.

- **Unreadable entries cannot be pinned.** `O_PATH` pins a mode-000 file or folder; macOS has no
  descriptor that does, so pinning one fails with `EACCES` and the operation reports a
  permission error. Folders with only execute permission still work through `O_SEARCH`.
- **Device nodes.** `O_EVTONLY` opens a device's driver, which `O_PATH` never does. The
  emulation checks the entry's type first and refuses to pin a device; a swap between the
  check and the open is the remaining window.
- **Minimum macOS version.** `O_RESOLVE_BENEATH` reuses an old internal flag value, so an older
  kernel could ignore it. Strata checks once that the kernel refuses `..` beneath a folder,
  and refuses every beneath-lookup if it does not, rather than resolving outside the folder.
- **`RESOLVE_NO_XDEV` checks only where the lookup ends.** A path that crosses onto another
  volume and back is not caught. Strata's `NO_XDEV` lookups all pass `NO_SYMLINKS` too, so the
  path cannot leave through a link, only through a mount point inside the tree.
- **APFS volume groups share one device.** Every file on the sealed system volume reports the
  Data volume's `st_dev`, so the mount table reads a local mount's device from its mount point,
  not from `f_fsid`. Network mounts keep `f_fsid`, because a stat could block on an
  unreachable server.
- **Mount changes arrive within 2 s.** macOS has no descriptor that wakes on a mount change, so
  the table is polled. A caller that asks for a fresh table still gets one at once.
  DiskArbitration events could replace the poll.
- **Filesystem names are Linux's.** The table reports `msdos` as `vfat` and macFUSE as
  `fuseblk`, so the existing mount profiles apply. APFS and HFS+ keep their names, with
  their own name rules, and are in the atomic-exchange list (`renamex_np` with
  `RENAME_SWAP`); `smbfs` shares the SMB profile.

## Phases 1 and 2

### What changed

| Area | On macOS |
| --- | --- |
| Clipboard, drag and drop | Rune's NSPasteboard clipboard and its AppKit drops. Inside the window Strata follows a drag itself; one that leaves the window becomes a macOS drag of its local files (`strata-platform`'s `drag-out` shim over Rune's AppKit session), so Finder, the desktop, and other apps take them, copied or moved as the drag allows, and it can land back in Strata. The Wayland and X11 shims stay Linux-only |
| Strata's own files | Settings in `~/Library/Application Support/Strata`, state and data under it, caches in `~/Library/Caches/Strata`. A set `XDG_*_HOME` still wins |
| APFS, HFS+ | Mount profiles with UTF-8 names; swaps in place through `renamex_np` |
| Hidden entries | Entries with `UF_HIDDEN` (`chflags hidden`) are hidden like dotfiles, in listings and search |
| Content types | GIO's UTIs become MIME types where Strata reads them, and back where it asks GIO (descriptions, default apps, Open With) |
| Packages | `.app`, `.bundle`, `.rtfd` and other `com.apple.package` folders open with `open`, not as folders |
| Trash | The Trash place is `~/.Trash`; browsing, trashing, deleting from it, and emptying it work |
| Privacy (TCC) | A folder macOS hides says so and offers **Open Privacy Settings** (Full Disk Access) |
| Volumes | Rows for the shown mounts in `/Volumes` (GIO lists none); eject runs `diskutil eject`, or `diskutil unmount` for a share |
| Menu bar | Settings, File, Go, and View menus run Strata's commands, with their shortcuts |
| Keys | Command is the primary modifier; labels use ⌘⌥⇧⌃ |
| Window | Traffic lights over the header; the theme follows the system appearance. **File ▸ New Window** (⌘N) opens one at the folder shown. Closing the last window parks it, hidden, and Strata keeps running, as Mac apps do: clicking the Dock icon or opening a folder from Finder shows it again, and Quit ends Strata |
| Thumbnails, previews | Quick Look (`qlmanage -t`) for images, camera RAW, covers, and a PDF's first page, held from file operations like the sandbox's renders; `sips` reads an image's size |
| Restore, undo trash | Strata records where each item it trashes came from (with the item's inode) under its data folder; Restore and undo read those records |
| Terminal | With no terminal on `PATH`, folders and scripts open in Terminal |
| `PATH` | An app started from the Dock or Finder starts itself again with the login shell's `PATH` (`/etc/paths`, `/etc/paths.d`, Homebrew), so Homebrew's tools, terminals, and custom actions' programs are found |
| Opening from Finder | Open With, a drop on the Dock icon, and `open -a Strata` open a folder, or show a file selected in its folder; `Info.plist` declares folders and volumes, and any item at no rank |
| Busy volumes | An eject `diskutil` refuses names the program that holds the volume, as Linux does |
| Extraction | Extracted files take the permissions the umask allows, read from a probe folder since macOS has no `/proc` |
| Settings | Desktop Integration (portal, default file manager, udiskie) and Diagnostics' Linux-only rows are hidden; Diagnostics checks Seatbelt |
| Recent | Spotlight's files used in the last 30 days in the home folder, newest first, as Finder's Recents; Spotlight keeps no entry to remove, so Remove from Recent is not offered |
| Go keys | `g n` is offered only where GVfs browses the network |

### Left for later

- **Items Finder trashed.** Finder keeps where they came from in its private `.DS_Store`
  records, so Strata can restore only what Strata trashed; Finder's Put Back still works.
- **`clonefile` copies.** `fcopyfile` with `COPYFILE_CLONE` does not clone into an open file,
  and Strata's copies write into a staged file they opened, so copies are full copies. The
  engine would have to clone when it creates the stage.
- **Finder's navigation keys.** Back, Forward, and Enclosing Folder keep Strata's ⌥←, ⌥→, and
  ⌥↑; Finder uses ⌘[, ⌘], and ⌘↑.
- **Volumes.** A local volume's Properties shows its device, filesystem, mount point, and
  usage, with Set label and Eject; there is no Format (Disk Utility formats) or encrypted
  volume lock, and disk images and network shares show only through `/Volumes`.
- **Terminal apps.** iTerm2, Ghostty, WezTerm, and other terminals installed as apps are not
  detected; ones on `PATH` (Homebrew's `kitty`, `wezterm`, `alacritty`) are. Ghostty's command
  line cannot open a window on macOS.
- **Network shares.** A typed or Connect to Server `smb://`, `afp://`, `nfs://`, WebDAV
  (`dav://`, `davs://`), or `ftp://` address mounts under `/Volumes` as Finder mounts it
  (`mount volume`, with macOS's password dialog and Keychain; FTP read-only), and Strata
  opens the folder it names there; not yet tried against a real server. `sftp://` and
  network browsing need GVfs.

### Strings

Every macOS string is in all 16 languages, including the menu bar items Rune adds (About,
Hide, Quit, Services, Edit, Window), named through `rune::set_labels`. The privacy prompts
are translated in `packaging/macos/InfoPlist.json`, which the package script writes into
each language's `InfoPlist.strings`. Errors from `open`, and those `diskutil` gives without
naming a program, show the tools' own text.

### Tests

`scripts/test-macos.sh` runs the macOS adapters' tests (CI's `macos` job). Wider scoped runs
on macOS fail in places that already failed before these phases: config-link refusals in
`strata-core`, non-UTF-8 fixtures, Linux mount fixtures, and placement tests in
`strata-fs`, the preview sandbox's tests in `strata-preview`, and chooser, Open With,
properties, and search-palette thumbnail tests in `strata-app`. Each change was checked
against the same filtered run before it. The placement failures are fixtures that assume a
case-sensitive volume (writing `report` and then `Report` makes one file on APFS) or the
freedesktop.org trash; case-only renames themselves pass on APFS.

## Packaging

```sh
./scripts/package-macos.sh [OUTPUT_DIR]          # ad hoc: runs on this Mac only
STRATA_SIGN_IDENTITY="Developer ID Application: …" \
STRATA_NOTARY_PROFILE=strata ./scripts/package-macos.sh
```

The script builds a release binary with the updater off, copies every library outside
`/System` and `/usr/lib` into `Contents/Frameworks` with its references rewritten to
`@rpath`, adds the plugins under `Contents/Resources`, draws the icon from the SVG
(`packaging/macos/icon.swift`), fills `Info.plist`, signs, checks that the app starts on its
own libraries, and makes the DMG. `LSMinimumSystemVersion` is the newest minimum of the
binary and its libraries, so build releases on the oldest macOS to support: Homebrew on
macOS 26 gives a macOS 26 app, and CI's macOS 15 runner a macOS 15 one. The app is about
115 MB and the DMG about 55 MB, most of it Poppler and its dependencies, which only the
Linux sandbox uses. Store the notary credentials once with
`xcrun notarytool store-credentials strata`.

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
- [x] Make `strata-fs` compile on macOS (Phase 1's second change).
- [x] Catalogue `strata-desktop` and `strata-app`: 9 errors in all, each a Linux-only
  feature (desktop entries, pidfds, the Unix-socket plugin connect, QA's `memfd`).
- [x] Go or no-go: **go.** Rune, GLib, and the Metal backend hold up; every blocker was a
  Linux interface with a clear macOS answer or a fail-closed refusal.

### What compiles

| Crate | State on darwin |
| --- | --- |
| Rune (with `x11` and `dbus` on) | Compiles |
| `strata-kit`, `strata-components`, `strata-gallery` | Compile unchanged. The gallery binary links with `metal-backend` |
| `strata-luau`, `strata-plugin-ir`, `strata-qa` | Compile unchanged |
| `strata-core`, `strata-platform`, `strata-test-support` | Compile after five fixes for Linux-only calls (`gettid`, `pipe2`, `memfd_create`, `O_TMPFILE`) |
| `strata-preview` | Compiles. The sandbox fails closed off Linux (see [Preview sandbox off Linux](#preview-sandbox-off-linux)) |
| `strata-fs` | Compiles with its tests and passes clippy, through the `sys` layer |
| `strata-desktop`, `strata-app` | Compile after gating Linux-only features (see below); the `strata` binary links |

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

Phase 0 found bubblewrap was Strata's only confinement and refused every native parser off
Linux. Phase 3 replaced that refusal with Seatbelt; see
[macOS](preview-sandbox.md#macos).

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
| `update_install::review_tests::staged_elf_can_execute_and_replace_the_install` | Stages a Linux ELF binary | 4 (updater) |

The stall watchdog's tests decode `/proc` samples and are scoped to Linux. In
`strata-preview`, the tests that start real renderers, drive the worker pool, open document
images, build a password's bubblewrap command, or decode through FFmpeg under `prlimit` are
scoped to Linux too; 60 of its 61 remaining tests pass on macOS.

### `strata-desktop` and `strata-app` on macOS

Nine errors, all Linux-only features, each gated so Linux is unchanged:

| Feature | On macOS |
| --- | --- |
| Restoring Nautilus as the folder handler | No freedesktop file manager to restore |
| Stopping old instances after an update (`/proc`, pidfds) | Skipped; Phase 4's updater replaces the `.app` |
| `StartupNotify` from a desktop entry | Not set |
| Plugins' `unix_http` | Refused with `Unsupported`: its safety rests on connecting through `/proc/self/fd` to a pinned socket, which macOS cannot do |
| QA session buffers (`memfd`), QA runner pidfds | QA runs only in the Linux container |

Linking needs Homebrew's `libxkbcommon` for the `xkb-keys` key-name lookup. Phase 4
decides whether the `.app` bundles it.

### `strata-fs` tests on macOS

Of the library's 521 unit tests, 433 pass, 85 fail, and 3 hang. Two macOS behaviours found
through these failures are fixed: birth times are not reported (see
[Known gaps](#known-gaps)), and the paths behind descriptors come from `F_GETPATH`, not
`/proc/self/fd`, which also brought back the fault injection most tests rely on. The rest
fall into groups, all for Phase 5:

| Group | Cause |
| --- | --- |
| Non-UTF-8 names (`EILSEQ`) | APFS refuses names that are not UTF-8, so fixtures cannot create them |
| `File.txt` beside `file.txt`, `Bar` beside `bar` | The default volume is case-insensitive |
| Trash, undo through trash | The XDG trash layout, before Phase 2's trash adapter |
| Mount profiles (`ext4`, `nfs3`, `cifs`, `vfat` fixtures) | Fixtures publish Linux mount ids, which macOS lacks |
| `security.*` extended attributes | Linux xattr namespaces |
| Previews, thumbnails, content types | The preview sandbox fails closed; GIO reports UTIs |
| `app::browser` sort and staging tests (3) | Hang; not yet investigated |

The integration tests under `tests/` were not reached in this run.

### Open decisions for the owner

- **GUI tests.** `AGENTS.md` forbids GUI and test runs on the developer's display, and macOS
  has no private headless session. Proposed: macOS runs only Rune's headless tests; windowed
  checks run on a dedicated CI machine.
- **Tracking.** Issues are disabled on this fork, so this page is the checkpoint until
  issues exist upstream.
