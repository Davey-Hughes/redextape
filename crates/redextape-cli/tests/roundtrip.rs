//! `emit` then `run` is the oracle expressed as two shell commands: a program compiled all the way
//! to a Turing machine, written to a file, read back by a parser that shares no code with the
//! compiler, simulated, and decoded to the same value the tree-walker gives. Exercised through the
//! real binary, twice, because that is the whole point.

use redextape_core::tm::{EncodingKind, MachineKind};

#[test]
fn emit_then_run_reproduces_the_reference_answer() {
    let dir = redextape_test_support::ScratchDir::new("roundtrip").unwrap();
    let src = dir.join("p.rxt");
    let art = dir.join("p.tm");
    std::fs::write(&src, "[1, 2, 3]").unwrap();

    assert_cmd::Command::cargo_bin("redextape")
        .unwrap()
        .args(["emit", src.to_str().unwrap(), "--lang", "tm", "-o", art.to_str().unwrap()])
        .assert()
        .success();

    assert_cmd::Command::cargo_bin("redextape")
        .unwrap()
        .args(["run", art.to_str().unwrap()])
        .assert()
        .success()
        .stdout("[1, 2, 3]\n");
}

/// `emit --lang tm --encoding unary --reduce <list>` on `program`, then `run` on the reduced file and
/// `run --backend reference` on the program, returning both answers. `5 - 3` is 2 rather than 0, for the reason
/// `reduced_tm_file.rs`'s corpus gives: a decode that goes wrong on a tape whose value is 0 reads 0
/// anyway. The file must be a reduced one: a `--reduce` that wrote a lowered file would give the
/// same answer, and nothing else here could tell.
#[allow(clippy::unwrap_used)]
fn reduced_and_reference_answers(case: &str, program: &str, list: &str) -> (String, String) {
    let dir = redextape_test_support::ScratchDir::new(case).unwrap();
    let src = dir.join("p.rxt");
    let art = dir.join("p.tm");
    std::fs::write(&src, program).unwrap();

    assert_cmd::Command::cargo_bin("redextape")
        .unwrap()
        .args(["emit", src.to_str().unwrap(), "--lang", "tm", "--encoding", "unary"])
        .args(["--reduce", list, "-o", art.to_str().unwrap()])
        .assert()
        .success();
    let text = std::fs::read_to_string(&art).unwrap();
    assert!(text.contains("\nversion 2\n"), "`--reduce {list}` must write a version 2 file");
    assert!(text.lines().any(|l| l.starts_with("reduced ")), "`--reduce {list}` must write a `reduced` line");

    let run = |args: &[&str]| {
        let done = assert_cmd::Command::cargo_bin("redextape").unwrap().args(args).assert().success();
        String::from_utf8(done.get_output().stdout.clone()).unwrap()
    };
    (run(&["run", art.to_str().unwrap()]), run(&["run", src.to_str().unwrap(), "--backend", "reference"]))
}

#[test]
fn a_file_reduced_to_one_tape_runs_to_the_reference_answer() {
    let (reduced, reference) = reduced_and_reference_answers("roundtrip-single-tape", "5 - 3", "single-tape");
    assert_eq!(reference, "2\n", "the reference answer for `5 - 3`");
    assert_eq!(reduced, reference);
}

#[test]
#[ignore = "slow tier: run via scripts/check-slow.sh"]
fn a_file_reduced_through_all_three_stages_runs_to_the_reference_answer() {
    let (reduced, reference) =
        reduced_and_reference_answers("roundtrip-all-three", "let a: Nat = 5; a - 3", "fold, single-tape, two-symbol");
    assert_eq!(reference, "2\n", "the reference answer for `let a: Nat = 5; a - 3`");
    assert_eq!(reduced, reference);
}

/// A reduced file whose result is a function: `run` undoes each reduction and reads the closure's
/// cell as `<fn>`, the line the reference prints for the program.
#[test]
fn a_reduced_file_of_a_function_valued_program_runs_to_the_reference_answer() {
    for (i, list) in ["fold", "fold, single-tape"].into_iter().enumerate() {
        let (reduced, reference) =
            reduced_and_reference_answers(&format!("roundtrip-fn-reduced-{i}"), "|x| x + 1", list);
        assert_eq!((reduced.as_str(), reference.as_str()), ("<fn>\n", "<fn>\n"), "--reduce {list}");
    }
}

#[test]
#[ignore = "slow tier: run via scripts/check-slow.sh"]
fn a_function_valued_file_reduced_through_all_three_stages_runs_to_the_reference_answer() {
    let (reduced, reference) =
        reduced_and_reference_answers("roundtrip-fn-all-three", "|x| x + 1", "fold, single-tape, two-symbol");
    assert_eq!((reduced.as_str(), reference.as_str()), ("<fn>\n", "<fn>\n"));
}

/// `redextape <args>` run for real: the exit code, stdout and stderr. Shared with the function-valued
/// table below, which compares whole outcomes rather than asserting a success.
#[allow(clippy::unwrap_used)]
fn redextape(args: &[&str]) -> (Option<i32>, String, String) {
    let o = assert_cmd::Command::cargo_bin("redextape").unwrap().args(args).output().unwrap();
    (o.status.code(), String::from_utf8(o.stdout).unwrap(), String::from_utf8(o.stderr).unwrap())
}

/// `run`'s flags for the machine of each kind.
fn tm_backends() -> Vec<Vec<&'static str>> {
    MachineKind::ALL.iter().map(|kind| vec!["--backend", "tm", "--encoding", kind.name()]).collect()
}

/// Each file `emit` writes that `run` reads, as its extension and `emit`'s flags for it: the `.rxm` file, then
/// the `.tm` file of each kind of machine.
fn file_forms() -> Vec<(&'static str, Vec<&'static str>)> {
    let tm = MachineKind::ALL.iter().map(|kind| ("tm", vec!["--lang", "tm", "--encoding", kind.name()]));
    std::iter::once(("rxm", vec!["--lang", "rxm"])).chain(tm).collect()
}

