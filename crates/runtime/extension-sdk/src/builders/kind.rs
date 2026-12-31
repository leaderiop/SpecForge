use super::FieldBuilder;
use crate::{EntityKindDescriptor, FieldWriter};

/// Builder for [`EntityKindDescriptor`].
pub struct KindBuilder(pub(crate) EntityKindDescriptor);

impl KindBuilder {
    pub(crate) fn new(name: &str) -> Self {
        Self(EntityKindDescriptor {
            name: name.to_string(),
            ..Default::default()
        })
    }
    pub fn description(&mut self, d: &str) -> &mut Self {
        self.0.description = Some(d.to_string());
        self
    }
    pub fn keyword(&mut self, k: &str) -> &mut Self {
        self.0.keyword = Some(k.to_string());
        self
    }
    pub fn testable(&mut self, t: bool) -> &mut Self {
        self.0.testable = t;
        self
    }
    pub fn singleton(&mut self, s: bool) -> &mut Self {
        self.0.singleton = s;
        self
    }
    pub fn supports_verify(&mut self, s: bool) -> &mut Self {
        self.0.supports_verify = s;
        self
    }
    pub fn incremental(&mut self, i: bool) -> &mut Self {
        self.0.incremental = Some(i);
        self
    }
    pub fn open_fields(&mut self, o: bool) -> &mut Self {
        self.0.open_fields = o;
        self
    }
    /// The kind's body carries syntax the extension parses, not the core
    /// grammar: the host does not report the core grammar's parse errors
    /// inside its entities.
    pub fn has_body_parser(&mut self) -> &mut Self {
        self.0.has_body_parser = true;
        self
    }
    /// Reference fields that target this kind are contract obligations of
    /// the entity that declares them (the `contracts` analysis, A010).
    pub fn contract_target(&mut self) -> &mut Self {
        self.0.contract_target = true;
        self
    }
    /// The kind's entity ids name types: custom validators receive them as
    /// `ValidatorContext::declared_types`.
    pub fn declares_types(&mut self) -> &mut Self {
        self.0.declares_types = true;
        self
    }
    /// The single `reference` field (with a target kind) naming the entity this kind's entities are scoped by:
    /// a name is unique within its scope, and an entity's id is its scope's path and its name (ADR 0284).
    /// The field may be absent from an entity, which is then in the project scope.
    pub fn scoped_by(&mut self, field: &str) -> &mut Self {
        self.0.scoped_by = Some(field.to_string());
        self
    }
    /// The kind's entities are a log (ADR 0287): one the baseline holds stays, and keeps every authored value.
    pub fn append_only(&mut self) -> &mut Self {
        self.0.append_only = true;
        self
    }
    /// An agent never identifies the kind's entities by inference from a codebase (ADR 0397 D8): each records the
    /// work as it is done (a commit, a session, a review round), and no source file holds it. The MCP infer
    /// workflow's step 2 leaves the kind out.
    pub fn never_inferred(&mut self) -> &mut Self {
        self.0.never_inferred = true;
        self
    }
    /// Only a person writes the kind's entities (ADR 0289): create, edit, delete and rename by an extension's
    /// plan, the MCP tools or a non-interactive CLI are refused.
    pub fn human(&mut self) -> &mut Self {
        self.0.writer = Some(FieldWriter::Human.as_str().to_string());
        self
    }
    /// The kind's entities are facts a collector writes (ADR 0327): never typed in a `.spec` file (E115) nor edited,
    /// stored by `specforge collect` and served read-only. `schemes` are the prefixes of their ids (`js` for
    /// `js:pkg/file#name`); a reference written in one that names no fact is unheld, not E003.
    pub fn collected(&mut self, schemes: &[&str]) -> &mut Self {
        self.0.writer = Some(FieldWriter::Collector.as_str().to_string());
        self.0.schemes = schemes.iter().map(|scheme| scheme.to_string()).collect();
        self
    }
    /// With [`Self::collected`]: the enum field holding a fact's result, its values `TestStatus` names (ADR 0329
    /// D3), what a reader of a reference to the fact takes as its result. On a kind no collector writes, or naming a
    /// field that is no such enum, it is W021 and dropped.
    pub fn result(&mut self, field: &str) -> &mut Self {
        self.0.result = Some(field.to_string());
        self
    }
    /// The kind's entities are complete while its enum field `field` holds one of `values`, else pending (ADR 0329
    /// D4): a pass reads it as `PassEntity::pending`, on them and on the entities they scope that declare none. A
    /// `field` the kind does not declare as an enum, or a value outside it, is W021 and the declaration is dropped.
    pub fn complete_when(&mut self, field: &str, values: &[&str]) -> &mut Self {
        self.0.complete_when = Some(crate::CompleteWhen {
            field: field.to_string(),
            values: values.iter().map(|value| value.to_string()).collect(),
        });
        self
    }
    pub fn semantic_token(&mut self, t: &str) -> &mut Self {
        self.0.semantic_token = Some(t.to_string());
        self
    }
    pub fn lsp_icon(&mut self, i: &str) -> &mut Self {
        self.0.lsp_icon = Some(i.to_string());
        self
    }
    pub fn dot_shape(&mut self, s: &str) -> &mut Self {
        self.0.dot_shape = Some(s.to_string());
        self
    }
    pub fn dot_color(&mut self, c: &str) -> &mut Self {
        self.0.dot_color = Some(c.to_string());
        self
    }
    pub fn dot_fillcolor(&mut self, c: &str) -> &mut Self {
        self.0.dot_fillcolor = Some(c.to_string());
        self
    }
    pub fn verify_kinds(&mut self, kinds: &[&str]) -> &mut Self {
        self.0.verify_kinds = kinds.iter().map(|s| s.to_string()).collect();
        self
    }
    pub fn inference_guide(&mut self, g: &str) -> &mut Self {
        self.0.inference_guide = Some(g.to_string());
        self
    }
    pub fn field(&mut self, name: &str, f: impl FnOnce(&mut FieldBuilder)) -> &mut Self {
        let mut b = FieldBuilder::new(name);
        f(&mut b);
        self.0.fields.push(b.0);
        self
    }
}
