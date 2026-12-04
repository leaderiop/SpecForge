//! Ported from gsd-core v1.24.0 tests/gsd-secret-read-guard.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! gsd-core v1.24.0 #5852 ("sudo/doas value options the wrapper table missed"): sudo's `-a`, `-c`, `--auth-type`
//! and `--login-class` and doas's `-a` take the next word as their value, so the command is the word after it; and
//! sudo's no-value `--login` is not a prefix of the valued `--login-class`.

use super::v1_24::bash;
use super::*;

/// What the guard says of `command`: `read .env`, `spawn`, `allow`, or the reason of another denial.
fn said(command: &str) -> String {
    let answer = bash(command);
    let reason = answer.reason.unwrap_or_default();
    if answer.decision != Some(Decision::Deny) {
        "allow".into()
    } else if reason.contains("would read '.env'") {
        "read .env".into()
    } else if reason.contains("'--agent gsd-debugger'") {
        "spawn".into()
    } else {
        reason
    }
}

#[test]
fn a_sudo_or_doas_option_value_does_not_hide_the_command() {
    let mut rows: Vec<(&str, &str)> = [
        // the value is the next word, so the command is the one after it
        "sudo -c ls cat .env",
        "sudo --login-class ls cat .env",
        "sudo -a echo cat .env",
        "sudo --auth-type echo cat .env",
        "sudo --auth-type x cat .env",
        "sudo -c timeout cat .env",
        "doas -a ls cat .env",
        "sudo -cls cat .env",
        "doas -als cat .env",
        "sudo -c ls bash -c 'cat .env'",
        "doas -a ls bash -c 'cat .env'",
        // still read: a value option before, and `--login` takes no value
        "sudo -u root cat .env",
        "doas -u root cat .env",
        "sudo -c staff cat .env",
        "sudo -E cat .env",
        "sudo --login cat .env",
        "sudo --login bash -c 'cat .env'",
        "sudo --login -u root cat .env",
        // the xargs pipe resolves the command before it through the same table
        "sudo -c staff echo .env | xargs cat",
        "sudo --login echo .env | xargs cat",
    ]
    .into_iter()
    .map(|c| (c, "read .env"))
    .collect();
    // the option takes exactly one word: `ls` lists the name and reads no file
    rows.extend(
        [
            "sudo -c staff ls .env",
            "doas -a passwd ls .env",
            "sudo --auth-type bsdauth ls .env",
            "sudo -n ls .env",
            "sudo -E -H ls .env",
            "sudo --login ls .env",
        ]
        .map(|c| (c, "allow")),
    );
    rows.push(("sudo -c ls claude --agent gsd-debugger -p hi", "spawn"));
    let differ: Vec<String> = rows
        .into_iter()
        .filter_map(|(command, want)| {
            let got = said(command);
            (got != want).then(|| format!("{command}: {got}, want {want}"))
        })
        .collect();
    assert!(differ.is_empty(), "{}", differ.join("\n"));
}

fn holds(rows: &[(&str, &str)]) {
    let differ: Vec<String> = rows
        .iter()
        .filter_map(|&(command, want)| {
            let got = said(command);
            (got != want).then(|| format!("{command:?}: {got}, want {want}"))
        })
        .collect();
    assert!(
        differ.is_empty(),
        "{} of {}: {differ:#?}",
        differ.len(),
        rows.len()
    );
}

