//! `redextape fmt` — the canonical `print ∘ parse` formatter.
//!
//! Two rules this module exists to keep. **A file that does not parse is never written**, which is
//! `redextape_core::format`'s own contract and the only safe thing to do with source the printer
//! cannot round-trip. And **one bad input does not stop the others**: a repo-wide invocation that
//! aborts on the first broken file is useless, so every input is processed and the exit code reports
//! the worst outcome seen.

use redextape_core::language::Language;

use crate::form::{Form, WriteOnly, source_language};
use crate::input::{Input, write_atomic};
use crate::report::render;

/// What a `fmt` run did.
///
/// **VARIANT ORDER IS LOAD-BEARING.** `Ord` is derived, and a derived `Ord` on a fieldless enum
/// ranks by DECLARATION order — so `a.max(b)` is exactly "the worse of the two" and there is no
/// hand-written rank table to fall out of step with the variants. Declare any new variant in
/// severity position, and see `the_variant_order_is_the_severity_order` below, which pins it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum Outcome {
    /// Every input was already formatted.
    Clean,
    /// At least one file was rewritten, and nothing failed.
    Rewritten,
    /// `--check` only: at least one file would be rewritten.
    WouldChange,
    /// At least one input could not be read, did not parse, or was a kind `fmt` has no printer for.
    Failed,
}

/// Format every input.
///
/// # Errors
///
/// Any `std::io::Error` from writing to `out` or `err`. A failure to read, write or parse an INPUT is
/// not an error here — it is reported and folded into the returned `Outcome`.
// `explicit_width` stays a separate `Option` from `width` so `one` can tell a user's flag from the
// config default it was already collapsed with (see `main.rs`'s own comment on that), and `form` is
// the user's `--form` override, resolved once inside `one` rather than here. Eight plain parameters
// naming eight independent things is the honest shape of that. **An enclosing struct is a taste
// call and not a correctness one**: a struct would carry the same fields under the same names and
// lose nothing.
#[allow(clippy::too_many_arguments)]
pub fn run(
    inputs: &[Input],
    check: bool,
    explicit_width: Option<usize>,
    form: Option<Form>,
    width: usize,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
    color: bool,
) -> std::io::Result<Outcome> {
    let mut worst = Outcome::Clean;
    for input in inputs {
        worst = worst.max(one(input, check, explicit_width, form, width, out, err, color)?);
    }
    Ok(worst)
}

/// A unified diff from `before` to `after`, headed with the real path on both sides.
///
/// Both headers name the file the user passed, never the sibling temporary `write_atomic` uses — the
/// temporary is an implementation detail and a diff header is user-visible.
#[must_use]
pub fn diff(label: &str, before: &str, after: &str) -> String {
    let d = similar::TextDiff::from_lines(before, after);
    d.unified_diff().header(&format!("{label} (before)"), &format!("{label} (after)")).to_string()
}

/// The language `one` formats `input` in, or why it refuses the input before reading it.
///
/// Before the read, for the reason `emit` and `lint` give: read as `.rxt`, a λ term raises a lexer
/// error for every `λ`, which blames the file's content for what is its kind, and a clif, LLVM IR or
/// assembly listing fails to parse the same way. `.tm` and `.rxm` are not refused because `fmt` has a
/// printer for each. rxC and rxML source is refused on the same terms, since formatting is redextape's
/// alone. Both refusals are skipped under `--form`, which overrides the extension they are judged from
/// and reads the file as the form it names.
fn language_to_format(input: &Input, explicit_form: Option<Form>) -> Result<Language, String> {
    if explicit_form.is_some() {
        return Ok(Language::Redextape);
    }
    if let Input::Path(p) = input
        && let Some(written) = WriteOnly::from_extension(p)
    {
        return Err(format!(
            "is {noun}, which `fmt` does not format\n  \
             `fmt` formats `.rxt`, `.tm` and `.rxm` files, and has no printer for {noun}\n  \
             format the program it was emitted from instead",
            noun = written.noun()
        ));
    }
    match source_language(input) {
        Language::Redextape => Ok(Language::Redextape),
        other => Err(format!(
            "is {name} source, which `fmt` does not format\n  \
             `fmt` formats `.rxt`, `.tm` and `.rxm` files, and has no printer for {name} source",
            name = other.label()
        )),
    }
}

