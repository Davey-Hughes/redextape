//! How much of the rxm optimizer a lowering runs: an `OptLevel` names a set of `OptPass`es, and an
//! `OptConfig` starts from one and turns single passes on or off. `lower_program_mapped_with` runs the
//! Core and rxm passes, and `OptConfig::frame_mode` picks the TM's `Call` frames.

use std::fmt;

use crate::tm::FrameMode;

/// A set of passes, named on the command line as `-O 0`, `-O 1` and `-O 2`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub enum OptLevel {
    /// No pass: the program as built.
    #[default]
    O0,
    /// The passes that rewrite within one function and never add an instruction.
    O1,
    /// Every pass: `RxmForm::Optimized`'s program, on `Call` frames that save only live `Loc`s.
    O2,
}

impl OptLevel {
    /// Every optimization level, lowest to highest.
    pub const ALL: [OptLevel; 3] = [OptLevel::O0, OptLevel::O1, OptLevel::O2];

    /// The level's command-line name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            OptLevel::O0 => "0",
            OptLevel::O1 => "1",
            OptLevel::O2 => "2",
        }
    }

    /// The level `s` names, matched exactly: `"02"` and `"O2"` name none.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|l| l.name() == s)
    }
}

/// One pass of the optimizer, named on the command line by `name`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OptPass {
    /// Forward copies within a block (`cleanup`'s `forward_copies`).
    CopyProp,
    /// Fold constants and identities, and drop a branch never taken, within a block (`fold_constants`).
    ConstFold,
    /// Reuse a pure computation already made, from the register holding it, within a block
    /// (`eliminate_common_subexprs`).
    Cse,
    /// Send a jump on to where its chain of jumps ends, and drop a jump to the next instruction
    /// (`thread_jumps`).
    JumpThread,
    /// Remove unreachable instructions and writes nothing reads (`remove_dead`).
    Dce,
    /// Share a function's `Loc`s where their values never meet (`share_registers`).
    RegShare,
    /// Call a known closure directly before defunctionalization (`known_closures::rewrite`).
    KnownClosures,
    /// Inline small direct calls in Core (`inline::rewrite`).
    Inline,
    /// Turn calls in tail position into jumps (`cleanup`'s `jump_tail_calls`).
    Tco,
    /// Give each function a call enters in a cycle of tail calls its own copy of the cycle, so `tco` turns
    /// the cycle's calls into jumps where it has several ways in (`copy_tail_call_cycles`). It finds
    /// nothing without `tco`.
    CycleCopies,
    /// Lay a TM's `Call` frames out with only the `Loc`s each call site reads after it returns
    /// (`FrameMode::LiveLocs`). It changes the machine, and the rxm program only where `cycle-copies` makes
    /// copies one frame layout's machine builds and the other's does not.
    LiveFrames,
}

impl OptPass {
    /// Every pass: `OptLevel::O1`'s, then the rest of `OptLevel::O2`'s, each in the order a lowering
    /// runs them.
    pub const ALL: [OptPass; 11] = [
        OptPass::CopyProp,
        OptPass::ConstFold,
        OptPass::Cse,
        OptPass::JumpThread,
        OptPass::Dce,
        OptPass::RegShare,
        OptPass::KnownClosures,
        OptPass::Inline,
        OptPass::Tco,
        OptPass::CycleCopies,
        OptPass::LiveFrames,
    ];

    /// The pass's command-line name.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            OptPass::CopyProp => "copy-prop",
            OptPass::ConstFold => "const-fold",
            OptPass::Cse => "cse",
            OptPass::JumpThread => "jump-thread",
            OptPass::Dce => "dce",
            OptPass::RegShare => "reg-share",
            OptPass::KnownClosures => "known-closures",
            OptPass::Inline => "inline",
            OptPass::Tco => "tco",
            OptPass::CycleCopies => "cycle-copies",
            OptPass::LiveFrames => "live-frames",
        }
    }

    /// The pass `name` names, matched exactly: `"TCO"` names none.
    #[must_use]
    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|p| p.name() == s)
    }

    /// The lowest level that runs the pass.
    #[must_use]
    pub const fn level(self) -> OptLevel {
        match self {
            OptPass::CopyProp
            | OptPass::ConstFold
            | OptPass::Cse
            | OptPass::JumpThread
            | OptPass::Dce
            | OptPass::RegShare => OptLevel::O1,
            OptPass::KnownClosures | OptPass::Inline | OptPass::Tco | OptPass::CycleCopies | OptPass::LiveFrames => {
                OptLevel::O2
            }
        }
    }

    const fn bit(self) -> u16 {
        1 << self as u16
    }
}

/// Which `OptPass`es a lowering runs. `Default` is `OptLevel::O0`'s, with none on.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct OptConfig {
    on: u16,
}

impl OptConfig {
    /// The passes `level` runs: each pass whose `OptPass::level` is at most `level`.
    #[must_use]
    pub fn for_level(level: OptLevel) -> Self {
        let mut config = OptConfig::default();
        for pass in OptPass::ALL.into_iter().filter(|p| p.level() <= level) {
            config.enable(pass);
        }
        config
    }

    /// `for_level(level)` with each `(pass, enabled)` override applied in order (`true` enables,
    /// `false` disables).
    #[must_use]
    pub fn from_flags(level: OptLevel, overrides: impl IntoIterator<Item = (OptPass, bool)>) -> Self {
        let mut config = Self::for_level(level);
        for (pass, enabled) in overrides {
            if enabled {
                config.enable(pass);
            } else {
                config.disable(pass);
            }
        }
        config
    }

