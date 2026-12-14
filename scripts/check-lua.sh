#!/usr/bin/env bash
# Gate the tracked Lua: syntax, the two lists in `plugin/redextape.lua` that must equal lists elsewhere, and
# that file's tree-sitter handler leaving alone the filetypes that have no grammar.
#
# CI invokes this same script (.forgejo/workflows/ci.yml) and so does the pre-commit hook
# (.pre-commit-config.yaml), so the local and CI gates cannot drift — the convention
# `scripts/check-all.sh` states and its sibling `check-*.sh` scripts already follow.
#
#   scripts/check-lua.sh              # scan the tracked Lua
#   scripts/check-lua.sh --self-test  # prove the detector still detects
#
# **WHY THIS EXISTS.** `plugin/redextape.lua` is shipped by a repository that gates every other language it
# ships — `cargo fmt` and `clippy` on `*.rs`, `biome ci` and `tsc` on `web/` — and nothing else covers it: a
# syntax error would ship green.
#
# **THE CHECKS AFTER THE FIRST ARE THE ONES THAT EARN THE SCRIPT, AND BOTH HAVE THE SAME SHAPE:** a
# list in `plugin/redextape.lua` that must equal a list somewhere else in the tree, where disagreeing
# is silent rather than loud.
#
# **`GRAMMARS` against the parser symbols.** Every editor loads a parser by looking up the C symbol
# `tree_sitter_<name>`, so the four keys of that file's `GRAMMARS` table have to equal the four
# symbols `grammars/*/src/parser.c` export. The file's own comment says getting one wrong "loads a
# different language rather than failing to find one" — a silent, wrong-colour failure that no test in
# this repository could otherwise see, because nothing here loads those parsers by name. A `luac -p`
# would not catch it; a human reading the table would not catch it either, since both spellings look
# plausible.
#
# **`FILETYPES` against the `languageId`s the server serves.** The same failure one layer up. Neovim
# attaches `redextape-lsp` to every filetype in that table and sends the buffer's filetype as the LSP
# `languageId`; `Language::from_language_id` in `crates/redextape-lsp/src/language.rs` answers `None`
# for anything it does not know. So a form added to the plugin and forgotten in the server gets
# a language server that attaches, tracks the document, publishes an empty diagnostic list and answers
# `null` to every format request — indistinguishable, from the editor, from a file with nothing wrong
# with it. Nothing on either side fails: the Lua is valid, the Rust compiles, and every test of both
# still passes.
#
# **THE INTERPRETER IS PROBED RATHER THAN NAMED.** `nvim --headless` with `loadfile` would be natural, since
# Neovim is required to use any of this anyway, but the runner (`catthehacker/ubuntu:act-latest` carries
# node, git and curl) has no Neovim and no Lua at all. With the interpreter missing, "a syntactically
# invalid file is rejected" passes for the wrong reason and "a valid file is accepted" fails, so it is the
# self-test, not the scan, that catches a missing interpreter.
#
# So any Lua-capable interpreter will do and the script takes the first one it finds. If it finds
# none it FAILS rather than skipping: a gate that quietly does less in one of the two places it runs
# is the drift `scripts/check-all.sh` says these scripts exist to prevent.
#
# **A FILETYPE WITH NO GRAMMAR MUST NOT REACH TREE-SITTER.** `FILETYPES` holds ids the language server
# serves before any grammar exists for them (`redextape_c`, `redextape_ml`). The plugin's FileType
# handler is keyed on `GRAMMARS` so a buffer of one never asks for a parser nobody can install, and
# never earns the `:TSInstall` advice. Nothing reads that from the text, so this check RUNS the plugin
# against a stand-in `vim` that records every `vim.treesitter` call and `vim.notify`, opens a buffer
# of each such filetype, and fails on any call. It also opens one filetype that has a grammar and
# requires its parser to be asked for: a stand-in that never reaches the handler would pass the
# first half vacuously. Running needs an interpreter that executes Lua, not `luac`, so it is probed
# for separately; CI's `lua5.4` package carries both.
set -euo pipefail
cd "$(dirname "$0")/.."