/// `emit <src> --lang tm --reduce <list> --encoding <encoding> --field-width <width> -o <art>`, run for real.
#[allow(clippy::unwrap_used)]
fn emit_reduced_at_width(
    src: &std::path::Path,
    art: &std::path::Path,
    list: &str,
    encoding: &str,
    width: u32,
) -> (Option<i32>, String, String) {
    let (src, art, width) = (src.to_str().unwrap(), art.to_str().unwrap(), width.to_string());
    redextape(&[
        "emit",
        src,
        "--lang",
        "tm",
        "--reduce",
        list,
        "--encoding",
        encoding,
        "--field-width",
        &width,
        "-o",
        art,
    ])
}

/// `Ok` if `holds`, else `miss()`: each case stops at its first miss, and its test reports every case's, so
/// a width that breaks cannot hide behind an earlier one.
fn check(holds: bool, miss: impl FnOnce() -> String) -> Result<(), String> {
    if holds { Ok(()) } else { Err(miss()) }
}

/// Panics naming each case whose `Err` `cases` holds.
fn assert_no_misses(cases: impl IntoIterator<Item = Result<(), String>>) {
    let misses: Vec<String> = cases.into_iter().filter_map(Result::err).collect();
    assert!(misses.is_empty(), "{} cases missed:\n{}", misses.len(), misses.join("\n"));
}

/// A TM file's lines before its first `state ` line: `tapes`, `start`, the header's directives and the `tape`
/// lines. A miss prints this rather than the whole file: the header is all the checks read, and the states after
/// it can be long. It ends at a `state ` line rather than a blank one so that it does not lean on the printer's
/// spacing.
fn header(text: &str) -> String {
    text.lines().take_while(|l| !l.starts_with("state ")).flat_map(|l| [l, "\n"]).collect()
}

/// `--reduce`'s stages, each run alone rather than in combination: every list takes the same reduced path
/// through `emit`, and the tests above run longer lists: `fold, single-tape` and, in the slow tier,
/// `fold, single-tape, two-symbol`.
const STAGES: [&str; 3] = ["fold", "single-tape", "two-symbol"];

/// `program` reduced by `stage` at `--encoding <encoding> --field-width <width>`: it must emit a version 2
/// file whose header keeps the encoding, the width and the stage alone, and which runs back to `value`.
#[allow(clippy::unwrap_used)]
fn reduced_at_width_keeps_it(
    stage: &str,
    width: u32,
    encoding: &str,
    program: &str,
    value: &str,
) -> Result<(), String> {
    let case = format!("--reduce {stage} --encoding {encoding} --field-width {width}, `{program}`");
    let dir = redextape_test_support::ScratchDir::new(&format!(
        "roundtrip-reduced-{stage}-width-{width}-{encoding}-is-{value}"
    ))
    .unwrap();
    let (src, art) = (dir.join("p.rxt"), dir.join("p.tm"));
    std::fs::write(&src, program).unwrap();
    let emitted = emit_reduced_at_width(&src, &art, stage, encoding, width);
    check(emitted.0 == Some(0), || format!("{case} must emit, but exits {:?}: {}", emitted.0, emitted.2))?;
    let text = std::fs::read_to_string(&art).unwrap();
    check(text.contains("\nversion 2\n"), || format!("{case}: a reduced file is version 2:\n{}", header(&text)))?;
    // `fold` writes nothing after its name. What another stage writes after its name describes the machine,
    // not the width, so only the name is held to: `fold`'s line is matched whole, another stage's by its start
    // and by holding no `, `. `write_reduced` puts `, ` between stages, and no symbol is whitespace, so `, `
    // names a stage `--reduce` was not given. A comma alone is not refused: a `two-symbol` symbol can be one.
    let reduced =
        if stage == "fold" { ("reduced fold".to_owned(), true) } else { (format!("reduced {stage} "), false) };
    for (line, whole) in [(format!("encoding {encoding}"), true), reduced, (format!("width {width}"), true)] {
        check(text.lines().any(|l| if whole { l == line } else { l.starts_with(&line) && !l.contains(", ") }), || {
            let says = if whole {
                format!("say `{line}`")
            } else {
                format!("have a line starting `{line}` and naming no other stage")
            };
            format!("{case}: the reduced header must {says}:\n{}", header(&text))
        })?;
    }
    let ran = redextape(&["run", art.to_str().unwrap()]);
    let want = format!("{value}\n");
    check((ran.0, ran.1.as_str()) == (Some(0), want.as_str()), || {
        format!("{case}: `run` must print {value} at exit 0, not {:?} at {:?}: {}", ran.1, ran.0, ran.2)
    })
}

/// **A NARROW PIN SURVIVES `--reduce`, UNDER EVERY STAGE.** Widths 1 to 3 are under the auto-fit search's
/// floor, so only a pin can put one on the file. `0` fits a field of 1 to 3 cells in both encodings, and `1 + 2`
/// one of 2 or 3 in binary, a value that needs more than one cell. Each file, reduced by each stage of `STAGES`,
/// must keep its width on its header and run back to the program's value: a reduced path that ignored the pin,
/// or raised it to the search's floor, would still run back to the value, so the header's `width` line is what
/// tells them apart.
///
/// Only the two char encodings are here and in the reduced tests below: a reduction needs cells that are single
/// characters, and the symbolic machine has no field to pin.
#[test]
fn a_reduced_file_keeps_a_narrow_pinned_width_and_runs_back() {
    let cases = [
        (1, "unary", "0", "0"),
        (1, "binary", "0", "0"),
        (2, "unary", "0", "0"),
        (2, "binary", "0", "0"),
        (2, "binary", "let a: Nat = 1; a + 2", "3"),
        (3, "unary", "0", "0"),
        (3, "binary", "0", "0"),
        (3, "binary", "let a: Nat = 1; a + 2", "3"),
    ];
    assert_no_misses(STAGES.into_iter().flat_map(|stage| {
        cases.map(|(width, encoding, program, value)| reduced_at_width_keeps_it(stage, width, encoding, program, value))
    }));
}

