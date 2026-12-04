//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`WRAPPERS`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The commands that run the command after their own options, each with its option grammar (`command::resolve` steps
//! over them; the secret scan and the debugger-spawn check both resolve through it). Upstream lists sudo, doas, env,
//! nice, nohup, command, time, timeout, stdbuf, setsid, busybox, chroot, flock and exec. The rest are swept from
//! coreutils, util-linux, the BSD and macOS base systems and common tools (their manuals): a wrapper the table does not
//! list hid the command it runs (`script -q /dev/null sh -c 'cat .env'`, `caffeinate`, `sandbox-exec`, `arch`,
//! `xcrun` and `lockf` printed a fake `.env` on macOS). The ones whose command is a shell script, not words (`script`,
//! `su`, `runuser`, `sg`, `newgrp`, and the runners that take shell strings: `tmux`, `hyperfine`, …), are read by
//! `rereaders`. The kernel's commit fact compiles this file as a module of its own (`#[path]`, as `table`), so it
//! steps over the same wrappers; it holds no `use`.

/// What `resolve` steps over after a wrapper: `short` letters and `long` options that take a separate value word,
/// `words` exact option words that take that many value words (`-arch NAME`, bwrap's `--bind SRC DEST`), leading
/// `VAR=value` words (`assigns`), positional `operands` (timeout's DURATION), the first `numeric` only when it is
/// digits (chrt's optional priority), and `leading` operands before the options (setarch's ARCH). `flags` are the long
/// options that take no value, matched exactly before any prefix of `long` (getopt_long prefers an exact match).
/// `split` is the option whose value env splits into the words it runs (`-S`, `--split-string`). `shell` names the
/// options that make the wrapper start a shell when no command follows (`sudo -s`; `*`: any), which reads its input.
/// From the man pages; a wrong entry fails open (the option's value becomes the command word).
pub(super) struct Wrapper {
    pub short: &'static str,
    pub long: &'static [&'static str],
    pub flags: &'static [&'static str],
    pub words: &'static [(&'static str, usize)],
    pub assigns: bool,
    pub operands: usize,
    pub numeric: bool,
    pub leading: usize,
    pub split: Option<(char, &'static str)>,
    pub shell: &'static [&'static str],
}

const BARE: Wrapper = Wrapper {
    short: "",
    long: &[],
    flags: &[],
    words: &[],
    assigns: false,
    operands: 0,
    numeric: false,
    leading: 0,
    split: None,
    shell: &[],
};

impl Wrapper {
    /// How many words the wrapper option `word` occupies: 1 and the value words it takes.
    pub fn width(&self, word: &str) -> usize {
        if let Some((_, n)) = self.words.iter().find(|(o, _)| *o == word) {
            return 1 + n;
        }
        if word.starts_with("--") {
            // getopt_long takes an exact match over a longer option it prefixes (`sudo --login` is not
            // `--login-class`), else any unambiguous prefix (`--adj 5`).
            let valued = !word.contains('=')
                && !self.flags.contains(&word)
                && word.len() > 2
                && self.long.iter().any(|l| l.starts_with(word));
            return if valued { 2 } else { 1 };
        }
        let valued = word
            .char_indices()
            .skip(1)
            .find(|&(_, c)| self.short.contains(c));
        // `-n5` carries its value; a valued letter last takes the next word.
        1 + usize::from(valued.is_some_and(|(i, _)| i + 1 == word.len()))
    }

    /// The string env splits when `word` is its split option: `Some(Some(value))` attached (`-Sv`,
    /// `--split-string=v`, `-iSv`), `Some(None)` when it is the next word, `None` for any other word (upstream's
    /// `splitOptionValue`).
    pub fn split_value<'t>(&self, word: &'t str) -> Option<Option<&'t str>> {
        let (short, long) = self.split?;
        if word.starts_with("--") {
            let (name, value) = word
                .split_once('=')
                .map_or((word, None), |(n, v)| (n, Some(v)));
            return (name.len() > 2 && long.starts_with(name)).then_some(value);
        }
        // the first valued letter takes the rest of the word: another letter's value is not a split string
        let (i, c) = word
            .char_indices()
            .skip(1)
            .find(|&(_, c)| self.short.contains(c))?;
        let rest = &word[i + c.len_utf8()..];
        (c == short).then_some((!rest.is_empty()).then_some(rest))
    }
}

