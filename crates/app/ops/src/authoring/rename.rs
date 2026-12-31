//! Renaming an entity ID: the MCP `specforge.rename` tool and the LSP's
//! `textDocument/rename` plan the same edits under the same rules. MCP
//! runs it ([`run`]: planned, then written as one project change unless the
//! request previews, as one planned change, ADR 0184) and recompiles; the LSP hands the plan's edits to the
//! editor. The edits are exactly the tokens the graph's finder reads (ADR 0163: the
//! declaration's name, each reference's token and each `use` binding's imported name, ADR 0233): text in strings,
//! comments and verify statements that mentions the ID is not a reference,
//! and is left alone (ADR 0016). A rename changes the graph by a substitution only: a name written for no entity that
//! its new ID would capture refuses it (`name_captured`, ADR 0198). A name a collected fact holds is rewritten in the
//! source file where its collector read it, and the fact's store is marked stale (ADR 0346 D7).

use crate::authoring::apply::{self, Origin};
use crate::authoring::entity_id::validate_id;
pub use crate::authoring::fact_names::{Marked, MarkedPlace};
use crate::authoring::planned::PlannedChange;
use crate::read::navigate::{Navigator, Precision, TextEdit, apply_edits};
use crate::view::EntityField;
use crate::{Caller, OpError, OpErrorKind, Refusal, Wrote};
use serde::Serialize;
use specforge_common::Sym;
use specforge_common::remedy::Data;
use specforge_common::shape::Shape;
use specforge_graph::{Form, Holder, Node, written_tokens};
use specforge_parser::lex::lex;
use specforge_project::harness::LedgerChange;
use std::collections::BTreeSet;

/// The field of a rename's request a refusal can be about (ADR 0072).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum RenameField {
    /// The entity to rename.
    OldId,
    /// The ID to rename it to.
    NewId,
}

/// The new ID already names an entity.
pub const TAKEN: &str = "entity_exists";
/// The entity's name is not an entity ID token (a spec block's name is a string): nothing to rename.
pub const NOT_RENAMEABLE: &str = "not_renameable";
/// A source that does not parse spells the ID: the rename cannot see its references.
pub const UNPARSED: &str = "source_unparsed";
/// The project writes the new ID for no entity (a type name, a reference that does not resolve): the rename would make
/// it name the renamed entity.
pub const CAPTURED: &str = "name_captured";
/// A source file a fact names the entity in is not the text its store's served places are in (the text collected, or
/// the text the renames since left: it was edited otherwise), or no longer spells the name where the store says: the
/// rename cannot rewrite it exactly (ADR 0346 D7).
pub const SOURCE_MOVED: &str = "source_moved";
/// A fact store holds the name the rename rewrites in a field where another of its facts holds the same name for
/// something else (another entity, or no reference): a stale line renames a name in every fact of the store that
/// holds it, so the rename cannot rewrite only the renamed entity's places. Or the rename would write over a name a
/// fact (of any store) holds at a place in the file and the rename does not rename: that fact would read another name
/// there (ADR 0346 D7).
pub const NAME_SHARED: &str = "name_shared";
/// Two places a rename would write in one source file cross one another (or nest, their names disagreeing): no one
/// text writes both (ADR 0346 D7).
pub const PLACES_CROSS: &str = "places_cross";
/// The ledger renames a name a fact store holds two ways (two merged branches each renamed it, W202): the store's places
/// are not served where the source has them, so no rename can rewrite them until the next collect (ADR 0346 D7).
pub const STALE_CONFLICT: &str = "stale_conflict";
/// The edits that rename one entity: its declaration and every reference, and the change they make.
#[derive(Debug, Clone)]
pub struct RenamePlan {
    /// The renamed entity's path, and the path it has afterwards (its scope's and the new name).
    pub old_id: String,
    pub new_id: String,
    /// (old path, new path) of the entity and of each entity scoped under it.
    moved: Vec<(String, String)>,
    /// One per occurrence: the token's span as navigation found it, relative to the project root; its
    /// text becomes the new ID. Then each place a collected fact's name is written in a source file, its text the
    /// same suffix of the new path (ADR 0346 D7).
    edits: Vec<TextEdit>,
    /// The texts the edits make, planned with them (ADR 0184).
    change: PlannedChange,
    /// The stale line of each fact store whose facts name what the rename moves (ADR 0346 D7).
    stale: Vec<Marked>,
}

