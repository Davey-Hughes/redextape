#!/usr/bin/env bash
# Hold the numeric claims in the READMEs and in `docs/` to the tree they describe.
#
# CI invokes this same script (.forgejo/workflows/ci.yml) and so does the pre-commit hook
# (.pre-commit-config.yaml), so the local and CI gates cannot drift — the convention
# `scripts/check-all.sh` already states, and the siblings `scripts/check-citations.sh` and
# `scripts/check-text-bytes.sh` already follow.
#
#   scripts/check-doc-figures.sh              # check every claim in the table below
#   scripts/check-doc-figures.sh --self-test  # prove the locators still locate
#
# **WHY THIS GATE EXISTS: A README's FIGURE GOES STALE WHEN A DIFFERENT FILE CHANGES.** Adding one comment
# line to a `grammar.js` falsifies a README that asserts that file's line count, and nothing fails.
#
# **`docs/architecture.md`, `docs/development.md` AND `docs/language.md` HAVE REPO-LEVEL ROWS.** Their rows (`.`
# as the scope) describe the workspace rather than a grammar, and every one is a structural grep that compiles nothing.
#
# **HOW MANY DOCUMENTS THIS TABLE COVERS IS DELIBERATELY NOT STATED HERE:** a count goes stale when a README
# gets rows — the same failure the gate exists to stop, one level up, in the gate's own file. Read the table.
#
# **THE CROSS-REFERENCES ARE WHY THIS IS WORTH A GATE RATHER THAN A HABIT.** These READMEs quote
# each other: λ's cites the mini-language's line count AND its capture-name count, TM's cites the
# mini-language's, rxm's and λ's line counts, and rxm's cites the mini-language's and λ's. So editing
# ONE `grammar.js` can falsify several READMEs at once, and only one of them is the one the editor has
# any reason to open. The cross-reference rows below — the ones whose grammar-dir column is not their
# own README's — are the ones nobody is looking at. No count of them is given here, for the reason above.
#
# **A FIGURE ASSERTED TWICE IS TWO ROWS, BECAUSE IT DRIFTS TWICE.** The λ README states its
# capture-name count in three separate sentences — *"entire capture vocabulary is five names"*,
# *"holds nine patterns over five capture names"*, *"with five capture names and no
# `@function.call`"* — and the TM README states its own twice. Whoever updates the paragraph they
# are editing has no reason to suspect the other two. Each assertion gets its own row.
#
# **A CLAIM THAT CANNOT BE LOCATED IS A FAILURE, NOT A SKIP.** This is the whole design. The obvious
# construction — scan the prose for number-shaped things and check the ones found — passes when a rewording
# moves a figure out from under its pattern, which is the exact defect it exists to catch, reproduced inside
# the gate. So the table below is a REQUIRED set: every row must match EXACTLY once. Zero matches fails as
# loudly as a wrong number, and so do two or more, because an ambiguous locator may be reading a different
# sentence than the one intended. The cross-reference locators are anchored on their whole clause for that
# reason: a bare `mini-language's N` locator would also match the λ README's `mini-language's lexer`,
# since a number may be a word, and a bare `λ's N` the TM README's `λ's 912`, a different figure entirely,
# sharing only the possessive.
#
# **THIS SCAN IS NOT LINE-BASED, AND THAT DEPARTS FROM `check-citations.sh` DELIBERATELY.** That
# script documents the line wrap as its own blind spot — grep is line-based, so a citation split
# across a wrap is invisible to it. The TM README splits a claim across a wrap: it reads
# `queries/highlights.scm` / `holds **15 patterns**`. A line-based locator finds zero matches for the
# pattern-count claim — and under the rule above that is a failure rather than a silent pass, which
# is how this construction catches an error in its own implementation. Each README is normalized to
# a single line before matching, so a reflow is invisible here by design.
#
# **NUMBERS ARE SPELLED THREE WAYS AND ALL THREE ARE ACCEPTED.** The λ README writes *"nine
# patterns over five capture names"* where the TM README writes *"15 patterns over 11 capture
# names"* — and TM also opens a sentence with *"Eleven capture names for nine classes"*, capitalised.
# A digit-only locator misses every figure the λ README spells out, and without the required-set rule
# each miss would pass unchecked.
#
# **WHAT IT DELIBERATELY DOES NOT CATCH.**
#
#   1. THE ADJECTIVE BESIDE THE NUMBER. The rxm README says *"just over twice λ's 77"*. This gate
#      checks that 77 is λ's current line count; it cannot check "just over twice". If λ's grammar
#      doubled, the gate would demand the 77 be corrected and then pass on prose calling the new
#      figure "just over twice" its own. Anchoring the locator on the clause means EDITING the
#      adjective trips the gate, which is a tripwire, not a check — the relation itself stays a
#      review concern.
#   2. `docs/` — SPECS, PLANS AND THE ROADMAP — WHICH IS A BOUNDARY RATHER THAN AN EXEMPTION, and
#      the same one `check-citations.sh` draws for the same reason. A README says what the tree IS;
#      a dated roadmap entry says what the tree WAS on a date, and its figures are OBSERVATIONS.
#      One entry records `156 grammar.js lines`; that file has changed since and the entry is still
#      correct. Gating it would demand falsifying the record. The roadmap's own convention — a
#      block headed "Every count this entry quotes, with what produces it" — is how those are held
#      honest, at the time they are written, which is the only time they can be.
#   3. HISTORICAL FIGURES INSIDE A README, such as `(156 until …)` or `read 75 and 156 before
#      that`. Those are observations sitting in a present-tense document, and every locator below is
#      anchored to exclude them. `--self-test` asserts that exclusion rather than trusting it.
#   4. FIGURES THAT ARE NOT CHEAPLY DERIVABLE. The TM README's `18,905 bytes` and `6,865 spans`
#      averages, its `282,006 spans in 0.74 s`, and the `32`/`256` proptest case counts are
#      measurements or config, not properties a one-line command recovers. λ's *"Five positions,
#      five patterns"* is a claim about where `_atom` and `_term` appear in the grammar, not a
#      total, and is not derivable either. None are gated.
#   5. THE WORKSPACE'S TEST COUNT, AND ANYTHING ELSE THAT NEEDS A BUILD. `cargo nextest list --workspace`
#      costs 218 s warm; this whole script costs well under a second. Gating that figure would make every
#      commit in this repository unusable, and putting it in CI alone would break the one invariant both
#      sibling gates rest on — the same script in both places, so local and CI cannot drift. **The root
#      README states it as a DATED OBSERVATION instead**, which is the same move `docs/` gets and for the
#      same reason: a figure nothing can cheaply check should carry a date rather than a present tense. A
#      gate that cannot be cheap should not exist; a claim that cannot be gated should not be written in the
#      present tense.
#   6. A FIGURE WITH NO ROW HERE. Adding a claim to a README does not add it to this table. The
#      gate covers what it lists and reports that count on success, rather than implying the prose
#      is checked. Deleting a claimed figure, by contrast, fails loudly.
#
# **ONE ROW'S DOCUMENT IS A SOURCE FILE, NOT A README, AND THAT IS A DELIBERATE WIDENING.**
# `crates/redextape-wasm/src/lib.rs` calls `tapeNames()` "The EIGHTH export" in a doc comment, and
# `docs/architecture.md` says "eleven exported functions" and "the eighth, `tapeNames()`". An ORDINAL
# that moves whenever any export is added, with no gate behind it, goes stale with nothing to say so.
# The scan reads any path it is given — `normalize` just flattens a file — so the widening costs one row
# and no machinery.
#
# **THE ORDINAL IS DERIVED AS A POSITION, NOT AS THE COUNT.** `wasm_exports` and
# `wasm_tapenames_ordinal` are two derivations, and the second walks to `tapeNames` rather than
# assuming where it is: deleting an export before it and appending another leaves the COUNT unchanged while
# moving the position, and a single count-shaped derivation would report green through exactly that edit.
#
# **THE REAL TREE TELLS THE TWO DERIVATIONS APART ONLY WHILE AN EXPORT FOLLOWS `tapeNames`.** With it last,
# a position-shaped implementation that quietly became a count would pass every check that only ever runs
# against `wasm_export_names()`'s real output. `--self-test` does not rest on that order: its SYNTHETIC
# export list carries a name AFTER `tapeNames`, so the count (4) and the position (3) disagree there and a
# count masquerading as a position fails.
set -euo pipefail

