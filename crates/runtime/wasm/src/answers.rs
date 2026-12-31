//! The answers of the operations that hand text to a person or a model (D-31): a prompt's messages, a renderer's body
//! and a hook's words. The runtime reads that text whole, never masked when it decodes it, and types it [`Prose`], so
//! each surface writes it through its own display door (the CLI and a host's files through `printable_lines`, MCP
//! through its held reply, which keeps an entity id the project holds exact and two keys the mask writes alike apart).
//! What a program acts on beside it (a prompt's subject, a hook's decision, plan and state) is the answer's as written.
//! A container's `Debug` writes its prose through the display door.

use std::fmt;

use specforge_common::remedy::Prose;
use specforge_protocol_types::{
    Decision, EditPlan, HookOutput, PromptMessage, PromptOutput, PromptRole, StatePatch,
};

/// What a prompt's export answered: its messages, at least one, and the subject it picked, if any.
#[derive(Debug, Clone, PartialEq)]
pub struct Prompted {
    pub messages: Vec<Said>,
    /// The entity the prompt is about, as its full path (`PromptOutput::subject`): data, as written.
    pub subject: Option<String>,
}

/// One message of a prompt.
#[derive(Clone, PartialEq)]
pub struct Said {
    pub role: PromptRole,
    pub text: Prose,
}

impl fmt::Debug for Said {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Said")
            .field("role", &self.role)
            .field("text", &self.text.printable_lines())
            .finish()
    }
}

impl From<PromptOutput> for Prompted {
    fn from(PromptOutput { messages, subject }: PromptOutput) -> Self {
        Prompted {
            messages: messages
                .into_iter()
                .map(|PromptMessage { role, text }| Said {
                    role,
                    text: Prose::new(text),
                })
                .collect(),
            subject,
        }
    }
}

/// What a hook's export answered: its words to the model (`context`) and to the person (`reason`, `notice`,
/// `statusline`) as prose; its decision, its plan and its state patch as written.
#[derive(Clone, PartialEq, Default)]
pub struct Hooked {
    pub decision: Option<Decision>,
    pub reason: Option<Prose>,
    pub context: Option<Prose>,
    pub notice: Option<Prose>,
    pub statusline: Option<Prose>,
    pub plan: Option<EditPlan>,
    pub state: Option<StatePatch>,
}

impl fmt::Debug for Hooked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let shown = |prose: &Option<Prose>| prose.as_ref().map(Prose::printable_lines);
        f.debug_struct("Hooked")
            .field("decision", &self.decision)
            .field("reason", &shown(&self.reason))
            .field("context", &shown(&self.context))
            .field("notice", &shown(&self.notice))
            .field("statusline", &shown(&self.statusline))
            .field("plan", &self.plan)
            .field("state", &self.state)
            .finish()
    }
}

impl From<HookOutput> for Hooked {
    fn from(output: HookOutput) -> Self {
        // Taken apart whole, so a member the protocol adds is named here before it builds (D-33(1)).
        let HookOutput {
            decision,
            reason,
            context,
            notice,
            statusline,
            plan,
            state,
        } = output;
        Hooked {
            decision,
            reason: reason.map(Prose::new),
            context: context.map(Prose::new),
            notice: notice.map(Prose::new),
            statusline: statusline.map(Prose::new),
            plan,
            state,
        }
    }
}
