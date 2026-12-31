//! The one answer of the projects that judge an event (D-36(6)): the one a file is in, the one of the event's folder and
//! the one whose installed line runs.

use specforge_protocol_types::Decision;

use super::Outcome;
use crate::host::HookAnswer;

/// The answer `outcomes` come to, the host's one: any deny denies, then any ask asks, and an allow, which spares the
/// person's own confirmation, stands when each of them gives it. What they say is said once each, the reasons those of the decision taken.
/// A project that does not declare the hook is not heard beside one that does.
pub fn together(mut outcomes: Vec<Outcome>) -> Outcome {
    if outcomes.iter().any(|outcome| !outcome.unknown) {
        outcomes.retain(|outcome| !outcome.unknown);
    }
    if outcomes.len() < 2 {
        return outcomes.pop().unwrap_or_default();
    }
    let weight = |outcome: &Outcome| match outcome.answer.decision {
        Some(Decision::Deny) => 3,
        Some(Decision::Ask) => 2,
        None => 1,
        Some(Decision::Allow) => 0,
    };
    let taken = outcomes.iter().map(weight).max().unwrap_or_default();
    let said = |of: &dyn Fn(&HookAnswer) -> &Option<String>, all: bool| {
        let mut lines: Vec<&str> = Vec::new();
        for outcome in (outcomes.iter()).filter(|outcome| all || weight(outcome) == taken) {
            let line = of(&outcome.answer).as_deref();
            lines.extend(line.filter(|line| !lines.contains(line)));
        }
        (!lines.is_empty()).then(|| lines.join("\n"))
    };
    Outcome {
        answer: HookAnswer {
            decision: (outcomes.iter())
                .find(|outcome| weight(outcome) == taken)
                .and_then(|outcome| outcome.answer.decision),
            reason: said(&|answer| &answer.reason, false),
            context: said(&|answer| &answer.context, true),
            notice: said(&|answer| &answer.notice, true),
            statusline: said(&|answer| &answer.statusline, true),
        },
        stderr: outcomes.iter().map(|o| o.stderr.as_str()).collect(),
        called: outcomes.iter().any(|o| o.called),
        unknown: outcomes.iter().all(|o| o.unknown),
        changed: outcomes.iter().flat_map(|o| o.changed.clone()).collect(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn says(decision: Option<Decision>, text: &str) -> Outcome {
        let text = (!text.is_empty()).then(|| text.to_string());
        Outcome {
            answer: HookAnswer {
                decision,
                reason: text.clone(),
                context: text,
                ..HookAnswer::default()
            },
            ..Outcome::default()
        }
    }

    #[test]
    fn any_deny_denies_and_an_allow_needs_each_of_them() {
        use Decision::{Allow, Ask, Deny};
        for (given, taken, reason) in [
            (vec![(Some(Allow), "a"), (Some(Deny), "d")], Some(Deny), "d"),
            (vec![(Some(Ask), "q"), (Some(Deny), "d")], Some(Deny), "d"),
            (vec![(Some(Allow), "a"), (Some(Ask), "q")], Some(Ask), "q"),
            (vec![(Some(Allow), "a"), (None, "")], None, ""),
            (
                vec![(Some(Allow), "a"), (Some(Allow), "a")],
                Some(Allow),
                "a",
            ),
            (
                vec![(Some(Deny), "d"), (Some(Deny), "e")],
                Some(Deny),
                "d\ne",
            ),
        ] {
            let outcomes = given.iter().map(|(decision, text)| says(*decision, text));
            let answer = together(outcomes.collect()).answer;
            assert_eq!(answer.decision, taken, "{given:?}");
            assert_eq!(answer.reason.unwrap_or_default(), reason, "{given:?}");
        }
    }

    #[test]
    fn a_project_without_the_hook_is_not_heard_beside_one_with_it() {
        let unknown = || Outcome {
            unknown: true,
            ..says(None, "unknown_hook")
        };
        let heard = together(vec![unknown(), says(Some(Decision::Allow), "a")]);
        assert_eq!(heard.answer.decision, Some(Decision::Allow));
        assert_eq!(heard.answer.context.as_deref(), Some("a"));
        assert!(together(vec![unknown(), unknown()]).unknown);
    }
}
