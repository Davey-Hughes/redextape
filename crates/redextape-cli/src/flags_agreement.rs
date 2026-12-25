//! Verify that `clap` + `emit::off_target` and `redextape_core::flags::parse_line` agree on every
//! compile-flag line across `rxm` and `tm`, but for a `tm` line that names no encoding: the two
//! have defaults of their own, and `answers` says how such a line is compared.
//!
//! Three CLI flags are excluded on purpose: `--reduce` (not taken on the site) and `--` and `-o`
//! (not compile flags).

use clap::Parser;
use redextape_core::flags::{self, FieldWidth, View};
use redextape_core::tm::symbolic::RegTapes;
use redextape_core::tm::{MachineKind, OptConfig};

use crate::cli::{Cli, Command};
use crate::emit;
use crate::opt::OptRequest;

type Answer = (OptConfig, Option<MachineKind>, Option<FieldWidth>, Option<RegTapes>);

const VOCAB: &[&str] = &[
    // levels
    "-O0",
    "-O2",
    "-O 1",
    "-O=2",
    "--opt-level 2",
    "--opt-level=0",
    "-O3",
    "-O02",
    "-O",
    "-O=",
    // --optimize
    "--optimize",
    "--optimize=1",
    // passes
    "--opt tco",
    "--opt=dce",
    "--opt live-frames",
    "--no-opt known-closures",
    "--no-opt=tco",
    "--opt TCO",
    "--opt",
    "--opt=",
    // encodings
    "--encoding binary",
    "--encoding=unary",
    "--encoding symbolic",
    "--encoding ternary",
    "--encoding",
    // field widths
    "--field-width 8",
    "--field-width=64",
    "--field-width 0",
    "--field-width auto",
    "--field-width 65",
    "--field-width -1",
    "--field-width",
    // register tapes
    "--reg-tapes 3",
    "--reg-tapes auto",
    "--reg-tapes 0",
    "--reg-tapes 59",
    // unknown
    "word",
    "--bogus",
    "--Opt tco",
    "-x",
];

const FIXED: &[&str] = &[
    "-O2 --no-opt dce -O1",
    "--no-opt dce -O1",
    "-O2 --no-opt tco --opt tco",
    "-O2 --opt tco --no-opt tco",
    "-O0 --opt=dce --no-opt=dce --opt dce",
    "--optimize --no-opt known-closures",
    "--no-opt tco --optimize",
    "-O2 --encoding binary --field-width 16",
    "--encoding binary -O1 --field-width auto --no-opt cse",
    "-O2 --reg-tapes 3 --no-opt cse --encoding symbolic",
];

/// `emit p.rxt --lang <lang> <line>`'s settings, or `None` when clap or `emit::off_target` refuses
/// the line. Nothing is read: both refusals come before the input is.
fn cli_answer(lang: &str, line: &str) -> Option<Answer> {
    let argv = ["redextape", "emit", "p.rxt", "--lang", lang].into_iter().chain(line.split_whitespace());
    let cli = Cli::try_parse_from(argv).ok()?;
    let Command::Emit { lang, encoding, field_width, reg_tapes, reduce, optimize, opt_level, pass_overrides, .. } =
        cli.command
    else {
        unreachable!("argv names emit")
    };
    let opts = emit::Options {
        encoding,
        field_width,
        reg_tapes,
        reduce: reduce.as_deref(),
        opt: OptRequest::from_flags(optimize, opt_level, &pass_overrides),
        ..emit::Options::default()
    };
    if emit::off_target(lang, &opts).is_some() {
        return None;
    }
    Some((opts.opt.config, opts.encoding, opts.field_width, opts.reg_tapes))
}

fn site_answer(view: View, line: &str) -> Option<Answer> {
    flags::parse_line(view, line).ok().map(|f| (f.opt, f.encoding, f.field_width, f.reg_tapes))
}

/// Both answers to `line`. **A TM LINE THAT NAMES NO ENCODING IS PUT TO `emit` WITH THE SITE'S NAMED IN FRONT**, since
/// only there do the two defaults differ, and with them which layout flag such a line takes.
fn answers(lang: &str, view: View, line: &str) -> (Option<Answer>, Option<Answer>) {
    let site = site_answer(view, line);
    if view != View::Tm || line.contains("--encoding") {
        return (cli_answer(lang, line), site);
    }
    let named = format!("--encoding {} {line}", flags::VIEW_ENCODING.name());
    let site = site.map(|(opt, encoding, width, tapes)| (opt, encoding.or(Some(flags::VIEW_ENCODING)), width, tapes));
    (cli_answer(lang, &named), site)
}

#[test]
fn the_cli_and_the_flags_box_answer_every_line_alike() {
    let mut lines: Vec<String> = Vec::with_capacity(1 + VOCAB.len() + VOCAB.len() * VOCAB.len() + FIXED.len());
    lines.push(String::new());
    lines.extend(VOCAB.iter().map(|&s| s.to_owned()));
    for a in VOCAB {
        for b in VOCAB {
            lines.push(format!("{a} {b}"));
        }
    }
    lines.extend(FIXED.iter().map(|&s| s.to_owned()));

    let mut accepted = 0usize;
    let mut refused = 0usize;
    for (lang, view) in [("rxm", View::Rxm), ("tm", View::Tm)] {
        for line in &lines {
            let (cli, site) = answers(lang, view, line);
            assert_eq!(cli, site, "{lang}: {line:?}");
            if cli.is_some() {
                accepted += 1;
            } else {
                refused += 1;
            }
        }
    }

    assert_eq!(accepted, 450);
    assert_eq!(refused, 2852);
}
