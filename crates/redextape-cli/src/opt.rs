//! The optimization flags `run` and `emit` share: `-O`/`--opt-level`, `--opt`, `--no-opt` and the older
//! `--optimize`, resolved into the one `OptConfig` the lowering reads.

use clap::{
    Arg, ArgAction, ArgMatches, Args, Command, FromArgMatches, ValueEnum, builder::EnumValueParser, error::ErrorKind,
};
use redextape_core::tm::{OptConfig, OptLevel, OptPass};

/// `-O`'s value.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum OptLevelArg {
    /// The program as built.
    #[value(name = "0")]
    O0,
    /// The passes that rewrite within a function and never add an instruction: copy-prop, const-fold,
    /// cse, jump-thread, dce and reg-share.
    #[value(name = "1")]
    O1,
    /// Every pass: those of `-O 1`, known-closures, inline, tco, cycle-copies and live-frames.
    #[value(name = "2")]
    O2,
}

impl From<OptLevelArg> for OptLevel {
    fn from(level: OptLevelArg) -> Self {
        match level {
            OptLevelArg::O0 => OptLevel::O0,
            OptLevelArg::O1 => OptLevel::O1,
            OptLevelArg::O2 => OptLevel::O2,
        }
    }
}

/// `--opt`'s and `--no-opt`'s value: one `OptPass`, by the name `OptPass::name` gives it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, ValueEnum)]
pub enum PassArg {
    /// Forward copies within a block.
    CopyProp,
    /// Fold constants and identities, and drop a branch never taken.
    ConstFold,
    /// Reuse a pure computation already made; it finds repeats only once copy-prop has run.
    Cse,
    /// Send a jump on to where its chain of jumps ends.
    JumpThread,
    /// Remove unreachable instructions and writes nothing reads.
    Dce,
    /// Share a function's registers where their values never meet.
    RegShare,
    /// Call a known closure directly.
    KnownClosures,
    /// Copy small functions into their calls.
    Inline,
    /// Turn calls in tail position into jumps.
    Tco,
    /// Copy a cycle of tail calls for each function a call enters; it finds nothing without tco.
    CycleCopies,
    /// Save only the registers a call site reads after it returns, in the machine's call frames.
    LiveFrames,
}

impl From<PassArg> for OptPass {
    fn from(pass: PassArg) -> Self {
        match pass {
            PassArg::CopyProp => OptPass::CopyProp,
            PassArg::ConstFold => OptPass::ConstFold,
            PassArg::Cse => OptPass::Cse,
            PassArg::JumpThread => OptPass::JumpThread,
            PassArg::Dce => OptPass::Dce,
            PassArg::RegShare => OptPass::RegShare,
            PassArg::KnownClosures => OptPass::KnownClosures,
            PassArg::Inline => OptPass::Inline,
            PassArg::Tco => OptPass::Tco,
            PassArg::CycleCopies => OptPass::CycleCopies,
            PassArg::LiveFrames => OptPass::LiveFrames,
        }
    }
}

/// Every `--opt` (`true`) and `--no-opt` (`false`), in the order they were typed.
///
/// **A HAND-WRITTEN `Args`, BECAUSE THE ORDER IS THE MEANING.** Two derived `Vec` fields would lose
/// how the two flags interleave, and `-O2 --no-opt tco --opt tco` leaves `tco` on only if the later
/// flag wins. clap numbers every value it reads, across both flags and both the `--opt x` and
/// `--opt=x` forms, so sorting by that number restores the command line's order.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PassOverrides(pub Vec<(PassArg, bool)>);

const OPT: &str = "opt";
const NO_OPT: &str = "no_opt";

impl Args for PassOverrides {
    fn augment_args(cmd: Command) -> Command {
        cmd.arg(
            Arg::new(OPT)
                .long("opt")
                .value_name("PASS")
                .action(ArgAction::Append)
                .value_parser(EnumValueParser::<PassArg>::new())
                .help(
                    "Run this optimizer pass on top of the level, `-O 0` when none is given, wherever `-O` \
                     applies. Repeatable; `--opt` and `--no-opt` apply left to right, so the last one naming a \
                     pass wins",
                ),
        )
        .arg(
            Arg::new(NO_OPT)
                .long("no-opt")
                .value_name("PASS")
                .action(ArgAction::Append)
                .value_parser(EnumValueParser::<PassArg>::new())
                .help("Leave this optimizer pass out of the level, wherever `-O` applies. Repeatable, in order with `--opt`"),
        )
    }

    fn augment_args_for_update(cmd: Command) -> Command {
        Self::augment_args(cmd)
    }
}

