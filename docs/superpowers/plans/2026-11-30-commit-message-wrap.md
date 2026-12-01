# Wrapped Squash Commit Messages Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Every squash merge on forge.daveynet.xyz can produce a commit with the
subject `PR title (#N)` and the PR description wrapped at 72 columns, through
either a `forge-merge` command or a "Wrap to 72" button, with identical results.

**Architecture:** One dependency-free ES module (`wrap-commit.js`) holds the
rules. Forgejo serves it from its custom directory; a footer script adds the
button to the merge form; `forge-merge` imports the same file locally after
checking it matches the served copy. redextape's CI checks title length on PRs
and compares each merge on `main` with what the wrapper produces.

**Tech Stack:** JavaScript (ES modules, Node 24+, `node --test`), Forgejo 16.0.2
templates, Forgejo Actions, bash + rsync over SSH.

**Spec:** `docs/superpowers/specs/2026-11-30-commit-message-wrap-design.md`
(redextape, branch `commit-wrap`). Read it before any task.

## Global Constraints

- Width 72, counted in Unicode code points (`[...s].length`).
- Subject = `title.trim() + " (#" + N + ")"`, never wrapped or shortened.
- The wrapper changes only line breaks and whitespace; lines are never joined.
- No dependencies in any JS file; it must run unchanged in browsers and Node 24.
- Never send `force_merge`. Always send `head_commit_id`.
- Never commit `.env`, `app.ini`, tokens, or `.bak` files. Never print a secret.
- Two worktrees, never the user's checkouts: redextape at
  `/tmp/opencode/redextape-commit-wrap` (branch `commit-wrap`, already exists);
  dotfiles at `/tmp/opencode/dotfiles-forgejo` (branch `forgejo-merge-wrap`
  from the local `main` of `~/.dotfiles`). Both `~/.dotfiles` and
  `~/projects/redextape` have the user's uncommitted edits; do not touch them.