/// `program`, which fits no `width`-cell field, reduced by `stage` at `--encoding <encoding> --field-width
/// <width>`: it must be the pinned overflow, naming the width and the flag, at exit 2 with nothing on stdout,
/// and must write nothing at a path no earlier run has written to.
#[allow(clippy::unwrap_used)]
fn reduced_at_width_is_refused(stage: &str, width: u32, encoding: &str, program: &str) -> Result<(), String> {
    let case = format!("--reduce {stage} --encoding {encoding} --field-width {width}, `{program}`");
    let dir = redextape_test_support::ScratchDir::new(&format!(
        "roundtrip-reduced-{stage}-width-{width}-overflow-{encoding}"
    ))
    .unwrap();
    let (src, art) = (dir.join("p.rxt"), dir.join("refused.tm"));
    std::fs::write(&src, program).unwrap();
    check(!art.exists(), || format!("{case}: the refusal's output path must be fresh"))?;
    let (code, stdout, stderr) = emit_reduced_at_width(&src, &art, stage, encoding, width);
    check((code, stdout.as_str()) == (Some(2), ""), || {
        format!("{case}: must exit 2 with nothing on stdout, not {code:?} and {stdout:?}: {stderr}")
    })?;
    let overflow =
        format!("does not fit a tape field of width {width}, which is where `--field-width {width}` pinned it");
    check(stderr.contains(&overflow), || {
        format!("{case}: the pinned overflow, naming the width and the flag: {stderr}")
    })?;
    check(!art.exists(), || format!("{case}: the refusal must leave no file behind"))
}

/// **A NARROW PIN THAT DOES NOT FIT IS REFUSED UNDER EVERY `--reduce` STAGE AS IT IS WITHOUT.** `1 + 2` fits no
/// 1-cell field in either encoding, and `40 + 2` no field of 2 or 3 cells. Each case runs under each stage of
/// `STAGES`.
#[test]
fn a_reduced_emit_at_a_narrow_pin_that_does_not_fit_is_the_pinned_overflow_and_writes_nothing() {
    let cases = [
        (1, "unary", "1 + 2"),
        (1, "binary", "1 + 2"),
        (2, "unary", "40 + 2"),
        (2, "binary", "40 + 2"),
        (3, "unary", "40 + 2"),
        (3, "binary", "40 + 2"),
    ];
    assert_no_misses(STAGES.into_iter().flat_map(|stage| {
        cases.map(|(width, encoding, program)| reduced_at_width_is_refused(stage, width, encoding, program))
    }));
}

/// The same oracle, the second of the two artifact forms `run` executes (`.tm`'s, above, is the
/// first): `emit --lang rxm` then `run` on the emitted `.rxm` file, compiled to the register
/// machine rather than a Turing machine.
#[test]
fn emit_then_run_rxm_reproduces_the_reference_answer() {
    let dir = redextape_test_support::ScratchDir::new("roundtrip-rxm").unwrap();
    let src = dir.join("p.rxt");
    let art = dir.join("p.rxm");
    std::fs::write(&src, "[1, 2, 3]").unwrap();

    assert_cmd::Command::cargo_bin("redextape")
        .unwrap()
        .args(["emit", src.to_str().unwrap(), "--lang", "rxm", "-o", art.to_str().unwrap()])
        .assert()
        .success();

    assert_cmd::Command::cargo_bin("redextape")
        .unwrap()
        .args(["run", art.to_str().unwrap()])
        .assert()
        .success()
        .stdout("[1, 2, 3]\n");
}

/// The rxm round trip from an rxC program: the `.rxm` file prints as the register machine's own
/// listing language prints a list, `[4, 3, 2, 1]`, where `run` on the `.rxc` prints `{4, 3, 2, 1}`.
#[test]
fn emit_then_run_rxm_of_an_rxc_program_reproduces_the_reference_answer() {
    let dir = redextape_test_support::ScratchDir::new("roundtrip-rxm-c").unwrap();
    let src = dir.join("countdown.rxc");
    let art = dir.join("countdown.rxm");
    let example = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/examples/countdown.rxc");
    std::fs::copy(example, &src).unwrap();

    assert_cmd::Command::cargo_bin("redextape")
        .unwrap()
        .args(["emit", src.to_str().unwrap(), "--lang", "rxm", "-o", art.to_str().unwrap()])
        .assert()
        .success();

    assert_cmd::Command::cargo_bin("redextape")
        .unwrap()
        .args(["run", art.to_str().unwrap()])
        .assert()
        .success()
        .stdout("[4, 3, 2, 1]\n");
}

/// An ML variant prints in ML's spelling from the `.rxml` source, `[Square 3; Rect (2, 5)]`, and the
/// `.rxm` file it emits, in either currying mode, prints it as the register machine's own listing
/// language prints a variant, `[Square(3), Rect(2, 5)]`: the file carries the declarations, not the
/// source's language. A type with a parameter declares it in the header as `option<A>`.
#[test]
fn an_ml_variant_prints_in_ml_spelling_and_its_rxm_file_in_rxm_spelling() {
    let programs = [
        (
            "type shape = Square of nat | Rect of nat * nat\nlet main = [Square 3; Rect (2, 5)]\n",
            "[Square 3; Rect (2, 5)]\n",
            "[Square(3), Rect(2, 5)]\n",
        ),
        ("type 'a option = None | Some of 'a\nlet main = Some 3\n", "Some 3\n", "Some(3)\n"),
        ("let main = Some 3\n", "Some 3\n", "Some(3)\n"),
    ];
    let (mut got, mut want, mut stderr) = (Vec::new(), Vec::new(), String::new());
    for (i, (program, source, listing)) in programs.into_iter().enumerate() {
        let dir = redextape_test_support::ScratchDir::new(&format!("roundtrip-ml-variant-{i}")).unwrap();
        let src = dir.join("p.rxml");
        std::fs::write(&src, program).unwrap();
        for mode in [&[][..], &["--ml-currying", "all-at-once"][..]] {
            let (code, out, err) = redextape(&[&["--no-config", "run", src.to_str().unwrap()][..], mode].concat());
            got.push((program, mode.join(" "), "source", vec![code], out));
            want.push((program, mode.join(" "), "source", vec![Some(0)], source.to_owned()));
            stderr += &err;
            let art = dir.join("p.rxm");
            let emitted = redextape(
                &[
                    &["--no-config", "emit", src.to_str().unwrap(), "--lang", "rxm", "-o", art.to_str().unwrap()][..],
                    mode,
                ]
                .concat(),
            );
            let header = std::fs::read_to_string(&art).unwrap_or_default();
            assert!(header.lines().any(|l| l.starts_with("enum ")), "{program}: the rxm file declares its type");
            let ran = redextape(&["--no-config", "run", art.to_str().unwrap()]);
            got.push((program, mode.join(" "), "rxm", vec![emitted.0, ran.0], ran.1));
            want.push((program, mode.join(" "), "rxm", vec![Some(0), Some(0)], listing.to_owned()));
            stderr += &(emitted.2 + &ran.2);
        }
    }
    assert_eq!(got, want, "stderr:\n{stderr}");
    let dir = redextape_test_support::ScratchDir::new("roundtrip-ml-variant-header").unwrap();
    let src = dir.join("p.rxml");
    std::fs::write(&src, programs[1].0).unwrap();
    let (code, out, err) = redextape(&["--no-config", "emit", src.to_str().unwrap(), "--lang", "rxm"]);
    assert_eq!(code, Some(0), "{err}");
    assert!(out.lines().any(|l| l == "enum option<A> { None, Some(A) }"), "{out}");
}

