#!/usr/bin/env bash
# Hold the AOT runtime's exported names to `redextape-native-rt`'s `link-names` feature: with it, which is the
# default, the staticlib defines every runtime import under its bare name, and the entry `rt_run` beside them as
# `rt_run_` and 16 hex digits, a hash of its source; without it, no bare `rt_*` name at all.
#
# `scripts/check-all.sh` runs it, self-test first, as its `base|rtsymbols|` row, so the local and CI gates cannot
# drift; `scripts/check-scoped.sh` runs it the same way for a change to the runtime crate or to the table in
# `rt_imports.rs`. It needs cargo and an nm, and neither LLVM nor the wasm32 target: GNU nm (binutils) on Linux,
# and on macOS either the system nm or GNU nm. `NATIVE_RT_NM` names another one.
#
#   scripts/check-native-rt-symbols.sh              # build both configurations and read their symbols
#   scripts/check-native-rt-symbols.sh --self-test  # prove the readers and the comparison still fail
#
# The AOT link resolves the emitted object's imports by these names, so a missing one breaks it. Every `cdylib`
# that links the crate exports the bare names it defines, so one left bare without the feature leaks from the
# browser builds, which turn it off. `web/tests/node/clif-exports.test.ts` and `llvm-exports.test.ts` read them once
# they are built.
#
# EACH CONFIGURATION BUILDS ALONE, in its own fresh target directory: `-p redextape-native-rt` alone keeps any
# other workspace member's features out of the resolution, and a fresh directory holds no archive that another
# configuration built. Each is a release build, as the runtime `aot.rs` links into an executable is.
set -euo pipefail
cd "$(dirname "$0")/.."

TABLE="crates/redextape-native/src/rt_imports.rs"
ARCHIVE="libredextape_native_rt.a"
NM="${NATIVE_RT_NM:-nm}"

fail() {
  echo "check-native-rt-symbols: $*" >&2
  exit 1
}

# How both lists write the entry: no symbol holds a `<`, so only `bare_names` can put it in the archive's.
ENTRY="rt_run_<hash>"

# The import table's functions, which both backends declare, then the entry `aot.rs` imports.
# Reject unreadable rows and an unclosed table so a name cannot go unchecked.
expected_names() {
  local names
  names="$(LC_ALL=C awk '
    { row = $0; sub(/\/\/.*/, "", row) }
    !inside && row ~ /^[ \t]*rt_imports![ \t]*[{][ \t]*$/ { inside = 1; next }
    inside && row ~ /^[ \t]*[}][ \t]*$/ { inside = 0; next }
    inside {
      if (row ~ /^[ \t]*$/) next
      if (row !~ /^[ \t]*[A-Za-z0-9_]+[ \t]*=>[ \t]*rt_[a-z0-9_]+[ \t]*,[ \t]*$/) {
        print "unreadable row: " $0 > "/dev/stderr"; bad = 1; next
      }
      sub(/^.*=>[ \t]*/, "", row); sub(/[ \t,]+$/, "", row); print row
    }
    END {
      if (inside) { print "unclosed rt_imports! table" > "/dev/stderr"; bad = 1 }
      exit bad
    }' "$1")" || fail "$1: could not read its \`rt_imports!\` table"
  [ -n "$names" ] || fail "$1: no \`Variant => rt_name,\` row in its \`rt_imports!\` table"
  printf '%s\n%s\n' "$names" "$ENTRY" | LC_ALL=C sort
}

# The flags after `-g -P` that make an nm list defined symbols only, from its `--version` text and the object
# format. GNU nm takes `--defined-only`. Any other nm must be reading Mach-O, where Apple's nm, cctools or LLVM,
# reads `-U` the same way. An LLVM nm also takes `--no-llvm-bc`, so it reads each object's own symbol table,
# which is what a link resolves, rather than the LLVM bitcode embedded beside it: an nm whose LLVM is older than
# rustc's cannot parse that bitcode, as Xcode's can be.
nm_defined_flags() {
  local version="$1" format="$2"
  case "$version" in
    "GNU nm"*) echo "--defined-only" ;;
    *)
      [ "$format" = macho ] || fail "needs GNU nm (binutils); $NM is not it. Set NATIVE_RT_NM=/path/to/gnu-nm"
      case "$version" in
        *LLVM*) echo "-U --no-llvm-bc" ;;
        *) echo "-U" ;;
      esac
      ;;
  esac
}

