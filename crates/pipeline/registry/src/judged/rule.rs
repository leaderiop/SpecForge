//! A judged rule as the registry holds it: the declaration after its shape was checked (`shape`) and its selectors
//! resolved against the loaded kinds and fields (`resolve`). A rule that cannot work is an `Err` with the reason, and
//! W112 is the caller's.

use std::collections::BTreeSet;

use specforge_common::Severity;
use specforge_protocol_types::{FieldType, FieldWriter, JudgedDescriptor, OwnerState};

use super::selector::{Chain, Head, Kinds, Selector, Step};
use crate::compilation::UnloadedPeers;
use crate::rules::Registries;

/// The name a verdict's cited files and entities digest under: an input cannot take it.
pub const CITED: &str = "cited";
/// The input a verdict's `cited_tests` are digested as, beside `cited`.
pub const CITED_TESTS: &str = "cited_tests";

/// One target kind of a judged rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct JudgedTargetRule {
    pub kind: String,
    /// Named inputs, in order.
    pub inputs: Vec<(String, Selector)>,
    pub unless_set: Vec<String>,
    /// The owner state an entity is judged in (ADR 0362); `None`, either.
    pub judged_while: Option<OwnerState>,
}

impl JudgedTargetRule {
    /// Whether an entity of this target whose owner is `pending` or not (ADR 0329 D4) owes a verdict: always, unless
    /// the target waits for the other owner state.
    pub fn judges(&self, pending: bool) -> bool {
        match self.judged_while {
            None => true,
            Some(OwnerState::Complete) => !pending,
            Some(OwnerState::Pending) => pending,
        }
    }
}

/// A registered judged rule (ADR 0290).
#[derive(Debug, Clone)]
pub struct JudgedRule {
    /// The qualified code: the verdict's name.
    pub code: String,
    pub extension: String,
    pub judge: String,
    pub outcomes: Vec<String>,
    pub passing: Vec<String>,
    pub targets: Vec<JudgedTargetRule>,
    /// `kind.field`s set from the verdict's `values`.
    pub values: Vec<String>,
    /// `kind.field`s that hold the verdict's outcome.
    pub outcome_fields: Vec<String>,
    pub severity: Severity,
    pub template: String,
}

impl JudgedRule {
    /// The target of `kind`, when the rule judges it.
    pub fn target(&self, kind: &str) -> Option<&JudgedTargetRule> {
        self.targets.iter().find(|t| t.kind == kind)
    }

    /// Whether `outcome` passes.
    pub fn passes(&self, outcome: &str) -> bool {
        self.passing.iter().any(|p| p == outcome)
    }
}

/// The prefix of a judge that is a prompt of the rule's own extension (ADR 0295).
pub const PROMPT_JUDGE: &str = "prompt:";

/// A judge: an agent id (a word) or `prompt:<id>`, `<id>` a word.
fn is_judge(text: &str) -> bool {
    is_word(text.strip_prefix(PROMPT_JUDGE).unwrap_or(text))
}

pub(crate) fn is_word(text: &str) -> bool {
    !text.is_empty()
        && text
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn unique<'a>(items: impl IntoIterator<Item = &'a String>) -> bool {
    let mut seen = BTreeSet::new();
    items.into_iter().all(|item| seen.insert(item))
}