/// An rxC struct prints with C's designators from every source backend, and the `.rxm` file it emits
/// prints it as the register machine's own listing language prints a record, `point { x: 3, y: 8 }`.
#[test]
fn an_rxc_struct_prints_with_designators_from_every_backend_and_in_rxm_spelling_from_its_file() {
    let dir = redextape_test_support::ScratchDir::new("roundtrip-c-struct").unwrap();
    let src = dir.join("point.rxc");
    let art = dir.join("point.rxm");
    std::fs::write(
        &src,
        "struct point { nat x; nat y; };\n\
         struct point mk(nat n) { return (struct point){.y = n + 1, .x = n}; }\n\
         struct point main() { struct point p = mk(3); p.y *= 2; return p; }\n",
    )
    .unwrap();
    let (mut got, mut want, mut stderr) = (Vec::new(), Vec::new(), String::new());
    for backend in ["reference", "lambda", "tm"] {
        let (code, out, err) = redextape(&["--no-config", "run", src.to_str().unwrap(), "--backend", backend]);
        got.push((backend, code, out));
        want.push((backend, Some(0), "{.x = 3, .y = 8}\n".to_owned()));
        stderr += &err;
    }
    let emitted =
        redextape(&["--no-config", "emit", src.to_str().unwrap(), "--lang", "rxm", "-o", art.to_str().unwrap()]);
    let ran = redextape(&["--no-config", "run", art.to_str().unwrap()]);
    got.push(("rxm", emitted.0.and(ran.0), ran.1));
    want.push(("rxm", Some(0), "point { x: 3, y: 8 }\n".to_owned()));
    stderr += &(emitted.2 + &ran.2);
    assert_eq!(got, want, "stderr:\n{stderr}");
}

#[test]
fn compiled_headers_report_incompatible_c_result_names() {
    let dir = redextape_test_support::ScratchDir::new("roundtrip-c-result-name").unwrap();
    let src = dir.join("names.rxc");
    for (tag, member) in [("_", "x"), ("point", "_")] {
        std::fs::write(
            &src,
            format!(
                "struct {tag} {{ nat {member}; }}; struct {tag} main() {{ return (struct {tag}){{.{member} = 3}}; }}"
            ),
        )
        .unwrap();
        for (_, target) in file_forms() {
            let (code, out, err) = redextape(&[&["--no-config", "emit", src.to_str().unwrap()], &target[..]].concat());
            assert_eq!(code, Some(2), "{err}");
            assert!(out.is_empty(), "{out}");
            assert!(err.contains("name `_`") && !err.contains("nests"), "{target:?}: {err}");
        }
    }
}

/// The rxm oracle on a higher-order program: a closure over `n` passed to `map` as a value.
/// `lower_rxm` alone refuses it, so it emits only because `emit --lang rxm` lowers through the
/// defunctionalising fallback `emit --lang tm` and `run --backend tm` use, and the file it writes must
/// still run to the answer the program itself gives.
#[test]
fn emit_then_run_rxm_of_a_higher_order_program_reproduces_the_reference_answer() {
    let dir = redextape_test_support::ScratchDir::new("roundtrip-rxm-higher-order").unwrap();
    let src = dir.join("p.rxt");
    let art = dir.join("p.rxm");
    std::fs::write(
        &src,
        "fn map(xs, f) { if is_empty(xs) { nil } else { cons(f(head(xs)), map(tail(xs), f)) } }\n\
         let n = 2;\n\
         map([1, 2, 3], |x| x + n)\n",
    )
    .unwrap();

    assert_cmd::Command::cargo_bin("redextape")
        .unwrap()
        .args(["emit", src.to_str().unwrap(), "--lang", "rxm", "-o", art.to_str().unwrap()])
        .assert()
        .success();

    let run = |path: &std::path::Path| {
        let done = assert_cmd::Command::cargo_bin("redextape")
            .unwrap()
            .args(["run", path.to_str().unwrap()])
            .assert()
            .success();
        String::from_utf8(done.get_output().stdout.clone()).unwrap()
    };
    let reference = run(&src);
    assert_eq!(reference, "[3, 4, 5]\n", "the reference answer");
    assert_eq!(run(&art), reference);
}

