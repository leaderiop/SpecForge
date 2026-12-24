//! The capabilities of an extension the host serves (D-35(1)): what a person approves is what runs. An approval shows a
//! capability through the display door, which masks what reads as a credential, so an extension could put the part that
//! runs where the mask falls. One any part of which a mask would change is refused with a reason (W021) beside the ones
//! the protocol refuses. The host asks here, never `ExtensionDeclaration::sound_capabilities`, which knows no mask
//! (a CLI test, `tests/printed_text/declared_values.rs`, finds one that does).

use specforge_common::credential_shape::holds_a_credential;
use specforge_protocol_types::{
    CapabilityDescriptor, CapabilityProblem, ExtensionDeclaration, Hosts, Owner, PortScope,
    SettingsItem,
};

use crate::consent::approval_line;
use crate::scope::{posts_queries, template_lines, word};

/// Every problem of `declaration`'s capabilities and collectors: the protocol's, then each capability a mask would hide
/// a part of. What the registry reports (W021), and what grants nothing.
pub fn capability_problems(declaration: &ExtensionDeclaration) -> Vec<CapabilityProblem> {
    let mut problems = specforge_protocol_types::capability_problems(declaration);
    for (index, capability) in declaration.capabilities.iter().enumerate() {
        problems.extend(
            hidden(declaration, capability)
                .into_iter()
                .map(|member| CapabilityProblem {
                    owner: Owner::Capability(index),
                    why: format!(
                        "its {member} holds text that reads as a credential, which an approval shows masked, so what a \
                         person approves would not be what is used"
                    ),
                }),
        );
    }
    problems
}

/// `declaration`'s capabilities that have no problem: the ones a grant reads.
pub fn sound_capabilities(declaration: &ExtensionDeclaration) -> Vec<&CapabilityDescriptor> {
    let problems = capability_problems(declaration);
    let bad = |index| problems.iter().any(|p| p.owner == Owner::Capability(index));
    declaration
        .capabilities
        .iter()
        .enumerate()
        .filter(|(index, _)| !bad(*index))
        .map(|(_, capability)| capability)
        .collect()
}

/// The members of `capability` an approval shows and a mask would change, each by its name: read as they are declared
/// and as an approval writes them; then what an approval shows as a whole, for a text only two members make together.
fn hidden(declaration: &ExtensionDeclaration, capability: &CapabilityDescriptor) -> Vec<String> {
    let mut shown: Vec<(String, &str)> = vec![
        ("extension's name".into(), declaration.name()),
        ("name".into(), &capability.name),
    ];
    let mut lists: Vec<(&str, &[String])> = Vec::new();
    let mut env = None;
    let mut template = String::new();
    match &capability.port {
        PortScope::Process(process) => {
            lists.extend([
                ("argv", &process.argv[..]),
                ("filter", &process.filter),
                ("env", &process.env),
            ]);
            if let Some(config) = &process.config {
                shown.push(("config's `name`".into(), &config.name));
                shown.push(("config's `template`".into(), &config.template));
                template = template_lines(&config.template);
            }
        }
        PortScope::Http(http) => {
            lists.push(("schemes", &http.schemes));
            if let Hosts::List(hosts) = &http.hosts {
                lists.push(("hosts", hosts));
            }
            if let Some(header) = &http.secret_header {
                env = declaration.settings.iter().find_map(|item| match item {
                    SettingsItem::Secret(s) if s.name == header.secret => Some(s.env.as_str()),
                    _ => None,
                });
                shown.push(("`secret_header`'s header".into(), &header.header));
                shown.extend(env.map(|env| ("`secret_header`'s variable".into(), env)));
            }
        }
        PortScope::Fs(fs) => lists.push(("roots", &fs.roots)),
        PortScope::Git(_) => {}
    }
    for (member, items) in lists {
        let items = items.iter().enumerate();
        shown.extend(items.map(|(n, item)| (format!("`{member}[{n}]`"), item.as_str())));
    }
    let hidden: Vec<String> = shown
        .into_iter()
        .filter(|(_, text)| holds_a_credential(text) || holds_a_credential(&word(text)))
        .map(|(member, _)| member)
        .collect();
    let queries = posts_queries(&capability.port, &capability.call_kinds);
    let line = approval_line(&capability.port, env, queries);
    if hidden.is_empty() && (holds_a_credential(&line) || holds_a_credential(&template)) {
        return vec!["scope, read as one line,".into()];
    }
    hidden
}

#[cfg(test)]
mod tests;