ROOT="$(git rev-parse --show-toplevel)"
cd "$ROOT"

readonly G_MINI="grammars/tree-sitter-redextape"
readonly G_C="grammars/tree-sitter-redextape-c"
readonly G_ML="grammars/tree-sitter-redextape-ml"
readonly G_LAM="grammars/tree-sitter-redextape-lambda"
readonly G_TM="grammars/tree-sitter-redextape-tm"
readonly G_RXM="grammars/tree-sitter-redextape-rxm"

# ---------------------------------------------------------------------------
# THE ONE DERIVATION IMPLEMENTATION. The scan and `--self-test` both call this, so the self-test
# exercises the real thing rather than a paraphrase of it that could drift into agreeing with a
# broken scan — the shape `check-text-bytes.sh` uses for the same reason.
# ---------------------------------------------------------------------------

# The tables live in `redextape-core::capture_map`, not in the checker crate: the web app needs them to
# colour an editor and cannot depend on `redextape-grammar-check`, which links six generated `parser.c`
# files through a `cc` build script that nothing shipped can carry. All six tables live in that one file,
# as six separate `pub const` items.
map_src() {
  case "$1" in
    "$G_MINI"|"$G_C"|"$G_ML"|"$G_LAM"|"$G_TM"|"$G_RXM") echo "crates/redextape-core/src/capture_map.rs" ;;
    *) echo "check-doc-figures: no capture-map module for $1" >&2; return 1 ;;
  esac
}

# The `pub const` name a grammar's table is bound to, since a shared filename cannot tell the six apart.
# `map_rows_raw` keys its `awk` range on this, because one file cannot use a single `CAPTURE_CLASSES`
# literal for six tables.
map_const() {
  case "$1" in
    "$G_MINI") echo "REDEXTAPE" ;;
    "$G_C")    echo "REDEXTAPE_C" ;;
    "$G_ML")   echo "REDEXTAPE_ML" ;;
    "$G_LAM")  echo "REDEXTAPE_LAMBDA" ;;
    "$G_TM")   echo "REDEXTAPE_TM" ;;
    "$G_RXM")  echo "REDEXTAPE_RXM" ;;
    *) echo "check-doc-figures: no capture-map const for $1" >&2; return 1 ;;
  esac
}

map_rows_raw() { awk "/pub const $(map_const "$1"):/,/^\];/" "$(map_src "$1")" | grep '^    ("'; }

# The FREE `#[wasm_bindgen]` functions of `redextape-wasm`, in declaration order, under the names
# JavaScript sees. The two `wasm_*` keys below both read this, so the count and the ordinal cannot
# disagree about what an export is.
#
# **A TOP-LEVEL `pub fn` ON THE NEXT LINE IS THE WHOLE TEST, AND A BARE `grep -c` IS NOT A SUBSTITUTE.**
# `#[wasm_bindgen]` also annotates `pub struct` declarations, `impl` blocks and `init` in that file, so
# counting the attribute alone reads more than the functions a caller can reach. A method inside an
# `impl` carries the attribute too and is indented, which is what `^pub fn` excludes.
#
# `#[wasm_bindgen(start)]` IS EXCLUDED, and the prose it gates says so: `init` runs on module
# instantiation and is not something a caller counts among the module's functions.
WASM_LIB="crates/redextape-wasm/src/lib.rs"

wasm_export_names() {
  awk '
    /^#\[wasm_bindgen/ { attr = $0; pending = 1; next }
    pending && /^pub fn / {
      if (attr !~ /\(start\)/) {
        if (attr ~ /js_name/) { n = attr; sub(/.*js_name[ ]*=[ ]*/, "", n); sub(/[^A-Za-z0-9_].*/, "", n) }
        else { n = $0; sub(/^pub fn /, "", n); sub(/[^A-Za-z0-9_].*/, "", n) }
        print n
      }
    }
    { pending = 0 }
  ' "$WASM_LIB"
}

# 1-based line number of `$1` in the newline-separated list piped in on stdin, or empty if absent.
# Factored out of `derive`'s `wasm_tapenames_ordinal` case below so `--self-test` can run this EXACT
# logic over a synthetic list where a position and a count disagree, rather than over a paraphrase of
# it that could drift into agreeing with a broken derivation — the same reason `wasm_export_names`
# above is one function the two `wasm_*` keys both call instead of two copies of one awk script.
list_position() {
  grep -n "^$1\$" | cut -d: -f1 | head -1
}

# The count at which the rxm `TooDeep` test first refuses the shape `$1`, from its `(what, refused)` table.
too_deep_refused() {
  awk -v shape="(\"$1\", " '{ i = index($0, shape); if (i) { s = substr($0, i + length(shape)); sub(/[^0-9].*/, "", s); print s } }' \
    crates/redextape-core/src/tm.rs
}

# The field `$1` of the rxm `DEFAULT_CAPS`, which a native run takes too.
rxm_default_cap() {
  sed -nE "s/^pub const DEFAULT_CAPS: Caps = Caps \{.* $1: ([0-9_]+)[, ].*$/\1/p" crates/redextape-core/src/tm/rxm.rs | tr -d _
}

# The entries of the table `pub const $1` in the Rust source on stdin, one a line. rustfmt gives an entry too long
# for a line a line for each part, with its `(` and its `),` alone on theirs. Those are joined, so that such an
# entry reads as it would on one line, unless a list inside it is wrapped too: that list keeps its last comma.
table_entries() {
  awk -v table="pub const $1:" '
    index($0, table) == 1 { inside = 1; next }
    !inside { next }
    /^\];/ { exit }
    /^    \($/ { entry = "    ("; wrapped = 1; next }
    wrapped && /^    \),$/ { sub(/,$/, "", entry); print entry "),"; wrapped = 0; next }
    wrapped { sub(/^ +/, ""); entry = entry (entry ~ /,$/ ? " " : "") $0; next }
    /^    \(/ { print }
  '
}

# The entries of the fixed corpus `$1` that `redextape-grammar-check` prints TM files from.
tm_corpus() { table_entries "$1" < crates/redextape-grammar-check/src/tm.rs; }

# How many fixtures `tests/golden.rs` holds for the language `$1`.
golden_fixtures() {
  awk "/^  \"$1\": [{]$/,/^  [}]/" grammars/capture-golden.json | grep -c '^    ".*": {$'
}

