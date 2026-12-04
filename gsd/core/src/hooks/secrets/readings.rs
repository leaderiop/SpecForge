//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (`scanBashReadings`, `readAsBefore` and `findDebuggerCliSpawnEitherWay`), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The heredoc readings a line is walked under (`scan::walk`), and which verdict each one judges. The secret read is
//! looked for under every reading that can read the line differently: the default one, then bash 3.2's `$( )` span and
//! the earlier tag reading for a line that opens a heredoc (#5513), the reading where a heredoc a closed span left
//! waiting waits for nothing (#5515), and the earlier brace reading (#5255); each where it holds a `${` also with the
//! `${…}` reader off (`readAsBefore`). The debugger launch is looked for under the plain reading, before #5515, and,
//! where that one read a brace as a heredoc tag, its earlier brace reading (`findDebuggerCliSpawnEitherWay`): a queued
//! orphan takes lines a real shell runs (`echo $(cat <<EOF) x` then `claude --agent gsd-debugger` spawns it). The plain
//! reading is the default one unless a heredoc waited for a closed span, and else the third of the others, so the
//! launch is found in a walk that looks for the read too. A read under any reading is the denial before a launch, as
//! `scanBashReadings` ranks them.

use super::heredoc;
use super::rereaders::holds_unreadable_span;
use super::scan::{Found, walk};
use super::shell::{Reading, reading, stopped, with_reading};

/// What a reading's walk met that runs another reading: a heredoc left waiting for a closed span's newline, a brace or
/// a `${` read as a heredoc tag.
#[derive(Clone, Copy)]
struct Met {
    queued: bool,
    brace_tag: bool,
}

/// The walk of the whole line under reading `r`, for the launch too when `spawns`, and what that walk met; where the
/// line holds a `${` and nothing was read, the walk with the `${…}` reader off is the read's (upstream's
/// `readAsBefore`): where the shell's grammar outruns the reader (a `#` comment or a `case` pattern's `)` in a `$( )`
/// in a `${…}`) the reader can end one later than the shell and miss a read the simple end finds.
fn whole(command: &str, r: Reading, spawns: bool) -> (Found, Met) {
    let outer = (heredoc::set_queued(false), heredoc::set_brace_tag(false));
    let mut found = with_reading(r, || walk(command, 0, spawns));
    let met = Met {
        queued: heredoc::queued(),
        brace_tag: heredoc::brace_tag_read(),
    };
    heredoc::set_queued(outer.0 || met.queued);
    heredoc::set_brace_tag(outer.1 || met.brace_tag);
    if !found.done() && !r.as_before && !stopped() && opens_parameter(command) {
        let before = Reading {
            as_before: true,
            ..r
        };
        found.read(with_reading(before, || walk(command, 0, false)).read);
    }
    (found, met)
}

/// Whether `command` holds a `${` once its line continuations are joined (a `$`, any `\` newline pairs, a `{`), read in
/// place: a copy of the joined line cost a mebibyte line a copy per reading.
pub(super) fn opens_parameter(command: &str) -> bool {
    let b = command.as_bytes();
    (0..b.len()).any(|i| {
        let mut j = i + 1;
        while b[i] == b'$' && b.get(j..j + 2) == Some(b"\\\n") {
            j += 2;
        }
        b[i] == b'$' && b.get(j) == Some(&b'{')
    })
}

/// The reading `Reading::DEFAULT` is but for its heredocs: their bodies skipped in a `$( )`, the tag read as a word,
/// a brace where a tag is due read as the tag.
fn other(bodies_skipped_in_spans: bool, tags_as_words: bool, brace_tags: bool) -> Reading {
    Reading {
        bodies_skipped_in_spans,
        tags_as_words,
        brace_tags,
        orphan_bodies: false,
        ..Reading::DEFAULT
    }
}

/// The denial of `command` under the `env -S` reading applied now: the first secret read under any heredoc reading,
/// else, unless the walks stopped or hold a `$'…'` word with no value (the secret scan's block, which upstream emits
/// before a launch), the first debugger launch.
pub(super) fn read_or_spawn(command: &str) -> Option<(&'static str, String)> {
    let mut found = Found::new(true);
    let (default, met) = whole(command, reading(), true);
    // the default reading is the plain one when no heredoc waited for a closed span: its launch is the plain one's
    let plain_is_queued = met.queued;
    let mut plain_braces = met.brace_tag;
    found.read(default.read);
    if !plain_is_queued {
        found.launch(default.spawn);
    }
    if !found.done() {
        under_other_readings(command, &mut found, plain_is_queued, &mut plain_braces);
    }
    if let Some(read) = found.read {
        return Some(("secret-read", read));
    }
    if stopped() || holds_unreadable_span() {
        return None;
    }
    found.spawn.map(|spawn| ("debugger-cli-spawn", spawn))
}

/// The walks under the other heredoc readings (#5513): bash 3.2's `$( )` span and the earlier tag reading, for a
/// command that opens a heredoc; the reading where a heredoc a closed span left waiting waits for nothing (#5515), when
/// one was left so, which is the plain reading the launch is looked for under when `plain_is_queued`; and the earlier
/// brace reading under the first two, when a brace or a `${` was read as a tag's text (#5255), the first of which looks
/// for the launch when the plain reading read such a tag (`plain_braces`). Each flag is set by any walk of the command,
/// a body it runs again included (an `eval` string's `<''<` opens a heredoc the line does not spell), so any other
/// command is not walked again; only the default reading queues a heredoc or reads a brace tag.
pub(super) fn under_other_readings(
    command: &str,
    found: &mut Found,
    plain_is_queued: bool,
    plain_braces: &mut bool,
) {
    let (opens, queued) = (command.contains("<<"), heredoc::queued());
    for (skipped, words, runs, plain) in [
        (false, true, opens, false),
        (true, false, opens, false),
        (true, true, queued, plain_is_queued),
    ] {
        if found.done() {
            return;
        }
        if !runs {
            continue;
        }
        let spawns = plain && found.seeks_spawn();
        let (walked, met) = whole(command, other(skipped, words, true), spawns);
        if spawns {
            *plain_braces = met.brace_tag;
        }
        found.add(walked);
    }
    if found.done() || !heredoc::brace_tag_read() {
        return;
    }
    let spawns = *plain_braces && found.seeks_spawn();
    if found.add(whole(command, other(true, true, false), spawns).0) {
        return;
    }
    found.add(whole(command, other(false, true, false), false).0);
}
