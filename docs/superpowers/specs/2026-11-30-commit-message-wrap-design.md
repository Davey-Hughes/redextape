# Squash commits with short titles and wrapped bodies: design

## Why

Squash merges on forge.daveynet.xyz put the PR title and the PR description into
the commit verbatim. On redextape that gives subjects of up to 260 characters
(228 of the 259 commits on `main` exceed 72) and bodies whose paragraphs are single
lines thousands of characters long, which reads badly in `git log`, `tig` and
every other terminal tool. The user wants commits in the conventional shape: a
short subject, a blank line, and a body wrapped at 72 columns, while the PR
description on the web page stays ordinary unwrapped Markdown.

Forgejo cannot do this on its own (no width setting, and the merge templates have
no wrap function), and hard-wrapping the description is not an option: Forgejo's
`ENABLE_HARD_LINE_BREAK_IN_COMMENTS` defaults to `true` on this instance, so a
wrapped description renders with a break at every line.

## Goals

- Every squash merge, on every repo on the forge, can produce a commit whose
  subject is the PR title plus ` (#N)` and whose body is the PR description
  wrapped at 72 columns.
- Two ways to merge, both producing byte-identical commit messages from the same
  PR: a terminal command (`forge-merge`) and a "Wrap to 72" button in the web
  merge form.
- One implementation of the wrapping rules, used by both.
- The Forgejo-side code, and the rest of the Forgejo stack's configuration, live
  in version control (`~/.dotfiles/os/unraid/forgejo/`).
- On redextape, CI rejects a PR title that would make the subject longer than 72
  columns, and flags after the fact any commit on `main` whose message is not
  what the wrapper produces.

## Non-goals

- Rewriting existing history. That is a later, separate task; its notes, and the
  user's rule that only messages that came from a PR description get rewritten,
  are in `~/.local/state/agents/redextape/history-rewrite/NOTES.md`.
- Shortening titles automatically. The tools refuse or warn; a person (or the
  agent that wrote the PR) writes the short title.
- Merge styles other than squash. Merge-commit, rebase and fast-forward merges
  keep Forgejo's behaviour.
- CI checks on repos other than redextape. They can copy redextape's later.

## Anti-goals

- The wrapper changing anything other than line breaks and whitespace. No
  re-styling of Markdown (no `*` to `_`, no escaping, no reordering).
- The button and the command drifting apart, so that the commit depends on which
  one was used.
- Breaking branch protection: merges still go through Forgejo's own checks
  (`ci / gate`, outdated branch, `apply_to_admins`); `force_merge` is never sent.
- `forge-merge` running code downloaded from the server.

## Constraints (verified 2026-11-30)

- Forgejo 16.0.2, Docker on Unraid (192.168.1.69, `ssh root@`), Compose Manager
  project at `/boot/config/plugins/compose.manager/projects/forgejo/`.
  `GITEA_CUSTOM=/data/gitea` = host `/mnt/user/appdata/forgejo/data/gitea`,
  files owned `1000:1000`. Custom themes already live in `public/assets/css/`.
  No `templates/` directory exists yet.
- `$GITEA_CUSTOM/public/assets/*` is served at `/assets/*` with
  `Cache-Control: private, max-age=21600` (6 hours). `templates/custom/footer.tmpl`
  is included on every page; templates load at startup (one container restart).
  No Content-Security-Policy header on normal pages.
- Checked against Forgejo 17.0.2 and the v18 development branch: the footer hook,
  `/assets`, the merge form, the squash prefill and the merge API are unchanged
  (the v17 switch to passing the message on stdin does not change the result).
- Merge form (Vue, `PullRequestMergeForm.vue`): `form.form-fetch-action` exists
  only after `.merge-button` is clicked; fields `input[name=merge_title_field]`,
  `textarea[name=merge_message_field]`; choosing a style rewrites both fields;
  fields are `v-model`, so set `.value` and dispatch an `input` event.
- Raw PR text in the page: description in `#issue-{ID}-raw.raw-content`
  (`textContent`, LF line endings); title in `#issue-title-editor input`
  (`data-old-title`), rendered for anyone who can edit the title, which includes
  anyone who can merge. The API does not accept the browser session, so the
  button cannot use it.