/// One operand before the command: a user, a directory, a lock file, a mask.
const ONE: Wrapper = Wrapper {
    operands: 1,
    ..BARE
};

/// The `WRAPPERS` that are zsh's own precommand modifiers and `repeat`, read as such only where the shell reads a
/// command.
pub(super) const ZSH_MODIFIERS: [&str; 4] = ["noglob", "nocorrect", "-", "repeat"];

/// bubblewrap's options and the value words each takes (bwrap(1)); any other `--` word takes none.
const BWRAP: &[(&str, usize)] = &[
    ("--args", 1),
    ("--argv0", 1),
    ("--userns", 1),
    ("--userns2", 1),
    ("--pidns", 1),
    ("--uid", 1),
    ("--gid", 1),
    ("--hostname", 1),
    ("--chdir", 1),
    ("--setenv", 2),
    ("--unsetenv", 1),
    ("--lock-file", 1),
    ("--sync-fd", 1),
    ("--perms", 1),
    ("--size", 1),
    ("--bind", 2),
    ("--bind-try", 2),
    ("--dev-bind", 2),
    ("--dev-bind-try", 2),
    ("--ro-bind", 2),
    ("--ro-bind-try", 2),
    ("--bind-fd", 2),
    ("--ro-bind-fd", 2),
    ("--remount-ro", 1),
    ("--overlay-src", 1),
    ("--overlay", 3),
    ("--tmp-overlay", 1),
    ("--ro-overlay", 1),
    ("--exec-label", 1),
    ("--file-label", 1),
    ("--proc", 1),
    ("--dev", 1),
    ("--tmpfs", 1),
    ("--mqueue", 1),
    ("--dir", 1),
    ("--file", 2),
    ("--bind-data", 2),
    ("--ro-bind-data", 2),
    ("--symlink", 2),
    ("--seccomp", 1),
    ("--add-seccomp-fd", 1),
    ("--block-fd", 1),
    ("--userns-block-fd", 1),
    ("--info-fd", 1),
    ("--json-status-fd", 1),
    ("--cap-add", 1),
    ("--cap-drop", 1),
    ("--chmod", 2),
    ("--level-prefix", 0),
];

