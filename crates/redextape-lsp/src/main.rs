//! The `redextape-lsp` binary: stdio, the initialize handshake, and the loop that hands every
//! message to `Server::handle`.
//!
//! **THIS FILE IS THE ONLY ONE IN THE CRATE THAT NAMES `lsp-server`.** Almost all of what it does is
//! transport: read a framed message off stdin, translate the envelope, hand it to the handler,
//! write what comes back. That is what makes the handler testable without a process and what keeps
//! the door open for a wasm caller that has no stdio at all.
//! `git grep -l lsp_server crates/redextape-lsp/src` must print this path and nothing else.
//!
//! **THE ONE EXCEPTION IS SHUTDOWN, AND SAYING SO IS CHEAPER THAN PRETENDING OTHERWISE.**
//! `Connection::handle_shutdown` below does not report the request and step aside — it answers it,
//! with an empty success response of its own, and then blocks for up to thirty seconds waiting for
//! `exit`, failing if anything else arrives. So the ordering rule the protocol states around those
//! two messages is enforced here, in the transport, and the handler's own `shutdown` arm never runs
//! over stdio. The helper is used anyway rather than reimplemented in the handler: it is the piece
//! that already knows that rule, and a second copy of it would be the drift this crate's layout
//! exists to avoid.
//!
//! **THE FRAMES ARE READ HERE, NOT BY `Connection::stdio`.** That reader ends the session at the
//! first body it cannot deserialize, and reads a request whose id it cannot hold as a notification,
//! which is never answered. `stdio` below builds the `Connection` instead, with a reader that answers such
//! a frame with a JSON-RPC error and reads on.

use std::error::Error;
use std::io::{self, BufRead, Read, Write};
use std::thread::{self, JoinHandle};

use crossbeam_channel::bounded;
use gen_lsp_types::ErrorCodes;
use gen_lsp_types::json_rpc::{Id, ResponseObject};
use lsp_server::{Connection, Message, Notification, Request, Response};
use redextape_lsp::{Outgoing, Server};

fn main() -> Result<(), Box<dyn Error + Sync + Send>> {
    let (connection, reader, writer) = stdio();
    let mut server = Server::new();

    // The handshake goes through the ordinary handler rather than through
    // `Connection::initialize`. That helper answers `initialize` itself with capabilities the
    // caller passes in, which would put the capability decision here rather than in the handler,
    // where the tests of it are.
    let (id, params) = connection.initialize_start()?;
    let init = to_request_object(&Request { id: id.clone(), method: "initialize".into(), params });
    for out in server.handle(init) {
        if let Outgoing::Response(response) = out {
            let value = response.result().cloned().ok_or("the initialize handler answered with an error")?;
            connection.initialize_finish(id.clone(), value)?;
        }
    }

    serve(&connection, &mut server)?;

    // The writer thread's channel is a rendezvous with `connection.sender` as its only producer;
    // `join` waits for that thread to see the channel close, which only happens once every sender
    // is gone. `connection` lives in this function's scope for the whole call, so without an
    // explicit drop here the sender outlives the join and the two wait on each other forever — a
    // hang distinct from the one a missing `initialized` causes.
    drop(connection);
    reader.join().map_err(|_| "the reader thread panicked")??;
    writer.join().map_err(|_| "the writer thread panicked")??;
    Ok(())
}

/// The loop after the handshake: each message to the handler and each answer back, until `exit` or
/// the end of the input.
///
/// **A `didChange` IS NOT PUBLISHED WHILE ANOTHER MESSAGE WAITS BEHIND IT.** Its text is taken at
/// once, and the diagnostics it owes are published before the next message that is not a
/// `didChange` is handled, or when nothing is waiting. So a run of queued edits costs one analysis
/// of each document's newest text rather than one for each edit. An edit with nothing queued behind it
/// is published at once.
fn serve(connection: &Connection, server: &mut Server) -> Result<(), Box<dyn Error + Sync + Send>> {
    let mut owed: Vec<String> = Vec::new();
    loop {
        let message = if owed.is_empty() {
            let Ok(message) = connection.receiver.recv() else { return Ok(()) };
            Some(message)
        } else {
            connection.receiver.try_recv().ok()
        };
        let message = match message {
            Some(Message::Notification(n)) if n.method == "textDocument/didChange" => {
                if let Some(uri) = server.change(n.params)
                    && !owed.contains(&uri)
                {
                    owed.push(uri);
                }
                continue;
            }
            // The protocol lets a server ignore a `$/` notification, and this one handles none. A response answers a
            // request, and this server sends none. An editor may send a `$/cancelRequest` after every edit, and
            // nothing it says is worth an analysis.
            Some(Message::Notification(n)) if n.method.starts_with("$/") => continue,
            Some(Message::Response(_)) => continue,
            other => other,
        };
        for uri in owed.drain(..) {
            connection.sender.send(to_message(&server.diagnostics(&uri))?)?;
        }
        match message {
            Some(Message::Request(request)) => {
                if connection.handle_shutdown(&request)? {
                    return Ok(());
                }
                dispatch(connection, server, to_request_object(&request))?;
            }
            Some(Message::Notification(notification)) => {
                dispatch(connection, server, notification_to_request_object(&notification))?;
            }
            Some(Message::Response(_)) | None => {}
        }
    }
}

