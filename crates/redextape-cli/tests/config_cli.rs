//! `--config`, `--no-config` and `--deny-warnings`, driven through the real binary.
//!
//! `#![allow(clippy::unwrap_used)]` at file level rather than per test: a `tests/` target is neither
//! a `#[test]` function's body nor a bare `#[cfg(test)]` module, so `clippy.toml`'s three
//! in-tests exemptions do not reach a free helper here. `clippy.toml` says so directly.
#![allow(clippy::unwrap_used)]

use assert_cmd::Command;

/// A directory holding one config file, bounded by a `.git` marker so discovery cannot climb out of
/// it into a shared `/tmp` another job is writing to.
///
/// Built on `redextape_test_support::ScratchDir`, which removes this directory once it goes out of
/// scope in the caller — but only when the calling test passed; see that type's own doc.
fn tree(name: &str, config: &str) -> redextape_test_support::ScratchDir {
    let root = redextape_test_support::ScratchDir::new(&format!("cfgcli-{name}")).unwrap();
    std::fs::write(root.join(".git"), "gitdir: elsewhere\n").unwrap();
    std::fs::write(root.join("redextape.toml"), config).unwrap();
    std::fs::write(root.join("a.rxt"), "let x = 1;\nx + 1\n").unwrap();
    root
}

#[test]
fn a_malformed_config_refuses_at_exit_2_and_names_the_file() {
    let root = tree("malformed", "[lint]\ndeny_warnings = true\n");
    let out = Command::cargo_bin("redextape").unwrap().current_dir(&root).args(["lint", "a.rxt"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2), "a config that cannot be understood stops the run");
    let text = String::from_utf8(out.stderr).unwrap();
    assert!(text.contains("redextape.toml"), "the message must name the file: {text}");
    assert!(text.contains("deny_warnings"), "and the key: {text}");
}

#[test]
fn no_config_ignores_a_malformed_file_entirely() {
    let root = tree("no-config", "[lint]\ndeny_warnings = true\n");
    Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(&root)
        .args(["--no-config", "lint", "a.rxt"])
        .assert()
        .success();
}

#[test]
fn an_explicit_config_that_is_missing_refuses() {
    let root = tree("explicit-missing", "");
    let out = Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(&root)
        .args(["--config", "nope.toml", "lint", "a.rxt"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2));
    assert!(String::from_utf8(out.stderr).unwrap().contains("nope.toml"));
}

