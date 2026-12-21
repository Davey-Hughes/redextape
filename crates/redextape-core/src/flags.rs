//! A line of flags for one view, using the CLI's spellings.
//!
//! See the "One flag parser" section of `docs/superpowers/specs/2026-12-18-view-compile-flags-design.md`.

use std::iter::Peekable;
use std::str::SplitWhitespace;

use crate::tm::{EncodingKind, OptConfig, OptLevel, OptPass, PINNED_FIELD_WIDTHS};

/// Longest accepted flags line, in bytes, checked before tokenising.
pub const MAX_LINE_BYTES: usize = 512;

/// Most whitespace-separated tokens accepted on one flags line, checked before parsing.
pub const MAX_LINE_TOKENS: usize = 64;

/// A view that accepts a flags line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum View {
    Rxm,
    Tm,
    Clif,
    Llvm,
    Asm,
}

impl View {
    /// Every view that accepts a flags line, in display order.
    pub const ALL: [View; 5] = [View::Rxm, View::Tm, View::Clif, View::Llvm, View::Asm];
}

/// The TM `--field-width` value.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FieldWidth {
    /// Let the width search choose the narrowest width that fits.
    Auto,
    /// Pin the machine to a fixed width in `PINNED_FIELD_WIDTHS`.
    Pinned(usize),
}

impl FieldWidth {
    /// Parse a `--field-width` value: `"auto"` and `0` select `Auto`, and integers in
    /// `PINNED_FIELD_WIDTHS` select `Pinned`.
    #[must_use]
    pub fn parse(s: &str) -> Option<FieldWidth> {
        if s == "auto" {
            return Some(FieldWidth::Auto);
        }
        match s.parse::<usize>().ok()? {
            0 => Some(FieldWidth::Auto),
            w if PINNED_FIELD_WIDTHS.contains(&w) => Some(FieldWidth::Pinned(w)),
            _ => None,
        }
    }
}

/// Cranelift optimization setting selected by `--cranelift-opt` or derived from the `-O` level.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum CraneliftOpt {
    #[default]
    None,
    Speed,
}

impl CraneliftOpt {
    /// Parse a `--cranelift-opt` value (`"none"` or `"speed"`).
    #[must_use]
    pub fn parse(s: &str) -> Option<CraneliftOpt> {
        match s {
            "none" => Some(CraneliftOpt::None),
            "speed" => Some(CraneliftOpt::Speed),
            _ => None,
        }
    }

    /// The default Cranelift optimization setting for an `-O` level.
    #[must_use]
    pub const fn for_level(level: OptLevel) -> CraneliftOpt {
        match level {
            OptLevel::O0 => CraneliftOpt::None,
            OptLevel::O1 | OptLevel::O2 => CraneliftOpt::Speed,
        }
    }
}

/// Assembly target architecture selected by `--target`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Target {
    #[default]
    X86_64,
    Arm64,
}

impl Target {
    /// Parse a `--target` value (`"x86-64"` or `"arm64"`).
    #[must_use]
    pub fn parse(s: &str) -> Option<Target> {
        match s {
            "x86-64" => Some(Target::X86_64),
            "arm64" => Some(Target::Arm64),
            _ => None,
        }
    }
}

/// The resolved settings produced by parsing a view's flags line.
///
/// `encoding` and `field_width` stay `None` when omitted so callers such as the CLI can fall back
/// to project configuration.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ViewFlags {
    pub opt: OptConfig,
    pub encoding: Option<EncodingKind>,
    pub field_width: Option<FieldWidth>,
    pub cranelift: CraneliftOpt,
    pub target: Target,
}