impl RenamePlan {
    /// (old path, new path) of the renamed entity and of each entity scoped under it (ADR 0284).
    pub fn moved(&self) -> &[(String, String)] {
        &self.moved
    }

    pub fn edits(&self) -> &[TextEdit] {
        &self.edits
    }

    pub fn change(&self) -> &PlannedChange {
        &self.change
    }

    /// The stale line of each fact store whose facts name what the rename moves, with the source files it writes the
    /// name at: what its ledger change writes.
    pub fn stale(&self) -> &[Marked] {
        &self.stale
    }
}

/// Plan renaming `old_id` to `new_id`: one edit per occurrence `nav`
/// finds, the declaration's name and each incoming reference's token,
/// each file read through the navigator. A rename is all or nothing: one
/// that cannot see every token (a file it cannot read, or whose text no
/// longer spells the ID where the graph says, or a source that does not parse
/// and spells the ID as a name) is refused, rather than guessing or leaving a
/// reference behind; so is a spec block, whose name is a string, not an
/// entity ID (`not_renameable`), and so is a new ID the project already writes for no entity, which the rename would
/// capture (`name_captured`). Refused with `config_invalid`
/// when the compile's `specforge.json` does not say which files are the
/// project's sources
/// ([`ConfigProblem::blocks_rewrites`](specforge_common::ConfigProblem::blocks_rewrites)).
pub fn plan(
    nav: &Navigator<'_>,
    old_id: &str,
    new_id: &str,
) -> Result<RenamePlan, Refusal<RenameField>> {
    // A rename rewrites the project's sources: a config that does not say
    // which files they are refuses it, from the compile's problems (as
    // `remove` refuses from them, ADR 0015 M5), before anything is planned.
    crate::config::refuse_rewrite(nav.view().env().config_problems())?;
    apply::flags::collected_rename(nav.view(), old_id)
        .map_err(|error| error.with_entity(old_id).about(RenameField::OldId))?;
    validate_id(new_id, nav.view().registries().kinds())
        .map_err(|error| error.about(RenameField::NewId))?;
    let graph = nav.view().graph();
    let node = nav.view().entity(old_id, RenameField::OldId)?.node;
    // The entity's path, and the path it has under its new name: a rename keeps the scope (ADR 0284).
    let old_id = node.id.raw.as_str();
    let new_path = node
        .scope
        .map_or_else(|| new_id.to_string(), |scope| format!("{scope}/{new_id}"));
    if graph.node(&new_path).is_some() {
        return Err(OpError::new(
            OpErrorKind::Conflict,
            TAKEN,
            format!("cannot rename '{old_id}': '{new_path}' exists"),
        )
        .with_entity(old_id)
        .about(RenameField::NewId));
    }
    if node.kind.raw.as_str() == specforge_common::structural::SPEC {
        return Err(OpError::new(
            OpErrorKind::InvalidInput,
            NOT_RENAMEABLE,
            format!(
                "cannot rename '{old_id}': a spec block's name is a string, not an entity ID; edit the string in {}",
                node.source_span.file
            ),
        )
        .with_entity(old_id)
        .about(RenameField::OldId));
    }
    let captured = captured(nav, node, new_id);
    if !captured.is_empty() {
        return Err(OpError::new(
            OpErrorKind::Conflict,
            CAPTURED,
            format!(
                "cannot rename '{old_id}' to '{new_id}': the project writes '{new_id}' for no entity at {}, \
                 which the rename would make name '{old_id}'",
                captured.join(", ")
            ),
        )
        .with_suggestion("choose another name, or change the name written there first")
        .with_entity(old_id)
        .about(RenameField::NewId));
    }
    let mut occurrences = nav
        .tokens(old_id, true)
        .map_err(|refusal| refusal.map_subject(|EntityField::EntityId| Some(RenameField::OldId)))?;
    // A name a collected fact holds (spanned in its store, or where its collector read it in a file that is no
    // source) is rewritten where its collector read it, below, not as a token of the compiled text.
    let sources: BTreeSet<&str> = nav.view().project().parsed().map(|(key, _)| key).collect();
    occurrences.retain(|o| {
        let file = o.span.file.as_str();
        sources.contains(file) && !specforge_common::facts::is_fact_store(file)
    });
    let unreadable: BTreeSet<&str> = occurrences
        .iter()
        .filter(|o| o.precision == Precision::Entity)
        .map(|o| o.span.file.as_str())
        .collect();
    if !unreadable.is_empty() {
        let files: Vec<&str> = unreadable.into_iter().collect();
        return Err(OpError::new(
            OpErrorKind::Internal,
            crate::FILE_UNREADABLE,
            format!(
                "cannot rename '{old_id}': {} do not spell it where the graph says",
                files.join(", ")
            ),
        )
        .into());
    }
    let unparsed = unparsed(nav, [node.name(), new_id]);
    if !unparsed.is_empty() {
        return Err(OpError::new(
            OpErrorKind::PreconditionFailed,
            UNPARSED,
            format!(
                "cannot rename '{old_id}': {} do not parse, and spell '{old_id}' or '{new_id}' where no reference can be read",
                unparsed.join(", ")
            ),
        )
        .with_suggestion("fix the syntax errors `specforge check` reports (E001), then rename")
        .with_entity(old_id)
        .into());
    }
    let edits: Vec<TextEdit> = occurrences
        .iter()
        .map(|o| TextEdit {
            span: o.span.clone(),
            new_text: new_id.to_string(),
        })
        .collect();
    // The edits are positions in the compiled text they were found in (ADR 0116 D1): one that does not lie in it is
    // a navigator fault, refused before anything is planned (ADR 0164 D2, amended by ADR 0184).
    let mut files = Vec::new();
    for file in edits
        .iter()
        .map(|e| e.span.file.as_str())
        .collect::<BTreeSet<_>>()
    {
        let written = nav.source_text(file).and_then(|text| {
            let edited = apply_edits(&text, edits.iter().filter(|e| e.span.file == file))?;
            Some((file.to_string(), Some(text), edited))
        });
        files.push(written.ok_or_else(|| {
            OpError::new(
                OpErrorKind::Internal,
                crate::FILE_UNREADABLE,
                format!(
                    "cannot rename '{old_id}': its edits do not lie in the compiled text of {file}"
                ),
            )
        })?);
    }
    let under = format!("{old_id}/");
    let mut moved = vec![(old_id.to_string(), new_path.clone())];
    for member in graph.nodes() {
        if let Some(rest) = member.id.raw.as_str().strip_prefix(&under) {
            moved.push((member.id.raw.to_string(), format!("{new_path}/{rest}")));
        }
    }
    let facts = crate::authoring::fact_names::rewrite(nav.view(), old_id, &moved)
        .map_err(|error| error.with_entity(old_id))?;
    let mut edits = edits;
    edits.extend(facts.edits);
    let change = PlannedChange::new(
        nav.view().env().sources().clone(),
        format!("cannot rename '{old_id}'"),
        files,
    )
    .rewriting_sources(facts.files)
    .keeping_ledger(
        nav.view().project(),
        LedgerChange {
            moves: moved.clone(),
            stale: facts.stale.iter().map(|m| m.line.clone()).collect(),
            ..Default::default()
        },
    );
    Ok(RenamePlan {
        old_id: old_id.to_string(),
        new_id: new_path,
        moved,
        edits,
        change,
        stale: facts.stale,
    })
}

