//! The tests that spawn the binary.
//!
//! Everything else in this crate calls `Server::handle` directly, which is what holds the
//! workspace coverage gate — no process, no stdio, no timing. That is also exactly why this file
//! has to exist: a handler test cannot see the framing, the handshake or the write loop, and all
//! three are in `main.rs`. A server whose `Content-Length` header was wrong would pass every other
//! test in this crate and hang the editor.

// The exemption in `clippy.toml` for `unwrap`/`expect`/`panic` reaches code lexically inside a
// `#[test]` function or a `#[cfg(test)]` module; `send` and `recv` below are free functions in an
// integration-test binary, in neither, so the allow is restated here at file scope.
#![allow(clippy::unwrap_used, clippy::expect_used, clippy::panic, clippy::pedantic)]

use std::io::{BufRead, BufReader, Read, Write};
use std::process::{Child, ChildStdin, ChildStdout, Command, Stdio};

/// Write one LSP message: the `Content-Length` header, a blank line, then the JSON.
fn send(stdin: &mut ChildStdin, msg: &serde_json::Value) {
    let body = serde_json::to_string(msg).expect("serializable");
    write!(stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).expect("write");
    stdin.flush().expect("flush");
}

/// Read one LSP message back, framing and all.
fn recv(out: &mut BufReader<ChildStdout>) -> serde_json::Value {
    let mut len = None;
    loop {
        let mut line = String::new();
        let n = out.read_line(&mut line).expect("read header");
        assert_ne!(n, 0, "the server closed its stdout mid-header");
        let line = line.trim_end();
        if line.is_empty() {
            break;
        }
        if let Some(v) = line.strip_prefix("Content-Length: ") {
            len = Some(v.parse::<usize>().expect("a numeric Content-Length"));
        }
    }
    let len = len.expect("every message carries a Content-Length");
    let mut body = vec![0u8; len];
    out.read_exact(&mut body).expect("read body");
    serde_json::from_slice(&body).expect("a JSON body")
}

