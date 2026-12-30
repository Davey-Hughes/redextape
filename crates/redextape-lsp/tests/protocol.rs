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
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitStatus, Stdio};
use std::sync::{Arc, Mutex, mpsc};
use std::thread;
use std::time::Duration;

/// Write one LSP message: the `Content-Length` header, a blank line, then the JSON.
#[track_caller]
fn send(stdin: &mut ChildStdin, msg: &serde_json::Value) {
    let body = serde_json::to_string(msg).expect("serializable");
    write!(stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).expect("write");
    stdin.flush().expect("flush");
}

/// Read one LSP message back, framing and all.
#[track_caller]
fn recv(out: &mut BufReader<ChildStdout>) -> serde_json::Value {
    let mut len = None;
    loop {
        let mut line = String::new();
        let n = out.read_line(&mut line).expect("read header");
        assert_ne!(n, 0, "the server closed its stdout, or was killed after {LIMIT:?}, with a message still due");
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

/// How long a server may run before it is killed. A server that leaves an answer out, or stops reading, blocks its
/// test in a read or a write that nothing else ends. A bound on a hang and not on speed, so it is far above what
/// any test here needs on a slow machine.
const LIMIT: Duration = Duration::from_secs(120);

/// A running server, killed at `LIMIT`.
struct Running {
    child: Arc<Mutex<Child>>,
    /// Dropped with this, which ends the watchdog.
    _watched: mpsc::Sender<()>,
}

impl Running {
    /// Waits for the server to end by itself, or to be killed. It asks again and again rather than block in
    /// `Child::wait`, which would hold the child the watchdog has to kill.
    fn wait(&self) -> ExitStatus {
        loop {
            if let Some(status) = self.child.lock().unwrap().try_wait().expect("the server is this process's child") {
                return status;
            }
            thread::sleep(Duration::from_millis(5));
        }
    }

    /// Everything the server writes to stderr until it ends.
    fn stderr(&self) -> String {
        // Taken in a statement of its own, so that the lock is free for the watchdog during the read.
        let stderr = self.child.lock().unwrap().stderr.take();
        let mut text = String::new();
        stderr.expect("piped").read_to_string(&mut text).expect("UTF-8");
        text
    }
}

/// The server, running, and the two ends this process holds.
fn spawn() -> (Running, ChildStdin, BufReader<ChildStdout>) {
    let mut child: Child = Command::new(env!("CARGO_BIN_EXE_redextape-lsp"))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .expect("the binary is built by the test harness");
    let stdin = child.stdin.take().expect("piped");
    let stdout = BufReader::new(child.stdout.take().expect("piped"));
    let child = Arc::new(Mutex::new(child));
    let (watched, ended) = mpsc::channel::<()>();
    let late = Arc::clone(&child);
    thread::spawn(move || {
        if ended.recv_timeout(LIMIT) == Err(mpsc::RecvTimeoutError::Timeout) {
            late.lock().unwrap().kill().expect("the server is this process's child");
        }
    });
    (Running { child, _watched: watched }, stdin, stdout)
}

#[test]
fn server_binary_speaks_the_protocol() {
    let (child, mut stdin, mut stdout) = spawn();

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

    let status = child.wait();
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
#[track_caller]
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
#[track_caller]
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
/// everything but formatting and a rename is asked of a file that holds no machine.
#[test]
fn a_symbolic_tm_file_is_served_as_a_char_one_is() {
    let (child, mut stdin, mut stdout) = spawn();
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

    // The `pc2` of the line that had the mistake, at its `goto` and at its `state` line.
    let at = serde_json::json!({
        "textDocument": file, "position": { "line": 11, "character": 19 }, "newName": "second"
    });
    let renamed = ask(to, from, "textDocument/rename", &at);
    let edit = |range| serde_json::json!({ "range": range, "newText": "second" });
    assert_eq!(
        renamed["changes"]["file:///symbolic.tm"],
        serde_json::json!([edit(on_line(11, 19, 22)), edit(on_line(12, 6, 9))])
    );
    // No form of a machine is completed.
    assert_eq!(ask(to, from, "textDocument/completion", &at), serde_json::Value::Null);

    ask(to, from, "shutdown", &serde_json::Value::Null);
    send(to, &serde_json::json!({ "jsonrpc": "2.0", "method": "exit" }));
    drop(stdin);
    assert!(child.wait().success());
}

/// Writes one frame around `body`, whatever it holds.
#[track_caller]
fn send_raw(stdin: &mut ChildStdin, body: &str) {
    write!(stdin, "Content-Length: {}\r\n\r\n{body}", body.len()).expect("write");
    stdin.flush().expect("flush");
}

/// The version the next publish names, and how many diagnostics it has.
#[track_caller]
fn published(from: &mut BufReader<ChildStdout>) -> (Option<u64>, usize) {
    let note = recv(from);
    assert_eq!(note["method"], "textDocument/publishDiagnostics", "{note:?}");
    (note["params"]["version"].as_u64(), note["params"]["diagnostics"].as_array().expect("an array").len())
}

/// A machine whose `goto scan`, on line 3, names the `scan` that line 2 declares.
const NAV_TM: &str = "tapes 1\nstart scan\nstate scan:\n  [1] -> write [*], move [R], goto scan\n  [*] -> write [1], move [S], goto halt\nstate halt: accept\n";

/// Asks where the `scan` of `goto scan` is defined, which only a server still holding `NAV_TM` can say.
#[track_caller]
fn the_document_is_still_served(stdin: &mut ChildStdin, stdout: &mut BufReader<ChildStdout>, after: &str) {
    let at =
        serde_json::json!({ "textDocument": { "uri": "file:///nav.tm" }, "position": { "line": 3, "character": 35 } });
    send(stdin, &serde_json::json!({ "jsonrpc": "2.0", "id": 77, "method": "textDocument/definition", "params": at }));
    let reply = recv(stdout);
    assert_eq!(reply["id"], 77, "after {after:?}: {reply:?}");
    assert_eq!(reply["result"]["range"], on_line(2, 6, 10), "after {after:?}: {reply:?}");
}

/// A frame that holds no message is answered with a JSON-RPC error, and the session and its documents go on. So
/// is a request whose id is none the protocol allows, which was read as a notification and never answered.
#[test]
fn a_frame_that_is_no_message_is_answered_with_an_error_and_the_session_goes_on() {
    let (child, mut stdin, mut stdout) = spawn();
    let (to, from) = (&mut stdin, &mut stdout);

    // Before the handshake too: the frame is refused and `initialize` is still answered.
    send_raw(to, "{not json");
    let reply = recv(from);
    assert_eq!((&reply["error"]["code"], &reply["id"]), (&serde_json::json!(-32700), &serde_json::Value::Null));

    ask(
        to,
        from,
        "initialize",
        &serde_json::json!({ "capabilities": { "general": { "positionEncodings": ["utf-8"] } } }),
    );
    send(to, &serde_json::json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }));
    let opened = serde_json::json!({ "textDocument": {
        "uri": "file:///nav.tm", "languageId": "redextape_tm", "version": 1, "text": NAV_TM
    } });
    assert_eq!(diagnostics_after(to, from, "textDocument/didOpen", &opened), serde_json::json!([]));
    the_document_is_still_served(to, from, "didOpen");

    let null = serde_json::Value::Null;
    let hover = |id: &str| format!(r#"{{"jsonrpc":"2.0","id":{id},"method":"textDocument/hover","params":{{}}}}"#);
    let refused: [(String, i64, serde_json::Value); 15] = [
        ("{not json".to_string(), -32700, null.clone()),
        (String::new(), -32700, null.clone()),
        ("\u{0}\u{1}".to_string(), -32700, null.clone()),
        ("5".to_string(), -32600, null.clone()),
        ("null".to_string(), -32600, null.clone()),
        (format!("[{}]", hover("5")), -32600, null.clone()),
        (r#"{"jsonrpc":"2.0","id":5}"#.to_string(), -32600, serde_json::json!(5)),
        (r#"{"jsonrpc":"2.0","id":"five","method":7,"params":{}}"#.to_string(), -32600, serde_json::json!("five")),
        (r#"{"jsonrpc":"2.0","method":7}"#.to_string(), -32600, null.clone()),
        (hover("5.5"), -32600, null.clone()),
        (hover("null"), -32600, null.clone()),
        // A notification, but none this server acts on, so nothing says it was meant as one.
        (r#"{"jsonrpc":"2.0","id":null,"method":"$/cancelRequest","params":{"id":1}}"#.to_string(), -32600, null.clone()),
        // Only a null id is read as none. This close has one no answer can carry, so it is refused and closes nothing.
        (
            r#"{"jsonrpc":"2.0","id":5.5,"method":"textDocument/didClose","params":{"textDocument":{"uri":"file:///nav.tm"}}}"#.to_string(),
            -32600,
            null.clone(),
        ),
        (hover(r#"{"a":1}"#), -32600, null.clone()),
        // Past 32 bits, so not an id the protocol allows, but one the answer can still carry.
        (hover("4294967296"), -32600, serde_json::json!(4_294_967_296_i64)),
    ];
    for (body, code, id) in &refused {
        send_raw(to, body);
        let reply = recv(from);
        assert_eq!(reply["jsonrpc"], "2.0", "{body:?}: {reply:?}");
        assert_eq!(reply["error"]["code"], *code, "{body:?}: {reply:?}");
        assert!(reply["error"]["message"].is_string() && reply.get("result").is_none(), "{body:?}: {reply:?}");
        assert_eq!(reply["id"], *id, "{body:?}: {reply:?}");
        the_document_is_still_served(to, from, body);
    }

    // A header's name is read in either case, and a header that is not the length is passed over.
    let body = hover("\"lower\"");
    write!(to, "content-type: application/vscode-jsonrpc\r\ncontent-length: {}\r\n\r\n{body}", body.len()).unwrap();
    to.flush().unwrap();
    let reply = recv(from);
    assert_eq!((&reply["id"], &reply["error"]["code"]), (&serde_json::json!("lower"), &serde_json::json!(-32602)));

    // A response answers nothing this server asked, and is not answered: the next reply is the request's.
    for body in
        [r#"{"jsonrpc":"2.0","id":9,"result":null}"#, r#"{"jsonrpc":"2.0","id":null,"error":{"code":1,"message":"x"}}"#]
    {
        send_raw(to, body);
        the_document_is_still_served(to, from, body);
    }

    ask(to, from, "shutdown", &serde_json::Value::Null);
    send(to, &serde_json::json!({ "jsonrpc": "2.0", "method": "exit" }));
    drop(stdin);
    assert!(child.wait().success());
}

/// Edits that arrive while the loop is busy are read all the same, and published once.
///
/// Nothing here is a race. The loop stops at the second answer: the first is more than a pipe holds, and the test
/// reads neither until everything is sent. The last message is more than a pipe holds too, so once it is written
/// the reader has begun on it, which it does only when every edit before it is with the loop.
#[test]
fn edits_that_arrive_while_an_answer_is_written_are_published_once() {
    const MORE_THAN_A_PIPE_HOLDS: usize = 1 << 20;
    let (child, mut stdin, mut stdout) = spawn();
    let (to, from) = (&mut stdin, &mut stdout);
    ask(to, from, "initialize", &serde_json::json!({ "capabilities": {} }));
    send(to, &serde_json::json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }));
    let long = format!("; {}\n{NAV_TM}", "x".repeat(MORE_THAN_A_PIPE_HOLDS));
    let opened = serde_json::json!({ "textDocument": {
        "uri": "file:///nav.tm", "languageId": "redextape_tm", "version": 1, "text": long
    } });
    assert_eq!(diagnostics_after(to, from, "textDocument/didOpen", &opened), serde_json::json!([]));

    let format = serde_json::json!({
        "textDocument": { "uri": "file:///nav.tm" }, "options": { "tabSize": 2, "insertSpaces": true }
    });
    for id in [2, 3] {
        send(
            to,
            &serde_json::json!({ "jsonrpc": "2.0", "id": id, "method": "textDocument/formatting", "params": format }),
        );
    }
    for version in 2..=21 {
        let params = serde_json::json!({
            "textDocument": { "uri": "file:///nav.tm", "version": version }, "contentChanges": [{ "text": NAV_TM }]
        });
        send(to, &serde_json::json!({ "jsonrpc": "2.0", "method": "textDocument/didChange", "params": params }));
    }
    let last = serde_json::json!({ "pad": "x".repeat(MORE_THAN_A_PIPE_HOLDS) });
    send(to, &serde_json::json!({ "jsonrpc": "2.0", "method": "$/pad", "params": last }));

    for id in [2, 3] {
        let answer = recv(from);
        assert_eq!(answer["id"], id);
        let text = answer["result"][0]["newText"].as_str().expect("an edit");
        assert!(text.len() > MORE_THAN_A_PIPE_HOLDS, "the answer fills the pipe");
    }
    let note = recv(from);
    assert_eq!((&note["method"], &note["params"]["version"]), (&"textDocument/publishDiagnostics".into(), &21.into()));
    // The next message is the answer to the next request, so there was one publish and no more.
    ask(to, from, "shutdown", &serde_json::Value::Null);
    send(to, &serde_json::json!({ "jsonrpc": "2.0", "method": "exit" }));
    drop(stdin);
    assert!(child.wait().success());
}

/// JSON-RPC 1.0 writes a notification with a null id, and each one this server acts on is obeyed when it is
/// written so.
#[test]
fn a_notification_the_server_handles_is_obeyed_with_a_null_id() {
    let (child, mut stdin, mut stdout) = spawn();
    let (to, from) = (&mut stdin, &mut stdout);
    let notify = |to: &mut ChildStdin, method: &str, params: serde_json::Value| {
        send(to, &serde_json::json!({ "jsonrpc": "2.0", "id": null, "method": method, "params": params }));
    };

    ask(to, from, "initialize", &serde_json::json!({ "capabilities": {} }));
    notify(to, "initialized", serde_json::json!({}));
    let opened = serde_json::json!({ "textDocument": {
        "uri": "file:///nav.tm", "languageId": "redextape_tm", "version": 1, "text": NAV_TM
    } });
    notify(to, "textDocument/didOpen", opened);
    assert_eq!(published(from), (Some(1), 0));
    let broken = NAV_TM.replacen("tapes 1\n", "tapes 1\ntapes 2\n", 1);
    let changed = serde_json::json!({
        "textDocument": { "uri": "file:///nav.tm", "version": 2 }, "contentChanges": [{ "text": broken }]
    });
    notify(to, "textDocument/didChange", changed);
    assert_eq!(published(from), (Some(2), 1));
    // A new mode publishes every open document again.
    let settings = serde_json::json!({ "settings": { "ml": { "currying": "all-at-once" } } });
    notify(to, "workspace/didChangeConfiguration", settings);
    assert_eq!(published(from), (Some(2), 1));
    notify(to, "textDocument/didClose", serde_json::json!({ "textDocument": { "uri": "file:///nav.tm" } }));
    assert_eq!(published(from), (None, 0));

    ask(to, from, "shutdown", &serde_json::Value::Null);
    notify(to, "exit", serde_json::Value::Null);
    // Before stdin closes, whose end would end the server too.
    assert!(child.wait().success());
}

/// The end of the input ends the server without an error between two frames, and after a whole header line too,
/// where no body is due yet. Inside a body it is an error, and so is a header that does not say where its frame ends.
///
/// Each error is told by its text, since a server that panicked instead would exit with the same status.
#[test]
fn the_end_of_the_input_or_a_header_it_cannot_read_ends_the_server() {
    for (tail, error) in [
        ("", None),
        ("Content-Length: 50\r\n", None),
        ("Content-Length: 50\r\n\r\n{", Some("the input ended inside a frame")),
        // A length nothing could allocate: the body is read as it comes, whatever the header promises.
        ("Content-Length: 18446744073709551615\r\n\r\n{", Some("the input ended inside a frame")),
        ("Content-Length: many\r\n\r\n{}", Some("InvalidDigit")),
        ("Content-Type: text/plain\r\n\r\n{}", Some("no Content-Length")),
        ("Content-Length 2\r\n\r\n{}", Some("malformed header")),
        ("Content-Length: 2\n\n{}", Some("malformed header")),
    ] {
        let (child, mut stdin, mut stdout) = spawn();
        ask(&mut stdin, &mut stdout, "initialize", &serde_json::json!({ "capabilities": {} }));
        send(&mut stdin, &serde_json::json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }));
        stdin.write_all(tail.as_bytes()).expect("write");
        drop(stdin);
        let stderr = child.stderr();
        assert_eq!(child.wait().success(), error.is_none(), "after {tail:?}: {stderr}");
        assert!(stderr.contains(error.unwrap_or_default()), "after {tail:?}: {stderr}");
    }
}

/// Edits written faster than they are analysed are all taken, in order, and whatever is published on the way is
/// for the text its version names, however many of the edits one publish covers.
#[test]
fn queued_edits_are_all_taken_and_each_publish_is_for_the_text_it_names() {
    let (child, mut stdin, mut stdout) = spawn();
    let (to, from) = (&mut stdin, &mut stdout);
    ask(
        to,
        from,
        "initialize",
        &serde_json::json!({ "capabilities": { "general": { "positionEncodings": ["utf-8"] } } }),
    );
    send(to, &serde_json::json!({ "jsonrpc": "2.0", "method": "initialized", "params": {} }));
    let opened = serde_json::json!({ "textDocument": {
        "uri": "file:///nav.tm", "languageId": "redextape_tm", "version": 1, "text": NAV_TM
    } });
    assert_eq!(diagnostics_after(to, from, "textDocument/didOpen", &opened), serde_json::json!([]));

    // Twenty edits in one write: an even version has a second `tapes` line, which is one error, and an odd one none.
    let broken = NAV_TM.replacen("tapes 1\n", "tapes 1\ntapes 2\n", 1);
    let mut frames = Vec::new();
    for version in 2..=21 {
        let text = if version % 2 == 0 { broken.as_str() } else { NAV_TM };
        let body = serde_json::json!({ "jsonrpc": "2.0", "method": "textDocument/didChange", "params": {
            "textDocument": { "uri": "file:///nav.tm", "version": version }, "contentChanges": [{ "text": text }]
        } })
        .to_string();
        write!(frames, "Content-Length: {}\r\n\r\n{body}", body.len()).unwrap();
    }
    to.write_all(&frames).unwrap();
    let at =
        serde_json::json!({ "textDocument": { "uri": "file:///nav.tm" }, "position": { "line": 3, "character": 35 } });
    send(to, &serde_json::json!({ "jsonrpc": "2.0", "id": 77, "method": "textDocument/definition", "params": at }));

    let mut versions = Vec::new();
    let reply = loop {
        let message = recv(from);
        if message.get("id").is_some() {
            break message;
        }
        assert_eq!(message["method"], "textDocument/publishDiagnostics", "{message:?}");
        let version = message["params"]["version"].as_u64().expect("a version");
        let found = message["params"]["diagnostics"].as_array().expect("an array").len();
        assert_eq!(
            found,
            usize::from(version.is_multiple_of(2)),
            "version {version} was published with another text's marks"
        );
        versions.push(version);
    };
    assert!(versions.is_sorted() && versions.len() <= 20, "{versions:?}");
    assert_eq!(versions.last(), Some(&21), "the newest text is published before the request is answered: {versions:?}");
    // And the request reads the last edit's text, where `scan` is declared on line 2.
    assert_eq!((&reply["id"], &reply["result"]["range"]), (&serde_json::json!(77), &on_line(2, 6, 10)));

    ask(to, from, "shutdown", &serde_json::Value::Null);
    send(to, &serde_json::json!({ "jsonrpc": "2.0", "method": "exit" }));
    drop(stdin);
    assert!(child.wait().success());
}
