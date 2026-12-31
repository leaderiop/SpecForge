//! Whether a project can say what its extensions declare. Where it cannot, a name nothing declares may still be one of
//! an extension it names: a hook answers by its policy (D-35(3)), and what refuses the name as unknown says why
//! (D-36(10)).

use specforge_common::remedy::printable;
use specforge_project::Environment;

/// The file a project says what it declares in.
pub(crate) const PROJECT_FILE: &str = "specforge.json";

/// Why `env`'s project cannot say what it declares; `None` when it can.
pub fn undeclared(env: &Environment) -> Option<String> {
    if !env.config_found() {
        return Some(format!("{PROJECT_FILE} is missing"));
    }
    let said = |d: specforge_common::Diagnostic| match d.suggestion {
        Some(fix) => format!("{}: {} ({fix})", d.code, d.message),
        None => format!("{}: {}", d.code, d.message),
    };
    if let Some(problem) = env.config_problems().first() {
        return Some(said(problem.diagnostic()));
    }
    let failed = env.enabled().iter().find_map(|e| {
        let failure = e.failure.as_ref()?;
        Some(format!(
            "the extension '{}' did not load: {}",
            printable(&e.name),
            said(failure.diagnostic.clone())
        ))
    });
    failed.or_else(|| {
        // No runtime: nothing was loaded, and nothing says so.
        let none = !env.enabled().is_empty() && env.enabled().iter().all(|e| !e.loaded);
        none.then(|| "the project's extensions are not loaded".to_string())
    })
}