/// The server, running, and the two ends this process holds.
fn spawn() -> (Child, ChildStdin, BufReader<ChildStdout>) {
    let mut child: Child = Command::new(env!("CARGO_BIN_EXE_redextape-lsp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("the binary is built by the test harness");
    let stdin = child.stdin.take().expect("piped");
    let stdout = BufReader::new(child.stdout.take().expect("piped"));
    (child, stdin, stdout)
}

#[test]
fn server_binary_speaks_the_protocol() {
    let (mut child, mut stdin, mut stdout) = spawn();

    send(
        &mut stdin,
        &serde_json::json!({
            "jsonrpc": "2.0", "id": 1, "method": "initialize",
            "params": { "capabilities": { "general": { "positionEncodings": ["utf-8"] } } }
        }),
    );
    let reply = recv(&mut stdout);
    assert_eq!(reply["id"], 1);
    assert_eq!(reply["result"]["capabilities"]["positionEncoding"], "utf-8");
    assert_eq!(reply["result"]["capabilities"]["documentFormattingProvider"], true);
    // The capability an editor dispatches `vim.lsp.buf.definition` off. A handler test sees this
    // field on an `InitializeResult`; only here is it the JSON a client actually reads.
    assert_eq!(reply["result"]["capabilities"]["definitionProvider"], true);

    send(
        &mut stdin,
        &serde_json::json!({
            "jsonrpc": "2.0", "method": "initialized", "params": {}
        }),
    );

    // The second line is the duplicate, so a diagnostic reported at 0:0 would be visibly wrong.
    send(
        &mut stdin,
        &serde_json::json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": { "textDocument": {
                "uri": "file:///a.tm", "languageId": "redextape_tm", "version": 1,
                // `TM_DUP`, as in the tests in `src/lib.rs`: one error, on line 1.
                "text": "tapes 1\ntapes 2\nstart q0\nstate q0: accept\n"
            }}
        }),
    );
    let note = recv(&mut stdout);
    assert_eq!(note["method"], "textDocument/publishDiagnostics");
    assert_eq!(note["params"]["uri"], "file:///a.tm");
    let diags = note["params"]["diagnostics"].as_array().expect("an array");
    assert_eq!(diags.len(), 1, "expected the duplicate-tapes error: {diags:?}");
    assert_eq!(diags[0]["range"]["start"]["line"], 1);
    let message = diags[0]["message"].as_str().expect("a message string");
    assert!(message.contains("duplicate") && message.contains("tapes"), "not the duplicate-tapes error: {message}");

    // An ordinary, id-bearing request that goes through the main loop's `dispatch` arm and
    // `to_message`'s `Outgoing::Response` arm — the path `initialize` and `shutdown` both bypass.
    // A second document, clean and with comments, so formatting it returns real edits rather than
    // a `null` that would round-trip even if the response path silently dropped the payload.
    send(
        &mut stdin,
        &serde_json::json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": { "textDocument": {
                "uri": "file:///b.tm", "languageId": "redextape_tm", "version": 1,
                "text": "; a machine\ntapes 1\nstart q0\n\nstate q0:\n  [a] -> write [b], move [R], goto q1 ; and a trailing one\nstate q1: accept\n"
            }}
        }),
    );
    let note = recv(&mut stdout);
    assert_eq!(note["method"], "textDocument/publishDiagnostics");
    assert_eq!(note["params"]["uri"], "file:///b.tm");
    assert_eq!(note["params"]["diagnostics"].as_array().expect("an array").len(), 0, "this fixture parses clean");

    send(
        &mut stdin,
        &serde_json::json!({
            "jsonrpc": "2.0", "id": 3, "method": "textDocument/formatting",
            "params": {
                "textDocument": { "uri": "file:///b.tm" },
                "options": { "tabSize": 2, "insertSpaces": true }
            }
        }),
    );
    let reply = recv(&mut stdout);
    assert_eq!(reply["id"], 3);
    assert!(reply.get("error").is_none(), "formatting a clean file must not error: {reply:?}");
    let edits = reply["result"].as_array().expect("a success response carrying an edit array");
    assert_eq!(edits.len(), 1, "FULL sync, so formatting is one whole-document edit: {edits:?}");
    let new_text = edits[0]["newText"].as_str().expect("a newText string");
    assert!(new_text.contains("; a machine"), "own-line comment lost:\n{new_text}");
    assert!(new_text.contains("; and a trailing one"), "trailing comment lost:\n{new_text}");

    // NAVIGATION OVER THE WIRE. The handler tests call `Server::handle` directly and cannot see
    // that a `Location` survives the framing and the write loop, or that a request answered after
    // three `didOpen` notifications on one connection still reads the document it names — this is
    // the third document opened here, and the two before it are the ones a server that had lost
    // track of which URI it was looking at would answer from.
    send(
        &mut stdin,
        &serde_json::json!({
            "jsonrpc": "2.0", "method": "textDocument/didOpen",
            "params": { "textDocument": {
                "uri": "file:///nav.tm", "languageId": "redextape_tm", "version": 1,
                // NAV_TM from the handler tests: `goto scan` on line 3 is a reference, `state scan:`
                // on line 2 is its definition, and `start scan` on line 1 is the decoy — a plain
                // string search for `scan` finds that one first.
                "text": "tapes 1\nstart scan\nstate scan:\n  [1] -> write [*], move [R], goto scan\n  [*] -> write [1], move [S], goto halt\nstate halt: accept\n"
            }}
        }),
    );
    let note = recv(&mut stdout);
    assert_eq!(note["method"], "textDocument/publishDiagnostics");
    assert_eq!(note["params"]["uri"], "file:///nav.tm");
    assert_eq!(note["params"]["diagnostics"].as_array().expect("an array").len(), 0, "this fixture parses clean");

    send(
        &mut stdin,
        &serde_json::json!({
            "jsonrpc": "2.0", "id": 10, "method": "textDocument/definition",
            "params": {
                "textDocument": { "uri": "file:///nav.tm" },
                // The `s` of the `scan` in `goto scan`.
                "position": { "line": 3, "character": 35 }
            }
        }),
    );
    let reply = recv(&mut stdout);
    assert_eq!(reply["id"], 10);
    assert!(reply.get("error").is_none(), "definition on a goto must not error: {reply:?}");
    // A single `Location`, not an array and not a `LocationLink`: the response type is untagged, so
    // the shape a client sees is decided by serialization rather than by the handler.
    assert_eq!(reply["result"]["uri"], "file:///nav.tm");
    assert_eq!(reply["result"]["range"]["start"]["line"], 2);
    assert_eq!(reply["result"]["range"]["start"]["character"], 6);
    assert_eq!(reply["result"]["range"]["end"]["line"], 2);
    assert_eq!(reply["result"]["range"]["end"]["character"], 10);

    send(&mut stdin, &serde_json::json!({ "jsonrpc": "2.0", "id": 2, "method": "shutdown" }));
    let reply = recv(&mut stdout);
    assert_eq!(reply["id"], 2);

    send(&mut stdin, &serde_json::json!({ "jsonrpc": "2.0", "method": "exit" }));
    drop(stdin);

    let status = child.wait().expect("the server exits after `exit`");
    assert!(status.success(), "the server exited with {status}");
}

/// `1 + 2` as the symbolic machine's file, with one space before its comment where the printer writes two.
const SYMBOLIC: &str = "\
version 3
encoding symbolic
reg-tapes 3
arithmetic nat 64-bit saturating, int 64-bit checked, division by 0 checked
result Int
tapes rr r0 r1 pairs boxes work stack heap box
start pc0

state pc0:
  -> r0 := 1, goto pc1
state pc1:
  -> r1 := 2, goto pc2 ; the second number
state pc2:
  -> rr := r0 +i r1, goto pc3
  -> goto overflow
state pc3:
  -> goto halt
state halt: accept
state overflow:
";

