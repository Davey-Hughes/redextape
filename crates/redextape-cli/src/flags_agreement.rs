//! Verify that `clap` + `emit::off_target` and `redextape_core::flags::parse_line` agree on every
//! compile-flag line in every `View`, but for two kinds of line. A `tm` line that names no encoding has a
//! default on each side, and `answers` says how such a line is compared. A `clif`, `llvm` or `asm` line that
//! names `live-frames` is refused by the site after `parse_line`, as `site_answer` says.
//!
//! Four CLI flags are excluded on purpose: `--reduce` (not taken on the site) and `--syntax`, `--` and `-o`
//! (not compile flags).

use clap::Parser;
use redextape_core::flags::{self, CraneliftOpt, FieldWidth, Target, View};
use redextape_core::tm::symbolic::RegTapes;
use redextape_core::tm::{MachineKind, OptConfig, OptPass};

use crate::cli::{Cli, Command};
use crate::emit;
use crate::opt::OptRequest;

type Answer = (OptConfig, Option<MachineKind>, Option<FieldWidth>, Option<RegTapes>, CraneliftOpt, Target);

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
    // Cranelift settings
    "--cranelift-opt none",
    "--cranelift-opt=speed",
    "--cranelift-opt fast",
    "--cranelift-opt",
    // targets
    "--target x86-64",
    "--target=arm64",
    "--target riscv",
    "--target",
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
    "--cranelift-opt none -O2",
    "--cranelift-opt speed --cranelift-opt none",
    "-O2 --target arm64 --cranelift-opt none",
];

/// The settings of `emit p.rxt --lang <view> <line>`, or `None` when clap or `emit::off_target` refuses
/// the line. Nothing is read: both refusals come before the input is.
fn cli_answer(view: View, line: &str) -> Option<Answer> {
    let argv = ["redextape", "emit", "p.rxt", "--lang", view.name()].into_iter().chain(line.split_whitespace());
    let cli = Cli::try_parse_from(argv).ok()?;
    let Command::Emit {
        lang,
        encoding,
        field_width,
        reg_tapes,
        reduce,
        cranelift_opt,
        target,
        optimize,
        opt_level,
        pass_overrides,
        ..
    } = cli.command
    else {
        unreachable!("argv names emit")
    };
    let opts = emit::Options {
        encoding,
        field_width,
        reg_tapes,
        reduce: reduce.as_deref(),
        cranelift_opt,
        target,
        opt: OptRequest::from_flags(optimize, opt_level, &pass_overrides),
        ..emit::Options::default()
    };
    if emit::off_target(lang, &opts).is_some() {
        return None;
    }
    let cranelift = opts.opt.cranelift(opts.cranelift_opt);
    let target = opts.target.unwrap_or_default();
    Some((opts.opt.config, opts.encoding, opts.field_width, opts.reg_tapes, cranelift, target))
}

/// What the site makes of `line`. **`live-frames` IN A NATIVE VIEW IS REFUSED BY `web/src/view-flags.ts`**, whose
/// `TM_PASS` holds that rule: `parse_line` takes every pass in every view. The site refuses it in its rxm view too,
/// which this leaves out: `emit --lang rxm` takes it, since beside `cycle-copies` it can change the rxm program.
fn site_answer(view: View, line: &str) -> Option<Answer> {
    if matches!(view, View::Clif | View::Llvm | View::Asm) && line.contains(OptPass::LiveFrames.name()) {
        return None;
    }
    flags::parse_line(view, line).ok().map(|f| (f.opt, f.encoding, f.field_width, f.reg_tapes, f.cranelift, f.target))
}

/// Both answers to `line`. **A TM LINE THAT NAMES NO ENCODING IS PUT TO `emit` WITH THE SITE'S NAMED IN FRONT**, since
/// only there do the two defaults differ, and with them which layout flag such a line takes.
fn answers(view: View, line: &str) -> (Option<Answer>, Option<Answer>) {
    let site = site_answer(view, line);
    if view != View::Tm || line.contains("--encoding") {
        return (cli_answer(view, line), site);
    }
    let named = format!("--encoding {} {line}", flags::VIEW_ENCODING.name());
    let site = site.map(|(opt, encoding, width, tapes, cranelift, target)| {
        (opt, encoding.or(Some(flags::VIEW_ENCODING)), width, tapes, cranelift, target)
    });
    (cli_answer(view, &named), site)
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
    for view in View::ALL {
        for line in &lines {
            let (cli, site) = answers(view, line);
            assert_eq!(cli, site, "{}: {line:?}", view.name());
            if cli.is_some() {
                accepted += 1;
            } else {
                refused += 1;
            }
        }
    }

    assert_eq!(accepted, 990);
    assert_eq!(refused, 10840);
}
