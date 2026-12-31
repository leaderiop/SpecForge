//! `@gsd/core`: the unified GSD meta-model for SpecForge (model: `gsd/core/spec`).
//!
//! Also ports gsd-core bin/lib modules: package-identity.cjs.

pub mod agents;
mod branch;
pub mod codes;
mod collectors;
pub mod commands;
pub mod contexts;
pub mod hooks;
mod js_regex;
pub mod judged;
mod kinds;
mod passes;
mod probe;
pub mod prompts;
mod quick_id;
mod release;
mod relocation;
mod route;
mod rules;
mod scope;
pub mod settings;
mod slash;
mod time;

use specforge_extension_sdk::prelude::*;

pub use kinds::path_fields;

/// The gsd-core release this crate tracks; `[package.metadata.gsd] tracks` in `Cargo.toml` says the same.
pub const TRACKS: &str = concat!("gsd-core@", gsd_kit::tracked_version!());

/// The `@code/core` versions whose `test` facts the thread and E501's truth input read (ADR 0331 D2, ADR 0371 D5); a
/// project works without it.
const CODE_CORE_RANGE: &str = "^1.0";

#[specforge_extension_sdk::extension(
    name = "@gsd/core",
    short = "gsd",
    description = "GSD in SpecForge: project, roadmap, plans, execution, verification and their checks"
)]
struct GsdCore;

impl Contributions for GsdCore {
    fn contribute(c: &mut ContributionsBuilder) {
        c.meta.keywords.push(format!("tracks:{TRACKS}"));
        c.optional_peer("@code/core", CODE_CORE_RANGE);
        // A path field is read by `@specforge/checks:file`.
        c.peer("@specforge/checks", "^1.0");
        // The file `specforge init` writes for a new project that enables @gsd/core (ADR 0394 D10).
        c.starter_template(include_str!("starter.spec"));
        agents::declare(c);
        kinds::declare(c);
        rules::declare(c);
        judged::declare(c);
        commands::declare(c);
        slash::declare(c);
        prompts::declare(c);
        passes::declare(c);
        collectors::declare(c);
        settings::declare(c);
        hooks::declare(c);
        route::declare(c);
        contexts::declare(c);
        codes::declare(c);
    }
}

/// The extension's contributions, as its guest builds them per call (tests serve the same declaration).
pub fn build() -> ContributionsBuilder {
    specforge_extension_build()
}

specforge_extension_sdk::component_guest!(build = build);
