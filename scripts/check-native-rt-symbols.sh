#!/usr/bin/env bash
# Hold the AOT runtime's exported names to `redextape-native-rt`'s `link-names` feature: with it, which is the
# default, the staticlib defines every runtime import under its bare name and `rt_run` beside them; without it,
# no bare `rt_*` name at all.
#
# `scripts/check-all.sh` runs it, self-test first, as its `base|rtsymbols|` row, so the local and CI gates cannot
# drift. It needs cargo and an nm, and neither LLVM nor the wasm32 target: GNU nm (binutils) on Linux, and on
# macOS either the system nm or GNU nm. `NATIVE_RT_NM` names another one.
#
#   scripts/check-native-rt-symbols.sh              # build both configurations and read their symbols
#   scripts/check-native-rt-symbols.sh --self-test  # prove the readers and the comparison still fail
#
# The AOT link resolves the emitted object's imports by these names, so a missing one breaks it. Every `cdylib`
# that links the crate exports the bare names it defines, so one left bare without the feature leaks from the
# browser builds, which turn it off. `web/tests/node/clif-exports.test.ts` reads one such build once it is built.
#
# EACH CONFIGURATION BUILDS ALONE, in its own fresh target directory: `-p redextape-native-rt` alone keeps any
# other workspace member's features out of the resolution, and a fresh directory holds no archive that another
# configuration built.
set -euo pipefail
cd "$(dirname "$0")/.."

TABLE="crates/redextape-native/src/rt_imports.rs"
ARCHIVE="libredextape_native_rt.a"
NM="${NATIVE_RT_NM:-nm}"

fail() {
  echo "check-native-rt-symbols: $*" >&2
  exit 1
}

# The import table's functions, which both backends declare, then `rt_run`, the entry `aot.rs` imports.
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
  printf '%s\nrt_run\n' "$names" | LC_ALL=C sort
}

# The bare `rt_*` names among an archive's defined globals, for the archive's object format: `elf`, or `macho`,
# whose symbols carry the C name after one leading underscore. An nm that fails or lists nothing is an error,
# so an unreadable archive cannot pass as the empty set the no-default build must have.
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
  printf '%s\n' "$listing" | awk -v p="$prefix" 'index($0, p "rt_") == 1 { print substr($0, length(p) + 1) }' |
    LC_ALL=C sort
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
# Apple's nm, cctools or LLVM, prints no `GNU nm` version, and both read `-U` as defined symbols only.
nm_version="$("$NM" --version 2>/dev/null || true)"
case "$nm_version" in
  "GNU nm"*) NM_DEFINED=(--defined-only) ;;
  *)
    [ "$FORMAT" = macho ] || fail "needs GNU nm (binutils); $NM is not it. Set NATIVE_RT_NM=/path/to/gnu-nm"
    NM_DEFINED=(-U)
    ;;
esac

# ---------------------------------------------------------------------------- self-test
if [ "${1:-}" = "--self-test" ]; then
  tmp="$(mktemp -d)"
  trap 'rm -rf "${tmp:?}"' EXIT
  printf 'rt_imports! {\n    Cons => rt_cons,\n    Head => rt_head,\n}\n' >"$tmp/table.rs"
  want="$(expected_names "$tmp/table.rs")"
  [ "$want" = "$(printf 'rt_cons\nrt_head\nrt_run')" ] || fail "self-test: the table read as: $want"
  printf 'rt_imports! {\n}\n' >"$tmp/empty.rs"
  if (expected_names "$tmp/empty.rs") 2>/dev/null; then fail "self-test: an empty table passed"; fi
  printf 'rt_imports! {\t// imports\n    Cons => rt_cons,\n    Head => rt_head , // why\n\tTail=>rt_tail,\n} // end\n' >"$tmp/loose.rs"
  want="$(expected_names "$tmp/loose.rs")"
  [ "$want" = "$(printf 'rt_cons\nrt_head\nrt_run\nrt_tail')" ] || fail "self-test: a loose table read as: $want"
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
  if compare "self-test" "$want" "$(printf 'rt_cons\nrt_run')" 2>/dev/null; then
    fail "self-test: a missing name passed"
  fi
  if compare "self-test" "$want" "$(printf 'rt_cons\nrt_head\nrt_run\nrt_tail')" 2>/dev/null; then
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

  # The stand-ins require this host's flags. The Mach-O listing includes both forms of a portable indirect
  # symbol and names with two underscores or none, neither of which a link of `rt_*` resolves.
  flags="-g -P ${NM_DEFINED[*]}"
  cat >"$tmp/nm-elf" <<NM
#!/bin/sh
[ "\$*" = "$flags \$4" ] || exit 2
printf '%s\\n' "lib.o:" "rt_run T 0 0" "_RNvCs1_19redextape_native_rt7rt_head T 0 4" "rt_cons W 0 4"
NM
  cat >"$tmp/nm-macho" <<NM
#!/bin/sh
[ "\$*" = "$flags \$4" ] || exit 2
printf '%s\\n' "" "/tmp/a b _rt_dir/lib.a(rt.o):" "_rt_run T 0 0" \\
  "__RNvCs1_19redextape_native_rt7rt_head T 10 0" "_rt_cons W 20 0" \\
  "__rt_twice T 30 0" "rt_none T 40 0" "_rt_alias I                  0" "_rt_alias_cctools I b 0"
NM
  printf '#!/bin/sh\necho "rt_cons T 0 0"\nexit 1\n' >"$tmp/nm-fails"
  printf '#!/bin/sh\nprintf "\\nlib.o:\\n"\n' >"$tmp/nm-member"
  chmod +x "$tmp/nm-elf" "$tmp/nm-macho" "$tmp/nm-fails" "$tmp/nm-member"
  for format in elf macho; do
    got="$(NM="$tmp/nm-$format" bare_names "$format" "$tmp/any.a")"
    expected="$(printf 'rt_cons\nrt_run')"
    if [ "$format" = macho ]; then expected="$(printf 'rt_alias\nrt_alias_cctools\nrt_cons\nrt_run')"; fi
    [ "$got" = "$expected" ] || fail "self-test: a $format listing read as: $got"
    if (NM="$tmp/nm-fails" bare_names "$format" "$tmp/any.a") 2>/dev/null; then
      fail "self-test: a failed nm read passed as $format"
    fi
    if (NM="$tmp/nm-member" bare_names "$format" "$tmp/any.a") 2>/dev/null; then
      fail "self-test: a member with no global passed as $format"
    fi
  done
  got="$(NM="$tmp/nm-macho" bare_names elf "$tmp/any.a")"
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
  echo "==> cargo build -p redextape-native-rt${flags[*]+ ${flags[*]}}, in its own target directory"
  cargo build -p redextape-native-rt ${flags[@]+"${flags[@]}"} --target "$host" --target-dir "$scratch/$config"
  got="$(bare_names "$FORMAT" "$scratch/$config/$host/debug/$ARCHIVE")"
  if [ "$config" = default ]; then expect="$want"; else expect=""; fi
  if compare "$config features: the bare rt_* names $ARCHIVE defines" "$expect" "$got"; then
    echo "==> $config features: $(printf '%s' "$got" | grep -c . || true) bare rt_* name(s), as expected"
  else
    status=1
  fi
done
exit "$status"