fail() {
  echo "check-lua: $*" >&2
  exit 1
}

# Ordered by how likely it is to be the cheapest thing present, not by preference — every one of them
# compiles without executing, so they agree on what a syntax error is.
LUA_CMD=""
for cand in luac5.4 luac5.3 luac5.1 luac luajit lua5.4 lua5.3 lua5.1 lua nvim; do
  if command -v "$cand" >/dev/null 2>&1; then
    LUA_CMD="$cand"
    break
  fi
done
[ -n "$LUA_CMD" ] || fail "no Lua-capable interpreter found (tried luac*, luajit, lua*, nvim).
  Install any one of them — on Debian/Ubuntu, 'apt-get install -y lua5.4' is enough."

LUA_RUN=""
for cand in lua5.4 lua5.3 lua5.1 lua luajit nvim; do
  if command -v "$cand" >/dev/null 2>&1; then
    LUA_RUN="$cand"
    break
  fi
done
[ -n "$LUA_RUN" ] || fail "no interpreter that runs Lua found (tried lua*, luajit, nvim); the filetype check
  executes the plugin, which luac cannot. On Debian/Ubuntu, 'apt-get install -y lua5.4' is enough."

lua_run() {
  if [ "$LUA_RUN" = nvim ]; then
    nvim --clean -l "$@"
  else
    "$LUA_RUN" "$@"
  fi
}

tmp="$(mktemp -d)"
trap 'rm -rf "${tmp:?}"' EXIT

# The ids in a plugin file's `FILETYPES`, sorted. awk rather than a `sed` range: `FILETYPES` is
# written on one line, and `sed -n '/{/,/}/p'` starts looking for its end on the NEXT line, so it
# would run on past the table it was given.
filetypes_of() {
  awk '/^local FILETYPES = \{/ { f = 1 } f { print } f && /\}/ { exit }' "$1" |
    grep -o '"[A-Za-z_][A-Za-z0-9_]*"' | tr -d '"' | sort
}

# The keys of a plugin file's `GRAMMARS` table, sorted.
grammars_of() {
  sed -n '/^local GRAMMARS = {$/,/^}$/p' "$1" | sed -n 's/^  \([A-Za-z_][A-Za-z0-9_]*\) = .*/\1/p' | sort
}

# The filetypes the plugin attaches the server to, against the `languageId`s the server answers.
# Both lists are read out of their own file rather than restated here: a third copy in this script
# would be one more place to forget. Prints the disagreement and returns non-zero; the caller decides
# what to do with it, which is what lets the self-test drive it over constructed files.
#
# An extraction that comes back EMPTY is a failure, not a pass. Renaming either list would otherwise
# turn this check off silently, which is the failure mode it exists to catch.
filetypes_agree() {
  local plugin="$1" lang="$2"
  local -a attached served

  mapfile -t attached < <(filetypes_of "$plugin")

  # Only the arms that RESOLVE. `_ => None` is the fallback, not a filetype.
  mapfile -t served < <(awk '/fn from_language_id/ { f = 1 } f && /^    \}$/ { exit } f { print }' "$lang" |
    sed -n 's/^ *"\([A-Za-z_][A-Za-z0-9_]*\)" => Some(.*/\1/p' | sort)

  if [ "${#attached[@]}" -eq 0 ]; then
    echo "found no FILETYPES entries in $plugin — has the table been renamed?"
    return 1
  fi
  if [ "${#served[@]}" -eq 0 ]; then
    echo "found no resolving languageId arms in $lang — has from_language_id been reshaped?"
    return 1
  fi
  if [ "${attached[*]}" != "${served[*]}" ]; then
    printf '%s\n' "$plugin's FILETYPES do not match the languageIds $lang serves" \
      "  attached by the plugin: ${attached[*]}" \
      "  served by the server:   ${served[*]}"
    return 1
  fi
  return 0
}