/// Where the project writes `new_id` as a name no entity carries, which the rename would make name `node` (a
/// capture): each token the graph's finder reads in the compiled parses as naming `new_id`, were an entity of `node`'s
/// kind declared under it (ADR 0163; the delete's referrer scan asks the same), as `file:line (holder, field)`, once
/// each, in key order. A type name in `node`'s own block is not one: a block derives no edge to itself.
fn captured(nav: &Navigator<'_>, node: &Node, new_id: &str) -> Vec<String> {
    let inputs = nav.view().registries().graph_inputs();
    let new_path = node
        .scope
        .map_or_else(|| new_id.to_string(), |scope| format!("{scope}/{new_id}"));
    let scopes = nav
        .view()
        .graph()
        .scopes()
        .added(Sym::new(&new_path), node.kind.raw, node.scope);
    let mut places = Vec::new();
    for (_, file) in nav.view().project().parsed() {
        for token in written_tokens(file, inputs, &scopes) {
            let own = token.holder == Holder::Block(node.id.raw) && token.form == Form::Derived;
            if token.target.as_str() != new_path || own {
                continue;
            }
            let place = token.place();
            if !places.contains(&place) {
                places.push(place);
            }
        }
    }
    places
}

/// The sources whose parse failed (E001) and whose text spells one of `ids` as a name (an identifier or ref
/// ID lexeme, so not in a string or a comment), in key order: references the graph does not hold,
/// which a rename would leave behind. A source whose text is unknown is not judged.
fn unparsed<'n>(nav: &'n Navigator<'_>, ids: [&str; 2]) -> Vec<&'n str> {
    nav.view()
        .project()
        .parsed()
        .filter(|(_, file)| !file.errors.is_empty())
        .filter(|(key, _)| {
            nav.source_text(key).is_some_and(|text| {
                lex(&text)
                    .iter()
                    .any(|l| l.is_name() && ids.contains(&l.text(&text)))
            })
        })
        .map(|(key, _)| key)
        .collect()
}

