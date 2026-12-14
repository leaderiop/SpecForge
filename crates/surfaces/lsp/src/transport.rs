//! The language server's JSON-RPC writer (ADR 0230): every message the server writes reaches its output through the
//! data door ([`specforge_common::remedy::exact_json`]), each C1 and bidirectional character inside a string written as
//! a `\uXXXX` escape, so no raw control or bidirectional character goes out on the transport (a file name holding
//! U+202E in `specforge/graph`, say), and the message parses to the same value. Nothing is masked here: a message holds
//! what the editor acts on (a URI, a range, an edit's `newText`, a watcher's glob), which stays exact (D-26); the text
//! it shows a person was masked where the answer was built ([`crate::display::Shown::held`]). `tower-lsp` serializes
//! with serde_json, which escapes C0 only: its frames are read here and written again with the body held and its
//! `Content-Length` counted anew.

use std::io;

use tokio::io::{AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader};
use tower_lsp::{ClientSocket, LspService, Server};

use crate::backend::Backend;

/// Serve `service` on `input` and `output` until the client exits: the server's frames go through [`held_frames`] on
/// their way to `output`.
pub async fn serve<I, O>(input: I, output: O, service: LspService<Backend>, socket: ClientSocket)
where
    I: AsyncRead + Unpin,
    O: AsyncWrite + Unpin,
{
    let (written, read) = tokio::io::duplex(1 << 16);
    let served = async move {
        Server::new(input, written, socket).serve(service).await;
        // `written` drops here: the frames end, and so does the writer.
    };
    // A failed write ends the writer; the server ends with its input, as it does without this writer.
    let _ = tokio::join!(served, held_frames(read, output));
}

/// Copy the frames of `server` (`Content-Length: n`, a blank line, `n` bytes of JSON) to `output`, each body
/// [`exact_json`](specforge_common::remedy::exact_json) and its length counted again, every other header as
/// it was; until `server` ends or `output` fails.
async fn held_frames(
    server: impl AsyncRead + Unpin,
    mut output: impl AsyncWrite + Unpin,
) -> io::Result<()> {
    let mut server = BufReader::new(server);
    loop {
        let mut headers = Vec::new();
        let mut length = None;
        loop {
            let mut line = String::new();
            if server.read_line(&mut line).await? == 0 {
                return Ok(());
            }
            if line == "\r\n" || line == "\n" {
                break;
            }
            match line.split_once(':') {
                Some((name, value)) if name.eq_ignore_ascii_case("content-length") => {
                    length = value.trim().parse::<usize>().ok();
                }
                _ => headers.push(line),
            }
        }
        let Some(length) = length else {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "a frame without its Content-Length",
            ));
        };
        let mut body = vec![0; length];
        server.read_exact(&mut body).await?;
        let body = String::from_utf8(body)
            .map_err(|error| io::Error::new(io::ErrorKind::InvalidData, error))?;
        let held = specforge_common::remedy::exact_json(&body);
        let mut frame = format!("Content-Length: {}\r\n", held.len());
        for header in headers {
            frame.push_str(&header);
        }
        frame.push_str("\r\n");
        output.write_all(frame.as_bytes()).await?;
        output.write_all(held.as_bytes()).await?;
        output.flush().await?;
    }
}