# derive <grammar-dir> <key> -> the true value, as a bare integer.
derive() {
  local dir="$1" key="$2" n
  case "$key" in
    grammar_js_lines) n=$(wc -l < "$dir/grammar.js") ;;
    parser_c_bytes)   n=$(wc -c < "$dir/src/parser.c") ;;
    # A "pattern" here is ONE CAPTURE OCCURRENCE, which is the sense both the READMEs and the
    # checker's totality tests use. Counted with `grep -o`, not `grep -c`: `-c` counts matching
    # LINES, so two captures on one line would read as one. That is true of none of the three files
    # today, which is exactly why it would go unnoticed if it started being false.
    # The `-v '^;'` matters: prose comments in these files name captures, and without it the
    # mini-language reads 14 patterns instead of 12.
    query_patterns)   n=$(grep -v '^;' "$dir/queries/highlights.scm" | grep -oE '@[a-z._]+' | wc -l) ;;
    capture_names)    n=$(grep -v '^;' "$dir/queries/highlights.scm" | grep -oE '@[a-z._]+' | sort -u | wc -l) ;;
    map_rows)         n=$(map_rows_raw "$dir" | wc -l) ;;
    # Distinct `TokenClass` values the rows project onto — fewer than the rows wherever two capture
    # names deliberately share a class.
    map_classes)      n=$(map_rows_raw "$dir" | sed -E 's/.*,[[:space:]]*(TokenClass::[A-Za-z]+).*/\1/' | sort -u | wc -l) ;;
    # Each `tree-sitter test` case is fenced by TWO `===` rules, so the count is half the rules.
    corpus_cases)     n=$(( $(cat "$dir"/test/corpus/* | grep -c '^===*$') / 2 )) ;;
    # REPO-LEVEL KEYS. These ignore `$dir` (passed as `.`) and describe the workspace rather than a
    # grammar. Each is a structural read of the tree — the reason they are gateable at all is that none
    # compiles anything. The workspace's TEST COUNT is deliberately absent: `cargo nextest list
    # --workspace` costs 218 s warm against this whole script's fraction of a second, so `docs/development.md`
    # states that figure as a dated observation instead. A gate that cannot be cheap should not exist.
    workspace_crates)   n=$(find crates -mindepth 1 -maxdepth 1 -type d | wc -l) ;;
    grammar_count)      n=$(find grammars -mindepth 2 -maxdepth 2 -name tree-sitter.json | wc -l) ;;
    precommit_hooks)    n=$(grep -c '^      - id: ' .pre-commit-config.yaml) ;;
    wasm_browser_tests) n=$(grep -c '#\[wasm_bindgen_test\]' crates/redextape-wasm/tests/browser.rs) ;;
    # A floor that does not read as a plain whole number is echoed as text, not returned as a failure: under
    # `set -e` a failing `derive` would end the scan at this row instead of listing it with the others.
    coverage_floor)     n=$(sed -nE 's/^[[:space:]]*(run:[[:space:]]+)?cargo llvm-cov nextest .*--fail-under-lines[= ]([0-9][0-9.]*).*/\2/p' .forgejo/workflows/ci.yml)
                        [[ "$n" =~ ^[1-9][0-9]*$ ]] || { echo "not a plain whole number: '${n//$'\n'/ }'"; return 0; } ;;
    wasm_exports)       n=$(wasm_export_names | wc -l) ;;
    # 1-based, and 0 if `tapeNames` is not an export at all — which fails the comparison loudly rather
    # than passing as "no position". `list_position` is the same logic `--self-test` runs over a
    # synthetic list below, so a position derivation that quietly became a count fails there too.
    wasm_tapenames_ordinal) n=$(wasm_export_names | list_position tapeNames) ;;
    # The CLI README's depth figures. Its limits are the constants `LowerError`'s sentences print; its examples are
    # read from the table `too_deep_names_the_limit_the_guard_holds` lowers, so an example the lowering stops bearing
    # out fails that test, and one that stops matching the table fails here.
    rxm_lower_depth)    n=$(sed -nE 's/^pub\(crate\) const MAX_LOWER_DEPTH: u32 = ([0-9]+);$/\1/p' crates/redextape-core/src/tm/lower_rxm.rs) ;;
    lambda_lower_depth) n=$(sed -nE 's/^const MAX_LAMBDA_LOWER_DEPTH: u32 = ([0-9]+);$/\1/p' crates/redextape-core/src/lambda/lower.rs) ;;
    rxm_refused_zeros)  n=$(too_deep_refused '[0, …]') ;;
    rxm_lowered_zeros)  n=$(( $(too_deep_refused '[0, …]') - 1 )) ;;
    rxm_refused_lists)  n=$(too_deep_refused '[[0], …]') ;;
    # The language guide's limits. Each λ literal limit is `MAX_TERM_DEPTH` less an offset, so both are read. A unary
    # field holds one less than its width, and ZigZag gives the odd codes to the negative numbers.
    lambda_max_literal) n=$(( $(sed -nE 's/^pub const MAX_TERM_DEPTH: [a-z0-9]+ = ([0-9_]+);$/\1/p' crates/redextape-core/src/lambda/reduce.rs | tr -d _) - $(sed -nE 's/^pub const MAX_LAMBDA_LITERAL: u64 = MAX_TERM_DEPTH as u64 - ([0-9]+);$/\1/p' crates/redextape-core/src/lambda/lower.rs) )) ;;
    lambda_max_int_literal) n=$(( $(sed -nE 's/^pub const MAX_TERM_DEPTH: [a-z0-9]+ = ([0-9_]+);$/\1/p' crates/redextape-core/src/lambda/reduce.rs | tr -d _) - $(sed -nE 's/^pub const MAX_LAMBDA_INT_LITERAL: u64 = MAX_TERM_DEPTH as u64 - ([0-9]+);$/\1/p' crates/redextape-core/src/lambda/lower.rs) )) ;;
    lambda_shape_nodes) n=$(sed -nE 's/^const MAX_SHAPE_NODES: usize = ([0-9]+);$/\1/p' crates/redextape-core/src/desugar.rs) ;;
    interp_budget)      n=$(sed -nE 's/^pub const DEFAULT_BUDGET: u64 = ([0-9_]+);$/\1/p' crates/redextape-core/src/interp.rs | tr -d _) ;;
    interp_depth)       n=$(sed -nE 's/^pub const MAX_EVAL_DEPTH: u32 = ([0-9_]+);$/\1/p' crates/redextape-core/src/interp.rs | tr -d _) ;;
    native_loop_turns)  n=$(rxm_default_cap steps) ;;
    native_call_depth)  n=$(rxm_default_cap stack) ;;
    native_heap_cells)  n=$(rxm_default_cap heap) ;;
    tm_field_width)     n=$(sed -nE 's/^pub const MAX_FIELD_WIDTH: usize = ([0-9]+);$/\1/p' crates/redextape-core/src/tm/build.rs) ;;
    tm_unary_max)       n=$(( $(sed -nE 's/^pub const MAX_FIELD_WIDTH: usize = ([0-9]+);$/\1/p' crates/redextape-core/src/tm/build.rs) - 1 )) ;;
    tm_unary_int_min)   n=$(( $(sed -nE 's/^pub const MAX_FIELD_WIDTH: usize = ([0-9]+);$/\1/p' crates/redextape-core/src/tm/build.rs) / 2 )) ;;
    tm_unary_int_max)   n=$(( ($(sed -nE 's/^pub const MAX_FIELD_WIDTH: usize = ([0-9]+);$/\1/p' crates/redextape-core/src/tm/build.rs) - 1) / 2 )) ;;
    # Containers one path through a value may hold. The CLI README's example wraps a `Z` in that many `S`, which is
    # one container too many, so its count is the constant itself.
    value_depth)        n=$(sed -nE 's/^pub const MAX_VALUE_DEPTH: usize = ([0-9]+);$/\1/p' crates/redextape-core/src/value.rs) ;;
    # The register tapes are what `MAX_TAPES` leaves once the machine's other tapes are counted, so both are read.
    tm_max_reg_tapes)   n=$(( $(sed -nE 's/^pub const MAX_TAPES: usize = ([0-9]+);$/\1/p' crates/redextape-core/src/tm/build.rs) - $(sed -nE 's/^pub const MAX_REG_TAPES: usize = MAX_TAPES - ([0-9]+);$/\1/p' crates/redextape-core/src/tm/symbolic/lower.rs) )) ;;
    # The TM grammar README's table of corpora, and the fixtures its browser leg compares.
    tm_generated_cases) n=$(sed -nE 's/.*ProptestConfig \{ cases: ([0-9]+),.*/\1/p' crates/redextape-grammar-check/tests/tm.rs) ;;
    tm_headered_pairs)  n=$(tm_corpus HEADERED_CORPUS | wc -l) ;;
    tm_headered_programs) n=$(tm_corpus HEADERED_CORPUS | sed -E 's/, MachineKind::[A-Za-z]+\),$//' | sort -u | wc -l) ;;
    tm_shared_programs) n=$(tm_corpus SHARED_CORPUS | wc -l) ;;
    tm_reduced_files)   n=$(tm_corpus REDUCED_CORPUS | wc -l) ;;
    tm_golden_fixtures) n=$(golden_fixtures redextape_tm) ;;
    rxm_golden_fixtures) n=$(golden_fixtures redextape_rxm) ;;
    *) echo "check-doc-figures: unknown key '$key'" >&2; return 1 ;;
  esac
  echo "$((n))"
}

