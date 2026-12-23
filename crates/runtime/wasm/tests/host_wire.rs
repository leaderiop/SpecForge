//! A host contribution is on the wire (ADR 0292, protocol 1.10.0): the input the host sends a `render__` or
//! `hook__*` export, what a hook answers, and the time a hook is held to.

use serde_json::Value;
use specforge_common::remedy::Prose;
use specforge_protocol_types::Operation;
use specforge_protocol_types::{HookInput, HookOutput, RawGraph, RenderInput};
use specforge_wasm::testing::InProcessRuntime;
use specforge_wasm::{CallFailure, ExtensionCalls, Hooked, WasmCallResult};

use crate::prompt_wire::KEY;

const EXT: &str = "@calls/host";

fn wire(name: &str) -> Value {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("tests/wire")
        .join(name);
    serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap()
}

fn extension() -> specforge_extension_sdk::ContributionsBuilder {
    specforge_extension_sdk::ContributionsBuilder::new(specforge_extension_sdk::ExtensionMeta::new(
        EXT, "1.0.0",
    ))
}

fn runtime() -> InProcessRuntime {
    InProcessRuntime::new().with_handler(extension, |export, _| match export {
        "render__" => Some(Ok(br##"{"body":"# t-planner\n\nline two\n"}"##.to_vec())),
        "hook__x" => Some(Ok(wire("hook.output.json").to_string().into_bytes())),
        _ => None,
    })
}

#[test]
fn a_render_call_sends_the_golden_input_and_reads_the_body_with_its_lines() {
    let runtime = runtime();
    let golden = wire("render.input.json");
    let input: RenderInput = serde_json::from_value(golden.clone()).unwrap();
    let output = ExtensionCalls::new(&runtime).render(EXT, &input).unwrap();
    assert_eq!(runtime.calls().last().unwrap().input, golden);
    assert_eq!(output.printable_lines(), "# t-planner\n\nline two\n");
}

#[test]
fn a_hook_call_sends_the_golden_input_and_reads_the_golden_output() {
    let runtime = runtime();
    let golden = wire("hook.input.json");
    let plain: HookInput = serde_json::from_value(golden.clone()).unwrap();
    let input = HookInput::<RawGraph> {
        event: plain.event,
        host: plain.host,
        cwd: plain.cwd,
        today: plain.today,
        now: plain.now,
        session: plain.session,
        tool: plain.tool,
        paths: plain.paths,
        shell: plain.shell,
        commit: plain.commit,
        prompt: plain.prompt,
        response: plain.response,
        status: plain.status,
        graph: None,
        revisions: plain.revisions,
        state: plain.state,
        ..HookInput::default()
    };
    let output = ExtensionCalls::new(&runtime)
        .run_hook(EXT, "hook__x", &input, 5_000)
        .unwrap();
    assert_eq!(runtime.calls().last().unwrap().input, golden);
    let expected: HookOutput = serde_json::from_value(wire("hook.output.json")).unwrap();
    assert_eq!(output, Hooked::from(expected));
}

/// A renderer's body and a hook's words are read whole (D-31): prose a surface's own door reads unmasked and the
/// display door writes masked; a hook's state patch beside them, data, is exact.
#[test]
fn a_body_and_a_hook_s_words_are_read_whole_and_its_state_exact() {
    let words = format!("see {KEY}\nnext");
    let answer = |value: Value| WasmCallResult::Ok(value.to_string().into_bytes());
    let runtime = InProcessRuntime::new()
        .answer_raw(EXT, "render__", answer(serde_json::json!({"body": words})))
        .answer_raw(
            EXT,
            "hook__x",
            answer(serde_json::json!({
                "decision": "deny", "reason": words, "context": words, "notice": words, "statusline": words,
                "state": {"session": {"token": KEY}},
            })),
        );
    let calls = ExtensionCalls::new(&runtime);
    let body = calls.render(EXT, &RenderInput::default()).unwrap();
    assert!(body == Prose::new(words.as_str()));
    assert_eq!(body.printable_lines(), "see ‹masked›\nnext");
    let output = calls
        .run_hook(EXT, "hook__x", &HookInput::default(), 5_000)
        .unwrap();
    for prose in [&output.reason, &output.context, &output.notice] {
        let prose = prose.as_ref().unwrap();
        assert!(*prose == Prose::new(words.as_str()));
        assert_eq!(prose.printable_lines(), "see ‹masked›\nnext");
    }
    let statusline = output.statusline.as_ref().unwrap();
    assert_eq!(statusline.printable(), "see ‹masked›\\nnext");
    assert_eq!(
        output.state.unwrap().session,
        Some(serde_json::json!({"token": KEY}))
    );
}

#[test]
fn a_hook_answer_that_is_not_a_hook_output_is_e028() {
    let runtime = InProcessRuntime::new().with_handler(extension, |export, _| {
        (export == "hook__x").then(|| Ok(br#"{"decision":"maybe"}"#.to_vec()))
    });
    let error = ExtensionCalls::new(&runtime)
        .run_hook(EXT, "hook__x", &HookInput::default(), 5_000)
        .unwrap_err();
    assert_eq!(error.operation, Operation::Hook);
    assert!(matches!(
        error.failure,
        CallFailure::Malformed {
            expected: "HookOutput",
            ..
        }
    ));
    assert_eq!(error.diagnostic().code, "E028");
}
