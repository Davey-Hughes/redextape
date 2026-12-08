//! `emit` then `run` is the oracle expressed as two shell commands: a program compiled all the way
//! to a Turing machine, written to a file, read back by a parser that shares no code with the
//! compiler, simulated, and decoded to the same value the tree-walker gives. Exercised through the
//! real binary, twice, because that is the whole point.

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

/// `emit --lang tm --reduce <list>` on `program`, then `run` on the reduced file and `run --backend
/// reference` on the program, returning both answers. `5 - 3` is 2 rather than 0, for the reason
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
        .args(["emit", src.to_str().unwrap(), "--lang", "tm", "--reduce", list, "-o", art.to_str().unwrap()])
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
        reduced_and_reference_answers("roundtrip-all-three", "5 - 3", "fold, single-tape, two-symbol");
    assert_eq!(reference, "2\n", "the reference answer for `5 - 3`");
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

/// `emit <src> --lang tm --reduce fold --encoding <encoding> --field-width 1 -o <art>`, run for real.
#[allow(clippy::unwrap_used)]
fn emit_reduced_at_width_1(
    src: &std::path::Path,
    art: &std::path::Path,
    encoding: &str,
) -> (Option<i32>, String, String) {
    let (src, art) = (src.to_str().unwrap(), art.to_str().unwrap());
    redextape(&[
        "emit",
        src,
        "--lang",
        "tm",
        "--reduce",
        "fold",
        "--encoding",
        encoding,
        "--field-width",
        "1",
        "-o",
        art,
    ])
}

/// **A NARROW PIN SURVIVES `--reduce`.** Width 1 is under the auto-fit search's floor, so only the pin
/// can put it on the file. `0` fits a 1-cell field in both encodings, and the reduced file must keep
/// that width on its header and run back to `0`: a reduced path that ignored the pin, or raised it to
/// the search's floor, would still run back to `0`, so the header's `width` line is what tells them
/// apart.
#[test]
fn a_reduced_file_keeps_a_narrow_pinned_width_and_runs_back() {
    for encoding in ["unary", "binary"] {
        let dir = redextape_test_support::ScratchDir::new(&format!("roundtrip-reduced-width-1-{encoding}")).unwrap();
        let (src, art) = (dir.join("p.rxt"), dir.join("p.tm"));
        std::fs::write(&src, "0").unwrap();
        let emitted = emit_reduced_at_width_1(&src, &art, encoding);
        assert_eq!(emitted.0, Some(0), "`0` at --encoding {encoding} --field-width 1 must emit: {}", emitted.2);
        let text = std::fs::read_to_string(&art).unwrap();
        assert!(text.contains("\nversion 2\n"), "--encoding {encoding}: a reduced file is version 2:\n{text}");
        let expected_encoding = format!("encoding {encoding}");
        assert!(
            text.lines().any(|l| l == expected_encoding),
            "--encoding {encoding}: the reduced header must say `{expected_encoding}`:\n{text}"
        );
        assert!(
            text.lines().any(|l| l == "reduced fold"),
            "--encoding {encoding}: the reduced header must say `reduced fold`:\n{text}"
        );
        assert!(
            text.lines().any(|l| l == "width 1"),
            "--encoding {encoding}: the reduced header must keep the pinned width 1:\n{text}"
        );
        let ran = redextape(&["run", art.to_str().unwrap()]);
        assert_eq!((ran.0, ran.1.as_str()), (Some(0), "0\n"), "--encoding {encoding}: {}", ran.2);
    }
}

/// **A NARROW PIN THAT DOES NOT FIT IS REFUSED UNDER `--reduce` AS IT IS WITHOUT.** `1 + 2` fits no
/// 1-cell field in either encoding, so the emit must be the pinned overflow, naming the width and the
/// flag, at exit 2, and must write nothing at a path no earlier run has written to.
#[test]
fn a_reduced_emit_at_a_narrow_pin_that_does_not_fit_is_the_pinned_overflow_and_writes_nothing() {
    for encoding in ["unary", "binary"] {
        let dir =
            redextape_test_support::ScratchDir::new(&format!("roundtrip-reduced-width-1-overflow-{encoding}")).unwrap();
        let (src, art) = (dir.join("p.rxt"), dir.join("refused.tm"));
        std::fs::write(&src, "1 + 2").unwrap();
        assert!(!art.exists(), "the refusal's output path must be fresh");
        let (code, stdout, stderr) = emit_reduced_at_width_1(&src, &art, encoding);
        assert_eq!((code, stdout.as_str()), (Some(2), ""), "--encoding {encoding}: `1 + 2` at width 1: {stderr}");
        assert!(
            stderr.contains("does not fit a 1-cell tape field, which is where `--field-width 1` pinned it"),
            "--encoding {encoding}: the pinned overflow, naming the width and the flag: {stderr}"
        );
        assert!(!art.exists(), "--encoding {encoding}: the refusal must leave no file behind");
    }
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

/// A function-valued program through both file forms and both tape encodings: `emit` writes its type
/// on the `result` line, and `run` on the file prints what the reference prints for the program. The
/// table is compared whole, so a failure shows every case it reaches rather than the first.
#[test]
fn emit_then_run_of_a_function_valued_program_prints_what_the_reference_prints() {
    let forms: [(&str, &[&str]); 3] =
        [("rxm", &["--lang", "rxm"]), ("tm", &["--lang", "tm"]), ("tm", &["--lang", "tm", "--encoding", "binary"])];
    let (mut got, mut want, mut stderr) = (Vec::new(), Vec::new(), String::new());
    let programs = [("|x| x + 1", "<fn>\n"), ("[|x| x + 1]", "[<fn>]\n"), ("|f| f(1)", "<fn>\n"), ("|| 1", "<fn>\n")];
    for (i, (program, printed)) in programs.into_iter().enumerate() {
        let dir = redextape_test_support::ScratchDir::new(&format!("roundtrip-fn-{i}")).unwrap();
        let src = dir.join("p.rxt");
        std::fs::write(&src, program).unwrap();
        let (code, out, err) = redextape(&["run", src.to_str().unwrap(), "--backend", "reference"]);
        got.push((program, "reference".to_owned(), vec![code], out));
        want.push((program, "reference".to_owned(), vec![Some(0)], printed.to_owned()));
        stderr += &err;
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
    for (case, src, lang) in
        [("fn-miss-one", "[1]", "rxm"), ("fn-miss-two", "[1, 2]", "rxm"), ("fn-miss-tm", "let xs = [1, 2]; 1", "tm")]
    {
        let (code, stdout, stderr) = run_with_result_edited(case, src, lang, "(Nat) -> Nat");
        assert_eq!((code, stdout.as_str()), (Some(0), "<fn>\n"), "`{src}` as .{lang}: {stderr}");
    }
}