/// How many messages the reader may hold ahead of the loop. A rendezvous would hold one, and `serve`
/// could then see the change queued behind the one it is taking only if the reader got to it first.
const READ_AHEAD: usize = 64;

/// The connection over stdin and stdout, and its reader and writer threads.
///
/// The way out is a rendezvous, as `Connection::stdio` builds it, and the way in is bounded, so a
/// client that stops reading still stops this server reading. A frame `decode` refuses is answered
/// from the reader thread, which is why both threads take the stdout lock for one frame at a time.
fn stdio() -> (Connection, JoinHandle<io::Result<()>>, JoinHandle<io::Result<()>>) {
    let (to_main, receiver) = bounded::<Message>(READ_AHEAD);
    let (sender, from_main) = bounded::<Message>(0);
    let reader = thread::spawn(move || {
        let mut stdin = io::stdin().lock();
        while let Some(body) = read_frame(&mut stdin)? {
            match decode(&body) {
                Ok(Some(message)) => {
                    let is_exit = matches!(&message, Message::Notification(n) if n.method == "exit");
                    to_main.send(message).map_err(io::Error::other)?;
                    if is_exit {
                        break;
                    }
                }
                Ok(None) => {}
                Err(refusal) => write_frame(&mut io::stdout().lock(), &serde_json::to_string(&refusal)?)?,
            }
        }
        Ok(())
    });
    let writer = thread::spawn(move || from_main.into_iter().try_for_each(|m| m.write(&mut io::stdout().lock())));
    (Connection { sender, receiver }, reader, writer)
}

fn invalid_data(error: impl Into<Box<dyn Error + Send + Sync>>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, error)
}

/// The body of the next frame, or `None` at the end of the input.
///
/// A header this cannot read is an error and ends the session, since nothing then says where the
/// next frame starts. A body is returned whatever it holds: its length is known, so `decode` can
/// refuse it and the frame after it still reads.
fn read_frame(input: &mut impl BufRead) -> io::Result<Option<Vec<u8>>> {
    let mut size = None;
    let mut line = String::new();
    loop {
        line.clear();
        if input.read_line(&mut line)? == 0 {
            return Ok(None);
        }
        let Some(header) = line.strip_suffix("\r\n") else {
            return Err(invalid_data(format!("malformed header: {line:?}")));
        };
        if header.is_empty() {
            break;
        }
        let Some((name, value)) = header.split_once(": ") else {
            return Err(invalid_data(format!("malformed header: {header:?}")));
        };
        if name.eq_ignore_ascii_case("Content-Length") {
            size = Some(value.parse::<u64>().map_err(invalid_data)?);
        }
    }
    let size = size.ok_or_else(|| invalid_data("no Content-Length"))?;
    // `take`, not a buffer of `size` bytes filled: a length no input backs must not be allocated.
    let mut body = Vec::new();
    input.take(size).read_to_end(&mut body)?;
    if u64::try_from(body.len()).is_ok_and(|read| read < size) {
        return Err(io::Error::new(io::ErrorKind::UnexpectedEof, "the input ended inside a frame"));
    }
    Ok(Some(body))
}

fn write_frame(out: &mut impl Write, body: &str) -> io::Result<()> {
    write!(out, "Content-Length: {}\r\n\r\n{body}", body.len())?;
    out.flush()
}

fn refuse(id: Id, code: ErrorCodes, message: impl Into<String>) -> ResponseObject {
    ResponseObject::from_error(id, gen_lsp_types::json_rpc::Error { code, message: message.into(), data: None })
}

/// The notifications this server acts on: the ones `Server::handle` has an arm for, and `initialized` and `exit`,
/// which the transport reads.
const HANDLED: [&str; 6] = [
    "initialized",
    "textDocument/didOpen",
    "textDocument/didChange",
    "textDocument/didClose",
    "workspace/didChangeConfiguration",
    "exit",
];

