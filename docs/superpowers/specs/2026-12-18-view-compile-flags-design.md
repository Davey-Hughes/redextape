# Compile flags for each view

Date: 2026-12-18. Status: approved by Davey, 2026-12-18.

Depends on two lanes of the 2026-12-17 duet packet: O6 (`opt-levels-and-pass-flags.md`, the `-O` levels and the `--opt`/`--no-opt` pass flags) and R0 (the `optimise` → `optimize` rename). Build this after both merge. Names below use R0's spelling. Line numbers are at `main` @4e4edf05.

## Intent

The site should work like Compiler Explorer (godbolt): each view has a box in its header for compile flags, and editing it recompiles that view with those flags. What this is for is comparison: two rxm views side by side at `-O0` and `-O2`, or a unary TM beside a binary one. Unoptimized is the default.

## Goals

- The rxm, TM, clif, llvm and asm views each get a flags box in their header.
- Each pane has its own flags. Two panes of the same kind can show different flags at once.
- The flags are the CLI's flags. A line from the rxm box means the same after `redextape emit --lang rxm`, and one from the TM box after `emit --lang tm`. Lines from the clif, llvm and asm boxes gain a CLI meaning when the native CLI path lands. `run --backend tm` keeps its fixed unary encoding and auto width, and gains no `--encoding` or `--field-width`.
- A click in one view still marks the matching parts of every other view, including views at different flags.
- The pickers views have today become shortcuts that rewrite the box. They move from the header bar into the view's `⋯` menu, so the header bar holds only the steps, the box, `⋯` and `✕`.
- Flags are saved with each pane and travel in share links. Old share links and stored programs open with their settings turned into flags.

## Non-goals

- `--reduce` on the site. The TM view draws the lowered machine's tapes; showing a reduced machine is a design of its own.
- LLVM's passes, or LLVM machine code, in the browser. The llvm view stays "the module before any pass".
- A native backend in the CLI. That is the next spec, and it adopts the Cranelift and target flags this one names.
- Flags for the λ view, which has none to take. The source view keeps the language and rxML currying, which apply to every view.
- New optimization passes, or `redextape.toml` keys for any of these flags.

## Anti-goals

- The site and the CLI disagreeing about what a flag means or what it accepts. Each side writes its own error message, since the CLI names `--lang` targets and the site names views.
- A box that silently ignores a flag. A flag that doesn't apply to a view is refused there, as the CLI refuses a flag off its target (`error: \`--encoding\` applies to \`--lang tm\` only`). This is O6's rule that no pass name is a silent no-op, extended to every flag.
- A busier header than today's.
- An edit whose cost grows with the front end's cost times the number of flag sets. The front end runs once per edit.

## The flags

