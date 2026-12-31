//! Whether a host event is one a hook fires on (ADR 0292): the event, the tool's class and the paths its input
//! names. `specforge hook` asks it from its flags before loading anything, and again from the hook's declaration once
//! the project is loaded.

use std::path::Path;

use specforge_protocol_types::HookEvent;

use super::{facts, facts::Place, spec_root_from};
use crate::host::{HostHookEvent, glob};

#[derive(Debug, Clone)]
pub struct Filter {
    pub event: HookEvent,
    /// Tool classes; empty: any tool.
    pub tools: Vec<String>,
    /// Project-relative globs; empty: any path.
    pub paths: Vec<String>,
}

impl Filter {
    /// What a hook on `event` declares, for the project at `root`: `{spec_root}` in a path is where `spec_root` is from
    /// it (nothing for the project root), or any directory when the project cannot say (`None`).
    pub fn new(
        event: HookEvent,
        tools: Vec<String>,
        paths: &[String],
        root: &Path,
        spec_root: Option<&Path>,
    ) -> Self {
        let at = spec_root.map_or_else(|| "**".to_string(), |at| spec_root_from(root, at));
        let spelled = |glob: &String| match at.as_str() {
            "" => glob.replace("{spec_root}/", "").replace("{spec_root}", "."),
            at => glob.replace("{spec_root}", at),
        };
        Filter {
            event,
            tools,
            paths: paths.iter().map(spelled).collect(),
        }
    }

    /// Whether `event` is one this fires on, for the project at `root`.
    pub fn matches(&self, event: &HostHookEvent, root: &Path) -> bool {
        let place = Place::of(event, root);
        // A commit is a shell tool's pre event: the host has no event of its own for it.
        let wanted = event.event == self.event
            || (self.event == HookEvent::PreCommit && event.event == HookEvent::PreTool);
        if !wanted {
            return false;
        }
        if self.event == HookEvent::FileChanged {
            return event.file.as_deref().is_some_and(|file| {
                self.paths.is_empty()
                    || place
                        .key(file)
                        .is_some_and(|rel| self.paths.iter().any(|g| glob::matches(g, &rel)))
            });
        }
        if !self.event.takes_tools() {
            return true;
        }
        let Some(tool) = &event.tool else {
            return false;
        };
        if self.event == HookEvent::PreCommit {
            return tool.class == "shell" && facts::commit(&tool.input).is_some();
        }
        if !self.tools.is_empty() && !self.tools.iter().any(|t| glob::matches(t, &tool.class)) {
            return false;
        }
        if self.paths.is_empty() {
            return true;
        }
        facts::path_names(tool).iter().any(|name| {
            place
                .key(name)
                .is_some_and(|rel| self.paths.iter().any(|g| glob::matches(g, &rel)))
        })
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::host::ToolUse;

    #[specforge_test_macros::test(requirement = "FEATURE-013")]
    fn a_filter_reads_the_spec_root_and_a_glob_of_mcp_tools() {
        let root = Path::new("/p");
        let on = |class: &str, file: &str| HostHookEvent {
            event: HookEvent::PreTool,
            tool: Some(ToolUse {
                class: class.into(),
                input: json!({ "file_path": file }),
                ..ToolUse::default()
            }),
            ..HostHookEvent::default()
        };
        let filter = |spec_root: &str| {
            Filter::new(
                HookEvent::PreTool,
                vec!["write".into(), "mcp:ctx/get_*".into()],
                &["{spec_root}/**/*.spec".to_string()],
                root,
                (!spec_root.is_empty()).then_some(Path::new(spec_root)),
            )
        };
        let fires = |spec_root: &str, class: &str, file: &str| {
            filter(spec_root).matches(&on(class, file), root)
        };
        assert!(fires("/p/it's $(x)", "write", "it's $(x)/a/b.spec"));
        assert!(!fires("/p/it's $(x)", "write", "spec/b.spec"));
        assert!(fires("/p", "write", "spec/b.spec"));
        assert!(fires("/p", "mcp:ctx/get_docs", "b.spec"));
        assert!(!fires("/p", "mcp:ctx/put_docs", "b.spec"));
        // A project that cannot say where its specs are: any directory (D-35(3)).
        assert!(fires("", "write", "b.spec"));
        assert!(fires("", "write", "x/y/b.spec"));
        assert!(!fires("", "write", "x/y/b.md"));
    }
}