/// One frame's body as the message it carries, or the error that answers it.
///
/// `Ok(None)` is a malformed response: this server sends no request, so there is nothing a response answers,
/// and replying to one would invite a reply back. The error carries the frame's own id when that is
/// a string or an integer, and `null` otherwise, as JSON-RPC answers an id it could not read.
///
/// **A REQUEST'S ID IS CHECKED HERE BECAUSE `Message` DOES NOT CHECK IT.** It is an untagged enum,
/// so a call whose id `RequestId` cannot hold, `5.5` or `null` or one past 32 bits, deserializes as
/// a notification, and a client that sent a request then waits for an answer nothing sends. A null id on one of
/// `HANDLED` is the exception: JSON-RPC 1.0 writes a notification so, and nobody waits for an answer to one.
fn decode(body: &[u8]) -> Result<Option<Message>, ResponseObject> {
    let value: serde_json::Value = serde_json::from_slice(body)
        .map_err(|e| refuse(Id::Null, ErrorCodes::ParseError, format!("the message is not JSON: {e}")))?;
    let Some(object) = value.as_object() else {
        return Err(refuse(Id::Null, ErrorCodes::InvalidRequest, "the message is not a JSON object"));
    };
    let handled = object.get("method").is_some_and(|method| HANDLED.iter().any(|name| method == name));
    let id = object
        .get("id")
        .filter(|id| !(handled && id.is_null()))
        .map(|id| serde_json::from_value::<Id>(id.clone()).unwrap_or(Id::Null));
    let invalid = |message: &str| refuse(id.clone().unwrap_or(Id::Null), ErrorCodes::InvalidRequest, message);
    match object.get("method") {
        None if object.contains_key("result") || object.contains_key("error") => {
            Ok(serde_json::from_value(value).ok().map(Message::Response))
        }
        None => Err(invalid("the message names no method")),
        Some(method) if !method.is_string() => Err(invalid("the method is not a string")),
        Some(_) if id.is_some() => serde_json::from_value(value)
            .map(|request| Some(Message::Request(request)))
            .map_err(|_| invalid("a request's id is a string or a 32-bit integer")),
        Some(_) => serde_json::from_value(value)
            .map(|notification| Some(Message::Notification(notification)))
            .map_err(|_| invalid("the notification is malformed")),
    }
}

/// An `lsp-server` request as the JSON-RPC envelope the handler speaks.
///
/// Both sides are plain serde types over the same wire shape, so the translation is a round trip
/// through `serde_json::Value` rather than a field-by-field copy that could drift from either.
fn to_request_object(request: &Request) -> gen_lsp_types::json_rpc::RequestObject {
    serde_json::from_value(serde_json::json!({
        "jsonrpc": "2.0",
        "id": request.id,
        "method": request.method,
        "params": request.params,
    }))
    .unwrap_or_else(|_| unreachable!("a Request always forms a valid RequestObject"))
}

/// An `lsp-server` notification as the JSON-RPC envelope the handler speaks. See
/// [`to_request_object`]: same round trip, minus the `id` a notification never carries.
fn notification_to_request_object(n: &Notification) -> gen_lsp_types::json_rpc::RequestObject {
    serde_json::from_value(serde_json::json!({
        "jsonrpc": "2.0",
        "method": n.method,
        "params": n.params,
    }))
    .unwrap_or_else(|_| unreachable!("a Notification always forms a valid RequestObject"))
}

/// Hand one envelope to the handler and write back everything it returns.
fn dispatch(
    connection: &Connection,
    server: &mut Server,
    object: gen_lsp_types::json_rpc::RequestObject,
) -> Result<(), Box<dyn Error + Sync + Send>> {
    for out in server.handle(object) {
        connection.sender.send(to_message(&out)?)?;
    }
    Ok(())
}