    /// Run `pass`.
    pub fn enable(&mut self, pass: OptPass) {
        self.on |= pass.bit();
    }

    /// Do not run `pass`.
    pub fn disable(&mut self, pass: OptPass) {
        self.on &= !pass.bit();
    }

    /// Whether `pass` runs.
    #[must_use]
    pub const fn is_enabled(self, pass: OptPass) -> bool {
        self.on & pass.bit() != 0
    }

    /// The raw bitmask of enabled passes, one bit per `OptPass` discriminant.
    #[must_use]
    pub const fn bits(self) -> u16 {
        self.on
    }

    /// The `Call` frames a machine for this config's program is laid out with: only the `Loc`s each call
    /// site reads after it returns under `live-frames`, and every `Loc` otherwise.
    #[must_use]
    pub const fn frame_mode(self) -> FrameMode {
        if self.is_enabled(OptPass::LiveFrames) { FrameMode::LiveLocs } else { FrameMode::FullBank }
    }

    /// Whether a pass that rewrites the rxm program is on: any but `live-frames`.
    pub(crate) const fn rewrites_rxm(self) -> bool {
        self.on & !OptPass::LiveFrames.bit() != 0
    }

    /// Whether a pass `cleanup::cleanup_with` runs is on: any but the two Core passes and `live-frames`.
    pub(crate) const fn any_cleanup(self) -> bool {
        self.on & !(OptPass::KnownClosures.bit() | OptPass::Inline.bit() | OptPass::LiveFrames.bit()) != 0
    }
}

/// The names of the passes that are on, as a set: `{"dce", "tco"}`.
impl fmt::Debug for OptConfig {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_set().entries(OptPass::ALL.into_iter().filter(|p| self.is_enabled(*p)).map(OptPass::name)).finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_names_round_trip() {
        assert_eq!(OptLevel::ALL.map(OptLevel::name), ["0", "1", "2"]);
        for level in OptLevel::ALL {
            assert_eq!(OptLevel::parse(level.name()), Some(level));
        }
        for bad in ["3", "02", "O2", "-1", "", " 2"] {
            assert_eq!(OptLevel::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn from_flags_applies_overrides_over_the_level_in_order() {
        assert_eq!(OptConfig::from_flags(OptLevel::O0, []), OptConfig::default());
        assert!(
            OptConfig::from_flags(OptLevel::O2, [(OptPass::Tco, false), (OptPass::Tco, true)]).is_enabled(OptPass::Tco)
        );
        assert!(
            !OptConfig::from_flags(OptLevel::O2, [(OptPass::Tco, true), (OptPass::Tco, false)])
                .is_enabled(OptPass::Tco)
        );
        let mut want = OptConfig::for_level(OptLevel::O1);
        want.disable(OptPass::Dce);
        assert_eq!(OptConfig::from_flags(OptLevel::O1, [(OptPass::Dce, false)]), want);
    }

    #[test]
    fn pass_names_round_trip() {
        for pass in OptPass::ALL {
            assert_eq!(OptPass::parse(pass.name()), Some(pass));
        }
        assert!(OptPass::parse("inline").is_some(), "every landed pass has a name");
        for bad in ["TCO", "Dce", "bogus", "", "copy_prop", " tco", "live_frames"] {
            assert_eq!(OptPass::parse(bad), None, "{bad:?}");
        }
    }

    #[test]
    fn each_level_adds_passes_to_the_one_below() {
        let on =
            |level| OptPass::ALL.into_iter().filter(|p| OptConfig::for_level(level).is_enabled(*p)).collect::<Vec<_>>();
        assert_eq!(on(OptLevel::O0), []);
        assert_eq!(
            on(OptLevel::O1),
            [OptPass::CopyProp, OptPass::ConstFold, OptPass::Cse, OptPass::JumpThread, OptPass::Dce, OptPass::RegShare]
        );
        assert_eq!(on(OptLevel::O2), OptPass::ALL);
        assert_eq!(OptConfig::for_level(OptLevel::O0), OptConfig::default());
    }

    #[test]
    fn enable_and_disable_touch_one_pass() {
        for pass in OptPass::ALL {
            let mut config = OptConfig::default();
            config.enable(pass);
            let on: Vec<_> = OptPass::ALL.into_iter().filter(|p| config.is_enabled(*p)).collect();
            assert_eq!(on, [pass]);
            assert_eq!(format!("{config:?}"), format!("{{{:?}}}", pass.name()));
            let mut all = OptConfig::for_level(OptLevel::O2);
            all.disable(pass);
            assert!(!all.is_enabled(pass));
            assert_eq!(OptPass::ALL.into_iter().filter(|p| all.is_enabled(*p)).count(), OptPass::ALL.len() - 1);
            assert_eq!(config.rewrites_rxm(), pass != OptPass::LiveFrames, "{pass:?}");
            let core = matches!(pass, OptPass::KnownClosures | OptPass::Inline);
            assert_eq!(config.any_cleanup(), !core && pass != OptPass::LiveFrames, "{pass:?}");
        }
        assert_eq!(OptConfig::default().frame_mode(), FrameMode::FullBank);
        assert_eq!(OptConfig::for_level(OptLevel::O2).frame_mode(), FrameMode::LiveLocs);
    }
}
