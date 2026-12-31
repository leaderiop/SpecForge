//! Sample sources the surfaces' tests share. Ops test support (behind the `testing` feature), read by the ops, CLI
//! and MCP tests. Every text uses the kinds of `@gsd/core` and is compiled with [`GSD`] enabled; each says which
//! kinds it holds and which codes fire on it.

/// The builtins the roadmap texts are written for: `@gsd/core` and `@specforge/checks`, the peer it requires.
pub const GSD: [&str; 2] = ["@specforge/checks", "@gsd/core"];

/// Three requirements (`PARSE-01`, `EMIT-01`, `READ-01`) and nothing else. Under [`GSD`]: no Error and no Warning
/// (a requirement in no phase is reported only once the project has a phase).
pub const REQUIREMENTS: &str = r#"
requirement PARSE-01 "Parse every valid input" {
    text     "The system parses every valid input"
    category "Core"
    tier     v1
}

requirement EMIT-01 "Emit structured output" {
    text     "The system emits structured output"
    category "Core"
    tier     v1
}

requirement READ-01 "Read the input files" {
    text     "The system reads its input files"
    category "Input"
    tier     v2
}
"#;

/// [`REQUIREMENTS`] on a roadmap: the four kinds requirement, milestone, phase and decision. Milestone `v1`;
/// phase `01` holds `PARSE-01` and `READ-01`; phase `02` depends on `01` and holds `EMIT-01`; decision
/// `parse_first` is on phase `01`. Seven edges. Under [`GSD`]: no Error and no Warning.
pub const ROADMAP: &str = r#"
requirement PARSE-01 "Parse every valid input" {
    text     "The system parses every valid input"
    category "Core"
    tier     v1
}

requirement EMIT-01 "Emit structured output" {
    text     "The system emits structured output"
    category "Core"
    tier     v1
}

requirement READ-01 "Read the input files" {
    text     "The system reads its input files"
    category "Input"
    tier     v2
}

milestone v1 "First release" {
    goal "A parser that emits structured output"
}

phase 01 "Parsing" {
    milestone        v1
    slug             "parsing"
    goal             "Every valid input parses"
    requirements     [PARSE-01, READ-01]
    success_criteria ["A valid file parses", "An invalid file is refused"]
}

phase 02 "Output" {
    milestone        v1
    slug             "output"
    goal             "The parsed input is emitted"
    depends_on       [01]
    requirements     [EMIT-01]
    success_criteria ["The output is structured", "The output is stable"]
}

decision parse_first "Parse before emitting" {
    phase  01
    text   "Parsing lands before output"
    origin context
}
"#;

/// A chain and a node outside it: phase `02` is a root with two references of different fields (`depends_on`
/// phase `01`, `milestone` `v1`); phase `01` holds requirement `CHAIN-01` and is on milestone `v1`; decision `stray`
/// references nothing and nothing references it. Five nodes, four edges. Under [`GSD`]: no Error and no Warning.
pub const PHASE_CHAIN: &str = r#"
requirement CHAIN-01 "Chained" {
    text     "The chain ends here"
    category "Core"
    tier     v1
}

milestone v1 "First release" {
}

phase 01 "Base" {
    milestone        v1
    slug             "base"
    goal             "The base lands first"
    requirements     [CHAIN-01]
    success_criteria ["The base builds", "The base is tested"]
}

phase 02 "Top" {
    milestone        v1
    slug             "top"
    goal             "The top lands on the base"
    depends_on       [01]
    success_criteria ["The top builds", "The top is tested"]
}

decision stray "A decision on no phase" {
    text   "Linked to nothing"
    origin project
}
"#;

/// A dependency cycle: phases `01` -> `02` -> `03` -> `01` over `depends_on`, each on milestone `v1`. Under
/// [`GSD`]: host W061 (the reference cycle) and `gsd/E102` on each of the three phases (on a dependency cycle).
pub const PHASE_CYCLE: &str = r#"
milestone v1 "First release" {
}

phase 01 "Cycle A" {
    milestone        v1
    slug             "cycle-a"
    goal             "First of the cycle"
    depends_on       [02]
    success_criteria ["It closes", "It is checked"]
}

phase 02 "Cycle B" {
    milestone        v1
    slug             "cycle-b"
    goal             "Second of the cycle"
    depends_on       [03]
    success_criteria ["It closes", "It is checked"]
}

phase 03 "Cycle C" {
    milestone        v1
    slug             "cycle-c"
    goal             "Third of the cycle"
    depends_on       [01]
    success_criteria ["It closes", "It is checked"]
}
"#;

/// One decision, `lone`, with no references (an isolated node). Under [`GSD`]: no Error and no Warning; a trace
/// reports its `phase` and `plan` links missing.
pub const LONE: &str = r#"
decision lone "A decision on its own" {
    text   "Nothing links here"
    origin project
}
"#;

/// References across the four roadmap kinds: phases `01` (holds `CROSS-01`) and `02` (holds `CROSS-02`, depends
/// on `01`) on milestone `v1`, and decision `base` on phase `01`. Six edges. Under [`GSD`]: no Error and no Warning.
pub const CROSS_KIND: &str = r#"
requirement CROSS-01 "Resolve references" {
    text     "Every reference resolves to a declared entity"
    category "Graph"
    tier     v1
}

requirement CROSS-02 "Validate the graph" {
    text     "The graph is valid before export"
    category "Graph"
    tier     v1
}

milestone v1 "First release" {
}

phase 01 "Resolution" {
    milestone        v1
    slug             "resolution"
    goal             "References resolve"
    requirements     [CROSS-01]
    success_criteria ["Every reference resolves", "A typo is reported"]
}

phase 02 "Validation" {
    milestone        v1
    slug             "validation"
    goal             "The graph validates"
    depends_on       [01]
    requirements     [CROSS-02]
    success_criteria ["The graph validates", "An invalid graph is refused"]
}

decision base "Resolve before validating" {
    phase  01
    text   "Resolution lands first"
    origin context
}
"#;

/// What a trace reports as missing links: phase `01` holds `PAY-01`; requirement `REFUND-01` is in no phase;
/// decision `pay_once` is on phase `01` (its `plan` is missing) and decision `refund_later` references nothing (its
/// `phase` and `plan` are missing). Under [`GSD`]: `gsd/E101` on `REFUND-01`, nothing else.
pub const UNLINKED: &str = r#"
requirement PAY-01 "Take payment once" {
    text     "The system takes a payment once"
    category "Payments"
    tier     v1
}

requirement REFUND-01 "Return the payment" {
    text     "The system returns the payment"
    category "Payments"
    tier     v1
}

milestone v1 "First release" {
}

phase 01 "Checkout" {
    milestone        v1
    slug             "checkout"
    goal             "Buyers can pay"
    requirements     [PAY-01]
    success_criteria ["A buyer pays once", "A second payment is refused"]
}

decision pay_once "Charge once" {
    phase  01
    text   "A payment is taken once"
    origin context
}

decision refund_later "Refunds later" {
    text   "Refunds wait for a later milestone"
    origin project
}
"#;