/// The rule `descriptor` declares, without its code, severity and template: its shape checked, its selectors parsed.
pub(crate) fn shape(
    descriptor: &JudgedDescriptor,
) -> Result<(Vec<JudgedTargetRule>, JudgedDescriptor), String> {
    let d = descriptor;
    if !is_judge(&d.judge) {
        return Err(format!(
            "judge '{}' is neither an agent id (a word) nor prompt:<id>",
            d.judge
        ));
    }
    if d.outcomes.is_empty() || !d.outcomes.iter().all(|o| is_word(o)) || !unique(&d.outcomes) {
        return Err("outcomes must be words, each once, and at least one".into());
    }
    if d.passing.is_empty() || !d.passing.iter().all(|p| d.outcomes.contains(p)) {
        return Err("passing must be a non-empty subset of outcomes".into());
    }
    if d.targets.is_empty() || !unique(d.targets.iter().map(|t| &t.kind)) {
        return Err("targets must name each kind once, and at least one".into());
    }
    let mut targets = Vec::new();
    for target in &d.targets {
        if !unique(target.inputs.iter().map(|i| &i.name))
            || target
                .inputs
                .iter()
                .any(|i| !is_word(&i.name) || i.name == CITED || i.name == CITED_TESTS)
        {
            return Err(format!(
                "target '{}': input names must be words, each once, and not '{CITED}' or '{CITED_TESTS}'",
                target.kind
            ));
        }
        let mut inputs = Vec::new();
        for input in &target.inputs {
            let selector = Selector::parse(&input.selector).map_err(|why| {
                format!(
                    "target '{}': input '{}': selector '{}': {why}",
                    target.kind, input.name, input.selector
                )
            })?;
            check_paths(&selector).map_err(|why| {
                format!(
                    "target '{}': input '{}': selector '{}': {why}",
                    target.kind, input.name, input.selector
                )
            })?;
            inputs.push((input.name.clone(), selector));
        }
        let judged_while = match target.judged_while.as_deref() {
            None => None,
            Some(word) => Some(OwnerState::parse(word).ok_or_else(|| {
                format!(
                    "target '{}': judged_while '{word}' is neither 'complete' nor 'pending'",
                    target.kind
                )
            })?),
        };
        targets.push(JudgedTargetRule {
            kind: target.kind.clone(),
            inputs,
            unless_set: target.unless_set.clone(),
            judged_while,
        });
    }
    Ok((targets, d.clone()))
}

/// The paths of a `file("…")` selector: from the project root, inside it, no glob, no spec source.
pub(crate) fn check_paths(selector: &Selector) -> Result<(), String> {
    let Selector::Files(paths) = selector else {
        return Ok(());
    };
    for path in paths {
        let mut depth = 0i32;
        for segment in path.split('/') {
            match segment {
                ".." => depth -= 1,
                "" | "." => {}
                _ => depth += 1,
            }
            if depth < 0 {
                return Err(format!("path '{path}' leaves the project root"));
            }
        }
        // shortcut: every `.spec` path is refused, not only those under the spec root; a spec source is read
        // through the entities it declares. Narrow it when a project keeps spec text outside its spec root.
        if path.is_empty()
            || path.starts_with('/')
            || path.contains(['*', '?', '['])
            || path.ends_with(".spec")
        {
            return Err(format!(
                "path '{path}' must be a file from the project root, with no glob, and not a .spec source"
            ));
        }
    }
    Ok(())
}

/// Who reads a chain the registry checks: a judged rule's verdict, a trace route (ADR 0330) or a context route's
/// section (ADR 0356). It picks the reason a computed or verdict-written reference is refused.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Reader {
    Verdict,
    Route,
    Context,
}

/// Why a chain cannot be walked.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum WalkError {
    /// It names, or its reference reaches only, `kind`, which no loaded extension declares.
    Unloaded { kind: String, why: String },
    /// Anything else.
    Invalid(String),
}

impl WalkError {
    /// The reason, whichever it is.
    pub(crate) fn why(self) -> String {
        match self {
            WalkError::Unloaded { why, .. } | WalkError::Invalid(why) => why,
        }
    }
}

impl From<String> for WalkError {
    fn from(why: String) -> Self {
        WalkError::Invalid(why)
    }
}

/// The words of `path` the first field of `kind` takes: a block field takes the member words after it, down to the
/// reference that ends it (`requires.phase`); `Err` when `kind` declares none, or it ends in no reference.
/// Type-directed (ADR 0290): the words left are the next step's.
pub(crate) fn reference_end(
    registries: Registries<'_>,
    kind: &str,
    words: &[&str],
    reader: Reader,
) -> Result<usize, String> {
    for end in 1..=words.len() {
        let path = words[..end].join(".");
        let (_, form) = registries
            .fields
            .get_path(kind, &path)
            .ok_or_else(|| format!("kind '{kind}' declares no field '{path}'"))?;
        if form.field_type().is_reference() {
            forbid_written(kind, &path, form.writer(), reader)?;
            return Ok(end);
        }
        if !form.field_type().is_block() {
            return Err(format!("'{kind}.{path}' is not a reference"));
        }
    }
    Err(format!("'{kind}.{}' is not a reference", words.join(".")))
}