# The command a reader can run to reproduce a derivation, printed on failure so the error names its
# own fix rather than only its own unhappiness.
derive_cmd() {
  local dir="$1" key="$2" src const
  # Guarded: a REPO-LEVEL scope (`.`) has no capture-map module, and `map_src`/`map_const` return
  # non-zero for it. Unguarded under `set -e` that aborts the whole run while merely composing an
  # error message.
  src="$(map_src "$dir" 2>/dev/null || echo '<no capture-map module>')"
  const="$(map_const "$dir" 2>/dev/null || echo '<no capture-map const>')"
  case "$key" in
    grammar_js_lines) echo "wc -l < $dir/grammar.js" ;;
    parser_c_bytes)   echo "wc -c < $dir/src/parser.c" ;;
    query_patterns)   echo "grep -v '^;' $dir/queries/highlights.scm | grep -oE '@[a-z._]+' | wc -l" ;;
    capture_names)    echo "grep -v '^;' $dir/queries/highlights.scm | grep -oE '@[a-z._]+' | sort -u | wc -l" ;;
    map_rows)         echo "awk '/pub const ${const}:/,/^\\];/' $src | grep -c '^    (\"'" ;;
    map_classes)      echo "awk '/pub const ${const}:/,/^\\];/' $src | grep '^    (\"' | sed -E 's/.*,[[:space:]]*(TokenClass::[A-Za-z]+).*/\\1/' | sort -u | wc -l" ;;
    corpus_cases)     echo "cat $dir/test/corpus/* | grep -c '^===*\$'  # halved" ;;
    workspace_crates)   echo "find crates -mindepth 1 -maxdepth 1 -type d | wc -l" ;;
    grammar_count)      echo "find grammars -mindepth 2 -maxdepth 2 -name tree-sitter.json | wc -l" ;;
    precommit_hooks)    echo "grep -c '^      - id: ' .pre-commit-config.yaml" ;;
    wasm_browser_tests) echo "grep -c '#\[wasm_bindgen_test\]' crates/redextape-wasm/tests/browser.rs" ;;
    coverage_floor)     echo "sed -nE 's/^[[:space:]]*(run:[[:space:]]+)?cargo llvm-cov nextest .*--fail-under-lines[= ]([0-9][0-9.]*).*/\\2/p' .forgejo/workflows/ci.yml" ;;
    wasm_exports)       echo "scripts/check-doc-figures.sh's wasm_export_names | wc -l  # over $WASM_LIB" ;;
    wasm_tapenames_ordinal) echo "scripts/check-doc-figures.sh's wasm_export_names | grep -n '^tapeNames\$'  # over $WASM_LIB" ;;
    rxm_lower_depth)    echo "grep -n 'const MAX_LOWER_DEPTH' crates/redextape-core/src/tm/lower_rxm.rs" ;;
    lambda_lower_depth) echo "grep -n 'const MAX_LAMBDA_LOWER_DEPTH' crates/redextape-core/src/lambda/lower.rs" ;;
    rxm_refused_zeros|rxm_refused_lists) echo "grep -n 'for (what, refused) in' crates/redextape-core/src/tm.rs" ;;
    rxm_lowered_zeros)  echo "grep -n 'for (what, refused) in' crates/redextape-core/src/tm.rs  # the [0, …] row's count, less one" ;;
    lambda_max_literal) echo "grep -nE 'const MAX_(TERM_DEPTH|LAMBDA_LITERAL)' crates/redextape-core/src/lambda/{reduce,lower}.rs" ;;
    lambda_max_int_literal) echo "grep -nE 'const MAX_(TERM_DEPTH|LAMBDA_INT_LITERAL)' crates/redextape-core/src/lambda/{reduce,lower}.rs" ;;
    lambda_shape_nodes) echo "grep -n 'const MAX_SHAPE_NODES' crates/redextape-core/src/desugar.rs" ;;
    interp_budget)      echo "grep -n 'const DEFAULT_BUDGET' crates/redextape-core/src/interp.rs" ;;
    interp_depth)       echo "grep -n 'const MAX_EVAL_DEPTH' crates/redextape-core/src/interp.rs" ;;
    native_loop_turns|native_call_depth|native_heap_cells) echo "grep -n 'const DEFAULT_CAPS' crates/redextape-core/src/tm/rxm.rs" ;;
    tm_field_width)     echo "grep -n 'const MAX_FIELD_WIDTH' crates/redextape-core/src/tm/build.rs" ;;
    tm_unary_max)       echo "grep -n 'const MAX_FIELD_WIDTH' crates/redextape-core/src/tm/build.rs  # less one" ;;
    tm_unary_int_min)   echo "grep -n 'const MAX_FIELD_WIDTH' crates/redextape-core/src/tm/build.rs  # halved" ;;
    tm_unary_int_max)   echo "grep -n 'const MAX_FIELD_WIDTH' crates/redextape-core/src/tm/build.rs  # less one, halved" ;;
    value_depth)        echo "grep -n 'const MAX_VALUE_DEPTH' crates/redextape-core/src/value.rs" ;;
    tm_max_reg_tapes)   echo "grep -nE 'const MAX_(TAPES|REG_TAPES)' crates/redextape-core/src/tm/{build,symbolic/lower}.rs" ;;
    tm_generated_cases) echo "grep -n 'ProptestConfig { cases:' crates/redextape-grammar-check/tests/tm.rs" ;;
    tm_headered_pairs)  echo "scripts/check-doc-figures.sh's tm_corpus HEADERED_CORPUS | wc -l" ;;
    tm_headered_programs) echo "scripts/check-doc-figures.sh's tm_corpus HEADERED_CORPUS  # its distinct programs" ;;
    tm_shared_programs) echo "scripts/check-doc-figures.sh's tm_corpus SHARED_CORPUS | wc -l" ;;
    tm_reduced_files)   echo "scripts/check-doc-figures.sh's tm_corpus REDUCED_CORPUS | wc -l" ;;
    tm_golden_fixtures) echo "scripts/check-doc-figures.sh's golden_fixtures redextape_tm" ;;
    rxm_golden_fixtures) echo "scripts/check-doc-figures.sh's golden_fixtures redextape_rxm" ;;
  esac
}

# ---------------------------------------------------------------------------
# Claim location
# ---------------------------------------------------------------------------

# Number words appear beside digits in these documents, and one TM sentence opens with a capitalised
# one. Input is lowercased before lookup. Anything unrecognised falls through with commas stripped, so
# `42,220` becomes 42220 and a non-numeric match stays non-numeric and fails the comparison loudly
# rather than silently reading as zero.
#
# **ORDINALS ARE HERE FOR THE `tapeNames()` ROWS, AND THEY READ AS THE POSITION THEY NAME.** Two
# documents call that export "the eighth" and one of them capitalises it; there is no sentence in this
# tree where an ordinal word means anything but its own number, so they share the table rather than
# getting a second one. The row that uses them derives a POSITION — see this file's header.
to_number() {
  local w="${1,,}"
  case "$w" in
    zero) echo 0 ;;  one) echo 1 ;;   two) echo 2 ;;    three) echo 3 ;;  four) echo 4 ;;
    five) echo 5 ;;  six) echo 6 ;;   seven) echo 7 ;;  eight) echo 8 ;;  nine) echo 9 ;;
    ten) echo 10 ;;  eleven) echo 11 ;; twelve) echo 12 ;; thirteen) echo 13 ;;
    fourteen) echo 14 ;; fifteen) echo 15 ;; sixteen) echo 16 ;; seventeen) echo 17 ;;
    eighteen) echo 18 ;; nineteen) echo 19 ;; twenty) echo 20 ;;
    first) echo 1 ;;  second) echo 2 ;;   third) echo 3 ;;    fourth) echo 4 ;;  fifth) echo 5 ;;
    sixth) echo 6 ;;  seventh) echo 7 ;;  eighth) echo 8 ;;   ninth) echo 9 ;;   tenth) echo 10 ;;
    eleventh) echo 11 ;; twelfth) echo 12 ;; thirteenth) echo 13 ;; fourteenth) echo 14 ;;
    fifteenth) echo 15 ;; sixteenth) echo 16 ;; seventeenth) echo 17 ;; eighteenth) echo 18 ;;
    nineteenth) echo 19 ;; twentieth) echo 20 ;;
    *) echo "${1//,/}" ;;
  esac
}

