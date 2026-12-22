// SPDX-License-Identifier: MIT
//! Memory limits for confined helpers on macOS.
//!
//! macOS does not enforce address-space limits (`RLIMIT_AS`), which is what bounds a helper's
//! memory on Linux. Instead a watcher sums the physical footprint of every process in the
//! helper's process group, the helper and the decoders it starts, and kills the group once it
//! passes the limit. The helper then fails the way an allocation failure fails it on Linux.

use std::{thread, time::Duration};

use libc::{c_int, pid_t};
use rustix::process::{Pid, Signal, kill_process_group};

#[cfg(test)]
mod tests;

const INTERVAL: Duration = Duration::from_millis(100);
/// Helpers start a decoder or two; more than this many processes is not a preview.
const MAX_MEMBERS: usize = 64;

/// Stops `group` once its processes together hold more than `limit` bytes; the watcher ends
/// when the group has no processes left.
pub(crate) fn watch(group: u32, limit: u64) {
    let Ok(group) = pid_t::try_from(group) else {
        return;
    };
    let watcher = move || {
        loop {
            thread::sleep(INTERVAL);
            let Some(used) = group_footprint(group) else {
                return;
            };
            if used > limit {
                tracing::warn!(used, limit, "a sandboxed helper exceeded its memory limit");
                if let Some(group) = Pid::from_raw(group) {
                    let _killed = kill_process_group(group, Signal::KILL);
                }
                return;
            }
        }
    };
    if let Err(error) = thread::Builder::new()
        .name("sandbox-memory".into())
        .spawn(watcher)
    {
        tracing::warn!(%error, "unable to watch a sandboxed helper's memory");
    }
}

/// The physical footprint of every process in `group`, or `None` once it has none.
pub(super) fn group_footprint(group: pid_t) -> Option<u64> {
    let mut members = [0; MAX_MEMBERS];
    let count = list_group(group, &mut members)?;
    (count > 0).then(|| {
        members[..count]
            .iter()
            .filter_map(|&pid| footprint(pid))
            .sum()
    })
}

#[expect(
    unsafe_code,
    reason = "libproc lists a process group's members only through C; docs/unsafe-code.md"
)]
fn list_group(group: pid_t, members: &mut [pid_t]) -> Option<usize> {
    let capacity = c_int::try_from(std::mem::size_of_val(members)).ok()?;
    // SAFETY: `members` is a writable buffer of exactly `capacity` bytes, which libproc fills
    // with at most that many bytes of process IDs and keeps no pointer to. Unlike
    // `proc_listpids`, it returns how many IDs it wrote, or a negative value on failure.
    let listed = unsafe { libc::proc_listpgrppids(group, members.as_mut_ptr().cast(), capacity) };
    Some(usize::try_from(listed).ok()?.min(members.len()))
}

/// `rusage_info_v2` as plain words: a 16-byte UUID, then 18 counters (160 bytes).
type UsageWords = [u64; 20];
const _: () =
    assert!(std::mem::size_of::<UsageWords>() == std::mem::size_of::<libc::rusage_info_v2>());
/// `ri_phys_footprint`, after the UUID's two words and seven counters.
const PHYSICAL_FOOTPRINT: usize = 9;

#[expect(
    unsafe_code,
    reason = "libproc reports another process's memory only through C; docs/unsafe-code.md"
)]
fn footprint(pid: pid_t) -> Option<u64> {
    let mut usage: UsageWords = [0; 20];
    // SAFETY: `usage` is an initialized, 8-byte-aligned buffer the size of `rusage_info_v2`,
    // the layout `RUSAGE_INFO_V2` asks libproc to write; libproc keeps no pointer to it and
    // returns 0 only after writing the whole structure.
    let status =
        unsafe { libc::proc_pid_rusage(pid, libc::RUSAGE_INFO_V2, usage.as_mut_ptr().cast()) };
    (status == 0).then_some(usage[PHYSICAL_FOOTPRINT])
}
