---
name: ship-change
description: Deliver a finished change as a pull request — branch/worktree setup, checks, commit, local council review, push, PR, checks follow-up, and branch/worktree cleanup; squash merge only when the user explicitly asks to merge. Use when the user says "$ship-change", "commit", "push", "push and babysit", "babysit the PR/pr", "open a PR", "create a PR and babysit", "review push and merge if mergeable", "merge"/"merge it", "squash & merge your PR", "rebase", or asks to clean up/remove stale branches or worktrees. "$ship-change", "open a PR", "push", "babysit", and green checks do not authorize merging. Read-only status requests — "give me the git state", "what's still needed", "is this branch merged", "list stale branches" — report and stop, never delete. Follows the current project AGENTS.md and README.md.
---

# Ship change

This repository lands work through short-lived branches and squash-merged pull
requests, with a local council review before push, the `Web checks` GitHub
Actions workflow, and Vercel checks for the web/backend on every PR. `origin`
has two push URLs (GitHub and Tangled), so one push updates both. Native
desktop installers are built by the `Desktop installers` GitHub Actions
workflow (draft GitHub releases on `desktop-v*` tags); auto-update
and code signing are not set up yet. Follow project `AGENTS.md` and `README.md`
for branch rules, checks, worktree setup, and cleanup constraints.

## 1. Preflight

Check the current branch/worktree and report it. A linked worktree is the
checkout for this change. If an unrelated checkout has uncommitted changes,
report instead of carrying them into the PR. Branch from `origin/main` unless
the work depends on current local state, per the AGENTS.md Git section (state
the base in the workspace line). For a fresh worktree follow README "Setup"
(`bun install --frozen-lockfile`, copy `.env.local` from the primary checkout;
never copy `node_modules`). For desktop work, also build `desktop/.env` with
`./desktop/scripts/sync-env.sh` and never copy `desktop/target/`.

## 2. Checks

For changes outside `desktop/`, run `bun run lint`, `bun run typecheck`,
`bun run format:check`, `bun run test`, `bun run test:edge`, and
`bun run test:nuxt`; report actual results. For changes
under `desktop/` (or touching both surfaces), also run from `desktop/`:
`cargo fmt --check`, `cargo clippy --all-targets -- -D warnings`, and
`cargo test`; Bun checks do not cover Rust. A failure in untouched pre-existing
code may be reported as pre-existing instead of fixing unrelated files as part
of this change. Prove
behavior directly (repro before/after, running the app, focused test); delete
temporary repro tests unless they clear the repo's testing bar, and keep a
permanent test only when it guards a realistic regression. Never add tests or
helpers just to chase nits or raise scores. For UI changes, when screenshots or
visual verification are requested, verify the affected surfaces per AGENTS.md
and attach before/after screenshots with viewports/window sizes and surfaces
named; otherwise state what was not verified.

## 3. Commit

- Subject: `type(scope): summary`, imperative, 72 characters or less. Scopes
  include `inventory`, `sales`, `preorder`, `mobile`, `desktop`, `auth`,
  `renovate`, `docs`, `agent`.
- Body only for the reason, tradeoff, or verification notes; no co-author or
  "generated with" trailers.
- Commit the whole reviewed change. Commit by default when the user asked for
  the change; push, PR, and merge require explicit requests.

## 4. Local council review

Run once per branch before the first push, using `council` review mode on the
committed branch diff `origin/main...HEAD` with one paragraph of intent and
checks already run. Review mode itself is read-only; `ship-change` owns applying
the in-scope fixes below after it reports. Commit work first; do not point
reviewers at untracked files. Skip only for commit-only requests or an explicit
user skip.

- If the panel cannot launch at all (provider unavailable, quota, auth), report
  which members failed and ask whether to ship without review; record the
  council as not run in the final report.
- Apply in-scope fixes only: defects and regressions in lines this change
  touches, plus stale references this change makes incorrect (e.g. another file
  quoting an old model roster, step number, or command). Do not implement
  features, refactors, file moves, or UX additions from panel feedback; list
  them as follow-ups.
- Wait for the panel to finish the round before editing; verify findings
  against current code as results arrive. Stop early when only out-of-scope/nit
  notes remain; do not run another round just to chase a higher score. If review
  fixes grow this branch's diff meaningfully, stop and check with the user.
- Re-run checks after fixes and commit them. Amend if unpushed and the fix
  belongs in the existing commit; otherwise add `fix: address local review`. Run
  another round only when fixes change behavior enough to warrant it, within
  council's three-round cap.
- Report merged verdict, score table, findings applied, and skipped findings
  with one-line reasons. Do not add council results to the PR description.

## 5. Push and PR

Push with `git push -u origin <branch>`. Open a real PR, not a draft. With
`pull_request_*` tools, use `pull_request_create` (base `main`) and let it link
the PR; otherwise use `gh pr create --base main --title "<subject>" --body
"<body>"` and `link_pull_request` with the full URL.