/// A function-valued program through the machine and the file of every kind: `emit` writes its type
/// on the `result` line, and `run` on the file prints what the reference prints for the program. The
/// table is compared whole, so a failure shows every case it reaches rather than the first.
#[test]
fn emit_then_run_of_a_function_valued_program_prints_what_the_reference_prints() {
    let forms = file_forms();
    let (mut got, mut want, mut stderr) = (Vec::new(), Vec::new(), String::new());
    let programs = [("|x| x + 1", "<fn>\n"), ("[|x| x + 1]", "[<fn>]\n"), ("|f| f(1)", "<fn>\n"), ("|| 1", "<fn>\n")];
    for (i, (program, printed)) in programs.into_iter().enumerate() {
        let dir = redextape_test_support::ScratchDir::new(&format!("roundtrip-fn-{i}")).unwrap();
        let src = dir.join("p.rxt");
        std::fs::write(&src, program).unwrap();
        for backend in std::iter::once(vec!["--backend", "reference"]).chain(tm_backends()) {
            let (code, out, err) = redextape(&[&["run", src.to_str().unwrap()], &backend[..]].concat());
            got.push((program, backend.join(" "), vec![code], out));
            want.push((program, backend.join(" "), vec![Some(0)], printed.to_owned()));
            stderr += &err;
        }
        for (j, (ext, args)) in forms.iter().enumerate() {
            let art = dir.join(format!("p{j}.{ext}"));
            let emitted =
                redextape(&[&["emit", src.to_str().unwrap()][..], args, &["-o", art.to_str().unwrap()]].concat());
            let ran = redextape(&["run", art.to_str().unwrap()]);
            got.push((program, args.join(" "), vec![emitted.0, ran.0], ran.1));
            want.push((program, args.join(" "), vec![Some(0), Some(0)], printed.to_owned()));
            stderr += &(emitted.2 + &ran.2);
        }
    }
    assert_eq!(got, want, "stderr:\n{stderr}");
}

/// Strings and characters print as their literals from every backend and every file form, each reading the
/// value by the program's type. The unary machine and its file run only the programs whose code points are all
/// below 64, which is all unary holds. Compared whole, as the function-valued table is.
#[test]
fn strings_and_chars_print_as_their_literals_from_every_backend_and_file() {
    let (mut got, mut want, mut stderr) = (Vec::new(), Vec::new(), String::new());
    let programs = [
        ("\"hi\"", "\"hi\"\n", false),
        ("chars(\"Ok\")", "['O', 'k']\n", false),
        ("['!', '\\'']", "['!', '\\'']\n", true),
        ("[\"1\\t2\", \"\"]", "[\"1\\t2\", \"\"]\n", true),
        ("char(code('0') + 1)", "'1'\n", true),
    ];
    for (i, (program, printed, below_64)) in programs.into_iter().enumerate() {
        let dir = redextape_test_support::ScratchDir::new(&format!("roundtrip-str-{i}")).unwrap();
        let src = dir.join("p.rxt");
        std::fs::write(&src, program).unwrap();
        let holds = |flags: &[&str]| below_64 || !flags.contains(&MachineKind::Unary.name());
        let backends =
            ["reference", "lambda"].map(|backend| vec!["--backend", backend]).into_iter().chain(tm_backends());
        for backend in backends.filter(|flags| holds(flags)) {
            let (code, out, err) = redextape(&[&["run", src.to_str().unwrap()], &backend[..]].concat());
            got.push((program, backend.join(" "), vec![code], out));
            want.push((program, backend.join(" "), vec![Some(0)], printed.to_owned()));
            stderr += &err;
        }
        for (j, (ext, args)) in file_forms().iter().filter(|(_, flags)| holds(flags)).enumerate() {
            let art = dir.join(format!("p{j}.{ext}"));
            let emitted =
                redextape(&[&["emit", src.to_str().unwrap()][..], args, &["-o", art.to_str().unwrap()]].concat());
            let ran = redextape(&["run", art.to_str().unwrap()]);
            got.push((program, args.join(" "), vec![emitted.0, ran.0], ran.1));
            want.push((program, args.join(" "), vec![Some(0), Some(0)], printed.to_owned()));
            stderr += &(emitted.2 + &ran.2);
        }
    }
    assert_eq!(got, want, "stderr:\n{stderr}");
}

/// `src` emitted as `--lang <lang>`, its `result` line replaced by `result <ty>`, then run: the exit
/// code, stdout and stderr. A header that lies about a function is what this writes.
#[allow(clippy::unwrap_used)]
fn run_with_result_edited(case: &str, src: &str, lang: &str, ty: &str) -> (Option<i32>, String, String) {
    let dir = redextape_test_support::ScratchDir::new(case).unwrap();
    let (prog, art) = (dir.join("p.rxt"), dir.join(format!("p.{lang}")));
    std::fs::write(&prog, src).unwrap();
    assert_cmd::Command::cargo_bin("redextape")
        .unwrap()
        .args(["emit", prog.to_str().unwrap(), "--lang", lang, "-o", art.to_str().unwrap()])
        .assert()
        .success();
    let text = std::fs::read_to_string(&art).unwrap();
    assert_eq!(text.lines().filter(|l| l.starts_with("result ")).count(), 1, "one `result` line in {case}");
    let edited: String = text
        .lines()
        .map(|l| if l.starts_with("result ") { format!("result {ty}\n") } else { format!("{l}\n") })
        .collect();
    std::fs::write(&art, edited).unwrap();
    let ran =
        assert_cmd::Command::cargo_bin("redextape").unwrap().args(["run", art.to_str().unwrap()]).output().unwrap();
    (ran.status.code(), String::from_utf8(ran.stdout).unwrap(), String::from_utf8(ran.stderr).unwrap())
}

/// A `.rxm` header that names a function where the run left no closure is the file's lie, exit 1, even
/// where the word addresses a heap cell: `rr` made by `li` (the first two), a cell whose head was made
/// by `cons` (a list, then a closure pointer), and a closure's `li`-made tag word read as a function.
#[test]
fn a_function_header_over_words_no_closure_was_made_from_is_refused() {
    let fun = "(Nat) -> Nat";
    for (case, src, ty) in [
        ("fn-header-li-over-cells", "let xs = [1, 2]; 1", fun),
        ("fn-header-li-bool", "let xs = [1]; true", fun),
        ("fn-header-list-of-lists", "[[1]]", fun),
        ("fn-header-list-of-closures", "[|x| x + 1]", fun),
        ("fn-header-closure-tag", "let f = |y| y; |x| x + 1", "List<(Nat) -> Nat>"),
    ] {
        let (code, stdout, stderr) = run_with_result_edited(case, src, "rxm", ty);
        assert_eq!(code, Some(1), "`{src}` headered `{ty}`: {stdout}{stderr}");
        assert!(stderr.contains(&format!("its result does not decode as `{ty}`")), "`{src}`: {stderr}");
    }
}