/// Why a flags line was refused. Intentionally omits `Display` so the CLI and web app each word
/// errors in their own terms.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlagError {
    /// The line exceeded `MAX_LINE_BYTES` or `MAX_LINE_TOKENS`.
    TooLong,
    /// A token matched no known flag spelling.
    Unknown(String),
    /// A flag requiring a value had none (end of line, or next token started with `'-'`).
    MissingValue(&'static str),
    /// A flag received a value it does not accept (including any attached value on `--optimize`).
    BadValue { flag: &'static str, value: String },
    /// A single-valued flag that rejects repetition appeared more than once.
    Repeated(&'static str),
    /// `--optimize` appeared together with `-O` or `--opt-level`.
    Conflict { first: &'static str, second: &'static str },
    /// The flag exists, but `view` does not accept it.
    NotTaken { flag: &'static str, view: View },
}

#[derive(Clone, Copy)]
enum FlagKind {
    Level,
    Optimize,
    Pass(bool),
    Encoding,
    FieldWidth,
    CraneliftOpt,
    Target,
}

#[derive(Clone, Copy)]
struct FlagSpec {
    spelling: &'static str,
    kind: Option<FlagKind>,
    views: &'static [View],
}

const FLAGS: &[FlagSpec] = &[
    FlagSpec { spelling: "-O", kind: Some(FlagKind::Level), views: &View::ALL },
    FlagSpec { spelling: "--opt-level", kind: Some(FlagKind::Level), views: &View::ALL },
    FlagSpec { spelling: "--optimize", kind: Some(FlagKind::Optimize), views: &View::ALL },
    FlagSpec { spelling: "--opt", kind: Some(FlagKind::Pass(true)), views: &View::ALL },
    FlagSpec { spelling: "--no-opt", kind: Some(FlagKind::Pass(false)), views: &View::ALL },
    FlagSpec { spelling: "--encoding", kind: Some(FlagKind::Encoding), views: &[View::Tm] },
    FlagSpec { spelling: "--field-width", kind: Some(FlagKind::FieldWidth), views: &[View::Tm] },
    FlagSpec { spelling: "--cranelift-opt", kind: Some(FlagKind::CraneliftOpt), views: &[View::Clif, View::Asm] },
    FlagSpec { spelling: "--target", kind: Some(FlagKind::Target), views: &[View::Asm] },
    FlagSpec { spelling: "--reduce", kind: None, views: &[] },
];

/// Split a token into `(flag, attached_value)`. `-O` is handled before `=` so `-O2`, `-O=2`,
/// `-O=`, `-Ofoo`, and `-Ofoo=bar` all report flag `"-O"` with the attached text.
fn split_token(token: &str) -> (&str, Option<&str>) {
    if let Some(rest) = token.strip_prefix("-O") {
        if rest.is_empty() {
            ("-O", None)
        } else if let Some(val) = rest.strip_prefix('=') {
            ("-O", Some(val))
        } else {
            ("-O", Some(rest))
        }
    } else if let Some((name, val)) = token.split_once('=') {
        (name, Some(val))
    } else {
        (token, None)
    }
}

fn take_value<'a>(
    flag: &'static str,
    attached: Option<&'a str>,
    tokens: &mut Peekable<SplitWhitespace<'a>>,
) -> Result<&'a str, FlagError> {
    if let Some(val) = attached {
        return Ok(val);
    }
    tokens.next_if(|next| !next.starts_with('-')).ok_or(FlagError::MissingValue(flag))
}

fn parse_value<'a, T>(
    flag: &'static str,
    attached: Option<&'a str>,
    tokens: &mut Peekable<SplitWhitespace<'a>>,
    parse: impl FnOnce(&str) -> Option<T>,
) -> Result<T, FlagError> {
    let raw = take_value(flag, attached, tokens)?;
    parse(raw).ok_or_else(|| FlagError::BadValue { flag, value: raw.to_owned() })
}