/// One handler-side outgoing message as the `lsp-server` message it is written to stdout as.
fn to_message(out: &Outgoing) -> Result<Message, Box<dyn Error + Sync + Send>> {
    Ok(match out {
        Outgoing::Response(r) => Message::Response(serde_json::from_value::<Response>(serde_json::to_value(r)?)?),
        Outgoing::Notification(n) => Message::Notification(Notification {
            method: n.method().to_string(),
            params: n.params().cloned().unwrap_or(serde_json::Value::Null),
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    /// Clean, and with one error: a second `tapes` line.
    const CLEAN: &str = "tapes 1\nstart q0\nstate q0: accept\n";
    const BROKEN: &str = "tapes 1\ntapes 2\nstart q0\nstate q0: accept\n";

    fn note(method: &str, params: serde_json::Value) -> Message {
        Message::Notification(Notification { method: method.to_string(), params })
    }

    fn open(uri: &str) -> Message {
        let document = json!({ "uri": uri, "languageId": "redextape_tm", "version": 1, "text": CLEAN });
        note("textDocument/didOpen", json!({ "textDocument": document }))
    }

    fn change(uri: &str, version: i32, changes: &serde_json::Value) -> Message {
        let params = json!({ "textDocument": { "uri": uri, "version": version }, "contentChanges": changes });
        note("textDocument/didChange", params)
    }

    /// Runs `serve` over `queued`, all of it waiting before the loop starts, and lists what was written:
    /// a publish as its URI, version and number of diagnostics, a response as its id.
    fn served(queued: Vec<Message>) -> Vec<String> {
        let (connection, client) = Connection::memory();
        let Connection { sender, receiver } = client;
        for message in queued {
            sender.send(message).unwrap();
        }
        drop(sender);
        serve(&connection, &mut Server::new()).unwrap();
        drop(connection);
        receiver
            .iter()
            .map(|message| match message {
                Message::Notification(n) => {
                    let found = n.params["diagnostics"].as_array().unwrap().len();
                    format!("{} v{} {found}", n.params["uri"].as_str().unwrap(), n.params["version"])
                }
                Message::Response(r) => format!("response {}", r.id),
                Message::Request(r) => panic!("the server asks nothing: {r:?}"),
            })
            .collect()
    }

    #[test]
    fn queued_changes_publish_once_for_the_newest_text_before_anything_else_is_answered() {
        let whole = |text: &str| json!([{ "text": text }]);
        let partial = json!([{ "range": { "start": { "line": 0, "character": 0 }, "end": { "line": 0, "character": 0 } }, "text": "x" }]);
        let written = served(vec![
            open("file:///a.tm"),
            open("file:///b.tm"),
            change("file:///a.tm", 2, &whole(BROKEN)),
            change("file:///a.tm", 3, &whole(CLEAN)),
            change("file:///b.tm", 2, &whole(BROKEN)),
            // A change this server does not take owes nothing, and does not cancel what is owed.
            change("file:///a.tm", 4, &partial),
            change("file:///a.tm", 5, &whole(BROKEN)),
            Message::Request(Request { id: 7.into(), method: "textDocument/rename".to_string(), params: json!({}) }),
            change("file:///b.tm", 3, &whole(CLEAN)),
            note("textDocument/didClose", json!({ "textDocument": { "uri": "file:///b.tm" } })),
            change("file:///a.tm", 6, &whole(CLEAN)),
        ]);
        assert_eq!(
            written,
            [
                "file:///a.tm v1 0",
                "file:///b.tm v1 0",
                // One publish for each document, of its newest text, and before the request's answer.
                "file:///a.tm v5 1",
                "file:///b.tm v2 1",
                "response 7",
                // A close publishes an empty list with no version, after what was owed for the text it closes.
                "file:///b.tm v3 0",
                "file:///b.tm vnull 0",
                // The last change is published when the input ends with it still owed.
                "file:///a.tm v6 0",
            ]
        );
    }

    /// Neither a `$/` notification nor a response reads a document, so the edits on both sides of one are one run.
    /// Every other message ends it, one this server does nothing with and a `$/` request included.
    #[test]
    fn a_cancel_or_a_response_between_changes_does_not_end_the_run() {
        let edit = |version, text: &str| change("file:///a.tm", version, &json!([{ "text": text }]));
        let written = served(vec![
            open("file:///a.tm"),
            edit(2, BROKEN),
            note("$/cancelRequest", json!({ "id": 1 })),
            edit(3, CLEAN),
            Message::Response(Response::new_ok(1.into(), json!(null))),
            edit(4, BROKEN),
            note("textDocument/didSave", json!({ "textDocument": { "uri": "file:///a.tm" } })),
            edit(5, CLEAN),
            Message::Request(Request { id: 8.into(), method: "$/ask".to_string(), params: json!({}) }),
            edit(6, BROKEN),
            note("$/setTrace", json!({ "value": "off" })),
            edit(7, CLEAN),
        ]);
        assert_eq!(
            written,
            ["file:///a.tm v1 0", "file:///a.tm v4 1", "file:///a.tm v5 0", "response 8", "file:///a.tm v7 0"]
        );
    }
}
