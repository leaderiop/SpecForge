//! Ported from gsd-core v1.24.0 hooks/gsd-secret-read-guard.js (the tokenizer's quoting), MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! gsd-core v1.24.0 #5255 (`zshMathEnd`): zsh lexes `$[ … ]`, and a `$(( … ))` or `(( … ))` that ends in `))`, as
//! arithmetic before anything else, and in arithmetic a quote is not one, so zsh runs the read in `x$(($"));cat .env`,
//! `((x' ));cat .env;''` and `echo ${x+$[ } ' ]}; cat $'.env' #'`, where bash and dash see a quote that never closes.
//! Only zsh's reading (`ansi_c::each_shell`) reads them so; a `$(( ))` whose body holds no quote reads the same either
//! way and is left to the span readers.

use std::cell::Cell;

use super::ansi_c::{self, Shell};
use super::shell::{Stop, reading, stop};

/// How many characters the arithmetic readers may read in one judged scan (upstream's `MAX_SCAN_CHARACTERS`, eight
/// times the longest command). An opener that never closes is read to the end and then read past one character, so
/// a line of unclosed openers would otherwise take quadratic time; past it the scan stops (`Stop::Arithmetic`).
pub(super) const MAX_MATH_STEPS: usize = 8 * 1024 * 1024;

thread_local! {
    // The characters read so far inside `shell::judged`; `None` outside it, where nothing is counted, as its tokens.
    static STEPS: Cell<Option<usize>> = const { Cell::new(None) };
    // How many verdicts the walk running now judges by what the readers read (`per_verdict`).
    static VERDICTS: Cell<usize> = const { Cell::new(1) };
}

/// Sets the characters read so far, returning the count before (`shell::judged` starts each scan at 0).
pub(super) fn set_steps(n: Option<usize>) -> Option<usize> {
    STEPS.replace(n)
}

/// Runs `f` with each character the readers read charged once per verdict judged by it (`verdicts`): a walk that finds
/// both the secret read and the debugger launch in one reading of a line spends what the two scans it replaced spent,
/// one reading each, so no line is read within a budget it overran before. The count before is restored, even if `f`
/// panics.
pub(super) fn per_verdict<T>(verdicts: usize, f: impl FnOnce() -> T) -> T {
    struct Restore(usize);
    impl Drop for Restore {
        fn drop(&mut self) {
            VERDICTS.set(self.0);
        }
    }
    let _restore = Restore(VERDICTS.replace(verdicts));
    f()
}

/// Charges `n` characters, once per verdict (`per_verdict`); false, with the scan stopped (`Stop::Arithmetic`), once
/// the budget is spent. The `${…}` reader (`param_reader`) charges the same budget, as upstream's readers share
/// `readerSteps`.
pub(super) fn charge(n: usize) -> bool {
    let Some(before) = STEPS.get() else {
        return true;
    };
    let spent = before.saturating_add(n.saturating_mul(VERDICTS.get()));
    STEPS.set(Some(spent));
    if spent > MAX_MATH_STEPS {
        stop(Stop::Arithmetic);
    }
    spent <= MAX_MATH_STEPS
}

/// The index of the bracket closing the arithmetic whose opener is at `i` (the `[` of `$[`, or the inner `(` of
/// `$((` or `((`), counting only the brackets of its own kind. A `((` closes only on `))`, and is taken only when its
/// body holds a quote: otherwise it reads the same as the `$( )` holding a subshell it may be.
fn close(s: &[char], i: usize) -> Option<usize> {
    if reading().shell != Some(Shell::Zsh) || !charge(0) {
        return None;
    }
    let (open, shut) = if s.get(i) == Some(&'[') {
        ('[', ']')
    } else {
        ('(', ')')
    };
    let mut depth = 0usize;
    let end = (i..s.len()).find(|&p| {
        if s[p] == open {
            depth += 1;
        } else if s[p] == shut {
            depth -= 1;
        }
        depth == 0
    });
    if !charge(end.map_or(s.len(), |p| p + 1) - i) {
        return None;
    }
    let p = end?;
    if open == '[' {
        return Some(p);
    }
    (s.get(p + 1) == Some(&')') && s[i..p].iter().any(|&c| c == '\'' || c == '"')).then_some(p + 1)
}

/// zsh's `$[ … ]` after the run of `$` at `i`: where the run ends (the `[`) and the `]` that closes it, if one does.
/// zsh lexes `$[` at any run's last `$`, but inside double quotes it pairs the run first (`"$$[ " ]"` is the PID, a
/// `[` and a quote that closes), so there only an odd run opens it. `None` when no `[` follows the run, or under
/// another reading.
pub(super) fn bracket(s: &[char], i: usize, in_dq: bool) -> Option<(usize, Option<usize>)> {
    let run = ansi_c::dollar_run(s, i);
    if reading().shell != Some(Shell::Zsh) || s.get(run.end) != Some(&'[') {
        return None;
    }
    let opens = !in_dq || run.dollars % 2 == 1;
    Some((run.end, opens.then(|| close(s, run.end)).flatten()))
}

/// The `)` closing a `(( … ))` or `$(( … ))` whose inner `(` is at `i`, when zsh takes it as arithmetic.
pub(super) fn double_paren(s: &[char], i: usize) -> Option<usize> {
    (s.get(i) == Some(&'(')).then(|| close(s, i)).flatten()
}

/// Inside a span's body, where reading resumes past the arithmetic after the run of `$` at `i`: a `$[ … ]`, or out of
/// double quotes a `$(( … ))`. `None` when the run opens neither.
pub(super) fn skip(s: &[char], i: usize, in_dq: bool) -> Option<usize> {
    if let Some((open, end)) = bracket(s, i, in_dq) {
        return Some(end.map_or(open, |e| e + 1));
    }
    let run = ansi_c::dollar_run(s, i);
    let opens = !in_dq && s.get(run.end) == Some(&'(');
    opens
        .then(|| double_paren(s, run.end + 1))
        .flatten()
        .map(|e| e + 1)
}
