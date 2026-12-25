//! `specforge-lsp`: the language server on stdin and stdout.

use std::process::ExitCode;
use std::sync::Arc;

use specforge_lsp::transport::Ended;

#[tokio::main]
async fn main() -> ExitCode {
    // The composition root (ADR 0335): the effect plane's adapters, built once.
    let process = Arc::new(specforge_process::Runner);
    let ports = specforge_effects::Ports {
        git: Arc::new(specforge_git::Gix::default()),
        process,
        http: Arc::new(specforge_http::Client::new()),
        fs: Arc::new(specforge_fs::LocalFs),
    };
    let stdin = tokio::io::stdin();
    let stdout = tokio::io::stdout();
    let (service, socket) = specforge_lsp::backend::production(ports);
    let ended = specforge_lsp::transport::serve(stdin, stdout, service, socket).await;
    ExitCode::from(u8::from(ended == Ended::WithoutShutdown))
}