# Fill `NM_DEFINED`, the array `bare_names` passes to nm, with the flags for version text `$1` and format `$2`,
# one argument per flag. The self-test's `stand_in_names` fills it here too, so the stand-ins it runs see the
# arguments the real run passes.
set_nm_defined() {
  local flags
  flags="$(nm_defined_flags "$1" "$2")" || return 1
  read -r -a NM_DEFINED <<<"$flags"
}

# The bare `rt_*` names among an archive's defined globals, for the archive's object format: `elf`, or `macho`,
# whose symbols carry the C name after one leading underscore. An nm that fails or lists nothing is an error,
# so an unreadable archive cannot pass as the empty set the no-default build must have. The entry's 16 digits
# are read as `$ENTRY`, and any other name as it is: a plain `rt_run` would link with an object of any source.
bare_names() {
  local format="$1" archive="$2" listing prefix
  case "$format" in
    elf) prefix="" ;;
    macho) prefix="_" ;;
    *) fail "no object format $format" ;;
  esac
  listing="$("$NM" -g -P "${NM_DEFINED[@]}" "$archive")" || fail "$NM could not read $archive"
  # In -P output, LLVM leaves an indirect symbol's value blank; cctools prints it.
  listing="$(printf '%s\n' "$listing" | LC_ALL=C awk '
    $2 ~ /^[A-Za-z?]$/ && $3 ~ /^[0-9a-f]+$/ && (NF == 3 || (NF == 4 && $4 ~ /^[0-9a-f]+$/)) { print $1 }
  ')" || fail "could not parse $NM output for $archive"
  [ -n "$listing" ] || fail "$NM listed no defined global symbol in $archive"
  # The digits are counted by the name's length, since not every awk reads `{16}`.
  printf '%s\n' "$listing" | LC_ALL=C awk -v p="$prefix" -v entry="$ENTRY" 'index($0, p "rt_") == 1 {
    name = substr($0, length(p) + 1)
    if (name ~ /^rt_run_[0-9a-f]+$/ && length(name) == length("rt_run_") + 16) name = entry
    print name
  }' | LC_ALL=C sort
}

# Both lists are sorted. Only literal equality passes; diagnostics cannot turn a mismatch into success.
compare() {
  local label="$1" want="$2" got="$3"
  [ "$want" = "$got" ] && return 0
  echo "check-native-rt-symbols: $label" >&2
  if ! printf '%s\n\n%s\n' "$want" "$got" | LC_ALL=C awk '
    /^$/ { actual = 1; next }
    !actual { want[++nwant] = $0; expected[$0]++; next }
    { got[++ngot] = $0; found[$0]++ }
    END {
      for (i = 1; i <= nwant; i++) if (--found[want[i]] < 0) print "  missing: " want[i]
      for (i = 1; i <= ngot; i++) if (--expected[got[i]] < 0) print "  not expected: " got[i]
    }' >&2; then
    echo "  could not list differences" >&2
  fi
  return 1
}

case "$(uname -s)" in
  Linux) FORMAT=elf ;;
  Darwin) FORMAT=macho ;;
  *) fail "reads the archive a Linux or macOS build makes; this host is $(uname -s)" ;;
esac
nm_version="$("$NM" --version 2>/dev/null || true)"
set_nm_defined "$nm_version" "$FORMAT"

