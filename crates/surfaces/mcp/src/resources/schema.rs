use specforge_ops::read::{self, schema::SchemaRequest};
use specforge_ops::view::ProjectView;

use crate::resource::{CoreResource, ReadOutcome, ResourceText};
use crate::subscriptions::Watched;
use crate::tool::McpError;
use crate::uri_template::Matched;

/// `specforge://schema`: the GraphProtocolSchema a full export embeds, the
/// same document `specforge.schema` returns unfiltered.
pub struct SchemaResource;

impl CoreResource for SchemaResource {
    const URI: &'static str = "specforge://schema";
    const NAME: &'static str = "schema";
    const DESCRIPTION: &'static str = "Graph schema definition";
    const CHANGES_WITH: Watched = Watched::Schema;

    fn read(view: ProjectView<'_>, uri: &Matched<'_>) -> ReadOutcome {
        super::view::no_query(uri)?;
        let schema = read::schema::schema(&view, &SchemaRequest::default())
            .map_err(|refusal| Box::new(McpError::from(refusal.into_error())))?;
        Ok(ResourceText::noticed(
            schema.map(|outcome| crate::ModelText::of(&outcome)),
        ))
    }
}