lua_syntax_ok() {
  # Compile without executing, which is what makes this safe to run over a plugin file whose whole
  # purpose is to register autocmds.
  case "$LUA_CMD" in
    luac*) "$LUA_CMD" -p "$1" 2>&1 ;;
    nvim)
      nvim --headless \
        -c "lua local f, e = loadfile('$1'); if not f then io.stderr:write(tostring(e)); vim.cmd('cq') end" \
        -c 'qa!' 2>&1
      ;;
    *) "$LUA_CMD" -e "local f, e = loadfile('$1'); if not f then io.stderr:write(tostring(e)); os.exit(1) end" 2>&1 ;;
  esac
}

# The stand-in `vim` and the buffers it opens. Every field the plugin reads at load or in its
# handlers is stubbed; one it reads and the stub lacks is an error, which fails this check rather
# than letting a changed plugin slip past it.
cat >"$tmp/filetypes.lua" <<'LUA'
-- Opens a buffer of each filetype against a stand-in `vim` and reports what reached tree-sitter.
-- Arguments: the plugin file, its filetypes with no grammar (space-separated), and one with a grammar.
local plugin, grammarless, grammared = arg[1], arg[2], arg[3]

local autocmds, asked, said, filetype_of = {}, {}, {}, {}
local vim = {
  g = {},
  log = { levels = { WARN = 3 } },
  fs = { normalize = function(p) return p end },
  fn = {
    fnamemodify = function(p) return p end,
    executable = function() return 0 end,
  },
  uv = { fs_stat = function() return nil end },
  api = {
    nvim_create_augroup = function() return 1 end,
    nvim_create_autocmd = function(event, opts) autocmds[#autocmds + 1] = { event = event, opts = opts } end,
    nvim_buf_get_lines = function() return {} end,
  },
  filetype = { add = function() end },
  lsp = { config = function() end, enable = function() end },
  notify = function(msg) said[#said + 1] = msg end,
  tbl_keys = function(t)
    local keys = {}
    for k in pairs(t) do
      keys[#keys + 1] = k
    end
    return keys
  end,
  bo = setmetatable({}, { __index = function(_, buf) return { filetype = filetype_of[buf] } end }),
  -- For a missing parser Neovim's `language.add` answers nil and a reason rather than raising, so
  -- the handler goes on to ask for its queries; the stand-in does the same.
  treesitter = {
    language = {
      add = function(lang)
        asked[#asked + 1] = "language.add(" .. lang .. ")"
        return nil, 'No parser for language "' .. lang .. '"'
      end,
    },
    query = { get = function(lang) asked[#asked + 1] = "query.get(" .. lang .. ")" end },
    start = function(_, lang) asked[#asked + 1] = "start(" .. tostring(lang) .. ")" end,
  },
}

-- The plugin reads the global `vim`; this environment gives it the stand-in without replacing
-- Neovim's own when `nvim -l` is the interpreter.
local env = setmetatable({ vim = vim }, { __index = _G })
local chunk = assert(loadfile(plugin))
if setfenv then
  setfenv(chunk, env)
else
  chunk = assert(loadfile(plugin, "t", env))
end
chunk()

-- Neovim reads a FileType pattern as a file pattern against the filetype (`:h autocmd-pattern`), so
-- the stand-in must too: matched by name only, `redextape_*` would reach every grammar-less id in
-- Neovim while this check saw nothing. A pattern splits at commas outside braces, `{a,b}` is a
-- choice, `*` any run, `?` one character, `[...]` a class (`[^...]` negated), case counts. A
-- pattern this cannot read (a backslash, nested braces, an unclosed bracket or brace) is taken to
-- match every filetype, so the check fails rather than passes on what it cannot judge.
local function glob_matches(glob, ft)
  local open = glob:find("{", 1, true)
  if open then
    local close = glob:find("}", open, true)
    local body = close and glob:sub(open + 1, close - 1)
    if not close or body:find("{", 1, true) then
      return true
    end
    for choice in (body .. ","):gmatch("([^,]*),") do
      if glob_matches(glob:sub(1, open - 1) .. choice .. glob:sub(close + 1), ft) then
        return true
      end
    end
    return false
  end
  if glob:find("\\", 1, true) then
    return true
  end
  local lua, i = { "^" }, 1
  while i <= #glob do
    local c = glob:sub(i, i)
    if c == "*" then
      lua[#lua + 1] = ".*"
    elseif c == "?" then
      lua[#lua + 1] = "."
    elseif c == "[" then
      local close = glob:find("]", i + 2, true)
      if not close then
        return true
      end
      lua[#lua + 1] = "[" .. glob:sub(i + 1, close - 1):gsub("%%", "%%%%") .. "]"
      i = close
    elseif c:match("%w") then
      lua[#lua + 1] = c
    else
      lua[#lua + 1] = "%" .. c
    end
    i = i + 1
  end
  return ft:match(table.concat(lua) .. "$") ~= nil
end

local function matches(pattern, ft)
  for _, p in ipairs(type(pattern) == "table" and pattern or { pattern }) do
    local depth, start = 0, 1
    for i = 1, #p + 1 do
      local c = p:sub(i, i)
      if c == "{" then
        depth = depth + 1
      elseif c == "}" then
        depth = depth - 1
      elseif (c == "," and depth == 0) or i > #p then
        if glob_matches(p:sub(start, i - 1), ft) then
          return true
        end
        start = i + 1
      end
    end
  end
  return false
end

local buf = 0
local function open(ft)
  asked, said = {}, {}
  buf = buf + 1
  filetype_of[buf] = ft
  for _, a in ipairs(autocmds) do
    if a.event == "FileType" and matches(a.opts.pattern or "*", ft) then
      a.opts.callback({ buf = buf, match = ft })
    end
  end
end

local failed, checked = false, {}
for ft in grammarless:gmatch("%S+") do
  open(ft)
  checked[#checked + 1] = ft
  if #asked > 0 or #said > 0 then
    print(("%s has no grammar, yet opening a buffer of it called %s and notified %d time(s)"):format(
      ft,
      #asked > 0 and table.concat(asked, ", ") or "nothing in vim.treesitter",
      #said
    ))
    failed = true
  end
end

open(grammared)
local reached = false
for _, call in ipairs(asked) do
  if call == "language.add(" .. grammared .. ")" then
    reached = true
  end
end
if not reached then
  print(("opening a %s buffer never asked for its parser, so nothing above could have been seen asking"):format(grammared))
  failed = true
end

if not failed then
  print(#checked > 0 and table.concat(checked, " ") or "none")
end
os.exit(failed and 1 or 0)
LUA

# Opening a buffer of a filetype `FILETYPES` attaches and `GRAMMARS` has no parser for must reach
# nothing in tree-sitter, and opening one it has a parser for must. On success prints the filetypes
# it checked; otherwise prints what went wrong and returns non-zero, as `filetypes_agree` does.
grammarless_filetypes_are_skipped() {
  local plugin="$1"
  local -a attached declared grammarless
  mapfile -t attached < <(filetypes_of "$plugin")
  mapfile -t declared < <(grammars_of "$plugin")
  if [ "${#attached[@]}" -eq 0 ] || [ "${#declared[@]}" -eq 0 ]; then
    echo "found no FILETYPES or no GRAMMARS in $plugin — has a table been renamed?"
    return 1
  fi
  mapfile -t grammarless < <(comm -23 <(printf '%s\n' "${attached[@]}") <(printf '%s\n' "${declared[@]}"))
  lua_run "$tmp/filetypes.lua" "$plugin" "${grammarless[*]}" "${declared[0]}" 2>&1
}

# ---------------------------------------------------------------------------- self-test
if [ "${1:-}" = "--self-test" ]; then
  printf 'local x = = 1\n' >"$tmp/broken.lua"
  if lua_syntax_ok "$tmp/broken.lua" >/dev/null 2>&1; then
    fail "self-test: a syntactically invalid file was accepted"
  fi

  printf 'local x = 1\nreturn x\n' >"$tmp/fine.lua"
  if ! lua_syntax_ok "$tmp/fine.lua" >/dev/null 2>&1; then
    fail "self-test: a valid file was rejected"
  fi

  # The FILETYPES/languageId check, proved the same way: construct a disagreeing pair and confirm it
  # is rejected. A check the self-test does not exercise is a check nothing holds.
  cat >"$tmp/language.rs" <<'RS'
    pub fn from_language_id(id: &str) -> Option<Self> {
        match id {
            "redextape" => Some(Language::Redextape),
            "redextape_tm" => Some(Language::Tm),
            _ => None,
        }
    }
RS

  printf 'local FILETYPES = { "redextape", "redextape_tm" }\n' >"$tmp/plugin.lua"
  if ! filetypes_agree "$tmp/plugin.lua" "$tmp/language.rs" >/dev/null; then
    fail "self-test: an agreeing FILETYPES/languageId pair was rejected"
  fi

  # A form attached by the plugin and forgotten in the server — the drift this check is for.
  printf 'local FILETYPES = { "redextape", "redextape_tm", "redextape_bf" }\n' >"$tmp/plugin.lua"
  if filetypes_agree "$tmp/plugin.lua" "$tmp/language.rs" >/dev/null; then
    fail "self-test: a filetype the server does not serve was accepted"
  fi

  # And the other direction, which is just as silent: served, never attached, so never reached.
  printf 'local FILETYPES = { "redextape" }\n' >"$tmp/plugin.lua"
  if filetypes_agree "$tmp/plugin.lua" "$tmp/language.rs" >/dev/null; then
    fail "self-test: a languageId no filetype attaches to was accepted"
  fi

  # Neither list may go missing quietly: an empty extraction must fail rather than pass vacuously.
  printf 'local OTHER = { "redextape", "redextape_tm" }\n' >"$tmp/renamed.lua"
  if filetypes_agree "$tmp/renamed.lua" "$tmp/language.rs" >/dev/null; then
    fail "self-test: a renamed FILETYPES table passed vacuously"
  fi
  printf 'local FILETYPES = { "redextape", "redextape_tm" }\n' >"$tmp/plugin.lua"
  printf 'fn nothing_of_the_sort() {}\n' >"$tmp/reshaped.rs"
  if filetypes_agree "$tmp/plugin.lua" "$tmp/reshaped.rs" >/dev/null; then
    fail "self-test: a reshaped from_language_id passed vacuously"
  fi

  # The grammar-less filetype check over constructed plugins: a handler keyed on GRAMMARS passes, one
  # keyed on FILETYPES asks for `redextape_c`'s parser and fails, and one that never asks for any
  # parser fails too, since then the check could not have seen the call it looks for.
  fixture() {
    printf '%s\n' 'local GRAMMARS = {' '  redextape = "tree-sitter-redextape",' '}' \
      'local FILETYPES = { "redextape", "redextape_c" }'
    if [ -n "$1" ]; then
      printf '%s\n' 'vim.api.nvim_create_autocmd("FileType", {' "  pattern = $1," \
        '  callback = function(args)' '    pcall(vim.treesitter.language.add, vim.bo[args.buf].filetype)' \
        '  end,' '})'
    fi
  }
  fixture 'vim.tbl_keys(GRAMMARS)' >"$tmp/skips.lua"
  if ! grammarless_filetypes_are_skipped "$tmp/skips.lua" >/dev/null; then
    fail "self-test: a FileType handler keyed on GRAMMARS was rejected"
  fi
  fixture 'FILETYPES' >"$tmp/fires.lua"
  if grammarless_filetypes_are_skipped "$tmp/fires.lua" >/dev/null; then
    fail "self-test: a FileType handler that asks for a grammar-less filetype's parser was accepted"
  fi
  fixture '' >"$tmp/handlerless.lua"
  if grammarless_filetypes_are_skipped "$tmp/handlerless.lua" >/dev/null; then
    fail "self-test: a plugin whose handler never asks for a parser passed vacuously"
  fi

  # Neovim reads the pattern as a file pattern, so each of these reaches `redextape_c` there and must
  # fail here; a glob that reaches only the grammar's filetype must still pass.
  for pattern in '{ "redextape", "redextape_*" }' '"redextape,redextape_c"' '"redextape{,_c}"' \
    '"redextape_[a-z]"' '"redextape_?"'; do
    fixture "$pattern" >"$tmp/glob.lua"
    if grammarless_filetypes_are_skipped "$tmp/glob.lua" >/dev/null; then
      fail "self-test: a FileType pattern $pattern that reaches a grammar-less filetype was accepted"
    fi
  done
  fixture '{ "redex*e" }' >"$tmp/narrow-glob.lua"
  if ! grammarless_filetypes_are_skipped "$tmp/narrow-glob.lua" >/dev/null; then
    fail "self-test: a FileType glob that reaches only the grammar's filetype was rejected"
  fi

  echo "self-test passed: a syntax error is caught, a valid file is not, and a FILETYPES/languageId \
disagreement is rejected in both directions while a renamed list fails rather than passing empty; a \
tree-sitter handler that reaches a grammar-less filetype is rejected, through a glob too, and so is one that \
reaches none"
  exit 0
fi

# ---------------------------------------------------------------------------- syntax
count=0
while IFS= read -r f; do
  [ -n "$f" ] || continue
  if ! out="$(lua_syntax_ok "$f")"; then
    fail "syntax error in $f: $out"
  fi
  count=$((count + 1))
done < <(git ls-files '*.lua')

# ---------------------------------------------------------------------------- symbol agreement
plugin="plugin/redextape.lua"
[ -f "$plugin" ] || fail "$plugin is missing; this script exists for it"

# The table keys, sorted.
mapfile -t declared < <(grammars_of "$plugin")

# The symbols the committed parsers actually export.
mapfile -t exported < <(grep -ho 'tree_sitter_[a-z_]*' grammars/*/src/parser.c |
  sed 's/^tree_sitter_//' | sort -u)

if [ "${#declared[@]}" -eq 0 ]; then
  fail "found no GRAMMARS keys in $plugin — has the table been renamed?"
fi

if [ "${declared[*]}" != "${exported[*]}" ]; then
  fail "$plugin's GRAMMARS keys do not match the exported parser symbols
  declared: ${declared[*]}
  exported: ${exported[*]}
  Every editor loads a parser as tree_sitter_<name>, so a mismatch loads the wrong language silently."
fi

# ------------------------------------------------------------------- filetype/languageId agreement
lang="crates/redextape-lsp/src/language.rs"
[ -f "$lang" ] || fail "$lang is missing; the FILETYPES check reads it"

if ! disagreement="$(filetypes_agree "$plugin" "$lang")"; then
  fail "$disagreement
  Neovim sends the buffer's filetype as the LSP languageId, so a filetype the server does not serve
  attaches, tracks the document, publishes no diagnostics and answers null to formatting — the same
  silent wrong answer the GRAMMARS check above exists to prevent, one layer up."
fi

# ------------------------------------------------------------------- grammar-less filetypes
if ! skipped="$(grammarless_filetypes_are_skipped "$plugin")"; then
  fail "$skipped
  $plugin's tree-sitter FileType handler must leave alone a filetype GRAMMARS has no parser for:
  it would look for a parser nobody can install and, where that lookup raises, advise a :TSInstall
  that cannot help."
fi

echo "check-lua: $count tracked Lua file(s) parse under $LUA_CMD; ${#declared[@]} GRAMMARS keys match the exported parser symbols, $plugin's FILETYPES match the languageIds $lang serves, and its tree-sitter handler, run under $LUA_RUN, leaves alone the filetypes with no grammar ($skipped)."
