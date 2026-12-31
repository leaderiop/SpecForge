//! The language server's JSON-RPC writer (ADR 0230): every message the server writes reaches its output through the
//! data door ([`specforge_common::remedy::exact_json`]), each C1 and bidirectional character inside a string written as
//! a `\uXXXX` escape, so no raw control or bidirectional character goes out on the transport (a file name holding
//! U+202E in `specforge/graph`, say), and the message parses to the same value. Nothing is masked here: a message holds
//! what the editor acts on (a URI, a range, an edit's `newText`, a watcher's glob), which stays exact (D-26); the text
//! it shows a person was masked where the answer was built ([`crate::display::Shown::held`]). `tower-lsp` serializes
//! with serde_json, which escapes C0 only: its frames are read here and written again with the body held and its
//! `Content-Length` counted anew.
//!
//! The server's input passes through here too ([`until_exit`]), for `tower-lsp` ends with its input, not at the
//! client's `exit`, and waits for every answer it asked of the client: the end of the input it sees is the client's
//! `exit` or the client's own end, and what was asked and not answered by then is given up.

use std::io;
use std::pin::Pin;
use std::task::{Context, Poll};

use tokio::io::{
    AsyncBufRead, AsyncBufReadExt, AsyncRead, AsyncReadExt, AsyncWrite, AsyncWriteExt, BufReader,
    ReadBuf,
};
use tokio::sync::watch;
use tower_lsp::{ClientSocket, LspService, Server};

use crate::backend::Backend;

/// How the client left. The protocol asks a server told `exit` for an exit code: 0 after a `shutdown`, 1 without one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Ended {
    /// It asked for `shutdown` before its `exit`, or closed the input and said no `exit`.
    Well,
    /// It said `exit` and had asked for no `shutdown`.
    WithoutShutdown,
}

/// Serve `service` on `input` and `output` until the client says `exit` or closes `input`: the server's frames go
/// through [`held_frames`] on their way to `output`.
pub async fn serve<I, O>(
    input: I,
    output: O,
    service: LspService<Backend>,
    socket: ClientSocket,
) -> Ended
where
    I: AsyncRead + Unpin,
    O: AsyncWrite + Unpin,
{
    let (written, read) = tokio::io::duplex(1 << 16);
    let (feed, fed) = tokio::io::duplex(1 << 16);
    let fed = Ending {
        input: fed,
        gone: service.inner().editor_gone(),
    };
    // An input that cannot be read has ended, and so has one the server no longer takes.
    let feeding = until_exit(BufReader::new(input), feed);
    let served = async move {
        // Every message is taken as it comes, whatever is still at work: a limit stops the reading once that many
        // changes wait behind a request of the server's own, and the answer they wait for is behind them in the input.
        let server = Server::new(fed, written, socket).concurrency_level(usize::MAX);
        server.serve(service).await;
        // `written` drops here: the frames end, and so does the writer.
    };
    // A failed write ends the writer; the server ends with its input, as it does without this writer.
    let (fed, ..) = tokio::join!(feeding, served, held_frames(read, output));
    fed.unwrap_or(Ended::Well)
}

/// The server's input, which says in `gone` that the server has read all of it: every answer the client gave is taken
/// by then, and `tower-lsp` writes nothing of its own accord after it.
struct Ending {
    input: tokio::io::DuplexStream,
    gone: watch::Sender<bool>,
}

impl AsyncRead for Ending {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let before = buf.filled().len();
        let read = Pin::new(&mut self.input).poll_read(cx, buf);
        if read.is_ready() && buf.filled().len() == before {
            self.gone.send_replace(true);
        }
        read
    }
}

/// The longest body looked at for `exit` or `shutdown`: neither has params, so its message is short.
const EXIT_AT_MOST: u64 = 1024;

/// Copy `input` to `server`, byte for byte, up to the `exit` notification, that one included, or to its end. The frames
/// are followed only to find it: what is no frame is copied too, for the server to answer.
async fn until_exit(
    mut input: impl AsyncBufRead + Unpin,
    mut server: impl AsyncWrite + Unpin,
) -> io::Result<Ended> {
    let mut ended = Ended::WithoutShutdown;
    let mut length = 0;
    let mut line = Vec::new();
    while input.read_until(b'\n', &mut line).await? > 0 {
        server.write_all(&line).await?;
        let header = std::str::from_utf8(&line).unwrap_or_default().trim_end();
        if let Some((name, value)) = header.split_once(':')
            && name.eq_ignore_ascii_case("content-length")
        {
            length = value.trim().parse().unwrap_or(0);
        } else if header.is_empty() && length > EXIT_AT_MOST {
            tokio::io::copy(&mut (&mut input).take(length), &mut server).await?;
            length = 0;
        } else if header.is_empty() && length > 0 {
            let mut body = Vec::new();
            (&mut input).take(length).read_to_end(&mut body).await?;
            server.write_all(&body).await?;
            length = 0;
            let said = specforge_common::written_json::ordinary(&body).unwrap_or_default();
            if said["method"] == "exit" {
                return Ok(ended);
            }
            // A request: what has no `id` asks for nothing.
            if said["method"] == "shutdown" && said.get("id").is_some() {
                ended = Ended::Well;
            }
        }
        line.clear();
    }
    Ok(Ended::Well)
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