/// What the check cannot tell from a closure, pinned so that a change to it is deliberate: a list of
/// values is laid out as a closure is, tags and all (`[1]` is a closure with tag 1 and no captures,
/// `[1, 2]` one capturing 2), and a `.tm` tape carries no tags, so an `li`-made word passes there.
#[test]
fn a_function_header_over_a_list_of_values_reads_as_a_function() {
    for (case, src, lang) in [
        ("fn-miss-one", "let a: Nat = 1; [a]", "rxm"),
        ("fn-miss-two", "let a: Nat = 1; [a, 2]", "rxm"),
        ("fn-miss-tm", "let xs = [1, 2]; 1", "tm"),
    ] {
        let (code, stdout, stderr) = run_with_result_edited(case, src, lang, "(Nat) -> Nat");
        assert_eq!((code, stdout.as_str()), (Some(0), "<fn>\n"), "`{src}` as .{lang}: {stderr}");
    }
}

/// An enum prints by its declaration from every backend and every file form: `--backend reference`, `lambda`
/// and `tm` on each kind of machine run separately, then each file `emit` writes, run with no `--backend`,
/// reading the declarations its header carries, the library's `Option` among them. A function
/// field prints as `<fn>` everywhere, λ's included, since the value around it is not a function. Compared
/// whole, as the function-valued table is.
#[test]
fn an_enum_prints_by_its_declaration_from_every_backend_and_file() {
    let (mut got, mut want, mut stderr) = (Vec::new(), Vec::new(), String::new());
    let programs = [
        (
            "enum Tree { Leaf, Node(Tree, Nat, Tree) } fn build(n: Nat) -> Tree { if n == 0 { Tree::Leaf } else { Tree::Node(build(n - 1), n, Tree::Leaf) } } build(3)",
            "Node(Node(Node(Leaf, 1, Leaf), 2, Leaf), 3, Leaf)\n",
        ),
        ("enum Op { Inc(fn(Nat) -> Nat), Const(Nat) } [Op::Inc(|x| x + 1), Op::Const(2)]", "[Inc(<fn>), Const(2)]\n"),
        // The library's `Option`, which the program does not declare.
        ("[4].first()", "Some(4)\n"),
    ];
    let forms = file_forms();
    for (i, (program, printed)) in programs.into_iter().enumerate() {
        let dir = redextape_test_support::ScratchDir::new(&format!("roundtrip-enum-{i}")).unwrap();
        let src = dir.join("p.rxt");
        std::fs::write(&src, program).unwrap();
        let backends = ["reference", "lambda"].map(|backend| vec!["--backend", backend]);
        for backend in backends.into_iter().chain(tm_backends()) {
            let (code, out, err) = redextape(&[&["run", src.to_str().unwrap()], &backend[..]].concat());
            got.push((program, backend.join(" "), vec![code], out));
            want.push((program, backend.join(" "), vec![Some(0)], printed.to_owned()));
            stderr += &err;
        }
        for (j, (ext, args)) in forms.iter().enumerate() {
            let art = dir.join(format!("p{j}.{ext}"));
            let emitted =
                redextape(&[&["emit", src.to_str().unwrap()][..], args, &["-o", art.to_str().unwrap()]].concat());
            let header = std::fs::read_to_string(&art).unwrap_or_default();
            assert!(header.lines().any(|l| l.starts_with("enum ")), "{program}: the {ext} file declares its enum");
            let ran = redextape(&["run", art.to_str().unwrap()]);
            got.push((program, args.join(" "), vec![emitted.0, ran.0], ran.1));
            want.push((program, args.join(" "), vec![Some(0), Some(0)], printed.to_owned()));
            stderr += &(emitted.2 + &ran.2);
        }
    }
    assert_eq!(got, want, "stderr:\n{stderr}");
}

/// A compiled file whose value is past a limit on its depth or its types is refused by the decode, exit 2, with one
/// line for what happened and one for the limits. The first program nests lists inside each `S`, so a decode that
/// counted only the `S` would recurse thirty times deeper than its limit. Its one `.tm` case is symbolic, since the
/// binary machine meets the step cap before it halts.
#[test]
fn an_emitted_file_whose_value_is_past_a_decode_limit_exits_2_and_names_the_limits() {
    let field = format!("{}N{}", "List<".repeat(30), ">".repeat(30));
    let nested = format!("{}n{}", "[".repeat(30), "]".repeat(30));
    let deep = format!("enum N {{ Z, S({field}) }} let mut n = N::Z; for _i in 0..511 {{ n = N::S({nested}); }} n");
    let layered = |field: &str, layers: usize| {
        let (open, close) = ("P::S(".repeat(layers), ")".repeat(layers));
        format!("enum P<T> {{ Z(List<T>), S(P<{field}>) }} let p: P<Nat> = {open}P::Z([]){close}; p")
    };
    let (doubling, nesting) = (layered("(T, T)", 12), layered("List<List<List<List<T>>>>", 16));
    let (rxm, tm) = (["--lang", "rxm"].as_slice(), ["--lang", "tm", "--encoding", "binary"].as_slice());
    let symbolic = ["--lang", "tm", "--encoding", "symbolic"].as_slice();
    let dir = redextape_test_support::ScratchDir::new("roundtrip-decode-limit").unwrap();
    let src = dir.join("p.rxt");
    for (program, ext, lang, held) in [
        (&deep, "rxm", rxm, " ran and computed a result, "),
        (&doubling, "rxm", rxm, " ran and computed a result, "),
        (&nesting, "rxm", rxm, " ran and computed a result, "),
        (&doubling, "tm", tm, "'s tapes hold a result, "),
        (&nesting, "tm", tm, "'s tapes hold a result, "),
        (&deep, "tm", symbolic, "'s tapes hold a result, "),
        (&doubling, "tm", symbolic, "'s tapes hold a result, "),
        (&nesting, "tm", symbolic, "'s tapes hold a result, "),
    ] {
        let art = dir.join(format!("p.{ext}"));
        std::fs::write(&src, program).unwrap();
        let (code, _, err) =
            redextape(&[&["emit", src.to_str().unwrap()][..], lang, &["-o", art.to_str().unwrap()]].concat());
        assert_eq!(code, Some(0), "{program}: {err}");
        let (code, out, err) = redextape(&["run", art.to_str().unwrap()]);
        assert_eq!((code, out.as_str()), (Some(2), ""), "{program} by {lang:?}: {err}");
        assert_eq!(
            err,
            format!(
                "error: `{}`{held}but it or its type is too large or too deep to decode\n  Decoding limits how large \
                 and how deep a result and its types can get; the value may be entirely valid — this is the tool's \
                 limit, not the file's\n",
                art.display()
            ),
            "{program} by {lang:?}"
        );
    }
}