/// What a chain's first `steps` steps reach, statically, from entities of the kinds `this` (its `self`): the kinds
/// its entities may be of.
pub(crate) fn walk(
    chain: &Chain,
    steps: usize,
    this: &BTreeSet<String>,
    registries: Registries<'_>,
    reader: Reader,
) -> Result<BTreeSet<String>, WalkError> {
    let loaded = |kind: &String| {
        if registries.kinds.contains(kind) {
            Ok(())
        } else {
            Err(WalkError::Unloaded {
                kind: kind.clone(),
                why: format!("kind '{kind}' is not loaded"),
            })
        }
    };
    let mut kinds: BTreeSet<String> = match &chain.head {
        Head::This => this.clone(),
        Head::Kinds(kinds) => {
            kinds.iter().try_for_each(loaded)?;
            check_filters(registries, kinds)?;
            kinds.iter().cloned().collect()
        }
    };
    for step in &chain.steps[..steps] {
        kinds = match step {
            Step::Path(path) => follow(registries, kinds, path, reader)?,
            Step::Referrers {
                kinds: sources,
                path,
            } => {
                sources.iter().try_for_each(loaded)?;
                check_filters(registries, sources)?;
                let words: Vec<&str> = path.split('.').collect();
                // The path may go on past its reference (ADR 0304): the prefix finds the referrers, the rest is a
                // forward path from each.
                let mut ends = BTreeSet::new();
                for kind in sources {
                    let end = reference_end(registries, kind, &words, reader)?;
                    ends.insert(end);
                    let targets = targets_of(registries, kind, &words[..end].join("."));
                    if !targets.is_empty() && targets.is_disjoint(&kinds) {
                        return Err(WalkError::Invalid(format!(
                            "'{kind}.{path}' names no kind of the entities before it"
                        )));
                    }
                }
                let end = match ends.iter().collect::<Vec<_>>()[..] {
                    [one] => *one,
                    _ => {
                        return Err(WalkError::Invalid(format!(
                            "'{path}' ends at a different reference in each of its kinds"
                        )));
                    }
                };
                let referrers: BTreeSet<String> = sources.iter().cloned().collect();
                if end == words.len() {
                    referrers
                } else {
                    follow(registries, referrers, &words[end..].join("."), reader)?
                }
            }
        };
    }
    Ok(kinds)
}

/// Every filter of `kinds` names an authored scalar field of its kind (ADR 0356 D13): a string, enum, bool or integer
/// field that no compute pass or verdict writes, and an enum filter's values are declared.
fn check_filters(registries: Registries<'_>, kinds: &Kinds) -> Result<(), WalkError> {
    for filter in &kinds.filters {
        let (kind, field) = (&filter.kind, &filter.field);
        let entry = registries.fields.get(kind, field).ok_or_else(|| {
            format!("filter '{kind}[{field}=…]': kind '{kind}' declares no field '{field}'")
        })?;
        if matches!(
            entry.writer(),
            Some(FieldWriter::Computed | FieldWriter::Verdict | FieldWriter::Context)
        ) {
            return Err(format!(
                "filter '{kind}[{field}=…]': '{kind}.{field}' is computed or written by a verdict or a context record, not authored"
            )
            .into());
        }
        let ty = entry.field_type();
        if !matches!(
            ty,
            FieldType::String | FieldType::Enum | FieldType::Bool | FieldType::Integer
        ) {
            return Err(format!(
                "filter '{kind}[{field}=…]': '{kind}.{field}' is a {}, not a string, enum, bool or integer",
                ty.as_str()
            )
            .into());
        }
        if ty == FieldType::Enum
            && let Some(value) = filter
                .values
                .iter()
                .find(|value| !entry.enum_values().iter().any(|v| v.exact() == *value))
        {
            return Err(format!(
                "filter '{kind}[{field}=…]': '{value}' is no value of the enum '{kind}.{field}'"
            )
            .into());
        }
    }
    Ok(())
}

