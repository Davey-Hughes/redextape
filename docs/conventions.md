# Conventions

How a change gets onto `main`.

`main` is linear, with no merge commits. Every commit on it is an atomic unit that builds and passes
the gate on its own. Work happens on a feature branch, and the branch lands as one squashed commit
through a pull request.

## Merging a pull request

1. Push the branch and open a PR at forge.daveynet.xyz:

       git push -u origin my-branch

2. Once CI is green, squash-merge it:

       forge-merge <N>

`forge-merge` shows the commit message it will write and asks before merging.

| Flag | What it does |
|---|---|
| `--dry-run` | stops after showing the message |
| `--yes` | skips the question |
| `--delete-branch`, `--keep-branch` | overrides the repository's default, which deletes the branch |

The web UI works too. Press **Wrap to 72** in the squash merge form before you merge.

If `main` has moved, rebase the branch onto `origin/main`. Never merge `main` in.

## Titles and descriptions

A squash commit's message is the PR's title and description.

- **A title is at most 65 characters** (64 from PR #1000). The commit's subject is the title plus
  ` (#N)`, it has to fit in 72 columns, and nothing wraps or shortens it at merge time.
- **A description is ordinary Markdown, one line per paragraph.** Forgejo shows a single newline as a
  line break, so a hand-wrapped description reads badly on the PR page. `forge-merge` and the
  **Wrap to 72** button do the wrapping.

Write the description for someone reading `git log`:

- Lead with what changes for users or maintainers, and why it matters.
- Keep the constraints, design decisions, compatibility or migration notes, and details of regressions
  the change fixes.
- Mention validation when it adds useful evidence, such as the edge case a test covers or the measured
  impact of a performance change. Say when a material case was not tested.
- Leave routine test output in CI. Put review checklists, review-round notes, branch commit lists and
  screenshots for reviewers in PR comments.
- Put longer rationale or measurements in the relevant docs, and link them.

Read it once before merging, and take out anything that only made sense while reviewing the PR.

## CI on a PR

CI runs against the PR's head when a PR is opened, reopened or pushed to.
[Development](development.md#ci) lists the jobs.

- **A draft gets `rust-scoped`** in place of the full Rust jobs. It covers the whole branch diff,
  and it gates nothing. `gate` stays red until the PR leaves draft and a push, or a close and reopen,
  runs the full jobs.
- **A PR into `main` that changes only `docs/`** skips the Rust and web jobs, and `gate` passes
  without them, draft or not.
- **Editing a title or description, or changing the base branch,** starts only `pr-title`. The comment
  guard judges what the branch adds to its base, so a PR moved onto `main` needs a push, or a close and
  reopen, before its gate covers the new base.

## What protects `main`

Branch protection:

- Direct pushes are off, so a PR is the only way in.
- `ci / gate (pull_request)` and `pr-title / check (pull_request)` are required. Don't require
  `rust`, `rust-coverage`, `rust-slow`, `rust-llvm` or `rust-browser` directly: Forgejo lets a skipped
  job satisfy a required check, and `gate` doesn't.
- `block_on_outdated_branch` is on, so a PR that was green against an older `main` can't merge.
- `apply_to_admins` is on, so the rules bind the repository's owner too.

The squashed commit itself is never tested before it exists. These rules close the two ways that
matters: a red head and a stale base.

Three layers keep `main` linear, and none relies on the others:

- `scripts/setup-dev.sh` sets `merge.ff = only` and `pull.ff = only`, so a local merge that isn't a
  fast-forward fails. This is a convenience and binds nobody.
- The remote allows only squash and fast-forward merges.
- CI's `linear-history` job rejects a merge commit on `main` however it arrived, unless the push
  changed only `docs/`, which starts no CI run.

## The commit message

Forgejo writes a description into the commit unwrapped. The forge serves a wrapper,
`/assets/js/wrap-commit.js`, that wraps the body at 72 columns and leaves the subject alone.
`forge-merge` and the web button both use it.

Two workflows guard the message:

- `pr-title.yml` fails when the title plus ` (#N)` is over 72 columns. It's separate from `ci.yml` so
  that editing a description can't reset `gate`.
- `merge-message.yml` runs after every push to `main`. It rebuilds each new commit's message from its
  PR and fails on any difference, and on a commit with no `(#N)`. It can't block a merge: a red mark on
  `main` is the signal. It skips a forced push, and fails in a shallow clone as a check that could not
  run.

The templates are in `.forgejo/default_merge_message/`. `SQUASH_TEMPLATE.md` stops at its first line,
and **the blank line after it must stay**:

- Forgejo already fills the squash box with the PR description, so a template body that names it writes
  it twice.
- With no second line at all, Forgejo falls back to its default body, which adds a `Reviewed-on:`
  trailer.

A branch's own commit messages aren't part of the squashed commit. They stay on the PR page and under
`refs/pull/N/head`, on the forge only, so anything worth keeping belongs in the description.