| View | Takes | An empty box means |
|---|---|---|
| rxm | `-O`/`--opt-level` `0`, `1` or `2` (and the attached `-O0`..`-O2`); `--opt <PASS>`, `--no-opt <PASS>`; `--optimize` (O6's alias for `-O2`) | `-O0`, the program as built |
| TM | the rxm flags, `--encoding unary\|binary`, `--field-width <N\|auto>` | `-O0`, width auto. The box starts as `--encoding binary` (below) |
| clif | the rxm flags, `--cranelift-opt none\|speed` | `-O0`, Cranelift `none` |
| llvm | the rxm flags | `-O0` |
| asm | clif's flags, `--target x86-64\|arm64` | `-O0`, Cranelift `none`, x86-64 |

- **No `speed-and-size`.** `Listing::opt_level` (`crates/redextape-native/src/module_free.rs`) records that the snapshots show `speed_and_size` producing the same code as `speed`, so offering it would be a choice that changes nothing.
- **One `-O` sets the whole pipeline,** as in clang. `-O0` is rxm at `O0` and Cranelift at `none`. `-O1` and `-O2` are rxm at that level and Cranelift at `speed`: the mapping `codegen::cranelift_opt_level` already uses for `redextape_native::OptLevel`'s `O1`..`O3`. `--cranelift-opt` sets Cranelift alone. As with O6's pass flags, the level is the base wherever `-O` appears in the line, and the other flags apply left to right on top of it. So `-O2 --cranelift-opt none` and `--cranelift-opt none -O2` both mean rxm at `O2` with Cranelift unoptimized.
- **Today's pickers in flag form.** The clif view's as built/optimised switch is `--cranelift-opt none`/`speed`. The asm view's listing switch is the same flag, and its target switch is `--target`. The TM view's encoding menu and width box are `--encoding` and `--field-width`. The asm view's emitter stays `clif`, and its `llvm` choice stays disabled, as today.
- **The TM default.** The site's TM has started in binary (`DEFAULT_ENCODING`, `web/src/examples.ts:80`) and the CLI's in unary (`EncodingArg`'s default). The site keeps binary, written in the box, so a copied line means the same in the CLI. Neither default changes.
- **`--field-width auto`.** The shared parser accepts `auto`, which is the default, and `1` to `64`. The CLI gains `auto` through the same parser and keeps `0` as a synonym, so existing command lines still work. This follows the rule that a tunable flag takes `auto`, resolved in one place.
- **The CLI and Cranelift.** Until the native CLI path lands, the CLI has no target that takes `--cranelift-opt` or `--target`, and its `clap` definitions don't list them. They arrive in the CLI with the native path.
- **Passes that can't change a view.** A box refuses an explicit `--opt` or `--no-opt` for a pass that cannot change what the view shows. O3's `live-frames`, for example, changes only the TM lowering, so the rxm, clif, llvm and asm boxes refuse it with a message saying it changes only the TM view. A level that includes such a pass is still fine. O6's `emit --lang rxm` accepts `--opt live-frames`; that one-way difference is deliberate.
- **Picking an example** keeps every box, so a comparison layout survives. The one exception is `--field-width`, which is removed from each box because a pinned width may not fit the new program; picking already resets the width to auto today (`pickedProgram`, `web/src/examples.ts`). The language and rxML currying reset as they do today.

## Approaches

Three choices were made in conversation (2026-12-18).

1. **Whose flags a view uses.** (a) Each view has its own full flags, as godbolt panes do. (b) Later views inherit the rxm view's flags and add only their own. (b) keeps one rxm program, so linking and stepping stay as they are, but it cannot compare two levels side by side. **Davey chose (a)**, because comparison is the point.
2. **The existing pickers.** (a) Remove them, so the box is the only control; this is less clutter, but you have to know the flag names. (b) Keep them as shortcuts that rewrite the box. **Davey chose (b).** Moving them into `⋯` is the controller's call, to keep the header bar to the box, and Davey judges it on a test server.
3. **How the worker compiles.** (a) One compile session per flag set, each running the whole pipeline: little new Rust, but the front end and λ are redone per set on every edit, memory grows per set, and links must match parts across separate copies of Core. (b) One Core per edit and a lowering per flag set: more work in `redextape-wasm` and the source map, but every run shares Core's `NodeId`s, so linking across levels falls out. **Davey approved (b)**, the controller's recommendation.

## How it is built

### One flag parser, in `redextape-core`

A new module parses a flags line for one view and returns either the settings or a structured error: an unknown flag, a bad value, a repeated flag, or a flag the view doesn't take. The settings are O6's `OptConfig`, plus the encoding, the field width (`auto` or a number), the Cranelift level and the target. The parser:

- splits on whitespace, with no quoting, since no flag value contains a space;
- applies `-O`, `--opt`, `--no-opt` and `--cranelift-opt` left to right, as O6 specifies;
- refuses a flag the view doesn't take, a repeated single-valued flag the CLI would refuse, and an unknown flag or value;
- is hand-written, because `redextape-core` keeps no dependencies at default features (so not `clap`).

`emit` builds its settings for these flags through the same function, so what a flag means is defined in one place. `clap` keeps parsing argv and writing its own errors for unknown flags and bad values, and the CLI's off-target wording stays as it is. How `clap` hands these flags over in their order is the builder's call. The site words each structured error in terms of views. A test runs the same lines through `emit --lang rxm` or `--lang tm` and through the parser for the rxm or TM view, and checks that both accept or both refuse each line and that the accepted settings are equal.

### One Core, a lowering per flag set

- **`sourcemap::Prepared`** is Core plus one lowering today (`Prepared::new` calls `lower_program_mapped`, `sourcemap.rs:170`). It becomes Core once, with a lowering per `OptConfig` (O6's `lower_program_mapped_with`). Each lowering's source map is built from its own `Lowered.origins`, which `known_closures` and `cleanup` already keep (only tests read them today, `sourcemap.rs:374`). Its TM states come from `lower_tm_mapped` over that lowering's program.
- **`redextape-wasm`'s `Session`** keeps Core and the λ leg once per edit. It also keeps one rxm program, rxm leg and `clif_input` per distinct `OptConfig`, and one TM leg per distinct (`OptConfig`, encoding, field width). It builds a lowering only for a set some open pane needs, and drops it when no pane needs it.
- **The worker and the page** key a leg by its kind and flags instead of by kind alone. `PaneSlot.resolve` finds a pane's leg from the pane's flags. Panes with the same effective flags share a leg, so they step together, as two panes of a kind do today. An llvm pane draws the rxm run of its own flags, which exists whenever such a pane needs it, whether or not an rxm pane shows it.
- **Links.** A `Pin` already carries its Core `node`. Within one program a pin can still name an rxm pc. In a leg of another flag set, the pin is matched through that leg's own map from node to instructions or states. A pc never crosses between programs.
- **The results line** shows each leg's rows, as now. When a kind has legs at different flags, each group of rows is labelled with its flags.

### Panes, storage and links

- **Flags belong to a pane,** stored in the workspace under its `LeafId`, beside the pane's display settings. `parseWorkspace` validates them. A pane opened with "another view of this" starts with a copy of its neighbour's flags.
- **Bound the input's shape before parsing.** A stored or shared flags line is refused past a fixed length and token count before it reaches the parser. This is the share-links lesson: an old validator was fed input far larger than anything a person could type. The builder sets the numbers; 256 bytes and 32 tokens is a starting point.
- **The program store** (`redextape.program`) holds `encoding`, `width`, `listing`, `asmTarget` and `asmListing` today. On the first load after this change they become the flags of the panes they applied to, and they are no longer written.
- **Share links.** A link carries each pane's flags inside its workspace. An old link's program-level `encoding`, `width`, `listing`, `asmTarget` and `asmListing` become flags on every pane of the kinds they applied to. A value the old decoder would refuse falls back as it does today.

### The box

- **Where it sits.** It goes in the header's actions, where the TM view's width box sits today, and holds the line as typed. An empty box shows a placeholder, `flags`. Labels use plain words, per `AGENTS.md`.
- **When it applies.** On Enter or blur, as the width box does (`fieldWidthControl`). Escape puts back the last applied line.
- **A refused line.** The view keeps its last good output, and the error shows anchored to the box, without moving anything on the page. Colours come from `web/src/palettes.ts`.
- **A picker in `⋯`** shows the value the box gives. Picking one rewrites that flag in place: the first occurrence is replaced, later ones are removed, and it is appended if absent. The box then applies as if typed.

## Constraints

- **History memory.** A run keeps a history up to `HISTORY_BYTES` (32 MiB, `web/src/protocol.ts:115`), and each distinct flag set adds runs. The builder bounds the total: a cap on live flag sets, a budget split, or both, chosen by measuring.
- **The web rules in `AGENTS.md`:** palette colours; no text or control touching a pane's edge; nothing that appears unprompted shifts the page; plain labels; a cursor change before a drawn handle.
- **Davey judges layout by using it.** Serve a build of the branch beside `main` on a test server before the PR.
- **New wasm exports** go through the existing packages; no new package is expected. A dependency change runs `scripts/check-licences.sh` and regenerates its JSON.

## Left to the builder

- How `clap` hands the shared flags to the parser in order.
- The bound on live flag sets and how history memory is split.
- Whether a leg whose last pane closed is kept briefly, for undo.
- The error's exact look, within the rules above.
- What a pane's flags become when its view kind changes (for example, dropping flags the new kind doesn't take).
- The task order and how the work splits into PRs.

## Checks

- **Parser.** Each view's accepted flags, its refusals (including a pass that can't change the view), the level as the base wherever `-O` sits, and left-to-right overrides, unit-tested; the CLI-and-site agreement test above.
- **Source map.** For each level on the oracle corpus, every rxm instruction's origin is a node of Core, and the TM states of an optimized lowering map to nodes.
- **Browser.**
  - Two rxm panes at `-O0` and `-O2` show different listings, and a click in one marks the matching instructions in the other.
  - A unary TM beside a binary TM step independently.
  - The clif and asm `⋯` pickers rewrite the box.
  - A refused line keeps the output and shows the error without shifting the page.
  - An old share link and an old stored program open with their settings as flags.
  - A flags line past the length bound is refused before parsing.
- **Cost.** On the largest example, an edit with four distinct flag sets open, against one, with the front end shown to run once.