/// One hop from `kinds` along the reference the first words of `words` end at: the words it took and the kinds it
/// reaches. A reference whose target kinds are all unloaded is [`WalkError::Unloaded`], naming the first.
fn hop(
    registries: Registries<'_>,
    kinds: &BTreeSet<String>,
    words: &[&str],
    reader: Reader,
) -> Result<(usize, BTreeSet<String>), WalkError> {
    let mut ends = BTreeSet::new();
    let mut reached = BTreeSet::new();
    let mut unloaded = BTreeSet::new();
    for kind in kinds {
        let end = reference_end(registries, kind, words, reader)?;
        ends.insert(end);
        let path = words[..end].join(".");
        reached.extend(targets_of(registries, kind, &path));
        if let Some((_, form)) = registries.fields.get_path(kind, &path) {
            let absent = |k: &&String| !registries.kinds.contains(k);
            unloaded.extend(form.target_kinds().iter().filter(absent).cloned());
        }
    }
    let why = || {
        format!(
            "'{}' reaches no one kind of loaded entities",
            words.join(".")
        )
    };
    match (ends.len(), reached.is_empty(), unloaded.into_iter().next()) {
        (1, false, _) => Ok((ends.into_iter().next().unwrap_or(1), reached)),
        (1, true, Some(kind)) => Err(WalkError::Unloaded { kind, why: why() }),
        _ => Err(WalkError::Invalid(why())),
    }
}

/// The kinds reached by following `path` from entities of `kinds`: a reference after a reference is the next hop.
fn follow(
    registries: Registries<'_>,
    mut kinds: BTreeSet<String>,
    path: &str,
    reader: Reader,
) -> Result<BTreeSet<String>, WalkError> {
    let words: Vec<&str> = path.split('.').collect();
    let mut at = 0;
    while at < words.len() {
        let (taken, reached) = hop(registries, &kinds, &words[at..], reader)?;
        at += taken;
        kinds = reached;
    }
    Ok(kinds)
}

/// Whether following `path` from `kinds` ends at a file field (or member) of every kind it reaches: a hop whose
/// reference reaches only unloaded kinds is [`WalkError::Unloaded`], as in [`walk`].
fn ends_at_file(
    registries: Registries<'_>,
    mut kinds: BTreeSet<String>,
    path: &str,
    reader: Reader,
) -> Result<(), WalkError> {
    let words: Vec<&str> = path.split('.').collect();
    let mut at = 0;
    loop {
        let rest = words[at..].join(".");
        // A file field, or (ADR 0304) a string or string list field holding a path from the project root.
        let file = |kind: &String| {
            registries
                .fields
                .get_path(kind, &rest)
                .is_some_and(|(_, form)| {
                    matches!(form.field_type(), FieldType::String | FieldType::StringList)
                })
        };
        if kinds.iter().all(file) {
            return Ok(());
        }
        if at + 1 >= words.len() {
            return Err(WalkError::Invalid(format!("'{path}' is not a file field")));
        }
        let (taken, reached) = hop(registries, &kinds, &words[at..], reader)?;
        at += taken;
        kinds = reached;
    }
}

/// The loaded kinds the reference `path` of `kind` may name.
fn targets_of(registries: Registries<'_>, kind: &str, path: &str) -> BTreeSet<String> {
    registries
        .fields
        .get_path(kind, path)
        .map(|(_, form)| {
            form.target_kinds()
                .iter()
                .filter(|k| registries.kinds.contains(k))
                .cloned()
                .collect()
        })
        .unwrap_or_default()
}