# ---------------------------------------------------------------------------- self-test
if [ "${1:-}" = "--self-test" ]; then
  tmp="$(mktemp -d)"
  trap 'rm -rf "${tmp:?}"' EXIT
  printf 'rt_imports! {\n    Cons => rt_cons,\n    Head => rt_head,\n}\n' >"$tmp/table.rs"
  want="$(expected_names "$tmp/table.rs")"
  [ "$want" = "$(printf 'rt_cons\nrt_head\nrt_run_<hash>')" ] || fail "self-test: the table read as: $want"
  printf 'rt_imports! {\n}\n' >"$tmp/empty.rs"
  if (expected_names "$tmp/empty.rs") 2>/dev/null; then fail "self-test: an empty table passed"; fi
  printf 'rt_imports! {\t// imports\n    Cons => rt_cons,\n    Head => rt_head , // why\n\tTail=>rt_tail,\n} // end\n' >"$tmp/loose.rs"
  want="$(expected_names "$tmp/loose.rs")"
  [ "$want" = "$(printf 'rt_cons\nrt_head\nrt_run_<hash>\nrt_tail')" ] || fail "self-test: a loose table read as: $want"
  printf 'rt_imports! {\n    Cons => rt_cons,\n    Alloc => host_alloc,\n}\n' >"$tmp/odd.rs"
  if (expected_names "$tmp/odd.rs") 2>/dev/null; then fail "self-test: an unreadable row was skipped"; fi
  printf 'rt_imports! {\n    Cons => rt_cons,\n' >"$tmp/unclosed.rs"
  if (expected_names "$tmp/unclosed.rs") 2>/dev/null; then fail "self-test: an unclosed table passed"; fi
  printf 'rt_imports! {\n    Head => rt_hea d,\n}\n' >"$tmp/split.rs"
  if (expected_names "$tmp/split.rs") 2>/dev/null; then fail "self-test: a split identifier passed"; fi
  printf 'rt_imports! {\n    Head => rt_head\n}\n' >"$tmp/no-comma.rs"
  if (expected_names "$tmp/no-comma.rs") 2>/dev/null; then fail "self-test: a row without a comma passed"; fi
  want="$(expected_names "$tmp/table.rs")"

  compare "self-test" "$want" "$want" || fail "self-test: the expected set failed against itself"
  if compare "self-test" "$want" "$(printf 'rt_cons\nrt_run_<hash>')" 2>/dev/null; then
    fail "self-test: a missing name passed"
  fi
  if compare "self-test" "$want" "$(printf 'rt_cons\nrt_head\nrt_run_<hash>\nrt_tail')" 2>/dev/null; then
    fail "self-test: an added name passed"
  fi
  if compare "self-test" "" "rt_cons" 2>/dev/null; then fail "self-test: a name in the empty set passed"; fi
  for tool in comm sed awk; do
    mkdir "$tmp/broken-$tool"
    printf '#!/bin/sh\nexit 2\n' >"$tmp/broken-$tool/$tool"
    chmod +x "$tmp/broken-$tool/$tool"
    if PATH="$tmp/broken-$tool:$PATH" compare "self-test" "rt_cons" "rt_head" 2>/dev/null; then
      fail "self-test: different names passed with a failed $tool"
    fi
  done

  # The flags for each kind of nm: GNU's, Xcode's, LLVM's own, and one that prints no version.
  gnu_version="GNU nm (GNU Binutils) 2.45.1"
  xcode_version="$(printf 'llvm-nm, compatible with GNU nm\nApple LLVM version 21.0.0')"
  llvm_version="$(printf 'llvm-nm, compatible with GNU nm\nLLVM (http://llvm.org/):\n  LLVM version 23.1.5')"
  expect_flags() {
    local got
    got="$(nm_defined_flags "$1" "$2")" || fail "self-test: no $2 flags for an nm that prints: $1"
    [ "$got" = "$3" ] || fail "self-test: the $2 flags for an nm that prints \"$1\" were: $got"
  }
  expect_flags "$gnu_version" elf "--defined-only"
  expect_flags "$gnu_version" macho "--defined-only"
  expect_flags "$xcode_version" macho "-U --no-llvm-bc"
  expect_flags "$llvm_version" macho "-U --no-llvm-bc"
  expect_flags "" macho "-U"
  if (nm_defined_flags "$llvm_version" elf) >/dev/null 2>&1; then fail "self-test: an LLVM nm was taken for ELF"; fi

  # Each stand-in takes only the flags of the nm it imitates, written out here rather than read from
  # `nm_defined_flags`, and the Xcode one fails without `--no-llvm-bc` as Xcode's nm does on rustc's
  # bitcode. The Mach-O listing includes both forms of a portable indirect symbol and names with two
  # underscores or none, neither of which a link of `rt_*` resolves.
  cat >"$tmp/nm-gnu" <<'NM'
#!/bin/sh
[ "$*" = "-g -P --defined-only $4" ] || exit 2
printf '%s\n' "lib.o:" "rt_run_0123456789abcdef T 0 0" "_RNvCs1_19redextape_native_rt7rt_head T 0 4" "rt_cons W 0 4"
NM
  cat >"$tmp/nm-xcode" <<'NM'
#!/bin/sh
[ "$*" = "-g -P -U --no-llvm-bc $5" ] || { echo "nm: error: Not an int attribute" >&2; exit 1; }
printf '%s\n' "" "/tmp/a b _rt_dir/lib.a(rt.o):" "_rt_run_0123456789abcdef T 0 0" \
  "__RNvCs1_19redextape_native_rt7rt_head T 10 0" "_rt_cons W 20 0" \
  "__rt_twice T 30 0" "rt_none T 40 0" "_rt_alias I                  0" "_rt_alias_cctools I b 0"