# A README as one line, so a claim that wraps is matched the same as one that does not.
normalize() { tr '\n' ' ' < "$1" | tr -s ' '; }

# find_claim <normalized-text> <regex> -> the claimed value; the empty string if the regex does not
# match at all; `AMBIGUOUS:<n>` if it matches more than once.
find_claim() {
  local text="$1" re="$2" hits n raw
  hits=$(printf '%s' "$text" | grep -oE "$re" || true)
  [ -z "$hits" ] && return 0
  n=$(printf '%s\n' "$hits" | wc -l)
  [ "$n" -ne 1 ] && { echo "AMBIGUOUS:$n"; return 0; }
  # Re-match the single hit to pull the captured value out of it.
  [[ "$hits" =~ $re ]] || return 0
  raw="${BASH_REMATCH[1]}"
  to_number "$raw"
}

# ---------------------------------------------------------------------------
# THE REQUIRED SET. Every row must match exactly once. Columns:
#   readme | grammar-dir the claim is ABOUT | key | description | locator regex
# The grammar-dir column is not always the README's own: a cross-reference is a claim in one README
# about ANOTHER grammar, and those are the rows nobody is looking at when they edit.
# ---------------------------------------------------------------------------
claims() {
  cat <<'ROWS'
docs/architecture.md|.|workspace_crates|workspace crates under crates/|([0-9,]+|[A-Za-z]+) crates under
docs/language.md|.|interp_budget|the interpreter's step limit|A run stops after \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} steps
docs/language.md|.|interp_depth|the interpreter's nesting limit|its work nests more than \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} levels
docs/language.md|.|lambda_max_literal|the largest `Nat` literal λ takes|A `Nat` above \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} written in the program
docs/language.md|.|lambda_max_int_literal|the largest `Int` literal λ takes|its limit is \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} on either side of zero
docs/language.md|.|lambda_shape_nodes|the parts of a value's type λ walks|lies past the first \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} parts
docs/language.md|.|tm_field_width|the widest tape field|a tape field, which is \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} cells at most
docs/language.md|.|tm_unary_max|the largest `Nat` a unary field holds|In unary that's a `Nat` up to \*{0,2}([0-9,]+|[A-Za-z]+)
docs/language.md|.|tm_unary_int_min|the lowest `Int` a unary field holds, without its sign|in unary it runs from -\*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} to
docs/language.md|.|tm_unary_int_max|the highest `Int` a unary field holds|in unary it runs from -[0-9]+ to \*{0,2}([0-9,]+|[A-Za-z]+)
docs/language.md|.|native_call_depth|how deep native calls nest|Calls can nest up to \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} deep
docs/language.md|.|native_loop_turns|the loop turns a native run takes|its loops have gone round more than \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} times
docs/language.md|.|native_heap_cells|the heap cells a native run has|it needs more than \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} heap cells
docs/development.md|.|precommit_hooks|pre-commit hooks (1 of 2: "There are N")|There are \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} pre-commit hooks
docs/development.md|.|precommit_hooks|pre-commit hooks (2 of 2: "All N are fast enough")|All \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} are fast enough
docs/development.md|.|wasm_browser_tests|wasm browser tests|has \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} browser tests
docs/development.md|.|coverage_floor|the CI line-coverage floor|against a \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2}% line floor
docs/architecture.md|.|wasm_exports|redextape-wasm free exports|to WASM through \*{0,2}([0-9,]+|[A-Za-z]+) exported functions
docs/architecture.md|.|wasm_tapenames_ordinal|tapeNames' position among them (1 of 2: docs/architecture.md)|exported functions\*{0,2} — the ([0-9,]+|[A-Za-z]+), `tapeNames\(\)`
crates/redextape-wasm/src/lib.rs|.|wasm_tapenames_ordinal|tapeNames' position among them (2 of 2: its own doc comment)|in tape order\. The ([0-9,]+|[A-Za-z]+) export\.
grammars/tree-sitter-redextape/README.md|grammars/tree-sitter-redextape|grammar_js_lines|mini grammar.js lines|`grammar\.js` is \*{0,2}([0-9,]+|[A-Za-z]+) lines
grammars/tree-sitter-redextape-c/README.md|grammars/tree-sitter-redextape-c|grammar_js_lines|c grammar.js lines|`grammar\.js` is \*{0,2}([0-9,]+|[A-Za-z]+) lines
grammars/tree-sitter-redextape-c/README.md|grammars/tree-sitter-redextape-c|query_patterns|c query patterns|highlights\.scm` holds \*{0,2}([0-9,]+|[A-Za-z]+) patterns
grammars/tree-sitter-redextape-c/README.md|grammars/tree-sitter-redextape-c|capture_names|c capture names|over \*{0,2}([0-9,]+|[A-Za-z]+) capture names
grammars/tree-sitter-redextape-c/README.md|grammars/tree-sitter-redextape-c|map_rows|c CAPTURE_CLASSES rows|CAPTURE_CLASSES` has \*{0,2}([0-9,]+|[A-Za-z]+) rows
grammars/tree-sitter-redextape-c/README.md|grammars/tree-sitter-redextape-c|map_classes|c distinct capture classes|onto \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} distinct `TokenClass`
grammars/tree-sitter-redextape-c/README.md|grammars/tree-sitter-redextape-c|corpus_cases|c tree-sitter test cases|`test/corpus/` holds \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} `tree-sitter test` cases
grammars/tree-sitter-redextape-ml/README.md|grammars/tree-sitter-redextape-ml|grammar_js_lines|ml grammar.js lines|`grammar\.js` is \*{0,2}([0-9,]+|[A-Za-z]+) lines
grammars/tree-sitter-redextape-ml/README.md|grammars/tree-sitter-redextape-ml|query_patterns|ml query patterns|highlights\.scm` holds \*{0,2}([0-9,]+|[A-Za-z]+) patterns
grammars/tree-sitter-redextape-ml/README.md|grammars/tree-sitter-redextape-ml|capture_names|ml capture names|over \*{0,2}([0-9,]+|[A-Za-z]+) capture names
grammars/tree-sitter-redextape-ml/README.md|grammars/tree-sitter-redextape-ml|map_rows|ml CAPTURE_CLASSES rows|CAPTURE_CLASSES` has \*{0,2}([0-9,]+|[A-Za-z]+) rows
grammars/tree-sitter-redextape-ml/README.md|grammars/tree-sitter-redextape-ml|map_classes|ml distinct capture classes|onto \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} distinct `TokenClass`
grammars/tree-sitter-redextape-ml/README.md|grammars/tree-sitter-redextape-ml|corpus_cases|ml tree-sitter test cases|`test/corpus/` holds \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} `tree-sitter test` cases
grammars/tree-sitter-redextape-lambda/README.md|grammars/tree-sitter-redextape-lambda|grammar_js_lines|lambda grammar.js lines|`grammar\.js` is \*{0,2}([0-9,]+|[A-Za-z]+) lines
grammars/tree-sitter-redextape-lambda/README.md|grammars/tree-sitter-redextape|grammar_js_lines|mini grammar.js lines (CROSS-REF from lambda)|under half the mini-language's \*{0,2}([0-9,]+|[A-Za-z]+)
grammars/tree-sitter-redextape-lambda/README.md|grammars/tree-sitter-redextape-lambda|query_patterns|lambda query patterns|highlights\.scm` holds \*{0,2}([0-9,]+|[A-Za-z]+) patterns
grammars/tree-sitter-redextape-lambda/README.md|grammars/tree-sitter-redextape-lambda|capture_names|lambda capture names (1 of 3: "over N capture names")|over \*{0,2}([0-9,]+|[A-Za-z]+) capture names
grammars/tree-sitter-redextape-lambda/README.md|grammars/tree-sitter-redextape-lambda|capture_names|lambda capture names (2 of 3: "capture vocabulary is N names")|capture vocabulary is \*{0,2}([0-9,]+|[A-Za-z]+) names
grammars/tree-sitter-redextape-lambda/README.md|grammars/tree-sitter-redextape-lambda|capture_names|lambda capture names (3 of 3: "with N capture names")|with \*{0,2}([0-9,]+|[A-Za-z]+) capture names
grammars/tree-sitter-redextape-lambda/README.md|grammars/tree-sitter-redextape|capture_names|mini capture names (CROSS-REF from lambda)|against the mini-language's \*{0,2}([0-9,]+|[A-Za-z]+)
grammars/tree-sitter-redextape-lambda/README.md|grammars/tree-sitter-redextape-lambda|map_classes|lambda distinct capture classes|project onto \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} `TokenClass`
grammars/tree-sitter-redextape-lambda/README.md|grammars/tree-sitter-redextape-lambda|map_rows|lambda CAPTURE_CLASSES rows|CAPTURE_CLASSES` has \*{0,2}([0-9,]+|[A-Za-z]+) rows
grammars/tree-sitter-redextape-lambda/README.md|.|grammar_count|grammar count (1 of 2: "All N are installed from the same clone")|All \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} are installed from the same clone
grammars/tree-sitter-redextape-lambda/README.md|.|grammar_count|grammar count (2 of 2: "N grammars, one clone")|\*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} grammars, one clone
grammars/tree-sitter-redextape-tm/README.md|grammars/tree-sitter-redextape-tm|grammar_js_lines|tm grammar.js lines|`grammar\.js` is \*{0,2}([0-9,]+|[A-Za-z]+) lines
grammars/tree-sitter-redextape-tm/README.md|grammars/tree-sitter-redextape|grammar_js_lines|mini grammar.js lines (CROSS-REF from tm)|against the mini-language's \*{0,2}([0-9,]+|[A-Za-z]+)
grammars/tree-sitter-redextape-tm/README.md|grammars/tree-sitter-redextape-rxm|grammar_js_lines|rxm grammar.js lines (CROSS-REF from tm)|rxm's \*{0,2}([0-9,]+|[A-Za-z]+)
grammars/tree-sitter-redextape-tm/README.md|grammars/tree-sitter-redextape-lambda|grammar_js_lines|lambda grammar.js lines (CROSS-REF from tm)|and λ's \*{0,2}([0-9,]+|[A-Za-z]+)
grammars/tree-sitter-redextape-tm/README.md|grammars/tree-sitter-redextape-tm|query_patterns|tm query patterns|highlights\.scm` holds \*{0,2}([0-9,]+|[A-Za-z]+) patterns
grammars/tree-sitter-redextape-tm/README.md|grammars/tree-sitter-redextape-tm|capture_names|tm capture names (1 of 2: "over N capture names")|over \*{0,2}([0-9,]+|[A-Za-z]+) capture names
grammars/tree-sitter-redextape-tm/README.md|grammars/tree-sitter-redextape-tm|capture_names|tm capture names (2 of 2: "N capture names for M classes")|\*{0,2}([0-9,]+|[A-Za-z]+) capture names for
grammars/tree-sitter-redextape-tm/README.md|grammars/tree-sitter-redextape-tm|map_classes|tm distinct capture classes|capture names for \*{0,2}([0-9,]+|[A-Za-z]+) classes
grammars/tree-sitter-redextape-tm/README.md|grammars/tree-sitter-redextape-tm|map_rows|tm CAPTURE_CLASSES rows|CAPTURE_CLASSES` has \*{0,2}([0-9,]+|[A-Za-z]+) rows
grammars/tree-sitter-redextape-tm/README.md|grammars/tree-sitter-redextape-tm|parser_c_bytes|tm parser.c bytes|`src/parser\.c` is \*{0,2}([0-9,]+|[A-Za-z]+) bytes
grammars/tree-sitter-redextape-tm/README.md|grammars/tree-sitter-redextape-tm|corpus_cases|tm tree-sitter test cases|`test/corpus/` holds \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} `tree-sitter test` cases
grammars/tree-sitter-redextape-tm/README.md|.|tm_generated_cases|the generated corpus's cases (1 of 2: the table)|\*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} proptest cases
grammars/tree-sitter-redextape-tm/README.md|.|tm_generated_cases|the generated corpus's cases (2 of 2: "N is a measurement")|\*{0,2}([0-9,]+|[A-Za-z]+) is a measurement, not a default
grammars/tree-sitter-redextape-tm/README.md|.|tm_headered_pairs|the headered corpus's entries|\*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} fixed \(program, machine kind\) pairs
grammars/tree-sitter-redextape-tm/README.md|.|tm_headered_programs|the headered corpus's programs|machine kind\) pairs over \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} programs
grammars/tree-sitter-redextape-tm/README.md|.|tm_shared_programs|the symbolic corpus's programs|\*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} fixed programs, and `every_form`
grammars/tree-sitter-redextape-tm/README.md|.|tm_reduced_files|the reduced corpus's entries|\*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} fixed reductions of
grammars/tree-sitter-redextape-tm/README.md|.|tm_golden_fixtures|the TM fixtures the browser leg compares|prints \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} headered fixtures
grammars/tree-sitter-redextape-tm/README.md|.|grammar_count|grammar count (1 of 3: "One of N grammars in this repository")|One of \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} grammars in this repository
grammars/tree-sitter-redextape-tm/README.md|.|grammar_count|grammar count (2 of 3: "All N install from the same clone")|All \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} install from the same clone
grammars/tree-sitter-redextape-tm/README.md|.|grammar_count|grammar count (3 of 3: "the shape this repository is in: N grammars in one clone")|shape this repository is in: \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} grammars in one clone
grammars/tree-sitter-redextape-rxm/README.md|grammars/tree-sitter-redextape-rxm|grammar_js_lines|rxm grammar.js lines|`grammar\.js` is \*{0,2}([0-9,]+|[A-Za-z]+) lines
grammars/tree-sitter-redextape-rxm/README.md|grammars/tree-sitter-redextape|grammar_js_lines|mini grammar.js lines (CROSS-REF from rxm)|— against the mini-language's \*{0,2}([0-9,]+|[A-Za-z]+)
grammars/tree-sitter-redextape-rxm/README.md|grammars/tree-sitter-redextape-lambda|grammar_js_lines|lambda grammar.js lines (CROSS-REF from rxm)|over twice λ's \*{0,2}([0-9,]+|[A-Za-z]+)
grammars/tree-sitter-redextape-rxm/README.md|grammars/tree-sitter-redextape-rxm|query_patterns|rxm query patterns|highlights\.scm` holds \*{0,2}([0-9,]+|[A-Za-z]+) patterns
grammars/tree-sitter-redextape-rxm/README.md|grammars/tree-sitter-redextape-rxm|capture_names|rxm capture names|over \*{0,2}([0-9,]+|[A-Za-z]+) capture names
grammars/tree-sitter-redextape-rxm/README.md|grammars/tree-sitter-redextape-rxm|map_rows|rxm CAPTURE_CLASSES rows|CAPTURE_CLASSES` has \*{0,2}([0-9,]+|[A-Za-z]+) rows
grammars/tree-sitter-redextape-rxm/README.md|grammars/tree-sitter-redextape-rxm|map_classes|rxm distinct capture classes|onto \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} distinct `TokenClass`
grammars/tree-sitter-redextape-rxm/README.md|grammars/tree-sitter-redextape-rxm|parser_c_bytes|rxm parser.c bytes|`src/parser\.c` is \*{0,2}([0-9,]+|[A-Za-z]+) bytes
grammars/tree-sitter-redextape-rxm/README.md|grammars/tree-sitter-redextape-rxm|corpus_cases|rxm tree-sitter test cases|`test/corpus/` holds \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} `tree-sitter test` cases
grammars/tree-sitter-redextape-rxm/README.md|.|rxm_golden_fixtures|the rxm fixtures the browser leg compares|prints \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} headered fixtures
grammars/tree-sitter-redextape-rxm/README.md|.|grammar_count|grammar count (1 of 3: "One of N grammars in this repository")|One of \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} grammars in this repository
grammars/tree-sitter-redextape-rxm/README.md|.|grammar_count|grammar count (2 of 3: "All N install from the same clone")|All \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} install from the same clone
grammars/tree-sitter-redextape-rxm/README.md|.|grammar_count|grammar count (3 of 3: "the shape this repository is in: N grammars in one clone")|shape this repository is in: \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} grammars in one clone
crates/redextape-cli/README.md|.|rxm_lower_depth|the rxm lowering's limit (1 of 2: "takes N levels of nesting")|takes \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} levels of nesting \(`MAX_LOWER_DEPTH`\)
crates/redextape-cli/README.md|.|lambda_lower_depth|the λ lowering's limit|the λ lowering \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} \(`MAX_LAMBDA_LOWER_DEPTH`\)
crates/redextape-cli/README.md|.|rxm_lower_depth|the rxm lowering's limit (2 of 2: the transcript's sentence)|nests deeper than the rxm lowering's \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} levels
crates/redextape-cli/README.md|.|rxm_refused_zeros|the transcript's list literal of 0s, refused|p\.rxt is a list literal of \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} `0`s
crates/redextape-cli/README.md|.|rxm_lowered_zeros|a list literal of 0s that lowers to rxm|a list literal of \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} `0`s lowers to rxm
crates/redextape-cli/README.md|.|rxm_refused_lists|a list literal of [0]s that does not lower|one of \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} `\[0\]`s does not
crates/redextape-cli/README.md|.|lambda_max_literal|the largest `Nat` literal λ takes|any with a `Nat` literal above \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} or
crates/redextape-cli/README.md|.|lambda_max_int_literal|the largest `Int` literal λ takes (1 of 2: the prose)|an `Int` literal more than \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} from zero
crates/redextape-cli/README.md|.|lambda_max_int_literal|the largest `Int` literal λ takes (2 of 2: the transcript)|literal with magnitude above \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} \(this one is 2999\)
crates/redextape-cli/README.md|.|tm_field_width|the widest tape field (1 of 2: the `binary` row)|as digits, in a field of up to \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} cells
crates/redextape-cli/README.md|.|tm_field_width|the widest tape field (2 of 2: the `unary` row)|as one cell per unit, in a field of up to \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} cells
crates/redextape-cli/README.md|.|tm_unary_max|the largest `Nat` a unary field holds|a `Nat` up to \*{0,2}([0-9,]+|[A-Za-z]+)
crates/redextape-cli/README.md|.|tm_unary_int_min|the lowest `Int` a unary field holds, without its sign|an `Int` from -\*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} to
crates/redextape-cli/README.md|.|tm_unary_int_max|the highest `Int` a unary field holds|an `Int` from -[0-9]+ to \*{0,2}([0-9,]+|[A-Za-z]+)
crates/redextape-cli/README.md|.|value_depth|the transcript's chain of `S`, one container too deep|for _ in 0\.\.([0-9,]+|[A-Za-z]+) \{ n = N::S\(n\); \}
crates/redextape-cli/README.md|.|value_depth|the containers one path through a value may hold|it nests more than \*{0,2}([0-9,]+|[A-Za-z]+)\*{0,2} containers deep
crates/redextape-cli/README.md|.|tm_max_reg_tapes|the most register tapes (1 of 2: the `--reg-tapes` row)|register tapes a symbolic machine has, from 1 to \*{0,2}([0-9,]+|[A-Za-z]+)
crates/redextape-cli/README.md|.|tm_max_reg_tapes|the most register tapes (2 of 2: the `[emit]` block)|0 is auto, or 1 to \*{0,2}([0-9,]+|[A-Za-z]+)
ROWS
}