/// A computed or verdict-written reference makes no edge (ADR 0299 D1): a verdict cannot read what it helps write, and
/// a route cannot follow it.
fn forbid_written(
    kind: &str,
    path: &str,
    writer: Option<FieldWriter>,
    reader: Reader,
) -> Result<(), String> {
    match (writer, reader) {
        (Some(FieldWriter::Computed | FieldWriter::Verdict), Reader::Verdict) => Err(format!(
            "'{kind}.{path}' is computed or written by a verdict: a verdict cannot read what it helps write"
        )),
        (Some(FieldWriter::Computed | FieldWriter::Verdict), Reader::Route) => Err(format!(
            "'{kind}.{path}' is computed or written by a verdict: it makes no edge, so a route cannot follow it"
        )),
        (Some(FieldWriter::Computed | FieldWriter::Verdict), Reader::Context) => Err(format!(
            "'{kind}.{path}' is computed or written by a verdict: it makes no edge, so a context section cannot \
             follow it"
        )),
        _ => Ok(()),
    }
}

/// Whether `selector` can be read from entities of the kinds `this` by `reader`: every kind and field it names loaded and
/// declared, every reference it crosses one that makes an edge, a `file()` of a chain ending at a file field.
/// `Ok(Some(kind))` when it is inert: an entity chain, every chain of a `test(..)`, or the chain of a `file()`
/// reaches only a kind of an optional peer the project does not load (`inert` says which kinds are), so it selects
/// nothing.
pub(crate) fn check_selector(
    selector: &Selector,
    this: &BTreeSet<String>,
    registries: Registries<'_>,
    reader: Reader,
    inert: impl Fn(&str) -> bool,
) -> Result<Option<String>, WalkError> {
    let settle = |walked: Result<(), WalkError>| match walked {
        Ok(()) => Ok(None),
        Err(WalkError::Unloaded { kind, .. }) if inert(&kind) => Ok(Some(kind)),
        Err(e) => Err(WalkError::Invalid(e.why())),
    };
    let selects = |chain: &Chain| {
        settle(walk(chain, chain.steps.len(), this, registries, reader).map(|_| ()))
    };
    match selector {
        Selector::Entities(chain) => selects(chain),
        Selector::Tests(chains) => {
            let mut inert_kinds = Vec::new();
            for chain in chains {
                inert_kinds.push(selects(chain)?);
            }
            Ok(match inert_kinds.iter().all(Option::is_some) {
                true => inert_kinds.into_iter().flatten().next(),
                false => None,
            })
        }
        Selector::FilesOf(chain) => settle(files_of(chain, this, registries, reader)),
        Selector::Files(_) => Ok(None),
    }
}

/// Whether the chain of a `file()` ends at a file field: [`WalkError::Unloaded`] when a kind it names, or a
/// reference it crosses, reaches only unloaded kinds, as [`walk`] reports it.
fn files_of(
    chain: &Chain,
    this: &BTreeSet<String>,
    registries: Registries<'_>,
    reader: Reader,
) -> Result<(), WalkError> {
    let (last, steps) = chain.steps.split_last().ok_or_else(|| {
        WalkError::Invalid("file() of a chain needs a step ending at a file field".into())
    })?;
    match last {
        Step::Path(path) => {
            let kinds = walk(chain, steps.len(), this, registries, reader)?;
            ends_at_file(registries, kinds, path, reader)
        }
        // The referrers are found by the path's reference prefix, as a check reads it (ADR 0304); the rest is a
        // forward path from them that ends at a file field.
        Step::Referrers { kinds, path } => {
            // A referrer kind is checked loaded before its fields are read, as `walk` checks its sources.
            if let Some(kind) = kinds.names.iter().find(|k| !registries.kinds.contains(k)) {
                return Err(WalkError::Unloaded {
                    kind: kind.clone(),
                    why: format!("kind '{kind}' is not loaded"),
                });
            }
            let words: Vec<&str> = path.split('.').collect();
            let first = kinds.names.first().map_or("", String::as_str);
            let end = reference_end(registries, first, &words, reader)?;
            if end == words.len() {
                return Err(WalkError::Invalid(format!(
                    "file() of '{path}' ends at a reference, not a file field"
                )));
            }
            let mut prefix = chain.clone();
            if let Some(Step::Referrers { path, .. }) = prefix.steps.last_mut() {
                *path = words[..end].join(".");
            }
            let reached = walk(&prefix, prefix.steps.len(), this, registries, reader)?;
            ends_at_file(registries, reached, &words[end..].join("."), reader)
        }
    }
}