/// `--optimize` gives `map-fold.rxml`'s answer, which its TMs as built do not reach within their caps:
/// through `run` on each kind of machine, and through each file `emit --optimize` writes, the `.rxm`, the
/// `.tm` of each kind and the folded `.tm` of each char encoding, read back by `run`. Each `.tm` restores only
/// the locals a call site keeps live, under states of that site's own, and none restores the whole bank, whose
/// state a char machine calls `ret.restore` and the symbolic one `ret.dispatch`.
#[test]
fn map_fold_runs_to_its_answer_optimized_through_run_and_every_emitted_file() {
    let example = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/examples/map-fold.rxml");
    let dir = redextape_test_support::ScratchDir::new("roundtrip-optimize").unwrap();
    for backend in tm_backends() {
        let (code, out, err) = redextape(&[&["run", "--optimize", example], &backend[..]].concat());
        assert_eq!((code, out.as_str(), err.as_str()), (Some(0), "9\n", ""), "{backend:?}");
    }
    let mut emits: Vec<_> = file_forms()
        .into_iter()
        .enumerate()
        .map(|(i, (ext, flags))| (dir.join(format!("p{i}.{ext}")), flags))
        .collect();
    // Not `MachineKind::ALL`: a reduction needs cells that are single characters.
    for kind in EncodingKind::ALL {
        let folded = vec!["--lang", "tm", "--encoding", kind.name(), "--reduce", "fold"];
        emits.push((dir.join(format!("{}-folded.tm", kind.name())), folded));
    }
    for (art, flags) in emits {
        let mut args = vec!["emit", example, "--optimize", "-o", art.to_str().unwrap()];
        args.extend(flags);
        let (code, _, err) = redextape(&args);
        assert_eq!((code, err.as_str()), (Some(0), ""), "{args:?}");
        let (code, out, err) = redextape(&["run", art.to_str().unwrap()]);
        assert_eq!((code, out.as_str(), err.as_str()), (Some(0), "9\n", ""), "{}", art.display());
        if art.extension().is_some_and(|e| e == "tm") && !args.contains(&"--reduce") {
            let text = std::fs::read_to_string(&art).unwrap();
            let symbolic = args.contains(&MachineKind::Symbolic.name());
            let (one_site, whole_bank) = if symbolic { ("ret.pop", "ret.dispatch") } else { ("ret.r0", "ret.restore") };
            assert!(text.contains(one_site) && !text.contains(whole_bank), "{}", art.display());
        }
    }
}

/// `-O`, `--opt` and `--no-opt` reach the emitted rxm: `-O 0` is the program as built and `-O 2` the
/// `--optimize` one, byte for byte, and the pass flags apply left to right on top of the level.
#[test]
fn opt_levels_and_pass_flags_shape_the_emitted_rxm() {
    let dir = redextape_test_support::ScratchDir::new("roundtrip-opt-levels").unwrap();
    let go = dir.join("go.rxt");
    std::fs::write(&go, "fn go(n, a, b) { if n == 0 { a * 10 + b } else { go(n - 1, b, a) } } go(3, 1, 2)\n").unwrap();
    let dead = dir.join("dead.rxt");
    std::fs::write(&dead, "let dead = 42; 7\n").unwrap();
    let emit = |path: &std::path::Path, flags: &[&str]| {
        let mut args = vec!["emit", path.to_str().unwrap(), "--lang", "rxm"];
        args.extend(flags);
        let (code, out, err) = redextape(&args);
        assert_eq!((code, err.as_str()), (Some(0), ""), "{args:?}");
        out
    };
    for path in [&go, &dead] {
        assert_eq!(emit(path, &["-O0"]), emit(path, &[]), "{}", path.display());
        assert_eq!(emit(path, &["-O2"]), emit(path, &["--optimize"]), "{}", path.display());
    }
    // The self call is `go`'s second `call\tgo.0`, after the root's.
    let calls = |text: &str| text.matches("call\tgo.0").count();
    let o2 = emit(&go, &["-O2"]);
    assert_eq!(emit(&go, &["-O2", "--no-opt", "tco", "--opt", "tco"]), o2);
    assert_eq!(calls(&o2), 1);
    let tco_off = emit(&go, &["-O2", "--opt", "tco", "--no-opt", "tco"]);
    assert_ne!(tco_off, o2);
    assert_eq!(calls(&tco_off), 2);

    assert!(emit(&dead, &["-O0"]).contains("#42"));
    assert!(!emit(&dead, &["-O0", "--opt", "dce"]).contains("#42"));
}