// Same shape, same reason as `run`'s own allow above — `one` is `run`'s per-input body and takes
// the identical eight things, one input at a time.
#[allow(clippy::too_many_arguments)]
fn one(
    input: &Input,
    check: bool,
    explicit_width: Option<usize>,
    explicit_form: Option<Form>,
    width: usize,
    out: &mut impl std::io::Write,
    err: &mut impl std::io::Write,
    color: bool,
) -> std::io::Result<Outcome> {
    let label = input.label();
    let language = match language_to_format(input, explicit_form) {
        Ok(language) => language,
        Err(refusal) => {
            writeln!(err, "error: `{label}` {refusal}")?;
            return Ok(Outcome::Failed);
        }
    };
    // Before the read, which would empty a pipe and leave nothing at the path to put back. A directory is left to
    // the read, whose error says what it is.
    if !check
        && let Input::Path(p) = input
        && std::fs::metadata(p).is_ok_and(|meta| !meta.is_file() && !meta.is_dir())
    {
        writeln!(
            err,
            "error: `{label}` is not a regular file, so `fmt` cannot format it in place\n  \
             `fmt --check` reads it and prints what would change, and `fmt -` formats standard input"
        )?;
        return Ok(Outcome::Failed);
    }
    let src = match input.read() {
        Ok(s) => s,
        Err(e) => {
            writeln!(err, "{e}")?;
            return Ok(Outcome::Failed);
        }
    };
    let form = Form::resolve(input, explicit_form, &src);
    // `--width` is a line budget for the `.rxt` pretty-printer. The `.tm` and `.rxm` printers take
    // no width at all — they lay out from their own content — so an explicit `--width` on either is
    // refused rather than silently ignored, the same way `run` refuses `--backend` on them. Keyed on
    // `explicit_width`, never on the effective `width`: `redextape.toml` carries a `fmt.width`, and
    // keying this on the collapsed value would refuse every `.tm`/`.rxm` format on any machine that
    // has a config file.
    if explicit_width.is_some() && form.is_artifact() {
        let noun = match form {
            Form::Tm => "a `.tm` file, which the printer lays out from its own content",
            Form::Rxm => "a `.rxm` file, which the printer lays out from its own content",
            Form::Rxt => unreachable!("is_artifact() is false for Rxt"),
        };
        writeln!(err, "error: `--width` does not apply to {noun}")?;
        return Ok(Outcome::Failed);
    }
    // The `.tm` and `.rxm` printers take no width — they lay out from their own content, which is
    // exactly why an explicit `--width` is refused above rather than threaded through to them.
    let formatted = match form {
        Form::Rxt => match redextape_core::format_in(language, &src, width) {
            Some(Ok(f)) => f,
            Some(Err(ds)) => {
                render(err, &label, &src, &ds, color)?;
                return Ok(Outcome::Failed);
            }
            None => unreachable!("a language with no printer is refused before the read"),
        },
        Form::Tm => {
            let file = redextape_core::tm::parse_tm_file(&src);
            if let Some(f) = file.print() {
                f
            } else {
                render(err, &label, &src, file.diagnostics(), color)?;
                return Ok(Outcome::Failed);
            }
        }
        Form::Rxm => {
            let doc = redextape_core::tm::parse_rxm_full(&src);
            if let Some(f) = redextape_core::tm::print_rxm_doc(&doc) {
                f
            } else {
                render(err, &label, &src, &doc.diagnostics, color)?;
                return Ok(Outcome::Failed);
            }
        }
    };
    match input {
        // `--check` means the same thing on every input: print a unified diff of what would change,
        // write nothing, and say so via the returned `Outcome` — exactly what `cli::Command::Fmt`'s
        // own shipped help text for `check` promises ("Print a diff instead of rewriting; exit 1
        // if anything would change."). Stdin has no path of its own to head the diff with, but
        // `Input::label` already returns the literal `<stdin>` for it, so `diff` below produces
        // `<stdin> (before)` / `<stdin> (after)` headers for free — no special-casing needed here
        // beyond routing to `diff` instead of dumping `formatted` whole.
        Input::Stdin if check => {
            if formatted == src {
                return Ok(Outcome::Clean);
            }
            write!(out, "{}", diff(&label, &src, &formatted))?;
            Ok(Outcome::WouldChange)
        }
        // Without `--check`, stdin has nowhere to be written back to, so it always prints the
        // reformatted source whole — this is what makes `redextape fmt -` usable as a pipeline
        // filter (`tests/fmt_stdin.rs` pins it). This arm is untouched by the `--check` diff
        // behaviour above: plain `fmt -` must keep printing SOURCE, never a diff.
        Input::Stdin => {
            write!(out, "{formatted}")?;
            Ok(Outcome::Clean)
        }
        Input::Path(p) => {
            if formatted == src {
                return Ok(Outcome::Clean);
            }
            if check {
                write!(out, "{}", diff(&label, &src, &formatted))?;
                return Ok(Outcome::WouldChange);
            }
            // Resolve `p` to the real file before writing. `write_atomic` takes its path
            // literally (see its own doc) — handed a symlink, it would rename a fresh file onto the
            // LINK's own name, replacing the link with a plain file and leaving whatever it used to
            // point at unformatted and untouched. Canonicalizing here, at the one call site that
            // needs it, keeps `write_atomic` itself a simple "replace exactly this path" primitive
            // and follows any chain of symlinks down to the real file rustfmt-style tools rewrite.
            // A broken symlink cannot reach this point — `input.read()` above already follows the
            // same link to read `src`, so a missing target has already failed there as `Failed` —
            // but `canonicalize` can still race against a target removed between that read and this
            // write, and reports that the same way every other write failure below does.
            let target = match p.canonicalize() {
                Ok(t) => t,
                Err(e) => {
                    writeln!(err, "cannot write `{label}`: {e}")?;
                    return Ok(Outcome::Failed);
                }
            };
            // A failure here is the target file's problem, not `out`/`err`'s — it must be reported and folded
            // into the outcome like a read or parse failure, not propagated with `?`, or every input after
            // this one is silently skipped. `a_write_failure_on_one_file_does_not_stop_the_others` pins this.
            if let Err(e) = write_atomic(&target, formatted.as_bytes(), false) {
                writeln!(err, "cannot write `{label}`: {e}")?;
                return Ok(Outcome::Failed);
            }
            Ok(Outcome::Rewritten)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use redextape_core::printer::MAX_WIDTH;

    /// `run` with no `--width` flag and no form override, uncoloured: the outcome, then what it wrote
    /// to stdout and to stderr.
    fn run_fmt(inputs: &[Input], check: bool, width: usize) -> (Outcome, Vec<u8>, Vec<u8>) {
        let (mut out, mut err) = (Vec::new(), Vec::new());
        let got = run(inputs, check, None, None, width, &mut out, &mut err, false).unwrap();
        (got, out, err)
    }

    // The two `--check`-on-a-clean-file tests below both ask for "check-clean", and
    // `redextape_test_support::ScratchDir`'s per-call counter is what keeps them from colliding
    // under `cargo test`; `cargo nextest` (one process per test) cannot see that collision.
    //
    // The directory this returns removes itself once the calling test's scope ends, but ONLY if that
    // test passed — see `ScratchDir`'s own doc.
    fn tmpdir(name: &str) -> redextape_test_support::ScratchDir {
        redextape_test_support::ScratchDir::new(&format!("fmt-{name}")).unwrap()
    }

    #[test]
    fn a_file_that_needs_formatting_is_rewritten_in_place() {
        let d = tmpdir("rewrite");
        let p = d.join("a.rxt");
        std::fs::write(&p, "let   x=1;\nx+1").unwrap();
        let (got, out, _) = run_fmt(&[Input::from_arg(&p)], false, MAX_WIDTH);
        assert!(matches!(got, Outcome::Rewritten), "got {got:?}");
        let after = std::fs::read_to_string(&p).unwrap();
        assert_eq!(after, redextape_core::format("let   x=1;\nx+1").unwrap());
        // Nothing stops the path arm from also dumping the formatted text to stdout, which would
        // make a repo-wide `fmt` unusable (and would silently double as a `cat` of every file touched).
        assert!(out.is_empty(), "formatting a path in place must not print to stdout: {out:?}");
    }

    #[test]
    fn formatting_twice_changes_nothing_the_second_time() {
        let d = tmpdir("idempotent");
        let p = d.join("a.rxt");
        std::fs::write(&p, "let   x=1;\nx+1").unwrap();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        run(&[Input::from_arg(&p)], false, None, None, redextape_core::printer::MAX_WIDTH, &mut out, &mut err, false)
            .unwrap();
        let once = std::fs::read_to_string(&p).unwrap();
        out.clear();
        let got = run(
            &[Input::from_arg(&p)],
            false,
            None,
            None,
            redextape_core::printer::MAX_WIDTH,
            &mut out,
            &mut err,
            false,
        )
        .unwrap();
        assert!(matches!(got, Outcome::Clean), "the second run has nothing to do: {got:?}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), once);
        assert!(out.is_empty(), "a clean path input must not print to stdout: {out:?}");
    }

    #[test]
    fn a_file_that_does_not_parse_is_left_exactly_as_it_was() {
        let d = tmpdir("broken");
        let p = d.join("bad.rxt");
        let original = "let x = ;";
        std::fs::write(&p, original).unwrap();
        let (got, out, err) = run_fmt(&[Input::from_arg(&p)], false, MAX_WIDTH);
        assert!(matches!(got, Outcome::Failed), "got {got:?}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), original, "THE FILE MUST NOT BE TOUCHED");
        // `!err.is_empty()` also passes for a one-byte stderr; require the message name the file,
        // the way the missing-file diagnostic below already is required to.
        assert!(String::from_utf8(err).unwrap().contains("bad.rxt"), "the diagnostic must name the file");
        assert_eq!(out, [] as [u8; 0]);
    }

    #[test]
    fn one_bad_file_does_not_stop_the_others_and_the_worst_outcome_wins() {
        let d = tmpdir("multi");
        let bad = d.join("bad.rxt");
        let good = d.join("good.rxt");
        std::fs::write(&bad, "let x = ;").unwrap();
        std::fs::write(&good, "let   y=2;\ny+1").unwrap();
        let (got, _, _) = run_fmt(&[Input::from_arg(&bad), Input::from_arg(&good)], false, MAX_WIDTH);
        assert!(matches!(got, Outcome::Failed), "the worst outcome wins: {got:?}");
        assert_eq!(std::fs::read_to_string(&good).unwrap(), redextape_core::format("let   y=2;\ny+1").unwrap());
    }

    // The case above only pins that an earlier worse outcome is not overwritten by a later better
    // one. The converse — a later worse outcome must not be shadowed by an earlier better one — needs
    // its own case, or "first non-`Clean` wins" would pass everything above too.
    #[test]
    fn the_worst_outcome_wins_even_when_the_bad_file_comes_second() {
        let d = tmpdir("multi-reversed");
        let good = d.join("good.rxt");
        let bad = d.join("bad.rxt");
        std::fs::write(&good, "let   y=2;\ny+1").unwrap();
        std::fs::write(&bad, "let x = ;").unwrap();
        let (got, _, _) = run_fmt(&[Input::from_arg(&good), Input::from_arg(&bad)], false, MAX_WIDTH);
        assert!(matches!(got, Outcome::Failed), "the worst outcome wins regardless of order: {got:?}");
        assert_eq!(std::fs::read_to_string(&good).unwrap(), redextape_core::format("let   y=2;\ny+1").unwrap());
    }

    // A write failure on one target must not abort the loop and skip every input after it, the same
    // way a read failure already does not. Make `write_atomic`'s temporary for the first file
    // impossible to create (the mechanism is below), then confirm the second file — which comes
    // after it in the input list — is still formatted, and that the failure message names the file
    // that could not be written.
    //
    // NOT a `0o500` directory: CI runs as root (`catthehacker/ubuntu:act-latest`). `CAP_DAC_OVERRIDE`
    // makes root exempt from directory permission checks, so as root the write SUCCEEDS, the outcome
    // comes back `Rewritten`, and the test fails — not because the product is wrong, but because the
    // mechanism does not induce the failure it exists to test. Reaching for `0o500` is the obvious
    // move for a reader hitting the same "make a write fail" problem; it produces a silently-vacuous
    // test — a run as any non-root uid would still pass, and never expose that the assertion is no
    // longer live under root.
    //
    // Instead, plant something at the exact path `write_atomic` will use for its sibling temporary,
    // which `input::temp_path` gives in this process as it does there, the same trick `input.rs`'s
    // `write_atomic_refuses_to_follow_a_symlink_planted_at_the_temp_path` already relies on. Its
    // `create_new` open then fails with `AlreadyExists`: an existence check, not a permission check,
    // so root is not exempt from it either.
    #[test]
    fn a_write_failure_on_one_file_does_not_stop_the_others() {
        let d = tmpdir("write-fails");
        let unwritable = d.join("a.rxt");
        std::fs::write(&unwritable, "let   x=1;\nx+1").unwrap();
        let blocked_tmp = crate::input::temp_path(&unwritable);
        std::fs::create_dir_all(&blocked_tmp).unwrap();
        let good = d.join("good.rxt");
        std::fs::write(&good, "let   y=2;\ny+1").unwrap();

        let (got, _, err) = run_fmt(&[Input::from_arg(&unwritable), Input::from_arg(&good)], false, MAX_WIDTH);

        assert!(matches!(got, Outcome::Failed), "got {got:?}");
        let err = String::from_utf8(err).unwrap();
        assert!(err.contains("a.rxt"), "the write-failure message must name the file it failed to write: {err}");
        // "cannot write", not "cannot read": confirms the READ of `unwritable` succeeded (it is an
        // ordinary file) and it was the WRITE that failed. Were the target unreadable instead — a
        // directory, say — `run` would still return `Failed` and still name the file, and this test
        // would pass for the wrong reason: the one bug this test exists to catch (a write failure aborting
        // the loop) would go uncovered.
        assert!(err.contains("cannot write"), "must be a write failure, not a read failure: {err}");
        assert_eq!(
            std::fs::read_to_string(&good).unwrap(),
            redextape_core::format("let   y=2;\ny+1").unwrap(),
            "THE INPUT AFTER THE FAILING ONE MUST STILL BE FORMATTED"
        );
    }

    // No test above tells the rename inside `write_atomic` apart from a plain write to the
    // target (a plain write to an EXISTING path truncates the same inode in place, so even
    // permission bits survive it unchanged; only a rename swaps the inode). Pin the mechanism
    // itself: `write_atomic` replaces the directory entry via rename, so the inode after
    // formatting must differ from the inode before it.
    #[cfg(unix)]
    #[test]
    fn fmt_writes_through_write_atomic_rather_than_truncating_in_place() {
        use std::os::unix::fs::MetadataExt;

        let d = tmpdir("inode");
        let p = d.join("a.rxt");
        std::fs::write(&p, "let   x=1;\nx+1").unwrap();
        let before = std::fs::metadata(&p).unwrap().ino();

        let (got, _, _) = run_fmt(&[Input::from_arg(&p)], false, MAX_WIDTH);
        assert!(matches!(got, Outcome::Rewritten), "got {got:?}");

        let after = std::fs::metadata(&p).unwrap().ino();
        assert_ne!(before, after, "fmt must write through write_atomic (rename), not truncate the file in place");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), redextape_core::format("let   x=1;\nx+1").unwrap());
    }

    // Formatting a symlinked source must rewrite the REAL file and leave the link standing, not
    // replace the link with a plain file (which is what a `write_atomic` call given the link's own
    // path, unresolved, would do — see `fmt::one`'s own comment on the `canonicalize` call this pins).
    #[cfg(unix)]
    #[test]
    fn a_symlink_is_left_a_symlink_and_the_real_file_it_points_at_is_formatted() {
        let d = tmpdir("symlink-same-dir");
        let real = d.join("real.rxt");
        std::fs::write(&real, "let   x=1;\nx+1").unwrap();
        let link = d.join("link.rxt");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let (got, _, err) = run_fmt(&[Input::from_arg(&link)], false, MAX_WIDTH);
        assert!(matches!(got, Outcome::Rewritten), "got {got:?} (stderr: {})", String::from_utf8_lossy(&err));

        assert!(
            std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink(),
            "the link must survive AS A LINK, not be replaced by a plain file"
        );
        assert_eq!(std::fs::read_link(&link).unwrap(), real, "the link must still point at the same real path");
        let formatted = redextape_core::format("let   x=1;\nx+1").unwrap();
        assert_eq!(std::fs::read_to_string(&real).unwrap(), formatted, "the REAL file must be the one rewritten");
        assert_eq!(std::fs::read_to_string(&link).unwrap(), formatted, "reading through the link sees the same text");
    }

    // The real file need not share the link's directory — canonicalizing must resolve to wherever the
    // link actually points, not assume it is a sibling.
    #[cfg(unix)]
    #[test]
    fn a_symlink_to_a_file_in_another_directory_still_formats_the_real_file() {
        let d = tmpdir("symlink-cross-dir");
        let real_dir = d.join("elsewhere");
        std::fs::create_dir_all(&real_dir).unwrap();
        let real = real_dir.join("real.rxt");
        std::fs::write(&real, "let   x=1;\nx+1").unwrap();
        let link_dir = d.join("here");
        std::fs::create_dir_all(&link_dir).unwrap();
        let link = link_dir.join("link.rxt");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        let (got, _, err) = run_fmt(&[Input::from_arg(&link)], false, MAX_WIDTH);
        assert!(matches!(got, Outcome::Rewritten), "got {got:?} (stderr: {})", String::from_utf8_lossy(&err));

        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "the link must survive");
        let formatted = redextape_core::format("let   x=1;\nx+1").unwrap();
        assert_eq!(std::fs::read_to_string(&real).unwrap(), formatted, "the file in the OTHER directory is rewritten");
        // Nothing must have been created in the link's own directory besides the link itself.
        let entries: Vec<_> = std::fs::read_dir(&link_dir).unwrap().map(|e| e.unwrap().file_name()).collect();
        assert_eq!(entries, vec![std::ffi::OsString::from("link.rxt")], "no stray file beside the link: {entries:?}");
    }

    // A chain of links must resolve all the way down, not just one hop.
    #[cfg(unix)]
    #[test]
    fn a_chain_of_symlinks_resolves_to_the_real_file_at_the_end() {
        let d = tmpdir("symlink-chain");
        let real = d.join("real.rxt");
        std::fs::write(&real, "let   x=1;\nx+1").unwrap();
        let middle = d.join("middle.rxt");
        std::os::unix::fs::symlink(&real, &middle).unwrap();
        let link = d.join("link.rxt");
        std::os::unix::fs::symlink(&middle, &link).unwrap();

        let (got, _, err) = run_fmt(&[Input::from_arg(&link)], false, MAX_WIDTH);
        assert!(matches!(got, Outcome::Rewritten), "got {got:?} (stderr: {})", String::from_utf8_lossy(&err));

        assert!(std::fs::symlink_metadata(&link).unwrap().file_type().is_symlink(), "the outer link must survive");
        assert!(std::fs::symlink_metadata(&middle).unwrap().file_type().is_symlink(), "the middle link must survive");
        let formatted = redextape_core::format("let   x=1;\nx+1").unwrap();
        assert_eq!(std::fs::read_to_string(&real).unwrap(), formatted, "the file at the end of the chain is rewritten");
    }

    // A symlink pointing at nothing must be a clean `Failed`, not a panic — and in fact never reaches
    // the `canonicalize` call at all: `input.read()` follows the same broken link first and fails
    // there, exactly like a missing plain path does.
    #[cfg(unix)]
    #[test]
    fn a_broken_symlink_is_a_clean_failure_not_a_panic() {
        let d = tmpdir("symlink-broken");
        let nowhere = d.join("does-not-exist.rxt");
        let link = d.join("link.rxt");
        std::os::unix::fs::symlink(&nowhere, &link).unwrap();

        let (got, out, err) = run_fmt(&[Input::from_arg(&link)], false, MAX_WIDTH);
        assert!(matches!(got, Outcome::Failed), "got {got:?}");
        assert!(String::from_utf8(err).unwrap().contains("link.rxt"), "the failure must name the link the user passed");
        assert_eq!(out, [] as [u8; 0]);
    }

    // Every test above passes `check = false`. The next six pin `--check` on file input; `fmt_stdin.rs`
    // (an integration test, since `Input::Stdin` reads the real process stdin) covers the stdin half.
    //
    // `check_on_a_dirty_file_prints_a_diff_and_leaves_the_file_alone` below owns `out`'s content. What
    // this test pins, and must never regress back to false, is disk: `--check` writes nothing to the
    // file no matter what it prints.
    #[test]
    fn check_reports_would_change_and_writes_nothing() {
        let d = tmpdir("check-dirty-disk");
        let p = d.join("a.rxt");
        let original = "let   x=1;\nx+1";
        std::fs::write(&p, original).unwrap();
        let (got, _, _) = run_fmt(&[Input::from_arg(&p)], true, MAX_WIDTH);
        assert!(matches!(got, Outcome::WouldChange), "got {got:?}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), original, "--check must never write the file");
    }

    #[test]
    fn check_reports_clean_when_the_file_is_already_formatted() {
        let d = tmpdir("check-clean");
        let p = d.join("a.rxt");
        let formatted = redextape_core::format("let   x=1;\nx+1").unwrap();
        std::fs::write(&p, &formatted).unwrap();
        let (got, out, _) = run_fmt(&[Input::from_arg(&p)], true, MAX_WIDTH);
        assert!(matches!(got, Outcome::Clean), "got {got:?}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), formatted);
        assert_eq!(out, [] as [u8; 0]);
    }

    #[test]
    fn check_does_not_change_the_worst_outcome_merge() {
        let d = tmpdir("check-multi");
        let would_change = d.join("a.rxt");
        let bad = d.join("bad.rxt");
        std::fs::write(&would_change, "let   x=1;\nx+1").unwrap();
        std::fs::write(&bad, "let x = ;").unwrap();
        let (got, _, _) = run_fmt(&[Input::from_arg(&would_change), Input::from_arg(&bad)], true, MAX_WIDTH);
        assert!(matches!(got, Outcome::Failed), "Failed still outranks WouldChange: {got:?}");
    }

    #[test]
    fn check_on_a_clean_file_says_nothing_and_writes_nothing() {
        let d = tmpdir("check-clean");
        let p = d.join("a.rxt");
        let clean = redextape_core::format("let x = 1;\nx + 1").unwrap();
        std::fs::write(&p, &clean).unwrap();
        let (got, out, err) = run_fmt(&[Input::from_arg(&p)], true, MAX_WIDTH);
        assert!(matches!(got, Outcome::Clean), "got {got:?}");
        assert!(out.is_empty() && err.is_empty(), "a clean --check is silent");
    }

    #[test]
    fn check_on_a_dirty_file_prints_a_diff_and_leaves_the_file_alone() {
        let d = tmpdir("check-dirty");
        let p = d.join("a.rxt");
        let original = "let   x=1;\nx+1";
        std::fs::write(&p, original).unwrap();
        let (got, out, _) = run_fmt(&[Input::from_arg(&p)], true, MAX_WIDTH);
        assert!(matches!(got, Outcome::WouldChange), "got {got:?}");
        assert_eq!(std::fs::read_to_string(&p).unwrap(), original, "--check writes NOTHING");
        let text = String::from_utf8(out).unwrap();
        assert!(text.contains("--- "), "a unified diff has a before header: {text}");
        assert!(text.contains("+++ "), "and an after header: {text}");
        assert!(text.contains(&format!("{}", p.display())), "both headers name the real path: {text}");
        // Headers alone tell you a file WOULD change, not WHAT would change — a stub `diff` that
        // emits only the two header lines above would satisfy every assertion before this one. Require
        // an actual hunk, and the specific before/after line content in it, so that stub fails here.
        assert!(text.contains("@@"), "a unified diff has a hunk header: {text}");
        assert!(text.contains("-let   x=1;"), "the diff must show the original line being removed: {text}");
        assert!(text.contains("+let x = 1;"), "the diff must show the formatted line being added: {text}");
    }

    #[test]
    fn the_diff_names_the_real_path_and_never_the_temporary() {
        let d = tmpdir("check-names");
        let p = d.join("a.rxt");
        std::fs::write(&p, "let   x=1;\nx+1").unwrap();
        let (mut out, mut err) = (Vec::new(), Vec::new());
        run(&[Input::from_arg(&p)], true, None, None, redextape_core::printer::MAX_WIDTH, &mut out, &mut err, false)
            .unwrap();
        let text = String::from_utf8(out).unwrap();
        assert!(!text.contains(".redextape-tmp"), "the temporary file is an implementation detail: {text}");
    }

    // A relative path resolves against the test process's cwd, which is incidental and shared with
    // every other test. Use an absolute path under this test's own temp directory instead.
    #[test]
    fn a_missing_file_reports_and_does_not_panic() {
        let d = tmpdir("missing");
        let p = d.join("nope.rxt");
        let (got, _, err) = run_fmt(&[Input::from_arg(&p)], false, MAX_WIDTH);
        assert!(matches!(got, Outcome::Failed));
        assert!(String::from_utf8(err).unwrap().contains("nope.rxt"));
    }

    #[test]
    fn the_variant_order_is_the_severity_order() {
        // `max` IS the merge rule, and it is correct only while the variants are declared worst-last.
        // Reordering the enum would silently invert every multi-file exit code, so it is pinned here
        // rather than left to the derive.
        assert!(Outcome::Clean < Outcome::Rewritten);
        assert!(Outcome::Rewritten < Outcome::WouldChange);
        assert!(Outcome::WouldChange < Outcome::Failed);
        assert_eq!(Outcome::Clean.max(Outcome::Failed), Outcome::Failed);
    }

    /// Parses clean. Printing it changes it (one space becomes two before the trailing comment),
    /// which is what lets a test tell formatting apart from a passthrough. Verbatim from
    /// `form.rs`'s own `TM_IN`.
    const TM_IN: &str = "; a machine\ntapes 1\nstart q0\n\nstate q0:\n  [a] -> write [b], move [R], goto q1 ; and a trailing one\nstate q1: accept\n";

    /// `TM_IN`'s printed form, byte-exact. Verbatim from `form.rs`'s own `TM_OUT`.
    const TM_OUT: &str = "; a machine\ntapes 1\nstart q0\n\nstate q0:\n  [a] -> write [b], move [R], goto q1  ; and a trailing one\nstate q1: accept\n";

    /// Parses clean. Printing it inserts a blank line after `result Nat` and doubles the spaces
    /// before each trailing comment. Note the literal tab after `li`. Verbatim from `form.rs`'s own
    /// `RXM_IN`.
    const RXM_IN: &str = "; a program\nresult Nat\nf: ; the entry\n    li\tr0, #1 ; and a trailing one\n    ret\n";

    /// `RXM_IN`'s printed form, byte-exact. Verbatim from `form.rs`'s own `RXM_OUT`.
    const RXM_OUT: &str = "; a program\nresult Nat\n\nf:  ; the entry\n    li\tr0, #1  ; and a trailing one\n    ret\n";

    #[test]
    fn comments_survive_fmt_on_both_forms() {
        for (name, input, expected) in [("p.tm", TM_IN, TM_OUT), ("p.rxm", RXM_IN, RXM_OUT)] {
            let dir = redextape_test_support::ScratchDir::new(&format!("fmt-comments-{name}")).unwrap();
            let p = dir.join(name);
            std::fs::write(&p, input).unwrap();

            let (outcome, _, _) = run_fmt(&[Input::from_arg(&p)], false, 80);
            assert_eq!(outcome, Outcome::Rewritten, "{name}");

            let got = std::fs::read_to_string(&p).unwrap();
            // Byte-exact against the measured printer output. This is the assertion the INPUT
            // cannot satisfy: `expected` differs from `input`, so a formatter that wrote the buffer
            // back unchanged fails here. Substring checks alone would not — both comments appear in
            // the input verbatim.
            assert_eq!(got, expected, "{name}");
        }
    }

    #[test]
    fn formatting_an_already_formatted_file_is_clean() {
        // What stops `fmt --check` flapping in CI, and the property a formatter is for.
        for (name, formatted) in [("p.tm", TM_OUT), ("p.rxm", RXM_OUT)] {
            let dir = redextape_test_support::ScratchDir::new(&format!("fmt-idem-{name}")).unwrap();
            let p = dir.join(name);
            std::fs::write(&p, formatted).unwrap();

            let (outcome, _, _) = run_fmt(&[Input::from_arg(&p)], false, 80);
            assert_eq!(outcome, Outcome::Clean, "{name} was not already formatted");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), formatted, "{name}");
        }
    }

    #[test]
    fn an_unparseable_artifact_reports_and_writes_nothing() {
        for (name, src) in [("p.tm", "tapes\n"), ("p.rxm", "li\n")] {
            let dir = redextape_test_support::ScratchDir::new(&format!("fmt-bad-{name}")).unwrap();
            let p = dir.join(name);
            std::fs::write(&p, src).unwrap();

            let (outcome, _, err) = run_fmt(&[Input::from_arg(&p)], false, 80);
            assert_eq!(outcome, Outcome::Failed, "{name}");
            // The same standard `a_file_that_does_not_parse_is_left_exactly_as_it_was` records for
            // the `.rxt` path: `!err.is_empty()` also passes for a one-byte stderr, so require the
            // message to NAME the file. Both artifact arms route through the same
            // `render(err, &label, ...)` the `.rxt` arm does, so the label is in the output.
            assert!(
                String::from_utf8(err).unwrap().contains(name),
                "{name}'s diagnostic must name the file, not merely exist"
            );
            // There is no partial format: a file that does not parse is left exactly as it was.
            assert_eq!(std::fs::read_to_string(&p).unwrap(), src, "{name}");
        }
    }

    #[test]
    fn an_uppercase_extension_formats_as_its_form() {
        let dir = redextape_test_support::ScratchDir::new("fmt-uppercase").unwrap();
        let p = dir.join("M.TM");
        std::fs::write(&p, TM_IN).unwrap();
        let (outcome, _, _) = run_fmt(&[Input::from_arg(&p)], false, 80);
        assert_eq!(outcome, Outcome::Rewritten);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), TM_OUT);
    }

    // `--check` on `.rxt` is covered by `check_on_a_dirty_file_prints_a_diff_and_leaves_the_file_alone`
    // above; this covers the two artifact forms. Reusing `diff` itself to build the expected text
    // (rather than hand-copying hunk lines) means this assertion is exactly as strict as the
    // production diff, and it is sensitive to a passthrough: a formatter that writes `src` back
    // unchanged makes `formatted == src`, which flips the outcome to `Clean` and empties `out`
    // before either assertion below runs.
    #[test]
    fn check_on_an_artifact_reports_would_change_and_writes_nothing() {
        for (name, input, expected) in [("p.tm", TM_IN, TM_OUT), ("p.rxm", RXM_IN, RXM_OUT)] {
            let dir = redextape_test_support::ScratchDir::new(&format!("fmt-check-artifact-{name}")).unwrap();
            let p = dir.join(name);
            std::fs::write(&p, input).unwrap();

            let (outcome, out, _) = run_fmt(&[Input::from_arg(&p)], true, 80);
            assert_eq!(outcome, Outcome::WouldChange, "{name}");
            assert_eq!(std::fs::read_to_string(&p).unwrap(), input, "{name}: --check must never write the file");
            let text = String::from_utf8(out).unwrap();
            assert_eq!(text, diff(&p.display().to_string(), input, expected), "{name}");
        }
    }

    #[test]
    fn an_explicit_width_is_refused_on_an_artifact_and_the_config_default_is_not() {
        // The flag is meaningless for these two forms: their printers lay out from their own
        // content. `run` already refuses `--backend` on them rather than ignoring it, and silently
        // accepting a flag that does nothing is worse in a formatter, where the user is asking for
        // a specific shape and will believe they got it.
        let dir = redextape_test_support::ScratchDir::new("fmt-width-artifact").unwrap();
        let p = dir.join("p.tm");
        std::fs::write(&p, TM_IN).unwrap();

        let (mut out, mut err) = (Vec::new(), Vec::new());
        let outcome = run(&[Input::from_arg(&p)], false, Some(80), None, 80, &mut out, &mut err, false).unwrap();
        assert_eq!(outcome, Outcome::Failed);
        let err = String::from_utf8(err).unwrap();
        assert!(err.contains("`--width` does not apply"), "stderr was: {err}");
        assert!(err.contains("`.tm`"), "the message must name the form: {err}");
        // Refused means refused: the file is untouched.
        assert_eq!(std::fs::read_to_string(&p).unwrap(), TM_IN);

        // With no explicit flag, the same file formats — the config default must stay silent.
        let (outcome, _, _) = run_fmt(&[Input::from_arg(&p)], false, 80);
        assert_eq!(outcome, Outcome::Rewritten);
        assert_eq!(std::fs::read_to_string(&p).unwrap(), TM_OUT);
    }

    /// **A λ TERM OR A NATIVE LISTING IS REFUSED FOR WHAT IT IS, IN EITHER CASE AND UNDER `--check`.** Read
    /// as `.rxt`, a λ term raises a lexer error for every `λ`, which blames a valid file on its content. The
    /// λ term's text stands in for the listings', since a refused file is not read: a missing `.rxlambda`
    /// gets the same refusal, which is what shows it. The `.rxt` file after each refused one must still be
    /// processed.
    #[test]
    fn output_fmt_has_no_printer_for_is_refused_before_it_is_parsed() {
        let term = "(λm. λn. λf. λx. m f (n f x)) (λf. λx. f x) (λf. λx. f (f x))\n";
        let messy = "let   x=1;\nx+1";
        let d = tmpdir("lambda");
        let good = d.join("good.rxt");
        for (filename, noun, written, check) in [
            ("q.rxlambda", "a λ term", true, false),
            ("Q.RxLambda", "a λ term", true, false),
            ("q.rxlambda", "a λ term", true, true),
            ("nope.rxlambda", "a λ term", false, false),
            ("p.clif", "a clif listing", true, false),
            ("p.ll", "an LLVM IR listing", true, true),
            ("P.S", "an assembly listing", true, false),
        ] {
            let p = d.join(filename);
            if written {
                std::fs::write(&p, term).unwrap();
            }
            std::fs::write(&good, messy).unwrap();
            let (got, _, err) = run_fmt(&[Input::from_arg(&p), Input::from_arg(&good)], check, MAX_WIDTH);
            let text = String::from_utf8(err).unwrap();
            let refusal = format!("error: `{}` is {noun}, which `fmt` does not format\n", p.display());
            assert!(text.contains(&refusal), "{filename} check={check}: {text}");
            assert!(!text.contains("Error"), "{filename} check={check} was lexed as a program: {text}");
            assert_eq!(got, Outcome::Failed, "{filename} check={check}: the tool cannot answer, exit 2");
            if written {
                assert_eq!(std::fs::read_to_string(&p).unwrap(), term, "{filename}: refused means untouched");
            }
            let want = if check { messy.to_string() } else { redextape_core::format(messy).unwrap() };
            assert_eq!(std::fs::read_to_string(&good).unwrap(), want, "{filename} check={check}: the next file");
        }

        // `--form` overrides the extension the refusal is judged from, as it does everywhere else.
        for filename in ["named.rxlambda", "named.s"] {
            let named = d.join(filename);
            std::fs::write(&named, messy).unwrap();
            let (mut out, mut err) = (Vec::new(), Vec::new());
            let input = [Input::from_arg(&named)];
            let got = run(&input, false, None, Some(Form::Rxt), MAX_WIDTH, &mut out, &mut err, false).unwrap();
            assert_eq!(got, Outcome::Rewritten, "{filename}: {}", String::from_utf8_lossy(&err));
            assert_eq!(std::fs::read_to_string(&named).unwrap(), redextape_core::format(messy).unwrap(), "{filename}");
        }
    }

    /// **rxC AND rxML SOURCE IS REFUSED BEFORE IT IS READ**, the λ term's rule above. A missing
    /// `.rxc` or `.rxml` gets the refusal rather than the read error, which is what shows the check
    /// comes first. The written files hold messy redextape, so a formatter that read them as
    /// redextape would rewrite them; refused, they stay as written, and the `.rxt` file after each is
    /// still processed.
    #[test]
    fn rxc_and_rxml_source_is_refused_before_it_is_read() {
        let messy = "let   x=1;\nx+1";
        let d = tmpdir("source-language");
        let good = d.join("good.rxt");
        for (filename, label, written, check) in [
            ("q.rxc", "rxC", true, false),
            ("q.rxc", "rxC", true, true),
            ("nope.rxc", "rxC", false, false),
            ("Q.RXML", "rxML", true, false),
            ("q.rxml", "rxML", true, true),
            ("nope.rxml", "rxML", false, false),
        ] {
            let p = d.join(filename);
            if written {
                std::fs::write(&p, messy).unwrap();
            }
            std::fs::write(&good, messy).unwrap();
            let (got, _, err) = run_fmt(&[Input::from_arg(&p), Input::from_arg(&good)], check, MAX_WIDTH);
            let text = String::from_utf8(err).unwrap();
            let refusal = format!("error: `{}` is {label} source, which `fmt` does not format\n", p.display());
            assert!(text.contains(&refusal), "{filename} check={check}: {text}");
            assert_eq!(got, Outcome::Failed, "{filename} check={check}: the tool cannot answer, exit 2");
            if written {
                assert_eq!(std::fs::read_to_string(&p).unwrap(), messy, "{filename}: refused means untouched");
            }
            let want = if check { messy.to_string() } else { redextape_core::format(messy).unwrap() };
            assert_eq!(std::fs::read_to_string(&good).unwrap(), want, "{filename} check={check}: the next file");
        }
    }
}