NM
  printf '#!/bin/sh\necho "rt_cons T 0 0"\nexit 1\n' >"$tmp/nm-fails"
  printf '#!/bin/sh\nprintf "\\nlib.o:\\n"\n' >"$tmp/nm-member"
  chmod +x "$tmp/nm-gnu" "$tmp/nm-xcode" "$tmp/nm-fails" "$tmp/nm-member"
  # `bare_names` with stand-in nm `$1`, given the `NM_DEFINED` that `set_nm_defined` fills for an nm printing `$2`.
  stand_in_names() {
    local -a NM_DEFINED
    set_nm_defined "$2" "$3" || return 1
    NM="$1" bare_names "$3" "$tmp/any.a"
  }
  for format in elf macho; do
    if [ "$format" = elf ]; then
      got="$(stand_in_names "$tmp/nm-gnu" "$gnu_version" elf)"
      expected="$(printf 'rt_cons\nrt_run_<hash>')"
    else
      got="$(stand_in_names "$tmp/nm-xcode" "$xcode_version" macho)"
      expected="$(printf 'rt_alias\nrt_alias_cctools\nrt_cons\nrt_run_<hash>')"
    fi
    [ "$got" = "$expected" ] || fail "self-test: a $format listing read as: $got"
    if (NM="$tmp/nm-fails" bare_names "$format" "$tmp/any.a") 2>/dev/null; then
      fail "self-test: a failed nm read passed as $format"
    fi
    if (NM="$tmp/nm-member" bare_names "$format" "$tmp/any.a") 2>/dev/null; then
      fail "self-test: a member with no global passed as $format"
    fi
  done
  # The entry is `rt_run_` and 16 lowercase hex digits; the plain name, another length or another digit is not.
  printf '#!/bin/sh\necho "$ENTRY_NAME T 0 0"\n' >"$tmp/nm-entry"
  chmod +x "$tmp/nm-entry"
  entry_reads() {
    local got
    got="$(export ENTRY_NAME="$1"; stand_in_names "$tmp/nm-entry" "$gnu_version" elf)" ||
      fail "self-test: could not list $1"
    compare "self-test" "$ENTRY" "$got" 2>/dev/null
  }
  entry_reads rt_run_0123456789abcdef || fail "self-test: the entry was not read"
  for name in rt_run rt_run_ rt_run_0123456789abcde rt_run_0123456789abcdef0 rt_run_0123456789abcdeg \
    rt_run_0123456789ABCDEF; do
    if entry_reads "$name"; then fail "self-test: $name was read as the entry"; fi
  done
  got="$(NM_DEFINED=(-U --no-llvm-bc); NM="$tmp/nm-xcode" bare_names elf "$tmp/any.a")"
  [ "$got" = rt_none ] || fail "self-test: a Mach-O listing read as ELF gave: $got"
  if (bare_names "$FORMAT" "$tmp/absent.a") 2>/dev/null; then fail "self-test: an absent archive read"; fi
  printf '!<arch>\n' >"$tmp/empty.a"
  if (bare_names "$FORMAT" "$tmp/empty.a") 2>/dev/null; then
    fail "self-test: an archive with no symbol read as empty"
  fi

  echo "check-native-rt-symbols: self-test passed"
  exit 0
fi

[ "$#" -eq 0 ] || { echo "usage: scripts/check-native-rt-symbols.sh [--self-test]" >&2; exit 2; }

scratch="$(mktemp -d)"
trap 'rm -rf "${scratch:?}"' EXIT
want="$(expected_names "$TABLE")"
# Named, so a build target set in the environment or a cargo config cannot move the archive elsewhere.
host="$(rustc -vV | sed -n 's/^host: //p')"
[ -n "$host" ] || fail "rustc -vV named no host"
status=0
for config in default no-default; do
  flags=()
  if [ "$config" = no-default ]; then flags=(--no-default-features); fi
  echo "==> cargo build --release -p redextape-native-rt${flags[*]+ ${flags[*]}}, in its own target directory"
  cargo build --release -p redextape-native-rt ${flags[@]+"${flags[@]}"} --target "$host" --target-dir "$scratch/$config"
  got="$(bare_names "$FORMAT" "$scratch/$config/$host/release/$ARCHIVE")"
  if [ "$config" = default ]; then expect="$want"; else expect=""; fi
  if compare "$config features: the bare rt_* names $ARCHIVE defines" "$expect" "$got"; then
    echo "==> $config features: $(printf '%s' "$got" | grep -c . || true) bare rt_* name(s), as expected"
  else
    status=1
  fi
done
exit "$status"
