// SPDX-License-Identifier: MIT

use std::{
    os::unix::process::{CommandExt, ExitStatusExt},
    process::{Child, Command},
    thread,
    time::{Duration, Instant},
};

use super::{group_footprint, watch};

const MIB: u64 = 1024 * 1024;

/// A process in its own group that holds `mib` MiB of touched memory for ten seconds.
fn holding(mib: u64) -> Child {
    Command::new("/usr/bin/perl")
        .arg("-e")
        .arg(format!("$x = 'a' x ({mib} * 1048576); sleep 10"))
        .process_group(0)
        .spawn()
        .expect("perl runs")
}

fn exited_within(child: &mut Child, limit: Duration) -> Option<std::process::ExitStatus> {
    let deadline = Instant::now() + limit;
    while Instant::now() < deadline {
        if let Some(status) = child.try_wait().expect("wait") {
            return Some(status);
        }
        thread::sleep(Duration::from_millis(20));
    }
    None
}

#[test]
fn a_group_past_its_memory_limit_is_killed_and_one_within_it_runs_on() {
    let mut greedy = holding(300);
    let mut modest = holding(20);
    thread::sleep(Duration::from_millis(500));
    let used = group_footprint(i32::try_from(greedy.id()).expect("pid")).expect("footprint");
    assert!(used > 250 * MIB, "footprint {used}");

    watch(greedy.id(), 100 * MIB);
    watch(modest.id(), 100 * MIB);
    let killed = exited_within(&mut greedy, Duration::from_secs(3)).expect("killed");
    assert_eq!(killed.signal(), Some(libc::SIGKILL));
    assert!(exited_within(&mut modest, Duration::from_millis(500)).is_none());
    let _ = modest.kill();
    let _ = modest.wait();
}