/// A target that waits for an owner state (ADR 0362) has an owner, and binds no verdict value of its kind: an owner
/// state is read after the compute passes, and a fresh verdict's values are given before them.
fn waits(
    target: &JudgedTargetRule,
    descriptor: &JudgedDescriptor,
    registries: Registries<'_>,
) -> Result<(), String> {
    let kind = &target.kind;
    if !registries.kinds.owner_declared(kind, registries.fields) {
        return Err(format!(
            "target '{kind}': judged_while needs an owner state, and neither '{kind}' nor a kind along its scoped_by \
             chain declares complete_when"
        ));
    }
    let prefix = format!("{kind}.");
    if let Some(bound) = descriptor
        .values
        .iter()
        .chain(&descriptor.outcome_fields)
        .find(|entry| entry.starts_with(&prefix))
    {
        return Err(format!(
            "target '{kind}': judged_while waits for the compute passes, and '{bound}' is given before them"
        ));
    }
    Ok(())
}

/// Every selector of the rule resolved, and every field it names declared: `Err` is the reason the rule can never
/// work, which is W112. An entity, test or file() chain that reaches only a kind of an optional peer the project
/// does not load (`unloaded`) is inert, as a route's step is (ADR 0330): it selects nothing, and the rule is kept
/// (ADR 0331 D7). A chain into any other kind no loaded extension declares is W112.
pub(crate) fn resolve(
    targets: &[JudgedTargetRule],
    descriptor: &JudgedDescriptor,
    extension: &str,
    registries: Registries<'_>,
    unloaded: &UnloadedPeers<'_>,
) -> Result<(), String> {
    for target in targets {
        if !registries.kinds.contains(&target.kind) {
            return Err(format!("target kind '{}' is not loaded", target.kind));
        }
        let this = BTreeSet::from([target.kind.clone()]);
        for (name, selector) in &target.inputs {
            check_selector(selector, &this, registries, Reader::Verdict, |kind| {
                unloaded.declare(kind)
            })
            .map_err(|e| format!("target '{}': input '{name}': {}", target.kind, e.why()))?;
        }
        for field in &target.unless_set {
            if registries.fields.get_path(&target.kind, field).is_none() {
                return Err(format!(
                    "target '{}': unless_set field '{field}' is not declared",
                    target.kind
                ));
            }
        }
        if target.judged_while.is_some() {
            waits(target, descriptor, registries)?;
        }
    }
    let judged_kinds: BTreeSet<&str> = targets.iter().map(|t| t.kind.as_str()).collect();
    let bound = |entry: &String, what: &str| -> Result<(String, String), String> {
        let (kind, field) = entry
            .split_once('.')
            .ok_or_else(|| format!("{what} '{entry}' is not 'kind.field'"))?;
        let own = judged_kinds.contains(kind)
            && registries
                .fields
                .get(kind, field.split('.').next().unwrap_or(field))
                .is_some_and(|f| f.source_extension() == extension);
        let (_, form) = registries
            .fields
            .get_path(kind, field)
            .filter(|_| own)
            .ok_or_else(|| {
                format!("{what} '{entry}' is not a field of a target kind of this extension")
            })?;
        if form.writer() != Some(FieldWriter::Verdict) {
            return Err(format!("{what} '{entry}' is not written by a verdict"));
        }
        Ok((kind.to_string(), field.to_string()))
    };
    for entry in &descriptor.values {
        bound(entry, "value")?;
    }
    for entry in &descriptor.outcome_fields {
        let (kind, field) = bound(entry, "outcome field")?;
        let enum_values: BTreeSet<String> = registries
            .fields
            .get_path(&kind, &field)
            .map(|(_, form)| {
                form.enum_values()
                    .iter()
                    .map(|v| v.exact().clone())
                    .collect()
            })
            .unwrap_or_default();
        if enum_values != descriptor.outcomes.iter().cloned().collect() {
            return Err(format!(
                "outcome field '{entry}' must be an enum of exactly the outcomes"
            ));
        }
    }
    Ok(())
}