impl FromArgMatches for PassOverrides {
    fn from_arg_matches(matches: &ArgMatches) -> Result<Self, clap::Error> {
        let mut typed = Vec::new();
        for (id, enabled) in [(OPT, true), (NO_OPT, false)] {
            // What clap's own derive answers for a value of the wrong type, rather than `get_many`'s panic.
            let passes = matches.try_get_many::<PassArg>(id).map_err(|e| {
                clap::Error::raw(
                    ErrorKind::ValueValidation,
                    format!("mismatch between definition and access of `{id}`: {e}"),
                )
            })?;
            let (Some(at), Some(passes)) = (matches.indices_of(id), passes) else {
                continue;
            };
            typed.extend(at.zip(passes).map(|(i, pass)| (i, (*pass, enabled))));
        }
        typed.sort_by_key(|(i, _)| *i);
        Ok(PassOverrides(typed.into_iter().map(|(_, flag)| flag).collect()))
    }

    fn update_from_arg_matches(&mut self, matches: &ArgMatches) -> Result<(), clap::Error> {
        *self = Self::from_arg_matches(matches)?;
        Ok(())
    }
}

/// The optimization a command was asked for, and the flag the off-target refusals name: the level flag
/// (`--optimize` or `--opt-level`) when one was typed, else the first `--opt` or `--no-opt`, and `None`
/// when no flag was typed, so a refusal always names a flag the user wrote. `Copy`, so `emit::Options`
/// stays `Copy`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct OptRequest {
    pub first_flag: Option<&'static str>,
    pub config: OptConfig,
}

impl OptRequest {
    /// `--optimize` or `-O` (they conflict, so at most one is set) picks the level, `-O 0` when
    /// neither does, and each `--opt` or `--no-opt` then turns one pass on or off, left to right.
    #[must_use]
    pub fn from_flags(optimize: bool, opt_level: Option<OptLevelArg>, overrides: &PassOverrides) -> Self {
        let level = if optimize { OptLevel::O2 } else { opt_level.map_or(OptLevel::O0, OptLevel::from) };
        let config = OptConfig::from_flags(level, overrides.0.iter().map(|&(pass, on)| (pass.into(), on)));
        let first_flag = if optimize {
            Some("--optimize")
        } else if opt_level.is_some() {
            Some("--opt-level")
        } else {
            overrides.0.first().map(|&(_, enabled)| if enabled { "--opt" } else { "--no-opt" })
        };
        OptRequest { first_flag, config }
    }
}

#[cfg(test)]
mod tests {
    use clap::Parser;

    use super::*;
    use crate::cli::{Cli, Command as Sub};

    /// The `OptRequest` `argv` asks for, from `run` or `emit`.
    fn request(argv: &[&str]) -> Result<OptRequest, clap::Error> {
        let cli = Cli::try_parse_from(std::iter::once("redextape").chain(argv.iter().copied()))?;
        Ok(match cli.command {
            Sub::Run { optimize, opt_level, pass_overrides, .. }
            | Sub::Emit { optimize, opt_level, pass_overrides, .. } => {
                OptRequest::from_flags(optimize, opt_level, &pass_overrides)
            }
            _ => panic!("not `run` or `emit`: {argv:?}"),
        })
    }

    fn level(level: OptLevel) -> OptConfig {
        OptConfig::for_level(level)
    }

    #[test]
    fn level_values_are_the_core_level_names() {
        let names: Vec<String> = OptLevelArg::value_variants()
            .iter()
            .map(|v| v.to_possible_value().unwrap().get_name().to_owned())
            .collect();
        let want: Vec<&str> = OptLevel::ALL.iter().map(|l| l.name()).collect();
        assert_eq!(names, want);
        for v in OptLevelArg::value_variants() {
            assert_eq!(OptLevel::from(*v).name(), v.to_possible_value().unwrap().get_name());
        }
    }

    #[test]
    fn pass_values_are_the_core_pass_names() {
        let names: Vec<String> =
            PassArg::value_variants().iter().map(|v| v.to_possible_value().unwrap().get_name().to_owned()).collect();
        let want: Vec<&str> = OptPass::ALL.iter().map(|p| p.name()).collect();
        assert_eq!(names, want);
        for v in PassArg::value_variants() {
            assert_eq!(OptPass::from(*v).name(), v.to_possible_value().unwrap().get_name());
        }
    }