/// Sends one request and returns its result, for a request nothing is wrong with. Each is answered before the
/// next is sent, so they can share an id.
fn ask(
    stdin: &mut ChildStdin,
    stdout: &mut BufReader<ChildStdout>,
    method: &str,
    params: &serde_json::Value,
) -> serde_json::Value {
    send(stdin, &serde_json::json!({ "jsonrpc": "2.0", "id": 1, "method": method, "params": params }));
    let reply = recv(stdout);
    assert_eq!(reply["id"], 1, "{method}: {reply:?}");
    assert!(reply.get("error").is_none(), "{method}: {reply:?}");
    reply["result"].clone()
}

/// Sends one notification that opens or changes a file, and returns the diagnostics published for it.
fn diagnostics_after(
    stdin: &mut ChildStdin,
    stdout: &mut BufReader<ChildStdout>,
    method: &str,
    params: &serde_json::Value,
) -> serde_json::Value {
    send(stdin, &serde_json::json!({ "jsonrpc": "2.0", "method": method, "params": params }));
    let note = recv(stdout);
    assert_eq!(note["method"], "textDocument/publishDiagnostics", "{method}: {note:?}");
    note["params"]["diagnostics"].clone()
}

/// The range from byte `from` to byte `to` of a line, both counted from 0.
fn on_line(line: usize, from: usize, to: usize) -> serde_json::Value {
    serde_json::json!({ "start": { "line": line, "character": from }, "end": { "line": line, "character": to } })
}

/// A symbolic machine's file gets what a char machine's does. It opens with a mistake in it, a missing comma, so
/// everything but formatting is asked of a file that holds no machine.
#[test]
fn a_symbolic_tm_file_is_served_as_a_char_one_is() {
    let (mut child, mut stdin, mut stdout) = spawn();
    let (to, from) = (&mut stdin, &mut stdout);
    let capabilities = serde_json::json!({ "capabilities": {
        "general": { "positionEncodings": ["utf-8"] },
        "textDocument": { "documentSymbol": { "hierarchicalDocumentSymbolSupport": true } }
    } });
    ask(to, from, "initialize", &capabilities);
    send(to, &serde_json::json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }));

    let file = serde_json::json!({ "uri": "file:///symbolic.tm" });
    let broken = SYMBOLIC.replace("r1 := 2, goto", "r1 := 2 goto");
    assert_ne!(broken, SYMBOLIC);
    let opened = serde_json::json!({ "textDocument": {
        "uri": "file:///symbolic.tm", "languageId": "redextape_tm", "version": 1, "text": broken
    } });
    let found = diagnostics_after(to, from, "textDocument/didOpen", &opened);
    let found = found.as_array().expect("an array");
    assert_eq!(found.len(), 1, "one mistake: {found:?}");
    assert_eq!(found[0]["message"], "expected `,`");
    assert_eq!(found[0]["range"], on_line(11, 0, "  -> r1 := 2 goto pc2 ; the second number".len()));

    // The `r1` of `-> rr := r0 +i r1, goto pc3`.
    let at = serde_json::json!({ "textDocument": file, "position": { "line": 13, "character": 17 } });
    let hover = ask(to, from, "textDocument/hover", &at);
    assert_eq!(hover["contents"]["value"], "rule → pc3\nalways\nwrites `rr := r0 +i r1`\nthen goes to `pc3`");
    assert_eq!(hover["range"], on_line(13, 0, "  -> rr := r0 +i r1, goto pc3".len()));

    // The `pc2` of the line with the mistake.
    let at = serde_json::json!({ "textDocument": file, "position": { "line": 11, "character": 19 } });
    let definition = ask(to, from, "textDocument/definition", &at);
    assert_eq!(definition["range"], on_line(12, 6, 9));

    let outline = ask(to, from, "textDocument/documentSymbol", &serde_json::json!({ "textDocument": file }));
    let listed: Vec<(&str, u64)> = outline
        .as_array()
        .expect("an array")
        .iter()
        .map(|s| (s["name"].as_str().unwrap(), s["selectionRange"]["start"]["line"].as_u64().unwrap()))
        .collect();
    assert_eq!(listed, [("pc0", 8), ("pc1", 10), ("pc2", 12), ("pc3", 15), ("halt", 17), ("overflow", 18)]);

    let fixed = serde_json::json!({
        "textDocument": { "uri": "file:///symbolic.tm", "version": 2 }, "contentChanges": [{ "text": SYMBOLIC }]
    });
    assert_eq!(diagnostics_after(to, from, "textDocument/didChange", &fixed), serde_json::json!([]));
    let options = serde_json::json!({ "textDocument": file, "options": { "tabSize": 2, "insertSpaces": true } });
    let edits = ask(to, from, "textDocument/formatting", &options);
    assert_eq!(edits.as_array().map(Vec::len), Some(1), "one edit for the whole file: {edits:?}");
    assert_eq!(edits[0]["newText"], SYMBOLIC.replace(" ; the second", "  ; the second"));

    ask(to, from, "shutdown", &serde_json::Value::Null);
    send(to, &serde_json::json!({ "jsonrpc": "2.0", "method": "exit" }));
    drop(stdin);
    assert!(child.wait().expect("the server exits after `exit`").success());
}