# ---------------------------------------------------------------------------
# The scan
# ---------------------------------------------------------------------------
scan() {
  local failures=0 checked=0 last_readme="" text="" readme dir key desc re claimed derived
  while IFS='|' read -r readme dir key desc re; do
    [ -z "${readme:-}" ] && continue
    if [ "$readme" != "$last_readme" ]; then
      if [ ! -f "$readme" ]; then
        echo "error: $readme does not exist." >&2
        failures=$((failures + 1))
        continue
      fi
      text="$(normalize "$readme")"
      last_readme="$readme"
    fi
    claimed="$(find_claim "$text" "$re")"
    derived="$(derive "$dir" "$key")"
    checked=$((checked + 1))

    if [ -z "$claimed" ]; then
      echo "error: $readme — the claim for '$desc' was NOT FOUND." >&2
      echo "  locator: $re" >&2
      echo "  a figure that cannot be located is a failure, not a skip. If the prose was reworded," >&2
      echo "  update the locator in scripts/check-doc-figures.sh; if the claim was deleted, delete" >&2
      echo "  its row. Leaving it unfound would silently stop checking it." >&2
      failures=$((failures + 1))
    elif [[ "$claimed" == AMBIGUOUS:* ]]; then
      echo "error: $readme — the locator for '$desc' matched ${claimed#AMBIGUOUS:} times." >&2
      echo "  locator: $re" >&2
      echo "  an ambiguous locator may be reading a different sentence than the one intended." >&2
      echo "  anchor it on more of its clause." >&2
      failures=$((failures + 1))
    elif [ "$claimed" != "$derived" ]; then
      echo "error: $readme — '$desc' claims $claimed, the tree says $derived." >&2
      echo "  derived by: $(derive_cmd "$dir" "$key")" >&2
      failures=$((failures + 1))
    fi
  done < <(claims)

  if [ "$failures" -gt 0 ]; then
    echo "" >&2
    echo "$failures of $checked documented figures do not match the tree." >&2
    return 1
  fi
  echo "check-doc-figures: $checked documented figures match the tree."
}