    #[test]
    fn every_spelling_of_a_level_parses_alike_on_run_and_emit() {
        for (spellings, want) in [
            (&[&["-O0"][..], &["-O", "0"], &["--opt-level", "0"], &["--opt-level=0"]], OptLevel::O0),
            (&[&["-O1"][..], &["-O", "1"], &["--opt-level", "1"], &["--opt-level=1"]], OptLevel::O1),
            (&[&["-O2"][..], &["-O", "2"], &["--opt-level", "2"], &["--opt-level=2"]], OptLevel::O2),
        ] {
            for spelling in spellings {
                for head in [&["run", "p.rxt", "--backend", "tm"][..], &["emit", "p.rxt", "--lang", "rxm"]] {
                    let argv: Vec<&str> = head.iter().chain(spelling.iter()).copied().collect();
                    let got = request(&argv).unwrap();
                    assert_eq!(got, OptRequest { first_flag: Some("--opt-level"), config: level(want) }, "{argv:?}");
                }
            }
        }
        let cli =
            Cli::try_parse_from(["redextape", "emit", "p.rxt", "--lang", "rxm", "-O", "2", "-o", "out.rxm"]).unwrap();
        let Sub::Emit { opt_level, out, .. } = cli.command else { panic!("not emit") };
        assert_eq!((opt_level, out), (Some(OptLevelArg::O2), Some("out.rxm".into())));
        assert_eq!(request(&["run", "p.rxt"]).unwrap(), OptRequest::default());
    }

    #[test]
    fn the_last_level_wins() {
        for head in [&["run", "p.rxt", "--backend", "tm"][..], &["emit", "p.rxt", "--lang", "rxm"]] {
            for (levels, want) in [(&["-O1", "-O2"][..], OptLevel::O2), (&["-O2", "--opt-level", "0"], OptLevel::O0)] {
                let argv: Vec<&str> = head.iter().chain(levels).copied().collect();
                let got = request(&argv).unwrap();
                assert_eq!(got, OptRequest { first_flag: Some("--opt-level"), config: level(want) }, "{argv:?}");
            }
        }
        let got = request(&["run", "p.rxt", "--backend", "tm", "-O2", "--no-opt", "dce", "-O1"]).unwrap();
        assert_eq!(got.config, {
            let mut c = level(OptLevel::O1);
            c.disable(OptPass::Dce);
            c
        });
        assert!(level(OptLevel::O1).is_enabled(OptPass::Dce), "the --no-opt before the last -O turns off an O1 pass");
    }

    #[test]
    fn clap_refuses_unknown_levels_and_passes_and_optimize_with_a_level() {
        for argv in [
            &["run", "p.rxt", "--backend", "tm", "-O", "3"][..],
            &["run", "p.rxt", "--backend", "tm", "-O3"],
            &["emit", "p.rxt", "--lang", "rxm", "--opt", "bogus"],
            &["emit", "p.rxt", "--lang", "rxm", "--no-opt", "TCO"],
            &["run", "p.rxt", "--backend", "tm", "--optimize", "-O", "1"],
            &["run", "p.rxt", "--backend", "tm", "-O", "2", "--optimize"],
            &["emit", "p.rxt", "--lang", "rxm", "--optimize", "--opt-level", "0"],
        ] {
            let e = request(argv).unwrap_err();
            assert_eq!(e.exit_code(), 2, "{argv:?}: {e}");
        }
    }

    #[test]
    fn opt_and_no_opt_apply_left_to_right() {
        let tco = |argv: &[&str]| request(argv).unwrap().config.is_enabled(OptPass::Tco);
        assert!(tco(&["run", "p.rxt", "--backend", "tm", "-O2", "--no-opt", "tco", "--opt", "tco"]));
        assert!(!tco(&["run", "p.rxt", "--backend", "tm", "-O2", "--opt", "tco", "--no-opt", "tco"]));

        let got =
            request(&["emit", "p.rxt", "--lang", "rxm", "-O0", "--opt=dce", "--no-opt=dce", "--opt", "dce"]).unwrap();
        let mut want = level(OptLevel::O0);
        want.enable(OptPass::Dce);
        assert_eq!(got, OptRequest { first_flag: Some("--opt-level"), config: want });

        let got = request(&["run", "p.rxt", "--backend", "tm", "--optimize", "--no-opt", "known-closures"]).unwrap();
        let mut want = level(OptLevel::O2);
        want.disable(OptPass::KnownClosures);
        assert_eq!(got, OptRequest { first_flag: Some("--optimize"), config: want });
    }

    #[test]
    fn the_first_flag_is_the_one_a_refusal_names() {
        let first = |argv: &[&str]| request(argv).unwrap().first_flag;
        assert_eq!(first(&["run", "p.rxt", "--no-opt", "tco", "--opt", "dce"]), Some("--no-opt"));
        assert_eq!(first(&["run", "p.rxt", "--opt", "dce", "-O", "1"]), Some("--opt-level"));
        assert_eq!(first(&["run", "p.rxt", "--opt=dce"]), Some("--opt"));
        assert_eq!(first(&["run", "p.rxt", "--optimize", "--opt", "dce"]), Some("--optimize"));
        assert_eq!(first(&["run", "p.rxt", "--backend", "tm"]), None);
    }
}