/// What a rename did: the plan it made, and whether it wrote (ADR 0162).
#[derive(Debug, Clone)]
pub struct Renamed {
    pub plan: RenamePlan,
    pub wrote: Wrote,
}

/// Plan renaming `old_id` to `new_id` over `nav` ([`plan`]) and write its planned change ([`apply::apply`], for `origin`)
/// unless `dry_run`. Refused as [`plan`] refuses, before anything is written, or with the change's error: about no
/// field, its writes the files it could not put back.
pub fn run(
    nav: &Navigator<'_>,
    old_id: &str,
    new_id: &str,
    dry_run: bool,
    origin: &Origin,
    caller: Caller<'_>,
) -> Result<Renamed, Refusal<RenameField>> {
    run_revised(nav, old_id, new_id, None, dry_run, origin, caller)
}

/// [`run`] when the caller read the file of `old_id` at `revision`: `stale_revision` when the file is no longer at it
/// (ADR 0289).
pub fn run_revised(
    nav: &Navigator<'_>,
    old_id: &str,
    new_id: &str,
    revision: Option<&str>,
    dry_run: bool,
    origin: &Origin,
    caller: Caller<'_>,
) -> Result<Renamed, Refusal<RenameField>> {
    apply::check_rename(nav.view(), origin, old_id, new_id)?;
    let files = apply::entity_revision(nav.view(), old_id, revision)?;
    let plan = plan(nav, old_id, new_id)?;
    let wrote = Wrote::unless_preview(dry_run, || {
        apply::apply_revised(nav.view(), plan.change(), &files, origin, caller)
    })?;
    Ok(Renamed { plan, wrote })
}

/// What `specforge.rename` answers (`McpRenameResult`) but its edits, which are the spec's `TextEdit` and MCP's to
/// spell, flattened beside it (ADR 0164 D3, ADR 0052 D2).
#[derive(Debug, Clone, Serialize, Shape)]
pub struct RenameDocument {
    pub old_name: Data<String>,
    pub new_name: Data<String>,
    /// The files the edits touch, relative to the project root, sorted.
    pub affected_files: Vec<Data<String>>,
    /// The rename was only planned: nothing was written.
    pub dry_run: bool,
}