pub(super) const WRAPPERS: [(&str, Wrapper); 73] = [
    (
        "sudo",
        Wrapper {
            short: "aCcDghpRrTtUu",
            long: &[
                "--auth-type",
                "--close-from",
                "--login-class",
                "--chdir",
                "--group",
                "--host",
                "--prompt",
                "--chroot",
                "--role",
                "--command-timeout",
                "--type",
                "--other-user",
                "--user",
            ],
            flags: &[
                "--askpass",
                "--background",
                "--bell",
                "--edit",
                "--help",
                "--list",
                "--login",
                "--non-interactive",
                "--preserve-env",
                "--preserve-groups",
                "--remove-timestamp",
                "--reset-timestamp",
                "--set-home",
                "--shell",
                "--stdin",
                "--validate",
                "--version",
            ],
            shell: &["-s", "-i", "--shell", "--login"],
            ..BARE
        },
    ),
    (
        "doas",
        Wrapper {
            short: "aCu",
            shell: &["-s"],
            ..BARE
        },
    ),
    (
        "env",
        Wrapper {
            short: "uCSaP",
            long: &["--unset", "--chdir", "--split-string", "--argv0"],
            assigns: true,
            split: Some(('S', "--split-string")),
            ..BARE
        },
    ),
    (
        "nice",
        Wrapper {
            short: "n",
            long: &["--adjustment"],
            ..BARE
        },
    ),
    ("nohup", BARE),
    ("command", BARE),
    // bash's and zsh's: it runs a builtin (`builtin eval …`, `builtin source …`)
    ("builtin", BARE),
    // zsh's precommand modifiers, where upstream takes them as the command word (`[env-split-string-reserved-word]`)
    ("noglob", BARE),
    ("nocorrect", BARE),
    ("-", BARE),
    (
        "repeat",
        Wrapper {
            operands: 1,
            ..BARE
        },
    ),
    (
        "time",
        Wrapper {
            short: "fo",
            long: &["--format", "--output"],
            ..BARE
        },
    ),
    (
        "timeout",
        Wrapper {
            short: "sk",
            long: &["--signal", "--kill-after"],
            operands: 1,
            ..BARE
        },
    ),
    (
        "stdbuf",
        Wrapper {
            short: "ioe",
            long: &["--input", "--output", "--error"],
            ..BARE
        },
    ),
    ("setsid", BARE),
    // `busybox sh -c`, `chroot NEWROOT cmd` and `flock FILE cmd` run the command that follows (#6114)
    ("busybox", BARE),
    (
        "chroot",
        Wrapper {
            // BSD's `-u user -g group -G list`
            short: "Ggu",
            long: &["--userspec", "--groups"],
            operands: 1,
            ..BARE
        },
    ),
    (
        "flock",
        Wrapper {
            short: "wE",
            long: &["--timeout", "--wait", "--conflict-exit-code"],
            operands: 1,
            ..BARE
        },
    ),
    ("exec", Wrapper { short: "a", ..BARE }),
    // coreutils; `runcon CONTEXT cmd` when no option names the context (`command::resolve`)
    (
        "runcon",
        Wrapper {
            short: "urtl",
            long: &["--user", "--role", "--type", "--range"],
            ..BARE
        },
    ),
    // util-linux
    (
        "ionice",
        Wrapper {
            short: "cnpPu",
            long: &["--class", "--classdata", "--pid", "--pgid", "--uid"],
            ..BARE
        },
    ),
    (
        "chrt",
        Wrapper {
            short: "TPD",
            long: &["--sched-runtime", "--sched-period", "--sched-deadline"],
            operands: 1,
            numeric: true,
            ..BARE
        },
    ),
    ("taskset", ONE),
    (
        "uclampset",
        Wrapper {
            short: "mM",
            ..BARE
        },
    ),
    ("setarch", Wrapper { leading: 1, ..BARE }),
    ("linux32", BARE),
    ("linux64", BARE),
    ("i386", BARE),
    ("x86_64", BARE),
    ("uname26", BARE),
    (
        "setpriv",
        Wrapper {
            long: &[
                "--ambient-caps",
                "--inh-caps",
                "--bounding-set",
                "--groups",
                "--ruid",
                "--euid",
                "--reuid",
                "--rgid",
                "--egid",
                "--regid",
                "--securebits",
                "--pdeathsig",
                "--selinux-label",
                "--apparmor-profile",
                "--landlock-access",
                "--landlock-rule",
                "--seccomp-filter",
            ],
            ..BARE
        },
    ),
    (
        "unshare",
        Wrapper {
            short: "SGRwl",
            long: &[
                "--setuid",
                "--setgid",
                "--root",
                "--wd",
                "--load-interp",
                "--propagation",
                "--setgroups",
                "--map-user",
                "--map-group",
                "--map-users",
                "--map-groups",
                "--monotonic",
                "--boottime",
            ],
            ..BARE
        },
    ),
    (
        "nsenter",
        Wrapper {
            short: "tSGW",
            long: &["--target", "--setuid", "--setgid", "--wdns"],
            ..BARE
        },
    ),
    (
        "prlimit",
        Wrapper {
            short: "po",
            long: &["--pid", "--output"],
            ..BARE
        },
    ),
    // macOS
    (
        "caffeinate",
        Wrapper {
            short: "tw",
            ..BARE
        },
    ),
    (
        "sandbox-exec",
        Wrapper {
            short: "fnpD",
            ..BARE
        },
    ),
    (
        "arch",
        Wrapper {
            words: &[("-arch", 1), ("-d", 1), ("-e", 1)],
            ..BARE
        },
    ),
    (
        "taskpolicy",
        Wrapper {
            short: "cdgGltp",
            ..BARE
        },
    ),
    (
        "xcrun",
        Wrapper {
            words: &[("-sdk", 1), ("-toolchain", 1)],
            long: &["--sdk", "--toolchain"],
            ..BARE
        },
    ),
    (
        "dtruss",
        Wrapper {
            short: "bnpt",
            ..BARE
        },
    ),
    // the BSDs
    (
        "lockf",
        Wrapper {
            short: "t",
            operands: 1,
            ..BARE
        },
    ),
    (
        "ktrace",
        Wrapper {
            short: "fgpt",
            ..BARE
        },
    ),
    (
        "cpuset",
        Wrapper {
            short: "lnsdjptx",
            ..BARE
        },
    ),
    ("rtprio", ONE),
    ("idprio", ONE),
    (
        "daemon",
        Wrapper {
            short: "pPtumosTlR",
            long: &[
                "--child-pidfile",
                "--supervisor-pidfile",
                "--title",
                "--user",
                "--output-mask",
                "--output-file",
                "--syslog-priority",
                "--syslog-tag",
                "--syslog-facility",
                "--restart-delay",
            ],
            ..BARE
        },
    ),
    // OpenSSH, D-Bus, systemd
    (
        "ssh-agent",
        Wrapper {
            short: "aEOPt",
            ..BARE
        },
    ),
    (
        "dbus-run-session",
        Wrapper {
            long: &["--config-file", "--dbus-daemon"],
            ..BARE
        },
    ),
    (
        "systemd-run",
        Wrapper {
            short: "HMupEC",
            long: &[
                "--host",
                "--machine",
                "--capsule",
                "--unit",
                "--property",
                "--description",
                "--slice",
                "--service-type",
                "--uid",
                "--gid",
                "--nice",
                "--working-directory",
                "--setenv",
                "--on-active",
                "--on-boot",
                "--on-startup",
                "--on-unit-active",
                "--on-unit-inactive",
                "--on-calendar",
                "--path-property",
                "--socket-property",
                "--timer-property",
                "--json",
                "--job-mode",
                "--background",
            ],
            ..BARE
        },
    ),
    // privilege and process-state tools
    (
        "pkexec",
        Wrapper {
            long: &["--user"],
            ..BARE
        },
    ),
    ("gosu", ONE),
    ("su-exec", ONE),
    ("setuidgid", ONE),
    ("envuidgid", ONE),
    ("envdir", ONE),
    ("setlock", ONE),
    (
        "softlimit",
        Wrapper {
            short: "acdflmoprst",
            ..BARE
        },
    ),
    (
        "chpst",
        Wrapper {
            short: "uUbe/nlLmdopfcrt",
            ..BARE
        },
    ),
    (
        "fakeroot",
        Wrapper {
            short: "lsib",
            long: &["--lib", "--faked"],
            shell: &["*"],
            ..BARE
        },
    ),
    (
        "firejail",
        Wrapper {
            shell: &["*"],
            ..BARE
        },
    ),
    (
        "bwrap",
        Wrapper {
            words: BWRAP,
            ..BARE
        },
    ),
    // tracers, preloaders and terminal tools
    (
        "strace",
        Wrapper {
            short: "abeEIoOpPsSuUX",
            long: &[
                "--abbrev",
                "--attach",
                "--columns",
                "--decode-pids",
                "--env",
                "--output",
                "--signal",
                "--status",
                "--string-limit",
                "--summary-sort-by",
                "--trace",
                "--trace-path",
                "--user",
            ],
            ..BARE
        },
    ),
    (
        "ltrace",
        Wrapper {
            short: "aADeFlnopsuwx",
            long: &[
                "--align",
                "--demangle",
                "--indent",
                "--library",
                "--output",
                "--user",
            ],
            ..BARE
        },
    ),
    ("valgrind", BARE),
    ("catchsegv", BARE),
    ("eatmydata", BARE),
    ("nocache", BARE),
    (
        "faketime",
        Wrapper {
            short: "p",
            operands: 1,
            ..BARE
        },
    ),
    ("proxychains", Wrapper { short: "f", ..BARE }),
    ("proxychains4", Wrapper { short: "f", ..BARE }),
    (
        "torsocks",
        Wrapper {
            short: "upaP",
            long: &["--user", "--pass", "--address", "--port"],
            ..BARE
        },
    ),
    (
        "rlwrap",
        Wrapper {
            short: "bCDefgHlOPqsStwzM",
            ..BARE
        },
    ),
    ("unbuffer", BARE),
];