- Merge API: `POST /api/v1/repos/{owner}/{repo}/pulls/{n}/merge` with
  `Do: "squash"`, `MergeTitleField`, `MergeMessageField`, `head_commit_id`.
  Forgejo trims title and body and joins them with a blank line (title only when
  the body is empty). Git then applies its `whitespace` cleanup: trailing
  whitespace removed, runs of blank lines collapsed, leading and trailing blank
  lines removed; `#` lines kept. The web form behaves the same.
- Columns are counted in Unicode code points. redextape messages use characters
  such as `⏭` and `λ`.
- Forgejo adds no trailers when it creates a squash commit, whoever merges.
  `Co-authored-by:` lines appear only in the web form's prefill
  (`services/pull/pull.go`, `GetSquashMergeCommitMessages`), which the button
  replaces; `ADD_CO_COMMITTER_TRAILERS` was removed in Forgejo 15.
- The merge API deletes the head branch only when `delete_branch_after_merge` is
  sent as `true`; the web form's checkbox starts from the repo's
  `default_delete_branch_after_merge`.
- All 39 commits on redextape's `main` without a `(#N)` suffix date from
  2026-07-19 to 2026-08-07, before branch protection turned direct pushes off;
  every commit since is a squash merge with `(#N)`.

## Approaches

**Overall shape (decided in conversation).** Considered: only a terminal command
(the web button would still produce unwrapped commits); only a web button (agents
and scripts have no way to merge); changing `ENABLE_HARD_LINE_BREAK_IN_COMMENTS`
and wrapping descriptions by hand (instance-wide side effects on every comment,
and wrapped text is awkward to edit). Chosen: both a command and a button, sharing
one wrapper file. The button reads the title and description from the page rather
than trusting Forgejo's prefill, so a fix to forgejo/forgejo#15447 cannot change
its output.

**Wrapping rule (user picked A).**

- A. Only split lines longer than 72; never join lines. Keeps line breaks the
  author put in on purpose; idempotent; leaves a ragged right edge where the
  author used short lines. **Picked.**
- B. Rejoin each paragraph and refill to 72. Even edge, but destroys intentional
  breaks, which Forgejo renders.
- C. A Markdown formatter (prettier, remark). Robust parsing, but heavy in the
  browser and it restyles Markdown, which the anti-goals rule out.

