//! Ported from gsd-core v1.24.0 tests/perf-317-context-monitor-fs.test.cjs, MIT, Copyright (c) 2026 Open GSD; see gsd/core/LICENSE-GSD
//!
//! The block `#6360 context-monitor: subagent inputs (agent_id) are silent and touch no session file`. A subagent's
//! input carries the parent's session: the host adapter marks it, and the kernel tells the hook no session and drops a
//! session patch it answers (D-22). The monitor decides on the state it is told, so a subagent's call is
//! `subagent_call` here: no session state in, nothing said, nothing patched. The other cases of the block are skipped
//! in `skipped.rs` with their reasons.

use super::*;

impl Session {
    /// A subagent's tool use at `now`, told no session: what the monitor says, and whether it answered a patch.
    fn subagent_call(&self, now: i64) -> (String, bool) {
        let mut f = self.facts(now);
        f.session_state = None;
        let out = context_monitor(&f, self.th);
        (out.context.unwrap_or_default(), out.state.is_some())
    }
}

/// The `#6360` cases the monitor decides, each asserted where it is written.
pub(super) fn subagent_ported(port: &mut impl FnMut(&str)) {
    // At CRITICAL the subagent's call says nothing and leaves the parent's state as it was; the parent's own call on
    // the same state is the control that proves the reading live. Neither spawns a record-session ([stopped-at]).
    let mut s = Session::new();
    s.metrics(20.0, NOW, 0);
    let before = s.state.clone();
    assert_eq!(s.subagent_call(NOW), (String::new(), false));
    assert_eq!(s.state, before);
    assert!(critical(&s.call(NOW)), "the top-level control");
    assert_eq!(s.state["monitor"]["level"], "critical");
    port(
        "a subagent input at CRITICAL in a GSD project emits nothing and never reaches the record-session spawn",
    );

    // The parent's debounce stays as it was, so its own next call still escalates WARNING to CRITICAL.
    let mut s = Session::new();
    s.metrics(20.0, NOW, 0).seed(2, "warning");
    let before = s.state.clone();
    assert_eq!(s.subagent_call(NOW), (String::new(), false));
    assert_eq!(s.state, before);
    assert!(
        critical(&s.call(NOW)),
        "the escalation is still the parent's"
    );
    port(
        "a subagent input leaves the parent's debounce sentinel byte-identical (no escalation spent)",
    );
}