impl Renamed {
    /// The document `specforge.rename` answers.
    pub fn document(&self) -> RenameDocument {
        RenameDocument {
            old_name: specforge_common::remedy::Data(self.plan.old_id.clone()),
            new_name: specforge_common::remedy::Data(self.plan.new_id.clone()),
            affected_files: self
                .plan
                .change()
                .affected_files()
                .map(String::from)
                .map(Data)
                .collect(),
            dry_run: self.wrote.previewed(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::authoring::entity_id::INVALID_ID;
    use specforge_test_macros::test as specforge_test;

    fn project(files: &[(&str, &str)]) -> (tempfile::TempDir, specforge_project::CompiledProject) {
        project_with_config(
            r#"{"name":"r","extensions":["@specforge/checks","@gsd/core"]}"#,
            files,
        )
    }

    fn project_with_config(
        config: &str,
        files: &[(&str, &str)],
    ) -> (tempfile::TempDir, specforge_project::CompiledProject) {
        let dir = tempfile::tempdir().unwrap();
        std::fs::write(dir.path().join("specforge.json"), config).unwrap();
        for (name, text) in files {
            std::fs::write(dir.path().join(name), text).unwrap();
        }
        let runtime = specforge_component::ComponentRuntime::with_user_cache();
        let project = specforge_project::CompiledProject::compile(
            &specforge_common::ProjectRoot::of(dir.path()).unwrap(),
            Some(std::sync::Arc::new(runtime)),
        );
        (dir, project)
    }

    /// A navigator over `project`, reading the text it was compiled from.
    fn nav(project: &specforge_project::CompiledProject) -> Navigator<'_> {
        Navigator::new(crate::view::ProjectView::of(project))
    }

    /// `project` as if the compile had no text of `limit.spec`.
    fn without_limit(
        project: &specforge_project::CompiledProject,
    ) -> specforge_project::CompiledProject {
        project.with_source_texts(
            project
                .source_texts()
                .into_iter()
                .filter(|(key, _)| key != "limit.spec"),
        )
    }

    /// A requirement, `session_limit`.
    const LIMIT: &str =
        "requirement session_limit \"Limit\" {\n  text \"x\"\n  category \"c\"\n  tier v1\n}\n";
    /// Milestone `login` and its phase `01`, which holds `session_limit`.
    const LOGIN: &str = "milestone login \"Login\" {\n}\n\nphase 01 \"Gate\" {\n  milestone login\n  slug \"gate\"\n  goal \"g\"\n  requirements [session_limit]\n  success_criteria [\"a\", \"b\"]\n}\n";

    #[specforge_test(requirement = "FEATURE-111")]
    fn a_config_that_hides_the_sources_refuses_the_rename() {
        let hiding =
            r#"{"name":"r","extensions":["@specforge/checks","@gsd/core"],"spec_root":["spec"]}"#;
        let (_dir, project) = project_with_config(hiding, &[("limit.spec", LIMIT)]);
        let refused = plan(&nav(&project), "session_limit", "session_cap").unwrap_err();
        assert_eq!(refused.error.code, "config_invalid");
        assert!(
            refused.error.message.contains("\"spec_root\""),
            "{}",
            refused.error.message
        );
        // The refusal wins over a bad name.
        let refused = plan(&nav(&project), "session_limit", "1 bad").unwrap_err();
        assert_eq!(refused.error.code, "config_invalid");

        // A problem the plan goes around plans as usual.
        let around = r#"{"name":7,"extensions":["@specforge/checks","@gsd/core"]}"#;
        let (_dir, project) = project_with_config(around, &[("limit.spec", LIMIT)]);
        assert!(plan(&nav(&project), "session_limit", "session_cap").is_ok());
    }

    #[test]
    fn a_plan_renames_the_declaration_and_every_reference() {
        let (dir, project) = project(&[("limit.spec", LIMIT), ("login.spec", LOGIN)]);

        let plan = plan(&nav(&project), "session_limit", "session_cap").unwrap();
        // The harness ledger records the renamed `@gsd/core` entity too.
        assert_eq!(
            plan.change().affected_files().collect::<Vec<_>>(),
            ["limit.spec", "login.spec", "specforge-harness"]
        );
        crate::authoring::apply::testing::apply(plan.change(), crate::testing::caller()).unwrap();
        let login = std::fs::read_to_string(dir.path().join("login.spec")).unwrap();
        assert!(login.contains("requirements [session_cap]"), "{login}");
        let limit = std::fs::read_to_string(dir.path().join("limit.spec")).unwrap();
        assert!(limit.starts_with("requirement session_cap "), "{limit}");
    }

    #[specforge_test(requirement = "FEATURE-111")]
    fn a_plan_leaves_prose_alone() {
        let text = "requirement session_limit \"session_limit cap\" {\n  text \"session_limit is never exceeded\"\n  category \"c\"\n  tier v1\n}\n\
                    milestone login \"Login\" {\n}\n\
                    phase 01 \"Gate\" {\n  milestone login\n  slug \"gate\"\n  goal \"g\"\n  requirements [session_limit]\n  // keeps session_limit\n  success_criteria [\"login respects session_limit\", \"b\"]\n}\n";
        let (dir, project) = project(&[("a.spec", text)]);

        let plan = plan(&nav(&project), "session_limit", "session_cap").unwrap();
        let at: Vec<(usize, usize)> = plan
            .edits()
            .iter()
            .map(|e| (e.span.start_line, e.span.start_col))
            .collect();
        assert_eq!(at, [(1, 13), (12, 17)], "the declaration and the reference");
        crate::authoring::apply::testing::apply(plan.change(), crate::testing::caller()).unwrap();
        assert_eq!(
            std::fs::read_to_string(dir.path().join("a.spec")).unwrap(),
            text.replace("requirement session_limit", "requirement session_cap")
                .replace("[session_limit]", "[session_cap]")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_failed_write_puts_every_file_back() {
        use std::os::unix::fs::PermissionsExt;
        let (dir, project) = project(&[("limit.spec", LIMIT), ("login.spec", LOGIN)]);
        let plan = plan(&nav(&project), "session_limit", "session_cap").unwrap();
        // limit.spec is written first; login.spec cannot be.
        let login = dir.path().join("login.spec");
        std::fs::set_permissions(&login, std::fs::Permissions::from_mode(0o444)).unwrap();
        if std::fs::OpenOptions::new().write(true).open(&login).is_ok() {
            return; // permissions don't bind this user (root)
        }

        let error =
            crate::authoring::apply::testing::apply(plan.change(), crate::testing::caller())
                .unwrap_err();

        assert_eq!(error.code, crate::FILE_UNWRITABLE);
        assert_eq!(
            std::fs::read_to_string(dir.path().join("limit.spec")).unwrap(),
            LIMIT
        );
        assert_eq!(std::fs::read_to_string(&login).unwrap(), LOGIN);
    }

    #[cfg(unix)]
    #[test]
    fn apply_writes_nothing_when_one_file_leaves_the_containment() {
        let (dir, project) = project(&[("limit.spec", LIMIT), ("login.spec", LOGIN)]);
        let plan = plan(&nav(&project), "session_limit", "session_cap").unwrap();
        // login.spec is a symlink to a file outside the directory.
        let outside = tempfile::tempdir().unwrap();
        let elsewhere = outside.path().join("login.spec");
        std::fs::write(&elsewhere, LOGIN).unwrap();
        std::fs::remove_file(dir.path().join("login.spec")).unwrap();
        std::os::unix::fs::symlink(&elsewhere, dir.path().join("login.spec")).unwrap();

        let held = crate::Containment::within(dir.path());
        let error =
            crate::authoring::apply::testing::apply(plan.change(), crate::testing::bounded(&held))
                .unwrap_err();

        assert_eq!(error.code, crate::OUTSIDE_ROOT, "{error:?}");
        assert_eq!(
            std::fs::read_to_string(dir.path().join("limit.spec")).unwrap(),
            LIMIT
        );
        assert_eq!(std::fs::read_to_string(&elsewhere).unwrap(), LOGIN);
    }

    #[test]
    fn a_plan_refuses_what_it_cannot_do_whole() {
        let (_dir, project) = project(&[("limit.spec", LIMIT), ("login.spec", LOGIN)]);
        let code = |r: Result<RenamePlan, Refusal<RenameField>>| r.unwrap_err().error.code;
        let navigator = nav(&project);

        assert_eq!(code(plan(&navigator, "session_limit", "x")), INVALID_ID);
        assert_eq!(code(plan(&navigator, "nope", "fine_name")), "E003");
        assert_eq!(
            plan(&navigator, "nope", "fine_name")
                .unwrap_err()
                .error
                .kind,
            OpErrorKind::EntityNotFound
        );
        assert_eq!(code(plan(&navigator, "session_limit", "login")), TAKEN);
        let without_limit = without_limit(&project);
        let refused = plan(&nav(&without_limit), "session_limit", "session_cap").unwrap_err();
        assert_eq!(refused.error.code, crate::FILE_UNREADABLE);
        assert!(
            refused.error.message.contains("limit.spec"),
            "{}",
            refused.error.message
        );
        // A file whose text no longer spells the ID where the graph says
        // (it changed since the compile) is refused the same way.
        let stale = project.with_source_texts(project.source_texts().into_iter().map(|(k, t)| {
            let text = if k == "login.spec" {
                format!("\n{t}")
            } else {
                t.to_string()
            };
            (k, text)
        }));
        let refused = plan(&nav(&stale), "session_limit", "session_cap").unwrap_err();
        assert_eq!(refused.error.code, crate::FILE_UNREADABLE);
        assert!(
            refused.error.message.contains("login.spec"),
            "{}",
            refused.error.message
        );
    }

    #[specforge_test(requirement = "INVARIANT-067")]
    fn rename_states_which_field_a_refusal_is_about() {
        let (_dir, project) = project(&[("limit.spec", LIMIT), ("login.spec", LOGIN)]);
        let navigator = nav(&project);
        let subject = |old: &str, new: &str| plan(&navigator, old, new).unwrap_err().subject;

        assert_eq!(subject("session_limit", "x"), Some(RenameField::NewId));
        assert_eq!(subject("session_limit", "login"), Some(RenameField::NewId));
        assert_eq!(subject("nope", "fine_name"), Some(RenameField::OldId));
        // A file the rename cannot read is a refusal of the environment: about no field.
        let without_limit = without_limit(&project);
        let refused = plan(&nav(&without_limit), "session_limit", "session_cap");
        assert_eq!(refused.unwrap_err().subject, None);
    }
}
