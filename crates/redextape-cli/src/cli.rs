//! The `clap` surface. Declarations only — every decision lives in the command modules, so this file
//! stays readable as a description of what the binary accepts.

use clap::{Parser, Subcommand};
use std::path::PathBuf;

#[derive(Parser)]
#[command(name = "redextape", version, about = "The redextape mini-language toolchain")]
pub struct Cli {
    /// Read settings from this file instead of searching for one. Naming a file that does not exist
    /// is an error, where finding no file during the search is not.
    #[arg(long, global = true, conflicts_with = "no_config", value_name = "PATH")]
    pub config: Option<PathBuf>,
    /// Ignore any `redextape.toml` and use built-in defaults.
    #[arg(long, global = true)]
    pub no_config: bool,
    #[command(subcommand)]
    pub command: Command,
}

#[derive(Subcommand)]
pub enum Command {
    /// Format `.rxt`, `.tm` and `.rxm` files in place.
    Fmt {
        /// Files to format. `-` reads standard input and writes standard output.
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Print a diff instead of rewriting; exit 1 if anything would change.
        #[arg(long)]
        check: bool,
        /// Line budget, overriding `fmt.width` in `redextape.toml`. A BUDGET, not a bound: binary
        /// chains, parameter lists and deep indentation can each exceed it, and do so more often the
        /// narrower it is.
        #[arg(long, value_name = "COLUMNS")]
        width: Option<usize>,
        /// Treat every input as this form, overriding both the file extension and, for standard
        /// input, the content. Without it a path is identified by its extension and standard input
        /// by what parses.
        #[arg(long, value_name = "FORM")]
        form: Option<crate::form::Form>,
    },
    /// Report parse, type and lint diagnostics.
    Lint {
        /// Files to check. `-` reads standard input.
        #[arg(required = true)]
        paths: Vec<PathBuf>,
        /// Make a warning fail the run: exit 1 rather than 0. Overrides `lint.deny-warnings` in
        /// `redextape.toml`.
        #[arg(long)]
        deny_warnings: bool,
        /// Report warnings without failing, overriding `lint.deny-warnings` in `redextape.toml`.
        #[arg(long, overrides_with = "deny_warnings")]
        no_deny_warnings: bool,
        /// How rxML (`.rxml`) inputs lower functions of several parameters, overriding `ml.currying` in
        /// `redextape.toml`. Applied to the `.rxml` inputs only; an error when none is one.
        #[arg(long, value_enum, value_name = "MODE")]
        ml_currying: Option<crate::form::CurryingArg>,
    },
    /// Run a program and print its value.
    Run {
        /// The file to run. `.rxt`, `.rxc` and `.rxml` are programs; `.tm` is a machine and `.rxm` is a
        /// register-machine listing, both already compiled. `-` reads standard input as a `.rxt` program.
        path: PathBuf,
        /// Which backend evaluates a `.rxt`, `.rxc` or `.rxml` program, `reference` when omitted. All
        /// three agree on any program all three can answer for; `lambda` and `tm` decode their result by
        /// type. A function-typed result prints as `<fn>` (`<fun>` in rxML) under `reference` and `tm`,
        /// and as its λ normal form under `lambda`. Rejected with any value, `reference` included, for a
        /// `.tm` or `.rxm` file, which is already compiled.
        // An `Option` with no `default_value_t`: a default would make a typed `--backend reference`
        // indistinguishable from an omitted flag, and `run` could not refuse it on an artifact.
        #[arg(long, value_enum)]
        backend: Option<crate::run::Backend>,
        /// Tape encoding of the machine `--backend tm` builds, binary when omitted; `emit.encoding` in
        /// `redextape.toml` is not read. `--backend tm` only: an error with any other backend or on a
        /// `.tm` or `.rxm` file. `binary` packs a far larger value into the same field width, so it can run
        /// programs unary refuses, and `symbolic` has no field at all.
        #[arg(long, value_parser = crate::machine::encoding_arg())]
        encoding: Option<redextape_core::tm::MachineKind>,
        /// How many register tapes the symbolic machine has. Accepts 1..=58, or `auto`, which is also what
        /// omitting the flag means: a tape for each register, up to 58. With fewer, the registers the
        /// program names least share one tape, which takes more steps and more states. `--encoding symbolic`
        /// only: an error with any other encoding or backend or on a `.tm` or `.rxm` file.
        #[arg(long, value_name = "N|auto", value_parser = crate::machine::reg_tapes_arg)]
        reg_tapes: Option<redextape_core::tm::symbolic::RegTapes>,
        /// How an rxML (`.rxml`) program lowers functions of several parameters, overriding
        /// `ml.currying` in `redextape.toml`. `curried` passes one argument per call; `all-at-once` passes
        /// a known function all its arguments in one call. An error on any other input.
        #[arg(long, value_enum, value_name = "MODE")]
        ml_currying: Option<crate::form::CurryingArg>,
        /// Run the optimized rxm program: the same value and the same first fault as the program as
        /// built, usually in far fewer steps. `--backend tm` only: an error with any other backend or
        /// on a `.tm` or `.rxm` file. The same as `-O 2`.
        #[arg(long)]
        optimize: bool,
        /// How much of the optimizer to run: `0` the program as built, `1` the passes that never add an
        /// instruction, `2` every pass. Every level keeps the value and the first fault. `--backend tm`
        /// only, like `--optimize`, which it cannot be passed with.
        // An `Option` with no `default_value_t`, as `backend` is: a typed `-O 0` must be refused off
        // target, and a default would make it indistinguishable from an omitted flag.
        #[arg(
            short = 'O',
            long = "opt-level",
            value_enum,
            value_name = "LEVEL",
            conflicts_with = "optimize",
            overrides_with = "opt_level"
        )]
        opt_level: Option<crate::opt::OptLevelArg>,
        #[command(flatten)]
        pass_overrides: crate::opt::PassOverrides,
    },
    /// Compile a program to a backend text form.
    Emit {
        /// The program to compile. `-` reads standard input.
        path: PathBuf,
        /// Which text form to write. `redextape run` takes an emitted `.tm` or `.rxm` file directly.
        #[arg(long, value_enum)]
        lang: crate::emit::Lang,
        /// Tape encoding, overriding `emit.encoding` in `redextape.toml` and defaulting to binary.
        /// `--lang tm` only: passing it with any other target is an error rather than a silent no-op.
        /// `binary` packs a far larger value into the same field width, so it can express programs unary
        /// refuses, and `symbolic` has no field at all.
        #[arg(long, value_parser = crate::machine::encoding_arg())]
        encoding: Option<redextape_core::tm::MachineKind>,
        /// TM tape field width in cells, overriding `emit.field-width` in `redextape.toml`. Accepts
        /// 1..=64 to pin a width, or `auto` (or `0`) to auto-fit — which is also what omitting the
        /// flag means, a search that starts narrow and widens until the values fit. Anything else
        /// exits 2. `--lang tm` only: passing it with any other target is an error rather than a
        /// silent no-op, and so is passing it with `--encoding symbolic`, whose cells hold whole numbers.
        #[arg(long, value_name = "CELLS", value_parser = crate::emit::field_width_arg)]
        field_width: Option<redextape_core::flags::FieldWidth>,
        /// How many register tapes the symbolic machine has, overriding `emit.reg-tapes` in
        /// `redextape.toml`. Accepts 1..=58, or `auto`, which is also what omitting the flag means: a tape
        /// for each register, up to 58. With fewer, the registers the program names least share one tape,
        /// which takes more steps and more states. `--encoding symbolic` only: passing it with any other
        /// encoding or target is an error rather than a silent no-op.
        #[arg(long, value_name = "N|auto", value_parser = crate::machine::reg_tapes_arg)]
        reg_tapes: Option<redextape_core::tm::symbolic::RegTapes>,
        /// Reduce the machine before writing it, through a comma-separated list of `fold`, `single-tape`
        /// and `two-symbol`, in that order and each at most once. The reduced machine is run and its value
        /// checked against the program's before anything is written, and the file it writes still runs
        /// under `redextape run`. `--lang tm` only: passing it with any other target is an error rather
        /// than a silent no-op, and so is passing it with `--encoding symbolic`: a reduction needs cells
        /// that are single characters.
        #[arg(long, value_name = "STAGES")]
        reduce: Option<String>,
        /// Compile the optimized rxm program: the same value and the same first fault as the program as
        /// built, usually in far fewer steps. The file does not say it was optimized. `--lang tm` and
        /// `--lang rxm` only: passing it with `--lang lambda` is an error. The same as `-O 2`.
        #[arg(long)]
        optimize: bool,
        /// How much of the optimizer to run: `0` the program as built, `1` the passes that never add an
        /// instruction, `2` every pass. Every level keeps the value and the first fault. `--lang tm` and
        /// `--lang rxm` only, like `--optimize`, which it cannot be passed with.
        // An `Option` with no `default_value_t`, as `encoding` is: a typed `-O 0` must be refused with
        // `--lang lambda`, and a default would make it indistinguishable from an omitted flag.
        #[arg(
            short = 'O',
            long = "opt-level",
            value_enum,
            value_name = "LEVEL",
            conflicts_with = "optimize",
            overrides_with = "opt_level"
        )]
        opt_level: Option<crate::opt::OptLevelArg>,
        #[command(flatten)]
        pass_overrides: crate::opt::PassOverrides,
        /// Write here instead of standard output.
        #[arg(short = 'o', long)]
        out: Option<PathBuf>,
        /// How an rxML (`.rxml`) program lowers functions of several parameters, overriding
        /// `ml.currying` in `redextape.toml`. An error on any other input.
        #[arg(long, value_enum, value_name = "MODE")]
        ml_currying: Option<crate::form::CurryingArg>,
    },
}