/// `-O 2` runs `map-fold.rxml` to its answer, and a `.tm` emitted at `-O 1` runs back to the same one.
#[test]
fn map_fold_runs_at_opt_level_2_and_round_trips_a_tm_emitted_at_opt_level_1() {
    let example = concat!(env!("CARGO_MANIFEST_DIR"), "/../../web/src/examples/map-fold.rxml");
    let (code, out, err) = redextape(&["run", "--backend", "tm", "-O2", example]);
    assert_eq!((code, out.as_str(), err.as_str()), (Some(0), "9\n", ""));
    let dir = redextape_test_support::ScratchDir::new("roundtrip-opt-level-1").unwrap();
    let art = dir.join("out.tm");
    let (code, _, err) = redextape(&["emit", example, "--lang", "tm", "-O1", "-o", art.to_str().unwrap()]);
    assert_eq!((code, err.as_str()), (Some(0), ""));
    let (code, out, err) = redextape(&["run", art.to_str().unwrap()]);
    assert_eq!((code, out.as_str(), err.as_str()), (Some(0), "9\n", ""));
}

/// `--opt live-frames` changes the machine `emit --lang tm` writes and not the rxm program: over `-O 0` the
/// rxm is the program as built, and the `.tm` it writes runs back to the same answer `run` gives.
#[test]
fn live_frames_changes_the_machine_and_leaves_the_rxm_as_built() {
    let dir = redextape_test_support::ScratchDir::new("roundtrip-live-frames").unwrap();
    let fib = dir.join("fib.rxt");
    std::fs::write(&fib, "fn fib(n) { if n <= 1 { n } else { fib(n - 1) + fib(n - 2) } } fib(7)\n").unwrap();
    let emit = |lang: &str, flags: &[&str]| {
        let mut args = vec!["emit", fib.to_str().unwrap(), "--lang", lang];
        if lang == "tm" {
            args.extend(["--encoding", "binary"]);
        }
        args.extend(flags);
        let (code, out, err) = redextape(&args);
        assert_eq!((code, err.as_str()), (Some(0), ""), "{args:?}");
        out
    };
    assert_eq!(emit("rxm", &["--opt", "live-frames"]), emit("rxm", &[]));
    let live = emit("tm", &["--opt", "live-frames"]);
    assert_ne!(live, emit("tm", &[]));
    assert_ne!(emit("tm", &["-O2", "--no-opt", "live-frames"]), emit("tm", &["-O2"]));
    let art = dir.join("live.tm");
    std::fs::write(&art, &live).unwrap();
    for args in [
        vec!["run", art.to_str().unwrap()],
        vec!["run", fib.to_str().unwrap(), "--backend", "tm", "--opt", "live-frames"],
    ] {
        let (code, out, err) = redextape(&args);
        assert_eq!((code, out.as_str(), err.as_str()), (Some(0), "13\n", ""), "{args:?}");
    }
}

/// A symbolic file `emit` writes is one `fmt` parses and prints back unchanged, whatever its result type, its
/// optimization and its register tape count.
#[test]
fn an_emitted_symbolic_file_reads_back_as_written() {
    let dir = redextape_test_support::ScratchDir::new("roundtrip-symbolic").unwrap();
    let (src, art) = (dir.join("p.rxt"), dir.join("p.tm"));
    for program in
        ["3 - 5", "[1, 2].map(|x| x - 3)", "|x| x", "enum Shape { Dot, Square(Int) } [Shape::Dot, Shape::Square(3)]"]
    {
        std::fs::write(&src, program).unwrap();
        for flags in [&[][..], &["-O2"], &["--reg-tapes", "1"], &["-O2", "--reg-tapes", "2"]] {
            let emit = ["emit", src.to_str().unwrap(), "--lang", "tm", "--encoding", "symbolic"];
            let (code, _, err) = redextape(&[&emit[..], &["-o", art.to_str().unwrap()], flags].concat());
            assert_eq!((code, err.as_str()), (Some(0), ""), "{program} {flags:?}");
            let (code, out, err) = redextape(&["fmt", "--check", art.to_str().unwrap()]);
            assert_eq!((code, out.as_str(), err.as_str()), (Some(0), "", ""), "{program} {flags:?}");
        }
    }
}

/// A number no tape field holds has a cell of its own on the symbolic machine, which is where `run` and `emit`
/// send a program that outgrew binary: run directly and through its file, it gives the reference's answer.
#[test]
fn the_symbolic_machine_runs_what_no_field_holds() {
    let dir = redextape_test_support::ScratchDir::new("roundtrip-no-field-holds").unwrap();
    let (src, art) = (dir.join("p.rxt"), dir.join("p.tm"));
    let (src, art) = (src.to_str().unwrap(), art.to_str().unwrap());
    std::fs::write(src, "let a: Nat = 18446744073709551615; a + 1").unwrap();
    let answer = (Some(0), "18446744073709551615\n".to_owned(), String::new());
    let symbolic = ["--encoding", "symbolic"];
    assert_eq!(redextape(&["run", src]), answer);
    assert_eq!(redextape(&[&["run", src, "--backend", "tm"], &symbolic[..]].concat()), answer);
    let emitted = redextape(&[&["emit", src, "--lang", "tm", "-o", art], &symbolic[..]].concat());
    assert_eq!(emitted, (Some(0), String::new(), String::new()));
    assert_eq!(redextape(&["run", art]), answer);
}

/// The optimization flags reach the symbolic machine twice, through the rxm program and through its call
/// frames, which `live-frames` alone changes.
#[test]
fn optimization_flags_shape_the_emitted_symbolic_machine() {
    let dir = redextape_test_support::ScratchDir::new("roundtrip-symbolic-opt").unwrap();
    let fib = dir.join("fib.rxt");
    std::fs::write(&fib, "fn fib(n) { if n <= 1 { n } else { fib(n - 1) + fib(n - 2) } } fib(7)\n").unwrap();
    let emit = |flags: &[&str]| {
        let args = [&["emit", fib.to_str().unwrap(), "--lang", "tm", "--encoding", "symbolic"], flags].concat();
        let (code, out, err) = redextape(&args);
        assert_eq!((code, err.as_str()), (Some(0), ""), "{args:?}");
        out
    };
    let built = emit(&[]);
    assert_ne!(emit(&["--opt", "live-frames"]), built);
    assert_ne!(emit(&["-O2", "--no-opt", "live-frames"]), built);
    assert_ne!(emit(&["-O2", "--no-opt", "live-frames"]), emit(&["-O2"]));
}