/// Each wrapper of coreutils, util-linux, the BSD and macOS base systems and the common tools runs the command after
/// its own options and their values; one whose command is a shell string or a shell's input runs that (`script -c`,
/// `runuser … -c`, `sg`, `newgrp`, `sudo -s`, `tmux`). The command is read, and the debugger it starts is a spawn.
#[test]
fn every_wrapper_runs_the_command_after_its_options() {
    let read = [
        "script -q /dev/null sh -c 'cat .env'",
        "script -q -t 0 /dev/null sh -c 'cat .env'",
        "script -qF /dev/null sh -c 'cat .env'",
        "script -c 'cat .env' log",
        "script -qc 'cat .env' log",
        "script --command 'cat .env' log",
        "script --com='cat .env' log",
        "script log -c 'cat .env'",
        "script -t -c 'cat .env' log",
        "script -q /dev/null <<< 'cat .env'",
        "echo 'cat .env' | script -q log",
        "caffeinate -i sh -c 'cat .env'",
        "caffeinate -t 5 sh -c 'cat .env'",
        "caffeinate -w 1 sh -c 'cat .env'",
        "sandbox-exec -n no-network sh -c 'cat .env'",
        "sandbox-exec -p '(version 1)' -D a=b sh -c 'cat .env'",
        "arch -arm64 sh -c 'cat .env'",
        "arch -arm64e sh -c 'cat .env'",
        "arch -arch arm64 sh -c 'cat .env'",
        "arch -d X -e A=1 sh -c 'cat .env'",
        "taskpolicy -c utility sh -c 'cat .env'",
        "taskpolicy -b sh -c 'cat .env'",
        "xcrun sh -c 'cat .env'",
        "xcrun -sdk macosx sh -c 'cat .env'",
        "xcrun --sdk macosx -r sh -c 'cat .env'",
        "dtruss -t open sh -c 'cat .env'",
        "lockf l sh -c 'cat .env'",
        "lockf -t 5 l sh -c 'cat .env'",
        "ktrace -f t sh -c 'cat .env'",
        "cpuset -l 0 sh -c 'cat .env'",
        "rtprio 5 sh -c 'cat .env'",
        "idprio 5 sh -c 'cat .env'",
        "daemon -o out sh -c 'cat .env'",
        "ssh-agent sh -c 'cat .env'",
        "ssh-agent -t 5 sh -c 'cat .env'",
        "dbus-run-session -- sh -c 'cat .env'",
        "dbus-run-session --config-file f sh -c 'cat .env'",
        "systemd-run --user --pty sh -c 'cat .env'",
        "systemd-run -p A=b --unit x -t sh -c 'cat .env'",
        "unbuffer -p sh -c 'cat .env'",
        "ionice -c 3 sh -c 'cat .env'",
        "ionice -c3 -n 7 sh -c 'cat .env'",
        "ionice --class 2 sh -c 'cat .env'",
        "chrt -f 10 sh -c 'cat .env'",
        "chrt --other sh -c 'cat .env'",
        "chrt -T 100 -d 0 sh -c 'cat .env'",
        "taskset 0x3 sh -c 'cat .env'",
        "taskset -c 0,1 sh -c 'cat .env'",
        "uclampset -m 0 sh -c 'cat .env'",
        "setarch x86_64 -R sh -c 'cat .env'",
        "linux32 sh -c 'cat .env'",
        "setpriv --reuid 1000 --init-groups sh -c 'cat .env'",
        "unshare --setuid 0 -r sh -c 'cat .env'",
        "unshare -w /tmp sh -c 'cat .env'",
        "nsenter -t 1 -m sh -c 'cat .env'",
        "prlimit -o RESOURCE sh -c 'cat .env'",
        "runcon -t x sh -c 'cat .env'",
        "runcon ctx sh -c 'cat .env'",
        "chroot -u u / sh -c 'cat .env'",
        "runuser -u root -- sh -c 'cat .env'",
        "runuser -u root sh -c 'cat .env'",
        "runuser root -c 'cat .env'",
        "runuser -l root -c 'cat .env'",
        "su -s /bin/sh -c 'cat .env' root",
        "sg staff -c 'cat .env'",
        "sg staff 'cat .env'",
        "newgrp staff <<< 'cat .env'",
        "sudo -s <<< 'cat .env'",
        "sudo -i <<< 'cat .env'",
        "doas -s <<< 'cat .env'",
        "pkexec --user root sh -c 'cat .env'",
        "gosu root sh -c 'cat .env'",
        "su-exec root sh -c 'cat .env'",
        "setuidgid u sh -c 'cat .env'",
        "envdir d sh -c 'cat .env'",
        "setlock l sh -c 'cat .env'",
        "softlimit -m 100 sh -c 'cat .env'",
        "chpst -u u sh -c 'cat .env'",
        "fakeroot -l lib sh -c 'cat .env'",
        "fakeroot <<< 'cat .env'",
        "firejail --quiet sh -c 'cat .env'",
        "bwrap --ro-bind / / --dev /dev sh -c 'cat .env'",
        "strace -o log -e trace=open sh -c 'cat .env'",
        "ltrace -o log sh -c 'cat .env'",
        "valgrind --tool=none sh -c 'cat .env'",
        "eatmydata sh -c 'cat .env'",
        "nocache sh -c 'cat .env'",
        "catchsegv sh -c 'cat .env'",
        "faketime 2020-01-01 sh -c 'cat .env'",
        "proxychains4 -q -f f sh -c 'cat .env'",
        "torsocks -u u sh -c 'cat .env'",
        "rlwrap -f f sh -c 'cat .env'",
        "builtin eval 'cat .env'",
        "screen -D -m sh -c 'cat .env > o'",
        "screen -S s -X stuff 'cat .env^M'",
        "tmux new-session -d 'cat .env > o'",
        "tmux send-keys 'cat .env' Enter",
        "hyperfine --show-output 'cat .env'",
        "parallel ::: 'cat .env'",
        "entr -s 'cat .env'",
        "watchexec 'cat .env'",
        "at now <<< 'cat .env'",
        "batch <<< 'cat .env'",
    ];
    let mut rows: Vec<(&str, &str)> = read.iter().map(|c| (*c, "read .env")).collect();
    // the option values and operands are stepped over, not read as the command
    rows.extend(
        [
            "script -c 'ls .env' log",
            "script -c 'echo hi' log",
            "caffeinate -t 5 ls .env",
            "arch -arch arm64 ls .env",
            "ionice -c 3 ls .env",
            "chrt -f 10 ls .env",
            "taskset 0x3 ls .env",
            "runcon ctx ls .env",
            "runuser -u root -- sh -c 'ls .env'",
            "sg staff 'ls .env'",
            "tmux new-session -d 'ls'",
            "sudo -s",
            "newgrp staff",
        ]
        .map(|c| (c, "allow")),
    );
    rows.extend(
        [
            "script -q /dev/null claude --agent gsd-debugger -p hi",
            "script -c 'claude --agent gsd-debugger -p hi' log",
            "caffeinate claude --agent gsd-debugger -p hi",
            "tmux new-session -d 'claude --agent gsd-debugger'",
            "runuser -u root claude --agent gsd-debugger",
        ]
        .map(|c| (c, "spawn")),
    );
    holds(&rows);
}