# ---------------------------------------------------------------------------
# --self-test: prove the locators still locate, and still refuse what they must refuse.
# ---------------------------------------------------------------------------
self_test() {
  local fails=0
  check() { # check <label> <expected> <actual>
    if [ "$2" = "$3" ]; then
      echo "  ok   $1"
    else
      echo "  FAIL $1 — expected '$2', got '$3'" >&2
      fails=$((fails + 1))
    fi
  }

  local lines_re='`grammar\.js` is \*{0,2}([0-9,]+|[A-Za-z]+) lines'
  local pat_re='highlights\.scm` holds \*{0,2}([0-9,]+|[A-Za-z]+) patterns'
  local cap_re='over \*{0,2}([0-9,]+|[A-Za-z]+) capture names'
  local cls_re='capture names for \*{0,2}([0-9,]+|[A-Za-z]+) classes'
  local xref_re="under half the mini-language's \\*{0,2}([0-9,]+|[A-Za-z]+)"
  local exports_re='to WASM through \*{0,2}([0-9,]+|[A-Za-z]+) exports'
  local ordinal_re='exports\*{0,2} — the ([0-9,]+|[A-Za-z]+), `tapeNames\(\)`'
  local rust_ordinal_re='in tape order\. The ([0-9,]+|[A-Za-z]+) export\.'

  echo "detector:"
  check "digits are read" 147 \
    "$(find_claim '`grammar.js` is **147 lines** — close to' "$lines_re")"
  check "number WORDS are read (the lambda README spells them)" 9 \
    "$(find_claim '`queries/highlights.scm` holds **nine patterns** over' "$pat_re")"
  check "a CAPITALISED number word is read (TM opens a sentence with one)" 9 \
    "$(find_claim '**Eleven capture names for nine classes**, and both' "$cls_re")"
  check "commas are stripped" 42220 \
    "$(find_claim '`src/parser.c` is **42,220 bytes** at ABI 15' '`src/parser\.c` is \*{0,2}([0-9,]+|[A-Za-z]+) bytes')"
  check "a claim WRAPPED across lines is found once flattened" 11 \
    "$(find_claim "$(printf 'holds **13 patterns** over **11\ncapture names**, and' | tr '\n' ' ')" "$cap_re")"
  check "a cross-reference is read" 171 \
    "$(find_claim "under half the mini-language's 171, which is" "$xref_re")"
  check "an ORDINAL word is read as its own number" 9 \
    "$(find_claim 'to WASM through **nine exports** — the ninth, `tapeNames()`, labels' "$ordinal_re")"
  check "a CAPITALISED ordinal is read (the Rust doc comment shouts it)" 9 \
    "$(find_claim "in tape order. The NINTH export. EXPORTED RATHER THAN" "$rust_ordinal_re")"

  echo "refusals:"
  check "a MISSING claim returns empty, so the scan fails rather than skipping" "" \
    "$(find_claim 'the grammar covers statements and expressions' "$lines_re")"
  check "a REWORDED claim returns empty rather than passing" "" \
    "$(find_claim 'the grammar file runs to 147 lines' "$lines_re")"
  check "an AMBIGUOUS locator is refused, not silently first-match" "AMBIGUOUS:2" \
    "$(find_claim '`grammar.js` is 171 lines and `grammar.js` is 78 lines' "$lines_re")"
  # An unanchored cross-reference locator reads the wrong clause: `mini-language's (...)` matches more
  # than one clause in the λ README.
  check "an UNANCHORED cross-reference is refused rather than reading the wrong clause" "AMBIGUOUS:2" \
    "$(find_claim "the mini-language's lexer and the mini-language's 171 lines" "mini-language's \\*{0,2}([0-9,]+|[A-Za-z]+)")"
  # The export count and the ordinal share one sentence, so each locator has to refuse the other's
  # number rather than reading whichever comes first.
  check "the export COUNT locator does not read the ordinal beside it" 9 \
    "$(find_claim 'to WASM through **nine exports** — the ninth, `tapeNames()`, labels' "$exports_re")"
  check "a reworded export claim returns empty rather than passing" "" \
    "$(find_claim 'compiles to WASM and exports nine functions' "$exports_re")"
  # Two historical figures of the shape a present-tense README can carry.
  check "a README's historical '156 until PR 3' is NOT captured" 171 \
    "$(find_claim '`grammar.js` is 171 lines (156 until PR 3 replaced extras)' "$lines_re")"
  check "a README's historical 'read 75 and 156 before that' is NOT captured" 78 \
    "$(find_claim '`grammar.js` is **78 lines** — under half. (they read 75 and 156 before that.)' "$lines_re")"

  echo "derivation reaches the real tree:"
  local k v
  for k in grammar_js_lines parser_c_bytes query_patterns capture_names map_rows map_classes corpus_cases; do
    v="$(derive "$G_TM" "$k")"
    if [ "$v" -gt 0 ] 2>/dev/null; then
      echo "  ok   derive($k) = $v"
    else
      echo "  FAIL derive($k) returned '$v'" >&2; fails=$((fails + 1))
    fi
  done
  for k in wasm_exports wasm_tapenames_ordinal rxm_lower_depth lambda_lower_depth rxm_refused_zeros rxm_lowered_zeros rxm_refused_lists interp_budget interp_depth native_loop_turns native_call_depth native_heap_cells lambda_max_literal lambda_max_int_literal lambda_shape_nodes tm_field_width tm_unary_max tm_unary_int_min tm_unary_int_max value_depth tm_max_reg_tapes tm_generated_cases tm_headered_pairs tm_headered_programs tm_shared_programs tm_reduced_files tm_golden_fixtures rxm_golden_fixtures coverage_floor; do
    v="$(derive "." "$k")"
    if [ "$v" -gt 0 ] 2>/dev/null; then
      echo "  ok   derive($k) = $v"
    else
      echo "  FAIL derive($k) returned '$v'" >&2; fails=$((fails + 1))
    fi
  done

  # No corpus has to hold a wrapped entry, so the tree cannot show that one is counted.
  echo "a table's entry that rustfmt wraps is one entry, read as it would be on one line:"
  local table
  table=$'pub const OTHER: &[(&str, Kind)] = &[\n    ("z", Kind::A),\n];\n\npub const TABLE: &[(&str, Kind)] = &[\n    ("a", Kind::A),\n    // Why b is here.\n    (\n        "b",\n        Kind::B,\n    ),\n    ("c", Kind::A),\n];\n'
  check "a table of three entries, one of them wrapped, has 3" 3 \
    "$(printf '%s' "$table" | table_entries TABLE | wc -l)"
  check "the wrapped entry's lines are joined" '    ("b", Kind::B),' \
    "$(printf '%s' "$table" | table_entries TABLE | sed -n 2p)"

  # **THE EXPORT LIST IS CHECKED BY NAME, NOT ONLY BY LENGTH**, because the two ways this derivation
  # can be wrong are both silent in a count. `init` is `#[wasm_bindgen(start)]` and must be absent; a
  # method on an `impl` block carries the same attribute and must be absent too; and a plain
  # `#[wasm_bindgen]` on a free function has no `js_name` to read, so its Rust name is what a caller
  # sees. One name from each class is asserted rather than the whole list, which would restate the
  # file.
  echo "the wasm export list is the free functions, and only those:"
  local names
  names="$(wasm_export_names)"
  check "a plain #[wasm_bindgen] free function is listed under its Rust name" "yes" \
    "$(printf '%s\n' "$names" | grep -qx 'compile' && echo yes || echo no)"
  check "a js_name is listed as JavaScript sees it, not as Rust spells it" "yes" \
    "$(printf '%s\n' "$names" | grep -qx 'tapeNames' && echo yes || echo no)"
  check "#[wasm_bindgen(start)] is NOT an export" "no" \
    "$(printf '%s\n' "$names" | grep -qx 'init' && echo yes || echo no)"
  check "a method on an #[wasm_bindgen] impl is NOT an export" "no" \
    "$(printf '%s\n' "$names" | grep -qx 'lambdaStatus' && echo yes || echo no)"

  # THE ORDINAL VS. THE COUNT, ON A LIST WHERE THEY DISAGREE. In a tree where `tapeNames` is the last
  # export, `wasm_exports` (a count) and `wasm_tapenames_ordinal` (a position) read the same number, so
  # neither the scan above nor the checks above it could tell a position derivation from a count-shaped one.
  # A synthetic list with a name AFTER `tapeNames` keeps them apart whatever the tree's order: the count
  # is 4 while `tapeNames`'s position is 3, so this only passes if `list_position` genuinely walks to the
  # name rather than counting the list.
  echo "the ordinal is a position, not a count — a synthetic list where they diverge:"
  local synthetic
  synthetic=$'compile\nanalyze\ntapeNames\nzzzExportAfterTapeNames'
  check "the synthetic list's export COUNT is 4" 4 \
    "$(printf '%s\n' "$synthetic" | wc -l)"
  check "the same list's tapeNames ORDINAL is 3, not the count 4" 3 \
    "$(printf '%s\n' "$synthetic" | list_position tapeNames)"

  echo ""
  if [ "$fails" -gt 0 ]; then
    echo "self-test: $fails assertion(s) failed — the detector is broken." >&2
    return 1
  fi
  echo "self-test: all assertions passed."
}

case "${1:-}" in
  --self-test) self_test ;;
  "") scan ;;
  *) echo "usage: $0 [--self-test]" >&2; exit 2 ;;
esac