/// Parse a flags line for `view` into resolved `ViewFlags`.
///
/// # Errors
///
/// Returns `FlagError::TooLong` if `line` exceeds `MAX_LINE_BYTES` or `MAX_LINE_TOKENS`, checked
/// before parsing any token. Otherwise returns the first problem encountered left to right:
/// unknown spelling, flag not taken by `view`, missing or bad value, or repeat/conflict.
pub fn parse_line(view: View, line: &str) -> Result<ViewFlags, FlagError> {
    if line.len() > MAX_LINE_BYTES {
        return Err(FlagError::TooLong);
    }
    let raw_tokens = line.split_whitespace();
    if raw_tokens.clone().nth(MAX_LINE_TOKENS).is_some() {
        return Err(FlagError::TooLong);
    }

    let mut tokens = raw_tokens.peekable();
    let mut level: Option<OptLevel> = None;
    let mut level_flag: Option<&'static str> = None;
    let mut optimize_seen = false;
    let mut passes = Vec::new();
    let mut encoding: Option<EncodingKind> = None;
    let mut field_width: Option<FieldWidth> = None;
    let mut cranelift: Option<CraneliftOpt> = None;
    let mut target: Option<Target> = None;

    while let Some(token) = tokens.next() {
        let (name, attached) = split_token(token);
        let Some(spec) = FLAGS.iter().find(|f| f.spelling == name) else {
            return Err(FlagError::Unknown(token.to_owned()));
        };
        let Some(kind) = spec.kind.filter(|_| spec.views.contains(&view)) else {
            return Err(FlagError::NotTaken { flag: spec.spelling, view });
        };
        match kind {
            FlagKind::Level => {
                let parsed = parse_value(spec.spelling, attached, &mut tokens, OptLevel::parse)?;
                if optimize_seen {
                    return Err(FlagError::Conflict { first: "--optimize", second: spec.spelling });
                }
                level_flag.get_or_insert(spec.spelling);
                level = Some(parsed);
            }
            FlagKind::Optimize => {
                if let Some(value) = attached {
                    return Err(FlagError::BadValue { flag: spec.spelling, value: value.to_owned() });
                }
                if optimize_seen {
                    return Err(FlagError::Repeated(spec.spelling));
                }
                if let Some(first) = level_flag {
                    return Err(FlagError::Conflict { first, second: spec.spelling });
                }
                optimize_seen = true;
                level = Some(OptLevel::O2);
            }
            FlagKind::Pass(enabled) => {
                let pass = parse_value(spec.spelling, attached, &mut tokens, OptPass::parse)?;
                passes.push((pass, enabled));
            }
            FlagKind::Encoding => {
                let parsed = parse_value(spec.spelling, attached, &mut tokens, EncodingKind::parse)?;
                if encoding.replace(parsed).is_some() {
                    return Err(FlagError::Repeated(spec.spelling));
                }
            }
            FlagKind::FieldWidth => {
                let parsed = parse_value(spec.spelling, attached, &mut tokens, FieldWidth::parse)?;
                if field_width.replace(parsed).is_some() {
                    return Err(FlagError::Repeated(spec.spelling));
                }
            }
            FlagKind::CraneliftOpt => {
                cranelift = Some(parse_value(spec.spelling, attached, &mut tokens, CraneliftOpt::parse)?);
            }
            FlagKind::Target => {
                let parsed = parse_value(spec.spelling, attached, &mut tokens, Target::parse)?;
                if target.replace(parsed).is_some() {
                    return Err(FlagError::Repeated(spec.spelling));
                }
            }
        }
    }

    let level = level.unwrap_or_default();
    Ok(ViewFlags {
        opt: OptConfig::from_flags(level, passes),
        encoding,
        field_width,
        cranelift: cranelift.unwrap_or_else(|| CraneliftOpt::for_level(level)),
        target: target.unwrap_or_default(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tm::{EncodingKind, OptConfig, OptLevel, OptPass};

    fn ok(view: View, line: &str) -> ViewFlags {
        parse_line(view, line).unwrap_or_else(|e| panic!("{view:?} {line:?}: {e:?}"))
    }

    fn err(view: View, line: &str) -> FlagError {
        parse_line(view, line).expect_err(line)
    }

    fn bad(flag: &'static str, value: &str) -> FlagError {
        FlagError::BadValue { flag, value: value.to_owned() }
    }

    fn level(l: OptLevel) -> OptConfig {
        OptConfig::for_level(l)
    }

    #[test]
    fn an_empty_line_is_the_program_as_built() {
        let want = ViewFlags {
            opt: OptConfig::default(),
            encoding: None,
            field_width: None,
            cranelift: CraneliftOpt::None,
            target: Target::X86_64,
        };
        assert_eq!(ViewFlags::default(), want);
        for view in View::ALL {
            for line in ["", "  ", "\t\n"] {
                assert_eq!(ok(view, line), ViewFlags::default(), "{view:?} {line:?}");
            }
        }
    }

    #[test]
    fn every_level_spelling_parses_alike() {
        for line in ["-O2", "-O 2", "-O=2", "--opt-level 2", "--opt-level=2", "--optimize"] {
            let f = ok(View::Clif, line);
            assert_eq!((f.opt, f.cranelift), (level(OptLevel::O2), CraneliftOpt::Speed), "{line}");
        }
        let o1 = ok(View::Clif, "-O1");
        assert_eq!((o1.opt, o1.cranelift), (level(OptLevel::O1), CraneliftOpt::Speed));
        let o0 = ok(View::Clif, "-O0");
        assert_eq!((o0.opt, o0.cranelift), (level(OptLevel::O0), CraneliftOpt::None));
        assert_eq!(ok(View::Rxm, "-O2 -O1").opt, level(OptLevel::O1));
    }

    #[test]
    fn the_level_is_the_base_wherever_it_sits() {
        let want = OptConfig::from_flags(OptLevel::O1, [(OptPass::Dce, false)]);
        for line in ["-O1 --no-opt dce", "--no-opt dce -O1", "-O2 --no-opt dce -O1"] {
            assert_eq!(ok(View::Rxm, line).opt, want, "{line}");
        }
        for line in ["-O2 --cranelift-opt none", "--cranelift-opt none -O2"] {
            let f = ok(View::Asm, line);
            assert_eq!((f.opt, f.cranelift), (level(OptLevel::O2), CraneliftOpt::None), "{line}");
        }
    }

    #[test]
    fn overrides_apply_left_to_right() {
        assert!(ok(View::Rxm, "-O2 --no-opt tco --opt tco").opt.is_enabled(OptPass::Tco));
        assert!(!ok(View::Rxm, "-O2 --opt tco --no-opt tco").opt.is_enabled(OptPass::Tco));
        assert_eq!(ok(View::Clif, "--cranelift-opt speed --cranelift-opt none").cranelift, CraneliftOpt::None);
    }

    #[test]
    fn every_view_takes_every_pass() {
        for view in View::ALL {
            for pass in OptPass::ALL {
                for flag in ["--opt", "--no-opt"] {
                    let line = format!("-O1 {flag} {}", pass.name());
                    let _ = ok(view, &line);
                }
            }
        }
    }

    #[test]
    fn each_view_takes_its_own_flags() {
        let tm = ok(View::Tm, "--encoding binary --field-width 8");
        assert_eq!((tm.encoding, tm.field_width), (Some(EncodingKind::Binary), Some(FieldWidth::Pinned(8))));
        assert_eq!(ok(View::Clif, "--cranelift-opt speed").cranelift, CraneliftOpt::Speed);
        assert_eq!(ok(View::Asm, "--cranelift-opt none --target arm64").target, Target::Arm64);

        let refused = [
            (View::Rxm, "--encoding binary", "--encoding"),
            (View::Rxm, "--field-width auto", "--field-width"),
            (View::Rxm, "--cranelift-opt speed", "--cranelift-opt"),
            (View::Tm, "--cranelift-opt speed", "--cranelift-opt"),
            (View::Clif, "--target arm64", "--target"),
            (View::Llvm, "--cranelift-opt speed", "--cranelift-opt"),
            (View::Asm, "--encoding binary", "--encoding"),
            (View::Rxm, "--encoding ternary", "--encoding"),
        ];
        for (view, line, flag) in refused {
            assert_eq!(err(view, line), FlagError::NotTaken { flag, view }, "{view:?} {line:?}");
        }
        for view in View::ALL {
            assert_eq!(err(view, "--reduce fold"), FlagError::NotTaken { flag: "--reduce", view }, "{view:?}");
        }
    }

    #[test]
    fn missing_and_bad_values_are_refused() {
        let missing = [
            (View::Asm, "-O", "-O"),
            (View::Asm, "--opt-level", "--opt-level"),
            (View::Asm, "--opt", "--opt"),
            (View::Asm, "--opt -O2", "--opt"),
            (View::Tm, "--field-width -1", "--field-width"),
        ];
        for (view, line, flag) in missing {
            assert_eq!(err(view, line), FlagError::MissingValue(flag), "{view:?} {line:?}");
        }

        let invalid = [
            (View::Asm, "-O3", "-O", "3"),
            (View::Asm, "-O02", "-O", "02"),
            (View::Asm, "-O=", "-O", ""),
            (View::Asm, "-Ofoo", "-O", "foo"),
            (View::Asm, "-Ofoo=bar", "-O", "foo=bar"),
            (View::Asm, "--opt TCO", "--opt", "TCO"),
            (View::Asm, "--opt=", "--opt", ""),
            (View::Asm, "--optimize=1", "--optimize", "1"),
            (View::Asm, "--optimize=", "--optimize", ""),
            (View::Tm, "--encoding ternary", "--encoding", "ternary"),
            (View::Tm, "--field-width 65", "--field-width", "65"),
            (View::Tm, "--field-width Auto", "--field-width", "Auto"),
            (View::Asm, "--cranelift-opt fast", "--cranelift-opt", "fast"),
            (View::Asm, "--target x86_64", "--target", "x86_64"),
        ];
        for (view, line, flag, value) in invalid {
            assert_eq!(err(view, line), bad(flag, value), "{view:?} {line:?}");
        }
    }

    #[test]
    fn repeats_and_conflicts_follow_the_cli() {
        assert_eq!(err(View::Rxm, "--optimize --optimize"), FlagError::Repeated("--optimize"));
        assert_eq!(err(View::Rxm, "--optimize -O1"), FlagError::Conflict { first: "--optimize", second: "-O" });
        assert_eq!(
            err(View::Rxm, "--opt-level=0 --optimize"),
            FlagError::Conflict { first: "--opt-level", second: "--optimize" }
        );
        assert_eq!(err(View::Tm, "--encoding binary --encoding=binary"), FlagError::Repeated("--encoding"));
        assert_eq!(err(View::Tm, "--field-width 8 --field-width 8"), FlagError::Repeated("--field-width"));
        assert_eq!(err(View::Asm, "--target arm64 --target arm64"), FlagError::Repeated("--target"));

        assert_eq!(ok(View::Rxm, "-O1 -O2").opt, level(OptLevel::O2));
        assert!(ok(View::Rxm, "--opt tco --opt tco").opt.is_enabled(OptPass::Tco));
        assert_eq!(ok(View::Asm, "--cranelift-opt none --cranelift-opt none").cranelift, CraneliftOpt::None);
    }

    #[test]
    fn unknown_tokens_are_refused_first_problem_first() {
        for token in ["word", "--bogus", "--Opt", "--opt-lev", "-o2", "--", "-x", "O2"] {
            assert_eq!(err(View::Rxm, token), FlagError::Unknown(token.to_owned()), "{token}");
        }
        assert_eq!(err(View::Rxm, "word --bogus"), FlagError::Unknown("word".to_owned()));
        assert_eq!(
            err(View::Rxm, "--encoding binary word"),
            FlagError::NotTaken { flag: "--encoding", view: View::Rxm }
        );
    }

    #[test]
    fn whitespace_of_any_kind_separates_tokens() {
        assert_eq!(ok(View::Rxm, "-O2\t--opt\ttco\n"), ok(View::Rxm, "-O2 --opt tco"));
    }

    #[test]
    fn field_width_takes_auto_zero_and_the_pinned_range() {
        for (raw, want) in [
            ("auto", Some(FieldWidth::Auto)),
            ("0", Some(FieldWidth::Auto)),
            ("00", Some(FieldWidth::Auto)),
            ("+0", Some(FieldWidth::Auto)),
            ("1", Some(FieldWidth::Pinned(1))),
            ("64", Some(FieldWidth::Pinned(64))),
            ("08", Some(FieldWidth::Pinned(8))),
            ("+8", Some(FieldWidth::Pinned(8))),
            ("65", None),
            ("-1", None),
            ("", None),
            ("Auto", None),
            ("x", None),
            ("18446744073709551616", None),
        ] {
            assert_eq!(FieldWidth::parse(raw), want, "{raw:?}");
        }
    }

    #[test]
    fn the_line_is_bounded_before_it_is_read() {
        assert_eq!(err(View::Rxm, &" ".repeat(MAX_LINE_BYTES + 1)), FlagError::TooLong);
        let at_limit = vec!["-O0"; MAX_LINE_TOKENS].join(" ");
        assert_eq!(ok(View::Rxm, &at_limit).opt, level(OptLevel::O0));
        let over_limit = vec!["-O0"; MAX_LINE_TOKENS + 1].join(" ");
        assert_eq!(err(View::Rxm, &over_limit), FlagError::TooLong);
        let over_bytes_with_unknown = format!("{} word", " ".repeat(MAX_LINE_BYTES));
        assert_eq!(err(View::Rxm, &over_bytes_with_unknown), FlagError::TooLong);
        assert_eq!(err(View::Rxm, &vec!["word"; MAX_LINE_TOKENS + 1].join(" ")), FlagError::TooLong);
    }

    #[test]
    fn the_longest_meaningful_line_fits_twice_over() {
        for view in View::ALL {
            let mut tokens = vec!["--opt-level".to_owned(), "2".to_owned()];
            for pass in OptPass::ALL {
                tokens.push("--no-opt".to_owned());
                tokens.push(pass.name().to_owned());
            }
            match view {
                View::Tm => tokens.extend(["--encoding", "binary", "--field-width", "auto"].map(str::to_owned)),
                View::Clif => tokens.extend(["--cranelift-opt", "speed"].map(str::to_owned)),
                View::Asm => {
                    tokens.extend(["--cranelift-opt", "speed", "--target", "x86-64"].map(str::to_owned));
                }
                View::Rxm | View::Llvm => {}
            }
            let line = tokens.join(" ");
            let _ = ok(view, &line);
            assert!(2 * line.len() <= MAX_LINE_BYTES, "{view:?}: {} bytes", line.len());
            assert!(2 * tokens.len() <= MAX_LINE_TOKENS, "{view:?}: {} tokens", tokens.len());
        }
    }
}