- Commit subjects at most 72 columns (this work's own rule).
- NAS: `ssh root@192.168.1.69`; Forgejo custom dir on the host is
  `/mnt/user/appdata/forgejo/data/gitea` (owned `1000:1000`); Compose Manager
  project `/boot/config/plugins/compose.manager/projects/forgejo/`.
- Token for API calls: `FORGEJO_TOKEN`, else the `token:` of the login whose
  `url:` is `https://forge.daveynet.xyz` in `~/.config/tea/config.yml`.

## Review Focus

1. The description is edited after the merge form was opened: the button must
   read the description at click time, not page load (Task 7, step 3).
2. The merge style is switched after wrapping: Forgejo overwrites both fields;
   the button must only show for squash and work again after a switch (Task 7,
   step 3).
3. A changed wrapper is deployed while a browser holds the old one in its 6-hour
   cache: the button must import with a cache-busting query (Task 3 code step;
   Task 7, step 4 checks the request).
4. redextape-style descriptions (`<details>`, tables, long single-line
   paragraphs, `⏭`): exempt lines untouched, everything else at most 72, and
   idempotent (Task 2 corpus run).
5. The PR head moves between `forge-merge` printing the message and the user
   confirming: Forgejo must refuse because of `head_commit_id`, and the command
   must print Forgejo's reason (Task 7, step 6).

---

### Task 1: Dotfiles worktree and the Forgejo stack under version control

**Files:**
- Create: `os/unraid/forgejo/compose.yaml`, `compose.override.yaml`,
  `build_tokyonight.py`, `patch_themes.py`, `theme-preview.html` (copied from
  the Compose Manager project dir)
- Create: `os/unraid/forgejo/runner/config.yml` (from
  `/mnt/user/appdata/forgejo/runner/config.yml`)
- Create: `os/unraid/forgejo/.env.example` (keys of the NAS `.env`, values empty)
- Create: `os/unraid/forgejo/custom/public/assets/css/*.css` (all 18 files from
  the custom dir)
- Create: `os/unraid/forgejo/README.md` (what is here, which host path each file
  maps to, that compose changes are applied by copying to the project dir and
  running Compose Manager's update, and that `deploy.sh` (Task 5) handles
  `custom/`)

- [ ] **Step 1:** `git -C ~/.dotfiles worktree add /tmp/opencode/dotfiles-forgejo -b forgejo-merge-wrap main`
- [ ] **Step 2:** Copy the files with `scp`/`rsync` from the NAS. Produce
  `.env.example` with `sed -E 's/=.*/=/'` on the NAS side so values never cross.
- [ ] **Step 3: Secret scan.** Run `gitleaks dir os/unraid/forgejo` if
  installed, and `grep -rniE 'token|secret|passw|key' os/unraid/forgejo`;
  read every hit. Expected: no live secret (`${DB_PASSWORD}`-style references
  are fine). Stop and report if the runner config holds a secret.
- [ ] **Step 4: Fidelity.** For each copied file, `sha256sum` here equals
  `sha256sum` on the NAS.
- [ ] **Step 5: Commit** `feat(forgejo): track the Forgejo stack config`

### Task 2: The wrapper

**Files:**
- Create: `os/unraid/forgejo/custom/public/assets/js/wrap-commit.js`
- Test: `os/unraid/forgejo/tests/wrap-commit.test.mjs`

**Interfaces:**
- Produces:
  `export const WIDTH = 72`;
  `export function columns(s: string): number`;
  `export function wrap(text: string): string`;
  `export function buildMessage({ number: number, title: string, description: string }): { subject: string, body: string, message: string, subjectTooLong: boolean }`

- [ ] **Step 1: Write the failing tests** (one `test()` each; `assert.strictEqual`
  unless noted). `w = 'aaaa'`:
  - empty: `wrap('')` and `wrap(' \n\n ')` → `''`
  - normalise: `wrap('a \r\nb\r\n\r\n\r\nc\n\n')` → `'a\nb\n\nc'`
  - exactly 72 kept: a 72-char line of words is unchanged
  - split: `wrap(Array(19).fill(w).join(' '))` →
    `Array(14).fill(w).join(' ') + '\n' + Array(5).fill(w).join(' ')`
  - long word: `'see https://example.com/' + 'a'.repeat(80)` →
    `'see\nhttps://example.com/' + 'a'.repeat(80)`; a 100-char word alone is unchanged
  - code points: `Array(37).fill('λ').join(' ')` (73 code points) splits after
    the 36th `λ`; `Array(36).fill('⏭').join(' ')` (71) is unchanged
  - lists: `'- ' + long` continues with 2 spaces; `'12. ' + long` with 4
    spaces; `'1) ' + long` with 3 spaces; every output line ≤ 72
  - quotes: `'> ' + long` continues with `'> '`; `'> - ' + long` continues
    with `'>   '`
  - plain indent: `'  ' + long` continues with 2 spaces
  - list continuation: `'- item\n    ' + long` wraps the second line with a
    4-space continuation
  - exempt, each unchanged even when 100+ chars: a line inside ```` ``` ````
    fences, inside `~~~` fences, `'para\n\n    ' + long` (indented code), a table
    row `'| ' + long + ' |'`, `'<summary>' + long + '</summary>'`,
    `'## ' + long`, `'[ref]: https://x ' + long`
  - idempotent: for a fixture mixing all of the above, `wrap(wrap(x)) === wrap(x)`
  - `buildMessage({ number: 12, title: '  Fix it ', description: '' })` →
    `{ subject: 'Fix it (#12)', body: '', message: 'Fix it (#12)', subjectTooLong: false }`
  - with a description: `message === subject + '\n\n' + body`, `body === wrap(description)`
  - `subjectTooLong` is `true` when `columns(subject) === 73`, `false` at 72
- [ ] **Step 2:** `node --test os/unraid/forgejo/tests/` → FAIL (module missing)
- [ ] **Step 3: Implement** per the spec's `wrap(D)` rules 1–5. Single pass
  over lines with state for "inside fence" and "inside list item" (a list item
  line, or a line indented by at least its marker width following one with no
  blank line between). The split point is the last space at or before column
  72, else the first space after it; keep splitting the remainder. Whether to
  avoid continuations starting with a Markdown block marker is your call.
- [ ] **Step 4:** `node --test os/unraid/forgejo/tests/` → PASS
- [ ] **Step 5: Corpus run (not committed).** In a scratch script, for every
  commit body on redextape's `main` (`git -C ~/projects/redextape log --format=%B%x00 origin/main`)
  and every open PR description (API, `state=open`): no output line over 72
  except exempt lines and single unbreakable words; `wrap` is idempotent; and
  removing all `\n` and spaces from input and output gives equal strings (only
  whitespace changed). Report counts.
- [ ] **Step 6: Commit** `feat(forgejo): add the shared commit message wrapper`

### Task 3: The "Wrap to 72" button

**Files:**
- Create: `os/unraid/forgejo/custom/public/assets/js/merge-wrap-button.js`
- Create: `os/unraid/forgejo/custom/templates/custom/footer.tmpl`

**Interfaces:**
- Consumes: `buildMessage` from Task 2, loaded at click time with
  `await import(new URL('wrap-commit.js?t=' + Date.now(), import.meta.url))`.

- [ ] **Step 1: `footer.tmpl`**: exactly one line,
  `<script type="module" src="{{AppSubUrl}}/assets/js/merge-wrap-button.js"></script>`.
- [ ] **Step 2: `merge-wrap-button.js`**, behaviour:
  - Return at once unless `window.config?.pageData?.pullRequestMergeForm` exists.
  - Watch the document (`MutationObserver`) for
    `textarea[name=merge_message_field]`. When it exists and
    `button[name=do]` has value `squash`, ensure one "Wrap to 72" button sits
    after the textarea; remove it when the style is not squash.
  - On click: number from `location.pathname` (`/pulls/(\d+)`); title from
    `#issue-title-editor input` (`data-old-title`, else `value`); description
    from the `textContent` of the first `.raw-content` whose `id` matches
    `/^issue-\d+-raw$/`. Build the message, set
    `input[name=merge_title_field]` to `subject` and the textarea to `body`,
    dispatch `new Event('input', { bubbles: true })` on each.
  - If `subjectTooLong`, show a warning next to the button:
    `Subject is {n} columns; shorten the PR title to {72 - len(" (#N)")} or fewer.`
  - On any missing element, show `Wrap to 72: could not read the PR from this page.`
    and change nothing.
- [ ] **Step 3: Syntax check:** `node --check` on the JS file → no output.
  Behaviour is verified live in Task 7.
- [ ] **Step 4: Commit** `feat(forgejo): add a Wrap to 72 button to the merge form`

### Task 4: `forge-merge`

**Files:**
- Create: `os/unraid/forgejo/forge-merge.mjs` (exports the pure functions,
  runs `main()` when executed directly)
- Create: `home/.local/bin/forge-merge` (executable launcher: resolves its own
  real path and dynamic-imports `../../../os/unraid/forgejo/forge-merge.mjs`
  relative to it)
- Test: `os/unraid/forgejo/tests/forge-merge.test.mjs`

**Interfaces:**
- Consumes: `buildMessage`, `columns` from Task 2 (static import of the local
  `custom/public/assets/js/wrap-commit.js`).
- Produces:
  `parseTarget(arg: string, originUrl: string | null): { host: string, owner: string, repo: string, number: number }`;
  `readToken(env: object, teaConfigText: string | null, host: string): string | null`;
  `sameWrapper(localBytes: Uint8Array, servedBytes: Uint8Array): boolean` (SHA-256 equality)

- [ ] **Step 1: Failing tests:**
  - `parseTarget('224', 'ssh://git@git.daveynet.xyz/davey/redextape.git')` →
    `{ host: 'forge.daveynet.xyz', owner: 'davey', repo: 'redextape', number: 224 }`
  - same for `'git@git.daveynet.xyz:davey/redextape.git'` and
    `'https://forge.daveynet.xyz/davey/redextape.git'`
  - `parseTarget('https://forge.daveynet.xyz/davey/portfolio/pulls/7', null)` →
    owner `davey`, repo `portfolio`, number 7
  - throws with a message naming the remote for `'git@github.com:x/y.git'`,
    and for `'abc'`
  - `readToken({ FORGEJO_TOKEN: 't1' }, cfg, 'forge.daveynet.xyz')` → `'t1'`;
    with an empty env and a two-login tea config, returns the token of the login
    whose `url` is `https://forge.daveynet.xyz`; returns `null` when none matches
  - `sameWrapper` true for equal bytes, false for one byte changed
- [ ] **Step 2:** run → FAIL
- [ ] **Step 3: Implement** the pure functions (tea config read line by line,
  no YAML library), then `main(argv)`:
  1. Flags `--dry-run`, `--yes`, `--delete-branch`, `--keep-branch`; one
     positional target. Origin URL from `git remote get-url origin` when the
     target is a bare number.
  2. `GET /api/v1/repos/{o}/{r}/pulls/{n}`: stop unless `state === 'open'` and
     not `merged`.
  3. `GET https://{host}/assets/js/wrap-commit.js` with `cache: 'no-store'`;
     stop with `served wrapper differs from local copy; run os/unraid/forgejo/deploy.sh`
     unless `sameWrapper`.
  4. Build the message; print it between two rule lines; with
     `subjectTooLong`, print the column count and stop with exit 1.
  5. `--dry-run`: stop here, exit 0 (the token is optional up to this point).
  6. Delete-branch value: flag if given, else `GET /repos/{o}/{r}` →
     `default_delete_branch_after_merge`.
  7. Unless `--yes`, ask `Merge #N with this message? [y/N]` on `/dev/tty`.
  8. `POST .../pulls/{n}/merge` with
     `{ Do: 'squash', MergeTitleField: subject, MergeMessageField: body, head_commit_id: pr.head.sha, delete_branch_after_merge }`.
     On a non-2xx, print the status and Forgejo's `message` verbatim, exit 1.
     On success, re-fetch the PR and print `merged as <merge_commit_sha>`.
- [ ] **Step 4:** run → PASS. Then `forge-merge --dry-run 223` from
  `~/projects/redextape` (PR #223 is merged, so expect the "not open" stop) and
  `node os/unraid/forgejo/forge-merge.mjs --dry-run <an open redextape PR>` →
  prints the message, or the "served wrapper differs" stop before Task 5 deploys.
- [ ] **Step 5: Commit** `feat(forgejo): add forge-merge`

### Task 5: Deploy script, CI, agent memory, and landing the dotfiles work

**Files:**
- Create: `os/unraid/forgejo/deploy.sh`
- Modify: `.forgejo/workflows/ci.yml` (dotfiles): in the `checks` job
  (`node:24-bookworm`), a step `node --test os/unraid/forgejo/tests/`
- Modify: `config/.claude/projects/-home-davey-projects-redextape/memory/forgejo-pr-title-limit.md`,
  `forgejo-pr-body-hard-wraps.md`, `forgejo-merge-message-template.md`, and the
  matching one-line entries in that directory's `MEMORY.md`
- Modify: `os/unraid/forgejo/README.md` (deploy section, and a Forgejo-upgrade
  checklist: open a PR's merge form and check the button still appears; the
  forms and selectors it relies on are listed in the spec's Constraints)

- [ ] **Step 1: `deploy.sh`** (`set -euo pipefail`, shellcheck clean):
  `rsync -rlt --chown=1000:1000 --itemize-changes` of `custom/` to
  `root@192.168.1.69:/mnt/user/appdata/forgejo/data/gitea/`, no `--delete`.
  If any changed path is under `templates/`: refuse to restart while
  `docker ps` on the NAS lists a container whose name contains
  `FORGEJO-ACTIONS-TASK` (print them and tell the user to rerun), otherwise
  `docker restart forgejo` and wait until `/api/healthz` reports `pass`. Print
  what changed and whether it restarted. `--dry-run` passes `-n` to rsync and
  never restarts.
- [ ] **Step 2:** `shellcheck os/unraid/forgejo/deploy.sh` → clean;
  `deploy.sh --dry-run` lists the two JS files and `footer.tmpl` as new and the
  CSS as unchanged.
- [ ] **Step 3: Memory.** Rewrite the three memory files to say: PR titles at
  most 65 characters (the subject is the title plus ` (#N)`, at most 72);
  descriptions stay one line per paragraph (unchanged rule); merge with
  `forge-merge <N>` (show the user the `--dry-run` output first, then
  `--yes`), never the plain merge button. Remove the "subjects run 180–250"
  guidance. Keep each file's front matter; update `modified`.
- [ ] **Step 4: Commit** `feat(forgejo): add deploy.sh and run the forgejo tests in CI`
  (and a separate `docs(claude): ...` commit for the memory files).
- [ ] **Step 5: Land.** `git -C ~/.dotfiles merge --ff-only forgejo-merge-wrap`
  (expected: fast-forward; the user's uncommitted files are not in this
  change. If it is not a fast-forward, stop and report), then
  `git -C ~/.dotfiles push origin main`. Re-stow the `home` package the way
  `install.sh` does; `readlink -f ~/.local/bin/forge-merge` → the dotfiles file.
- [ ] **Step 6: Deploy** with `deploy.sh`. Expected: restarted once (new
  template); `curl -s https://forge.daveynet.xyz/assets/js/wrap-commit.js | sha256sum`
  equals the local file's; the dotfiles CI run for the pushed commit passes.

### Task 6: redextape CI checks

**Files:**
- Create: `scripts/forge-commit-message.mjs`
- Create: `.forgejo/workflows/pr-title.yml`
- Create: `.forgejo/workflows/merge-message.yml`

**Interfaces:**
- Consumes: the served wrapper at `https://forge.daveynet.xyz/assets/js/wrap-commit.js`
  (downloaded to a temp file and imported; `buildMessage`, `columns`).
- Produces: `node scripts/forge-commit-message.mjs title` (reads
  `PR_TITLE`, `PR_NUMBER` from the environment; exit 1 with the column count
  when the subject is over 72 after stripping a leading `WIP:` or `[WIP]`) and
  `node scripts/forge-commit-message.mjs commits <before> <after>` (exit 1 on
  any mismatch, printing a unified diff per commit).

- [ ] **Step 1: The script.** `commits`: if `before` is all zeros or
  `git merge-base --is-ancestor before after` fails, print
  `forced or initial push; skipped` and exit 0. Else for each commit in
  `git rev-list --reverse before..after`: subject must end in `(#N)` (else fail
  `no (#N): <sha>`); fetch PR N from the API (no token: the repo is public);
  expected = `buildMessage(...).message`; actual = `git log -1 --format=%B <sha>`
  with the single trailing newline removed; compare exactly.
- [ ] **Step 2: Local proof.** `PR_TITLE='Short title' PR_NUMBER=224 node scripts/forge-commit-message.mjs title`
  → exit 0; a 70-character title → exit 1 naming 77 columns.
  `node scripts/forge-commit-message.mjs commits b93dd54~1 b93dd54` → exit 1
  (that commit predates wrapping; the diff shows the long lines), proving the
  check bites.
- [ ] **Step 3: Workflows.** Both `runs-on: docker`, container
  `node:26-bookworm`, checkout pinned to the SHA `ci.yml` uses.
  `pr-title.yml`: `on: pull_request: types: [opened, edited, reopened, synchronize]`,
  job `check`, no checkout needed beyond the script, env from
  `github.event.pull_request.title` / `.number`. `merge-message.yml`:
  `on: push: branches: [main]`, no `paths-ignore`,
  `concurrency: { group: merge-message-${{ github.sha }} }`, checkout with
  `fetch-depth: 0`, runs `commits ${{ github.event.before }} ${{ github.sha }}`.
  Each file's header comment says why it is separate from `ci.yml` (spec,
  "redextape" section).
- [ ] **Step 4:** Commit (pre-commit hooks pass)
  `ci: check PR titles and merged commit messages`

### Task 7: End-to-end proof on a throwaway repo

Uses the forge; needs the user for the button clicks. Nothing committed.

- [ ] **Step 1:** Create `davey/merge-wrap-test` (API, public, squash allowed),
  push `main` with one file, and two branches `a` and `b` with one commit each.
- [ ] **Step 2:** Open PRs from `a` and `b` with the same title and the same
  description: a fixture with a table, a fenced code block, a nested list, a
  `<details>` block, a 200-character paragraph and a long URL, sent with CRLF
  line endings.
- [ ] **Step 3: Button (user).** Ask the user to open the PR from `a`, click
  Merge, choose squash, click "Wrap to 72"; switch to merge-commit (the button
  disappears) and back to squash, click it again; then, without reloading, edit
  the description to add the sentence `Edited after opening.`, click "Wrap to
  72" again, confirm the sentence appears in the box, and merge. Then add the
  same sentence to PR `b`'s description through the API, so both PRs end with
  identical text.
- [ ] **Step 4: Cache.** Ask the user to confirm in the browser's network tab
  that `wrap-commit.js` was requested with a `?t=` query.
- [ ] **Step 5: Command.** `forge-merge --yes <PR b URL>`.
- [ ] **Step 6: Head moved.** Open a third PR `c`; run `forge-merge <PR c URL>`
  and, while it waits at the prompt, push a commit to `c`; answer `y`.
  Expected: refused, Forgejo's reason printed, exit 1.
- [ ] **Step 7: Compare.** The bodies of the two merge commits on the test
  repo's `main` are byte-identical, and equal `buildMessage` of PR `b`'s final
  title and description.
- [ ] **Step 8:** Ask the user before deleting `davey/merge-wrap-test`; delete
  it if they agree.

### Task 8: redextape docs, the PR, the required check, and the merge

**Files:**
- Modify: `docs/conventions.md` (the squash-merge section, lines 7–11 and the
  paragraph on the written body, ~53–62)

- [ ] **Step 1: Docs.** Merging is `forge-merge <N>` or the "Wrap to 72"
  button; PR titles at most 65 characters; descriptions are ordinary Markdown,
  one line per paragraph, never wrapped by hand; the two new workflows and what
  each guards. Keep the `SQUASH_TEMPLATE.md` paragraphs.
- [ ] **Step 2:** Commit `docs: merge with forge-merge or the wrap button`;
  push `commit-wrap`; open the PR with a title of at most 65 characters and a
  description (one line per paragraph) covering the spec's intent, the pieces,
  and the dotfiles commits by SHA.
- [ ] **Step 3:** `pr-title` runs and passes on the PR; read its status
  context name from `GET /repos/davey/redextape/commits/{head}/statuses`.
  Show the user the branch-protection change (add that context to
  `status_check_contexts`, keep everything else) and apply it after they agree:
  `PATCH /api/v1/repos/davey/redextape/branch_protections/main`. Read the rule
  back and confirm only the context list changed.
- [ ] **Step 4:** When `gate` is green, `forge-merge --dry-run <N>`, show the
  user, then `forge-merge --yes <N>`.
- [ ] **Step 5:** On `main`, `merge-message` runs for the merge commit and
  passes; `git log -1 --format=%B origin/main` has no line over 72 outside
  exempt lines.
- [ ] **Step 6:** Show the user proposed wording for their user-wide
  instructions (`~/.dotfiles/config/.claude/CLAUDE.md` and
  `config/codex/AGENTS.md`, both with uncommitted edits): PR titles at most 65
  characters; merge with `forge-merge`. Apply only if they ask.