**Scope (user's call):** all repos on the forge, so the wrapper, the button and
`forge-merge` live in `~/.dotfiles`; redextape gets the CI checks and its docs.

## The commit message

Given the PR number `N`, title `T` and description `D`:

- Subject: `T.trim() + " (#N)"`, same on every repo (each repo's
  `SQUASH_TEMPLATE.md` title is not consulted). Never wrapped or shortened. Over
  72 code points: `forge-merge` refuses; the button fills the fields anyway and
  shows a visible warning.
- Body: `wrap(D)`. Empty when `D` is empty or whitespace.
- The full message is the subject, a blank line and the body (subject alone when
  the body is empty), and is already in the form git's `whitespace` cleanup
  leaves it in, so the commit on `main` equals it byte for byte.

`wrap(D)`:

1. Normalise line endings (`\r\n` and `\r` to `\n`), strip trailing whitespace
   from every line, collapse runs of blank lines to one, trim leading and trailing
   blank lines, and remove the leading whitespace of the first kept line (Forgejo
   trims the whole body before git sees it). (This mirrors git's cleanup and
   Forgejo's trim, so the comparison in CI is exact.)
2. Leave these lines exactly as they are:
   - lines inside fenced code blocks (between ```` ``` ```` or `~~~` fences,
     fence lines included);
   - lines starting with four or more spaces or a tab that are not the
     continuation of a list item (indented code);
   - table rows (first non-space character `|`);
   - HTML lines (first non-space character `<`, which covers `<details>` and
     `<summary>`);
   - headings (`#` to `######` followed by a space);
   - link reference definitions (`[label]: url`).
3. Every other line longer than 72 code points is split at the last space at or
   before column 72 that is outside an inline code span; when there is none, at
   the last space at or before column 72 anywhere; when there is none, at the
   first space after it (a long URL or word stays whole on its own line). Repeat
   on the remainder. A code span is a run of N backticks up to the next run of
   exactly N; an unmatched run is literal text. A span is kept whole when it
   fits on a line, and one too long for a line is split like any other text, so
   that wrapping stays idempotent.
4. Continuation lines keep the line's structure: a list item (`- `, `* `, `+ `,
   `1. `, `1) `) continues indented by the marker's width; a block quote continues
   with the same `> ` prefix; both combine for a list inside a quote. A plain
   line that was itself indented keeps that indentation.
5. Lines are never joined. `wrap(wrap(x)) === wrap(x)`.

## The pieces

### Wrapper: `os/unraid/forgejo/custom/public/assets/js/wrap-commit.js`

A dependency-free ES module that runs unchanged in the browser and in Node 24.
Exports the width, `wrap(text)`, and a function that builds
`{ subject, body, message, subjectTooLong }` from `{ number, title,
description }`. It is the only place the rules exist.

### Button: `custom/templates/custom/footer.tmpl` + `custom/public/assets/js/merge-wrap-button.js`

- `footer.tmpl` adds one `<script type="module">` for `merge-wrap-button.js`.
  It loads on every page, so the script returns immediately unless the page has
  the merge form's page data (`window.config.pageData.pullRequestMergeForm`).
- When the merge form is open and the squash style is selected, a "Wrap to 72"
  button appears next to the message box. Clicking it reads the title and the
  raw description from the page at that moment (they change when the PR is
  edited), builds the message with the wrapper, writes the subject and body into
  the two fields and dispatches `input` events. When the subject is over 72 it
  shows a warning beside the button.
- It must always use the currently deployed wrapper, despite the 6-hour cache on
  `/assets`: it imports `wrap-commit.js` with a cache-busting query (for example
  the time of the click) rather than a static import.
- Forgejo upgrades: after each upgrade, check the button still attaches; the
  redextape post-merge check catches it if it silently stops working.

### Command: `home/.local/bin/forge-merge`

A Node script (stowed to `~/.local/bin` on every machine) that imports the
wrapper from its real path in the dotfiles checkout.

- Usage: `forge-merge <N>` inside a checkout (owner and repo from the `origin`
  remote; `git.daveynet.xyz` SSH remotes map to `https://forge.daveynet.xyz`), or
  `forge-merge <PR URL>`. Flags: `--dry-run` (print the message, merge nothing),
  `--yes` (skip the confirmation, for agents that have already shown the message).
- Token: `FORGEJO_TOKEN`, else the forge.daveynet.xyz login in
  `~/.config/tea/config.yml`.
- Steps: fetch the PR (title, body, head SHA, state); stop if it is not open or
  not a squash-capable PR; compare the SHA-256 of the local `wrap-commit.js` with
  the copy served at `/assets/js/wrap-commit.js` and stop with "run deploy.sh" if
  they differ; build the message; refuse if the subject is over 72; print the
  message; ask y/N; `POST .../merge` with `Do: "squash"`, the subject, the body
  and `head_commit_id`; report Forgejo's error text verbatim when it refuses
  (failed checks, outdated branch, head moved).
- Branch deletion matches the web form's default: it sends
  `delete_branch_after_merge` set to the repo's
  `default_delete_branch_after_merge`. `--delete-branch` and `--keep-branch`
  override it. (Builder's call, from the review.)

### Dotfiles layout and deploy: `os/unraid/forgejo/`

- `custom/` mirrors `$GITEA_CUSTOM` for the files we own: the two JS files,
  `templates/custom/footer.tmpl`, and the existing theme CSS from
  `public/assets/css/` (18 files, 372 KB, imported as they are on the server).
- The stack's configuration, copied from the NAS as it is now: `compose.yaml`,
  `compose.override.yaml`, `build_tokyonight.py`, `patch_themes.py`,
  `theme-preview.html`, the runner's `config.yml`, and an `.env.example` with
  the variable names and no values. Never `.env`, `app.ini`, or any `.bak`.
  Each file is checked for secrets before it is committed.
- `deploy.sh`: `rsync` of `custom/` to the NAS over SSH, owned `1000:1000`,
  without `--delete` (Forgejo writes other files under the custom directory); it
  restarts the `forgejo` container only when a template changed, and says so.
  Compose files are not deployed by the script; `README.md` says how to apply them
  through Compose Manager.
- Tests: `node --test` for the wrapper and the pure parts of `forge-merge`, added
  to the dotfiles CI's existing `node:24-bookworm` job.
- Dotfiles commits go straight to `main` (its history has no PR merges), with
  the user's uncommitted files left untouched; the work happens in a separate
  worktree.

### redextape: the PR on branch `commit-wrap`

- `.forgejo/workflows/pr-title.yml`: runs on `pull_request` `opened`, `edited`,
  `reopened`, `synchronize`. Fails when `title + " (#N)"` is over 72 code points,
  measured with the wrapper served by the forge, after stripping Forgejo's draft
  prefixes (`WIP:`, `[WIP]`). A separate workflow file because `ci.yml`
  deliberately ignores `edited` (a description edit must not re-run the whole
  tier or reset `gate`). Made a required check through branch protection after
  its first run reports its context name.
- `.forgejo/workflows/merge-message.yml`: runs on every push to `main` (no
  `paths-ignore`, its own concurrency group, so it never cancels `ci.yml`). For
  each commit in the push, finds the PR from the `(#N)` suffix, rebuilds the
  message from the PR's title and description with the served wrapper, and fails
  if the commit differs, printing the diff. It cannot block a merge; a red mark on
  `main` is the signal. A commit without `(#N)` fails too, since direct pushes are
  off and such a commit means something bypassed the merge path. A forced push
  (the event's `before` is not an ancestor of `after`; Forgejo's push payload has
  no `forced` field), as the planned history rewrite will be, is skipped
  with a notice, since its range is not a set of new merges. (Builder's calls,
  from the review.)
- `docs/conventions.md`: the merge section says to merge with `forge-merge N` or
  the button, that PR titles are at most 65 characters so the subject fits, and
  that descriptions are ordinary Markdown not wrapped by hand. The parts about
  `SQUASH_TEMPLATE.md` stay accurate and stay.
- Agents learn how to write PRs from redextape's Claude memory in
  `~/.dotfiles/config/.claude/projects/-home-davey-projects-redextape/memory/`:
  `forgejo-pr-title-limit.md` and `forgejo-pr-body-hard-wraps.md` currently say
  subjects run 180 to 250 characters, and `forgejo-merge-message-template.md`
  describes the merge path. They change (in the dotfiles commit) to the 65-character
  title limit and merging with `forge-merge`. The user-wide agent instructions
  (`config/.claude/CLAUDE.md`, `config/codex/AGENTS.md`) get the same two rules for
  every repo, but those files have the user's uncommitted edits, so the wording is
  proposed to the user rather than committed.
- This PR is itself merged with `forge-merge`, and its title is at most 65
  characters.

## Verification

- Wrapper tests: each exempt construct, list and quote continuations, a word
  longer than 72, CRLF input, blank-line runs, empty input, idempotence.
- A corpus run (not committed): wrap all 259 redextape commit bodies and every
  open PR description; no line over 72 except exempt lines and single long words,
  and wrapping again changes nothing.
- End to end on a throwaway repo on the forge, deleted afterwards: two PRs with
  the same title and description (Markdown with a table, a code block, a list, a
  long URL and CRLF line endings from the browser), one merged with the button and
  one with `forge-merge`; the two commit bodies are identical and equal to
  `forge-merge --dry-run`'s output.
- A PR with a failing or pending `gate` is refused by `forge-merge` with
  Forgejo's message.
- After deploy, a hard reload is not needed for the button to pick up a changed
  wrapper.

## Left to the builder

- Function names and file structure inside the JS files.
- Exactly where the button sits and how the warning looks.
- How to avoid continuation lines that start with a Markdown block marker
  (`- `, `1. `, `#`, `>`) after a split, if at all.
- The exact branch-protection API call and the required context's name.