PR body:

```md
## What changed

- <one line per behavior change>

## Verification

- `bun run lint`, `bun run typecheck`, `bun run format:check`, `bun run test` —
  pass, or note any pre-existing failure in untouched code explicitly.
- If `desktop/` changed: `cargo fmt --check`,
  `cargo clippy --all-targets -- -D warnings`, `cargo test` — pass, or note
  pre-existing failures explicitly.
- Proof: <repro before/after, scenario run, or focused test; add
  "Tests kept: none" when no permanent test is warranted>
- <surfaces checked, viewport/window sizes, and before/after screenshots when
  visual verification was in scope or requested; or state what was not
  verified>
```

When asked to babysit or merge, arm `watch_pull_request` and wait for its wake
instead of polling. Read failing checks with `ci_logs` and re-run them with
`ci_rerun` when available; otherwise use `gh`. Babysitting covers checks only:
when checks are green, report the PR URL and status and stop, unless the user's
request explicitly asked for a merge (then continue with §7). Do not merge
unless the user's request explicitly asked for a merge.

### Rebasing

When asked to rebase: `git fetch origin`, rebase onto `origin/main`, resolve
conflicts, rerun the §2 checks, and update the commit. Do not force-push on your
own; if the branch is already pushed and rewriting history requires a force
push, ask the user first.

## 6. Post-PR follow-up

The owner communicates in the T3 thread, not PR comments; owner-facing updates
always go there. Do not wait for human review or an automated review bot; wait
only for PR checks before calling the PR ready. Treat bot or outside-review
comments as advisory and verify each finding against current code first. Fix
only defects and regressions in lines this PR changes; keep features,
refactors, file moves, and UX additions as follow-ups in the final report.
After fixes, rerun checks and push; when a finding came from a PR comment
thread, reply in that thread with `pull_request_respond` when available.

## 7. Merge and cleanup

Merge only when the user's request explicitly asks for a merge (e.g. "merge",
"merge it", "merge if mergeable", "squash & merge"); a plain "$ship-change",
"open a PR", "push", or "babysit" request stops after reporting green checks
and does not authorize merging. Use squash (`pull_request_merge` when
available, else `gh pr merge <number> --squash`). After merge, delete the
remote branch (`git push origin --delete <branch>`) unless GitHub already
removed it.

Do not remove the worktree from this thread; T3's worktree cleanup owns merged
worktrees. Active sessions and shared worktrees are skipped; branches and
history are kept. From
a linked worktree do not switch to `main`, delete your current branch, or remove
your own worktree; report its path, branch, and merge commit for the parent or
primary checkout. Never force-remove. From the primary checkout, first run
`git status --short`; if it is dirty, report and stop instead of switching.
After confirming the PR is `MERGED` and its head SHA equals
`git rev-parse <branch>`: `git switch main`, `git pull --ff-only`,
`git branch -D <branch>`, `git fetch --prune`. You may also remove other clean
worktrees whose branch is verified merged (same PR/ancestor check), or report
the commands for a linked worktree.

### Status-only and cleanup requests

For a status-only request ("give me the git state", "what's still needed",
"is this branch merged", "list stale branches"): list branches
(`git branch -vv`), worktrees (`git worktree list`), stashes (`git stash
list`), and open PRs, then report and stop. Delete nothing unless the user
explicitly asks to clean up or remove branches/worktrees.

When cleanup is requested: before deleting a branch, verify its PR is `MERGED`
and `headRefOid` equals `git rev-parse <branch>`; anything newer is post-merge
work, so report it instead of deleting. Without a PR, use `git merge-base
--is-ancestor` and ask before deleting a squash merge. `git branch -D` is
allowed only for a PR-verified squash-merged branch, or for a clean throwaway
`ui-options` variant branch explicitly recorded from step 3 (`ui-option/<topic>-<n>`)
after the user picked a variant (the explicit exception in AGENTS.md; verify
only comparison commits via `git log origin/main..<branch>`, record branch
name/SHA, and never delete the chosen, unrecorded, dirty, or unexpected
variant). Never remove the worktree the thread is running in; T3 cleanup owns
merged worktrees. Report unmerged branches, dirty
worktrees, and stashes before deleting anything. From the primary checkout,
delete clean merged branches and clean worktrees whose branch is verified merged
(same PR/ancestor check) without extra confirmation; ask about the rest. From a
linked worktree, report the `git worktree remove` and `git branch -D` commands
for the primary instead of running them. Never force-remove a worktree.

Report the PR URL and merge commit SHA. When deploy is automatic for the
web/backend, say the deploy is running; do not claim production works without
checking it. Native desktop installers are built by the `Desktop installers`
workflow (see `desktop/README.md#packaging-and-installers`); auto-update and
code signing are not set up yet.