#[test]
fn config_and_no_config_together_are_a_clap_error() {
    let root = tree("conflict", "");
    let out = Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(&root)
        .args(["--config", "redextape.toml", "--no-config", "lint", "a.rxt"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(2), "clap's own code for a bad argument list");
}

/// A warning that is not denied still exits 0, and the diagnostic still reaches stderr.
///
/// The message assertion is not padding: a `--deny-warnings` implementation that swallowed the warning
/// would pass a code-only test in both directions.
#[test]
fn a_warning_exits_0_by_default_and_still_prints() {
    let root = tree("warn-default", "");
    std::fs::write(root.join("w.rxt"), "let mut x = 1;\nx + 1\n").unwrap();
    let out = Command::cargo_bin("redextape").unwrap().current_dir(&root).args(["lint", "w.rxt"]).output().unwrap();
    assert_eq!(out.status.code(), Some(0));
    let text = String::from_utf8(out.stderr).unwrap();
    assert!(text.contains("does not need to be mutable"), "the diagnostic must still print: {text}");
}

#[test]
fn the_flag_makes_a_warning_exit_1_and_the_message_still_prints() {
    let root = tree("warn-flag", "");
    std::fs::write(root.join("w.rxt"), "let mut x = 1;\nx + 1\n").unwrap();
    let out = Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(&root)
        .args(["lint", "--deny-warnings", "w.rxt"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(1));
    let text = String::from_utf8(out.stderr).unwrap();
    assert!(text.contains("does not need to be mutable"), "denying must not swallow it: {text}");
    assert!(text.contains("Warning"), "and it is still a WARNING, not relabelled an error: {text}");
}

#[test]
fn the_config_key_makes_a_warning_exit_1() {
    let root = tree("warn-config", "[lint]\ndeny-warnings = true\n");
    std::fs::write(root.join("w.rxt"), "let mut x = 1;\nx + 1\n").unwrap();
    let out = Command::cargo_bin("redextape").unwrap().current_dir(&root).args(["lint", "w.rxt"]).output().unwrap();
    assert_eq!(out.status.code(), Some(1), "the config alone must be enough");
}

/// The case the whole flag pair exists for.
#[test]
fn the_negation_flag_beats_a_config_that_denies() {
    let root = tree("warn-negate", "[lint]\ndeny-warnings = true\n");
    std::fs::write(root.join("w.rxt"), "let mut x = 1;\nx + 1\n").unwrap();
    let out = Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(&root)
        .args(["lint", "--no-deny-warnings", "w.rxt"])
        .output()
        .unwrap();
    assert_eq!(out.status.code(), Some(0), "flag beats config, in the off direction too");
}

/// A clean file is unaffected by denial, and an error is exit 1 either way — so a passing
/// `the_flag_makes_a_warning_exit_1` cannot be an implementation that returns 1 unconditionally.
#[test]
fn denial_changes_nothing_for_a_clean_file_or_an_errored_one() {
    let root = tree("warn-bounds", "[lint]\ndeny-warnings = true\n");
    std::fs::write(root.join("clean.rxt"), "let x = 1;\nx + 1\n").unwrap();
    std::fs::write(root.join("bad.rxt"), "let x = ;\n").unwrap();
    for (file, code) in [("clean.rxt", 0), ("bad.rxt", 1)] {
        let out = Command::cargo_bin("redextape").unwrap().current_dir(&root).args(["lint", file]).output().unwrap();
        assert_eq!(out.status.code(), Some(code), "{file} must exit {code} under denial");
    }
}

/// A narrower width really does change the output, and the flag beats the config.
///
/// **THE SOURCE IS ALREADY `w.rxt`'s OWN WIDTH-120 CANONICAL FORM.** A one-liner such as
/// `fn f(a) { a }` never reaches `--check` exit 0 at ANY width, because `printer::braced` always
/// breaks a function body onto its own lines regardless of the budget (see `printer.rs`'s own
/// comment on `braced`: "A block ALWAYS breaks"), so `fn f(a) { a }` differs from its canonical
/// form no matter what `width` is. Writing the fixture pre-broken removes that width-independent
/// noise, so the ONLY difference between widths is the call's argument list:
/// `format_with_width(SRC, 120) == SRC` (clean) and `format_with_width(SRC, 40)` wraps the list
/// onto its own lines (dirty).
const SRC: &str = "fn f(a) {\n    a\n}\nf([100000, 200000, 300000, 400000, 500000, 600000, 700000])\n";

#[test]
fn the_width_flag_beats_the_config_and_both_beat_the_default() {
    let root = tree("width", "[fmt]\nwidth = 40\n");
    std::fs::write(root.join("w.rxt"), SRC).unwrap();

    // **THE EXPECTED EXIT CODE IS PASSED IN PER CALL, NOT ACCEPTED AS A SET, AND THAT IS THE WHOLE
    // POINT OF THIS HELPER'S SHAPE.** Asserting `Some(0)` on every invocation cannot hold:
    // `fmt --check` returns `Clean` — and exits 0 — BEFORE writing anything to stdout,
    // so demanding 0 from both widths forces both diffs empty, contradicting the `assert_ne!` below
    // that this test exists for. The obvious repair, accepting `Some(0 | 1)` everywhere, is weaker
    // than it looks: deleting `fmt::one`'s clean short-circuit turns a genuinely clean file into
    // `WouldChange`, and a set-valued assertion cannot see that. This test knows which call should
    // be clean and which should change, so it says so.
    let at = |args: &[&str], want: i32| {
        let out = Command::cargo_bin("redextape").unwrap().current_dir(&root).args(args).output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(want),
            "`{}` must exit {want}; stderr: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };

    // 40 is narrower than this fixture's canonical form, so the file WOULD be rewritten: exit 1.
    let from_config = at(&["fmt", "--check", "w.rxt"], 1);
    // 120 is the width the fixture is already canonical at, so nothing changes: exit 0.
    let from_flag = at(&["fmt", "--check", "--width", "120", "w.rxt"], 0);
    let from_default = at(&["--no-config", "fmt", "--check", "w.rxt"], 0);

    assert_ne!(from_config, from_flag, "the flag must override the config's 40");
    assert_eq!(from_flag, from_default, "and 120 IS the default, so these two must agree");
}

/// An out-of-range width in the config refuses before any file is touched.
#[test]
fn an_out_of_range_config_width_refuses_and_names_the_bound() {
    let root = tree("width-bad", "[fmt]\nwidth = 4\n");
    let out =
        Command::cargo_bin("redextape").unwrap().current_dir(&root).args(["fmt", "--check", "a.rxt"]).output().unwrap();
    assert_eq!(out.status.code(), Some(2));
    let text = String::from_utf8(out.stderr).unwrap();
    assert!(text.contains("fmt.width"), "must name the key: {text}");
    assert!(text.contains("20"), "and the bound: {text}");
}

/// **THE MOST IMPORTANT TEST IN THIS FILE.** A config that sets an encoding must not make a non-`tm`
/// emit start failing. The wrong implementation — merging the config into the flag's `Option` before
/// the guard — exits 2 here and passes every other test in this file.
#[test]
fn a_configured_encoding_does_not_break_a_lambda_emit() {
    let root = tree("emit-guard", "[emit]\nencoding = \"unary\"\nfield-width = 32\n");
    std::fs::write(root.join("p.rxt"), "1 + 2\n").unwrap();
    // **EVERY NON-`tm` TARGET, NOT JUST LAMBDA.** The guard is `lang != Lang::Tm`, so the others are
    // covered by the same branch — but "covered by the same branch" is a claim about today's code,
    // and a config must not break ANY non-`tm` target.
    for lang in ["lambda", "rxm", "clif", "llvm", "asm"] {
        let out = Command::cargo_bin("redextape")
            .unwrap()
            .current_dir(&root)
            .args(["emit", "p.rxt", "--lang", lang])
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "a config file must never make a working `--lang {lang}` fail; stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(!String::from_utf8(out.stdout).unwrap().is_empty(), "and `--lang {lang}` must still emit something");
    }
}

/// The flag on a non-`tm` target is still an error — the guard must not have been loosened to make
/// the test above pass.
#[test]
fn the_flags_on_a_non_tm_target_are_still_errors() {
    let root = tree("emit-guard-flag", "");
    std::fs::write(root.join("p.rxt"), "1 + 2\n").unwrap();
    // Each flag against every non-`tm` target. The same `lang != Lang::Tm` branch refuses them all, and
    // pinning that here is what keeps it a tested fact rather than an inference from reading the condition.
    for lang in ["lambda", "rxm", "clif", "llvm", "asm"] {
        for flag in [["--encoding", "binary"], ["--field-width", "32"]] {
            let out = Command::cargo_bin("redextape")
                .unwrap()
                .current_dir(&root)
                .args(["emit", "p.rxt", "--lang", lang, flag[0], flag[1]])
                .output()
                .unwrap();
            assert_eq!(out.status.code(), Some(2), "{} off the tm target must exit 2", flag[0]);
            let text = String::from_utf8(out.stderr).unwrap();
            assert!(
                text.contains(flag[0]),
                "the message must name which flag was refused on `--lang {lang}`, got: {text}"
            );
        }
    }
}

/// With no flag and no config file, `--lang tm` writes the binary machine.
#[test]
fn the_default_encoding_is_binary() {
    let emit = |flags: &[&str]| {
        let (code, out, err) = emit_tm_under("default-encoding", "", &[&["--no-config"], flags].concat());
        assert_eq!((code, err.as_str()), (Some(0), ""), "{flags:?}");
        out
    };
    let default = emit(&[]);
    // `assert!` rather than `assert_eq!`: a failure would print both machines whole.
    let line = default.lines().find(|l| l.starts_with("encoding "));
    assert!(default == emit(&["--encoding", "binary"]), "with no flag, `emit` wrote {line:?}");
    assert!(default != emit(&["--encoding", "unary"]), "`--encoding unary` wrote the default's machine, {line:?}");
}

/// A configured encoding IS applied on the target it belongs to.
#[test]
fn a_configured_encoding_applies_to_a_tm_emit() {
    let root = tree("emit-encoding", "[emit]\nencoding = \"unary\"\n");
    std::fs::write(root.join("p.rxt"), "1 + 2\n").unwrap();
    let with_config = Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(&root)
        .args(["emit", "p.rxt", "--lang", "tm"])
        .output()
        .unwrap();
    let with_defaults = Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(&root)
        .args(["--no-config", "emit", "p.rxt", "--lang", "tm"])
        .output()
        .unwrap();
    assert_eq!(with_config.status.code(), Some(0));
    assert_eq!(with_defaults.status.code(), Some(0));
    assert_ne!(with_config.stdout, with_defaults.stdout, "unary and binary must not produce the same machine");
}

/// **THIS IS THE TAKES-EFFECT TEST FOR `emit.field-width`.** The other three keys each have one;
/// without it, a sabotage that reads the key, validates it and then ignores it passes every refusal
/// test there is.
///
/// The sabotage is one argument of the `Width::resolve` call in `emit.rs`: written
/// `Width::resolve(opts.field_width, 0)`, the configured value is discarded outright, so `(None, 0)`
/// resolves to `Width::AutoFit` and the pin is gone. With exactly that one argument changed, the two
/// tests that fail are this test and
/// `a_config_pinned_overflow_names_the_key_rather_than_a_flag_nobody_typed` in `emit.rs`.
///
/// **THE HEADER IS WHAT IS ASSERTED, NOT THE EXIT CODE.** `width 8` is the configured value arriving
/// in the artifact, which is the only thing the key is for. A `--no-config` run of the same program
/// is checked to NOT say `width 8`, so the assertion is about the config rather than about a
/// coincidence of what auto-fit happens to pick for `1 + 2`.
#[test]
fn a_configured_field_width_reaches_the_emitted_header_and_the_flag_beats_it() {
    let root = tree("emit-fw-config", "[emit]\nfield-width = 8\n");
    std::fs::write(root.join("p.rxt"), "let a: Nat = 1; a + 2\n").unwrap();
    let emit = |args: &[&str]| {
        let out = Command::cargo_bin("redextape").unwrap().current_dir(&root).args(args).output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "`{}` must emit; stderr: {}",
            args.join(" "),
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap()
    };

    let from_config = emit(&["emit", "p.rxt", "--lang", "tm"]);
    assert!(from_config.contains("\nwidth 8\n"), "the configured width must reach the header:\n{from_config}");

    let from_default = emit(&["--no-config", "emit", "p.rxt", "--lang", "tm"]);
    assert!(!from_default.contains("\nwidth 8\n"), "auto-fit must not happen to pick 8 here:\n{from_default}");

    let from_flag = emit(&["emit", "p.rxt", "--lang", "tm", "--field-width", "16"]);
    assert!(from_flag.contains("\nwidth 16\n"), "the flag must beat the configured 8:\n{from_flag}");
}

/// **THE FLAG THAT OVERRIDES A VALIDATED KEY IS VALIDATED TOO.** `config::validate` refuses
/// `emit.field-width` outside `0` or `1..=64` at exit 2, and so does `--field-width`, naming the flag
/// and the range: unchecked, core's pinned entry point would refuse `65` and `usize::MAX` as
/// `TooLarge`, whose message blames the state ceiling instead.
///
/// **`-o` IS PASSED ON EVERY REFUSED CASE ON PURPOSE.** Exit 2 alone does not say the artifact was
/// not written; asserting the destination does not exist is what pins it.
#[test]
fn an_out_of_range_field_width_flag_is_refused_and_writes_nothing() {
    let root = tree("emit-fw-range", "");
    std::fs::write(root.join("p.rxt"), "let a: Nat = 1; a + 2\n").unwrap();
    // Above the ceiling, and `usize::MAX`: below 1 there is only 0, the auto-fit sentinel.
    for bad in ["65", "18446744073709551615"] {
        let dest = root.join(format!("p-{bad}.tm"));
        let out = Command::cargo_bin("redextape")
            .unwrap()
            .current_dir(&root)
            .args(["emit", "p.rxt", "--lang", "tm", "--field-width", bad, "-o"])
            .arg(&dest)
            .output()
            .unwrap();
        assert_eq!(out.status.code(), Some(2), "`--field-width {bad}` must exit 2, never 0 and never 101");
        let text = String::from_utf8(out.stderr).unwrap();
        assert!(text.contains("--field-width"), "the message must name the flag: {text}");
        assert!(text.contains("1..=64"), "and the bounds it broke: {text}");
        assert!(text.contains(bad), "and the value it got: {text}");
        assert!(!dest.exists(), "`--field-width {bad}` must leave no file behind");
    }
    // The sentinel, auto's first rung and the ceiling still work, and each file reads back; the narrow
    // test below holds the floor, 1, which `1 + 2` overflows. A guard refusing these would be useless.
    for good in ["0", "4", "64"] {
        let dest = root.join(format!("ok-{good}.tm"));
        let out = Command::cargo_bin("redextape")
            .unwrap()
            .current_dir(&root)
            .args(["emit", "p.rxt", "--lang", "tm", "--field-width", good, "-o"])
            .arg(&dest)
            .output()
            .unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "`--field-width {good}` must still be accepted; stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let back = Command::cargo_bin("redextape").unwrap().current_dir(&root).arg("run").arg(&dest).output().unwrap();
        assert_eq!(
            back.status.code(),
            Some(0),
            "what `--field-width {good}` writes must read back; stderr: {}",
            String::from_utf8_lossy(&back.stderr)
        );
        assert_eq!(String::from_utf8(back.stdout).unwrap().trim(), "3");
    }
}

/// **A PIN BELOW THE SEARCH'S FLOOR IS A WIDTH LIKE ANY OTHER.** 1 to 3 are under `MIN_FIELD_WIDTH`,
/// where auto-fit never goes, and inside what the `.tm` reader takes, so each file must carry its
/// width and read back to the program's value. Each program is one that fits its field there. The
/// last case sets the encoding and the width in the config file and passes no flag: the key's pin
/// travels to core as `Width::Config`, not the flag's `Width::Flag`, so a clamp on the key's path
/// alone would otherwise pass.
#[test]
fn a_field_width_below_the_search_floor_emits_a_file_that_reads_back() {
    for (config, src, encoding, width, value) in [
        ("", "0", "unary", "1", "0"),
        ("", "let a: Nat = 1; a + 2", "binary", "2", "3"),
        ("", "let a: Nat = 1; a + 2", "binary", "3", "3"),
        ("[emit]\nencoding = \"unary\"\nfield-width = 1\n", "0", "unary", "1", "0"),
    ] {
        let from_key = !config.is_empty();
        let setting = if from_key {
            format!("`emit.encoding = \"{encoding}\"` and `emit.field-width = {width}`")
        } else {
            format!("`--encoding {encoding} --field-width {width}`")
        };
        let root =
            tree(&format!("emit-fw-narrow-{encoding}-{width}-{}", if from_key { "key" } else { "flag" }), config);
        std::fs::write(root.join("p.rxt"), format!("{src}\n")).unwrap();
        let dest = root.join("p.tm");
        let mut cmd = Command::cargo_bin("redextape").unwrap();
        cmd.current_dir(&root).args(["emit", "p.rxt", "--lang", "tm"]);
        if !from_key {
            cmd.args(["--encoding", encoding, "--field-width", width]);
        }
        let out = cmd.arg("-o").arg(&dest).output().unwrap();
        assert_eq!(
            out.status.code(),
            Some(0),
            "`{src}` at {setting} must emit; stderr: {}",
            String::from_utf8_lossy(&out.stderr)
        );
        let file = std::fs::read_to_string(&dest).unwrap();
        assert!(file.contains(&format!("\nwidth {width}\n")), "the header must carry the pin {setting}:\n{file}");
        let back = Command::cargo_bin("redextape").unwrap().current_dir(&root).arg("run").arg(&dest).output().unwrap();
        assert_eq!(
            back.status.code(),
            Some(0),
            "`{src}` written at width {width} must read back; stderr: {}",
            String::from_utf8_lossy(&back.stderr)
        );
        assert_eq!(String::from_utf8(back.stdout).unwrap().trim(), value);
    }
}

/// **A NARROW PIN THAT DOES NOT FIT REACHES THE OVERFLOW ARM, FROM EITHER SETTING.** `40 + 2` fits no
/// field of 1 to 3 cells in either encoding. The refusal must be the pinned overflow, naming the width
/// and the setting that chose it, not `TooLarge`, which `run_tm_described_at` also answers for a width
/// outside its range and which `a_pinned_field_width_can_refuse_what_auto_fit_accepts` guards against.
#[test]
fn a_narrow_pin_that_does_not_fit_is_the_overflow_refusal_and_writes_nothing() {
    for (config, flag, width, setting) in
        [("", Some("3"), "3", "`--field-width 3`"), ("[emit]\nfield-width = 2\n", None, "2", "`emit.field-width = 2`")]
    {
        let root = tree(&format!("emit-fw-narrow-overflow-{width}"), config);
        std::fs::write(root.join("p.rxt"), "40 + 2\n").unwrap();
        let dest = root.join("p.tm");
        let mut cmd = Command::cargo_bin("redextape").unwrap();
        cmd.current_dir(&root).args(["emit", "p.rxt", "--lang", "tm"]);
        if let Some(flag) = flag {
            cmd.args(["--field-width", flag]);
        }
        let out = cmd.arg("-o").arg(&dest).output().unwrap();
        assert_eq!(out.status.code(), Some(2), "{setting} on `40 + 2` must exit 2");
        let text = String::from_utf8(out.stderr).unwrap();
        assert!(
            text.contains(&format!("does not fit a tape field of width {width}")),
            "the overflow, at {width}: {text}"
        );
        assert!(text.contains(&format!("{setting} pinned it")), "naming the setting: {text}");
        assert!(!text.contains("0 (auto-fit)"), "a narrow pin is not a bad width: {text}");
        assert!(!dest.exists(), "{setting} must leave no file behind");
    }
}

/// A pinned width too narrow for the program is refused, and auto-fit accepts the same program —
/// which is the difference the setting exists to express.
#[test]
fn a_pinned_field_width_can_refuse_what_auto_fit_accepts() {
    let root = tree("emit-fw", "");
    std::fs::write(root.join("p.rxt"), "let a: Nat = 40; a + 2\n").unwrap();
    let pinned = Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(&root)
        .args(["emit", "p.rxt", "--lang", "tm", "--encoding", "unary", "--field-width", "4"])
        .output()
        .unwrap();
    assert_eq!(pinned.status.code(), Some(2), "a number that does not fit is a refusal");
    // **EXIT 2 ALONE CANNOT TELL THE TWO REFUSALS APART, AND THAT IS WHY THIS ASSERTION EXISTS.**
    // `emit_tm` has an `Overflow` arm ("… does not fit this encoding's widest tape field")
    // and a `TooLarge` arm ("this program lowers to more than N TM states"), and both exit 2. A
    // regression routing the pinned path through `TooLarge` would keep the code and swap the
    // message, and a code-only test would never see it.
    //
    // **AND THE MESSAGE MUST BE THE PINNED PATH'S OWN, NOT THE AUTO-FIT PATH'S.** The auto-fit message
    // reads "… does not fit this encoding's widest tape field (64 cells, `MAX_FIELD_WIDTH`)",
    // where 64 was never attempted here — the field was 4 — and then suggests `--encoding binary`,
    // which does not lift a pin (`--encoding binary --field-width 4` refuses this same program; `8`
    // emits). So the width tried and the setting that pinned it are what is asserted.
    let text = String::from_utf8(pinned.stderr).unwrap();
    assert!(
        text.contains("does not fit a tape field of width 4"),
        "the pinned refusal must be the OVERFLOW one, not `TooLarge`, and must name the width it tried: {text}"
    );
    assert!(text.contains("`--field-width 4` pinned it"), "and the setting that chose that width: {text}");
    assert!(!text.contains("widest tape field"), "64 was never attempted here: {text}");
    let fitted = Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(&root)
        .args(["emit", "p.rxt", "--lang", "tm", "--encoding", "unary"])
        .output()
        .unwrap();
    assert_eq!(fitted.status.code(), Some(0), "auto-fit widens and succeeds on the same program");
}

#[test]
fn auto_is_the_search_and_overrides_a_pinned_config_width() {
    let root = tree("emit-fw-auto", "[emit]\nfield-width = 2\n");
    std::fs::write(root.join("p.rxt"), "1 + 2\n").unwrap();

    let pinned = Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(&root)
        .args(["emit", "p.rxt", "--lang", "tm"])
        .output()
        .unwrap();
    assert_eq!(pinned.status.code(), Some(2), "pinned width 2 cannot hold 3");

    let auto_flag = Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(&root)
        .args(["emit", "p.rxt", "--lang", "tm", "--field-width", "auto"])
        .output()
        .unwrap();
    assert_eq!(
        auto_flag.status.code(),
        Some(0),
        "`--field-width auto` must override config pin; stderr: {}",
        String::from_utf8_lossy(&auto_flag.stderr)
    );

    let zero_flag = Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(&root)
        .args(["emit", "p.rxt", "--lang", "tm", "--field-width", "0"])
        .output()
        .unwrap();
    assert_eq!(
        zero_flag.status.code(),
        Some(0),
        "`--field-width 0` must override config pin; stderr: {}",
        String::from_utf8_lossy(&zero_flag.stderr)
    );

    let no_config = Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(&root)
        .args(["--no-config", "emit", "p.rxt", "--lang", "tm"])
        .output()
        .unwrap();
    assert_eq!(no_config.status.code(), Some(0));

    assert_eq!(auto_flag.stdout, zero_flag.stdout, "`auto` and `0` must produce identical output");
    assert_eq!(auto_flag.stdout, no_config.stdout, "`auto` must match `--no-config` auto-fit");
}

/// `emit p.rxt --lang tm` with `flags` under a config file holding `config`: the exit code, stdout and stderr.
fn emit_tm_under(case: &str, config: &str, flags: &[&str]) -> (Option<i32>, String, String) {
    let root = tree(case, config);
    std::fs::write(root.join("p.rxt"), "1 + 2\n").unwrap();
    let out = Command::cargo_bin("redextape")
        .unwrap()
        .current_dir(&root)
        .args(["emit", "p.rxt", "--lang", "tm"])
        .args(flags)
        .output()
        .unwrap();
    (out.status.code(), String::from_utf8(out.stdout).unwrap(), String::from_utf8(out.stderr).unwrap())
}

/// **A KEY THE ENCODING IN EFFECT DOES NOT TAKE IS IGNORED,** as `emit.encoding` is off `--lang tm`: a config
/// file sets up every encoding at once, and picking one with a flag must not need the file edited.
#[test]
fn a_configured_key_the_encoding_does_not_take_is_ignored() {
    for (case, config, flags, encoding) in [
        ("width-symbolic", "field-width = 8", &["--encoding", "symbolic"][..], "symbolic"),
        ("both-symbolic", "encoding = \"symbolic\"\nfield-width = 8", &[], "symbolic"),
        ("tapes-binary", "reg-tapes = 2", &["--encoding", "binary"], "binary"),
        ("tapes-reduced", "reg-tapes = 2", &["--encoding", "binary", "--reduce", "fold"], "binary"),
        ("typed-over-key", "encoding = \"symbolic\"", &["--encoding", "binary", "--field-width", "8"], "binary"),
    ] {
        let config = format!("[emit]\n{config}\n");
        let (code, out, err) = emit_tm_under(&format!("ignored-{case}"), &config, flags);
        assert_eq!((code, err.as_str()), (Some(0), ""), "{case}");
        assert!(out.contains(&format!("\nencoding {encoding}\n")), "{case}:\n{out}");
    }
}

/// **A TYPED FLAG IS CHECKED AGAINST THE ENCODING IN EFFECT, AND THE REFUSAL SAYS WHEN THE FILE CHOSE IT.**
/// The user who typed only `--field-width 8` has no `--encoding` on the command line to look at.
#[test]
fn a_typed_flag_the_configured_encoding_does_not_take_is_refused_naming_the_key() {
    const WIDTH: &str =
        "error: `--field-width` does not apply to the symbolic machine, whose cells hold whole numbers\n";
    const REDUCE: &str = "error: `--reduce` does not apply to the symbolic machine: a reduction needs cells that are \
                          single characters\n";
    const TAPES: &str = "error: `--reg-tapes` applies to `--encoding symbolic` only\n";
    for (case, encoding, flags, refusal, from_key) in [
        ("width", Some("symbolic"), &["--field-width", "8"][..], WIDTH, true),
        ("width-auto", Some("symbolic"), &["--field-width", "auto"], WIDTH, true),
        ("reduce", Some("symbolic"), &["--reduce", "fold"], REDUCE, true),
        ("tapes-unary", Some("unary"), &["--reg-tapes", "3"], TAPES, true),
        // The key set to the built-in default is still the key's doing, and with no key nothing is.
        ("tapes-binary", Some("binary"), &["--reg-tapes", "3"], TAPES, true),
        ("tapes-default", None, &["--reg-tapes", "3"], TAPES, false),
        ("width-typed", Some("symbolic"), &["--encoding", "symbolic", "--field-width", "8"], WIDTH, false),
    ] {
        let config = encoding.map_or(String::new(), |name| format!("[emit]\nencoding = \"{name}\"\n"));
        let (code, out, err) = emit_tm_under(&format!("refused-{case}"), &config, flags);
        let origin = if from_key { "  the encoding is the config file's `emit.encoding`\n" } else { "" };
        assert_eq!((code, out.as_str(), err), (Some(2), "", format!("{refusal}{origin}")), "{case}");
    }
}

/// The refusal comes before the read, so it wins over a missing input, which is what `emit` reports once
/// the flags fit.
#[test]
fn a_flag_the_encoding_does_not_take_is_refused_before_the_input_is_read() {
    let root = tree("emit-refused-unread", "");
    let emit = |flags: &[&str]| {
        let mut cmd = Command::cargo_bin("redextape").unwrap();
        let out = cmd.current_dir(&root).args(["emit", "missing.rxt", "--lang", "tm"]).args(flags).output().unwrap();
        (out.status.code(), String::from_utf8(out.stderr).unwrap())
    };
    let (code, err) = emit(&["--encoding", "symbolic", "--field-width", "8"]);
    assert_eq!(code, Some(2));
    assert!(err.starts_with("error: `--field-width` does not apply"), "{err}");
    assert!(!err.contains("missing.rxt"), "{err}");
    let (_, err) = emit(&["--encoding", "symbolic"]);
    assert!(err.contains("missing.rxt"), "the input must be missing: {err}");
}

/// `[emit]` is `emit`'s alone. The program overflows a tape field and not a symbolic cell, so `run` would answer
/// it if it took the encoding from the file.
#[test]
fn run_does_not_read_the_emit_table() {
    let root = tree("run-emit-table", "[emit]\nencoding = \"symbolic\"\nreg-tapes = 2\n");
    std::fs::write(root.join("p.rxt"), "let a: Nat = 18446744073709551615; a + 1\n").unwrap();
    let mut cmd = Command::cargo_bin("redextape").unwrap();
    let out = cmd.current_dir(&root).args(["run", "p.rxt", "--backend", "tm"]).output().unwrap();
    let err = String::from_utf8(out.stderr).unwrap();
    assert_eq!((out.status.code(), out.stdout.as_slice()), (Some(2), &b""[..]), "{err}");
    assert!(err.contains("exceeded the widest tape field"), "{err}");
}

/// `emit.reg-tapes` reaches the machine, 0 is `auto`, and the flag beats the key, `auto` included. `1 + 2`
/// names three registers, so `auto` builds three register tapes.
#[test]
fn configured_register_tapes_reach_the_file_and_the_flag_beats_them() {
    for (case, key, flags, tapes) in [
        ("key", "2", &[][..], 2),
        ("zero", "0", &[], 3),
        ("flag", "2", &["--reg-tapes", "1"], 1),
        ("flag-auto", "2", &["--reg-tapes", "auto"], 3),
    ] {
        let config = format!("[emit]\nencoding = \"symbolic\"\nreg-tapes = {key}\n");
        let (code, out, err) = emit_tm_under(&format!("reg-tapes-{case}"), &config, flags);
        assert_eq!((code, err.as_str()), (Some(0), ""), "{case}");
        assert!(out.contains(&format!("\nreg-tapes {tapes}\n")), "{case}:\n{out}");
    }
}

#[test]
fn an_out_of_range_configured_register_tape_count_is_refused_naming_the_key() {
    let (code, out, err) = emit_tm_under("reg-tapes-range", "[emit]\nreg-tapes = 59\n", &[]);
    assert_eq!((code, out.as_str()), (Some(2), ""));
    assert!(err.ends_with("redextape.toml: `emit.reg-tapes` must be 0 (`auto`) or in 1..=58, got 59\n"), "{err}");
}

/// Exercises `main`'s `Err(_) => Source::Defaults` fallback, taken when
/// `std::env::current_dir()` fails.
///
/// **THE MECHANISM.** A process whose working directory has been removed out from under it gets
/// `getcwd() -> -1 ENOENT` on Linux. `sh -c` reproduces that deterministically: `cd` into a
/// directory, `rmdir` that SAME directory (which only succeeds because it holds nothing else), then
/// `exec` the real binary so it STARTS with an already-gone cwd, rather than merely `chdir`-ing away
/// from a still-valid one partway through.
/// Both the binary's own path and the file to lint are passed in absolute — a relative path cannot
/// resolve against a cwd that no longer exists, which is exactly the condition under test.
///
/// **THE TRAP THAT DISTINGUISHES "THE FALLBACK RAN" FROM "SOME OTHER CODE PATH ALSO HAPPENED NOT TO
/// CRASH."** `root/redextape.toml` sets `deny-warnings = true`, and `root` is `w.rxt`'s own parent —
/// exactly where a NORMAL (cwd-intact) discovery walk starting from `root` would find it. `leaf/`,
/// the directory that actually gets removed, is a SUBDIRECTORY of `root`, not `root` itself, so
/// `root` and the config in it survive the whole exercise untouched on disk. `Source::Defaults`
/// skips discovery entirely, so this config is never consulted when the fallback fires correctly:
/// `w.rxt`'s warning is reported but not denied, exit 0. The control run at the end proves the trap
/// is live — the same config, given a chance to run through `Source::Discover` from an intact cwd,
/// DOES deny the same warning at exit 1 — so exit 0 in the deleted-cwd run is not merely "nothing
/// happened", it specifically means "no config was consulted", which is `Source::Defaults`'s
/// signature and not, say, a config search that silently swallowed an error partway through.
#[test]
fn a_deleted_working_directory_falls_back_to_defaults_rather_than_crashing() {
    let root = redextape_test_support::ScratchDir::new("cwd-gone").unwrap();
    std::fs::write(root.join("redextape.toml"), "[lint]\ndeny-warnings = true\n").unwrap();
    let w = root.join("w.rxt");
    std::fs::write(&w, "let mut x = 1;\nx + 1\n").unwrap();
    let leaf = root.join("leaf");
    std::fs::create_dir_all(&leaf).unwrap();

    let bin = assert_cmd::cargo::cargo_bin("redextape");
    let script =
        format!("cd {} && rmdir {} && exec {} lint {}", leaf.display(), leaf.display(), bin.display(), w.display());
    let out = std::process::Command::new("sh").arg("-c").arg(&script).output().unwrap();
    assert_eq!(
        out.status.code(),
        Some(0),
        "a process whose cwd vanished must fall back to defaults, not crash or exit non-zero; stderr: {}\nscript: {script}",
        String::from_utf8_lossy(&out.stderr)
    );
    let text = String::from_utf8(out.stderr).unwrap();
    assert!(text.contains("does not need to be mutable"), "the fallback must still actually lint the file: {text}");

    // Control: the identical config and file, reached NORMALLY (cwd intact), does deny the warning —
    // proving the config planted above is live rather than inert, so exit 0 above really is evidence
    // that no config was consulted, not evidence that this config never does anything.
    let control = std::process::Command::new(&bin).current_dir(&root).args(["lint", "w.rxt"]).output().unwrap();
    assert_eq!(control.status.code(), Some(1), "the same config, reached normally, must deny the same warning");
}
