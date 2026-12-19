---
name: catch-up
description: Catch up on an old thread when the user says "catch up" or "catch me up". Checks latest origin and live GitHub, drops obsolete work or rebases/verifies still-needed work, and gives a short ELI5 recap.
---

# Catch up

Get the user back into flow on an old thread with minimal cognitive load, or
clear it out if the work is no longer needed.

## Authority and guardrails

A "catch up" request authorizes closing/updating this thread's own PRs and
obsolete issues, rebasing and updating this task's own branch with
`--force-with-lease` against the recorded pre-rebase head SHA, cleaning up
task-started resources, and settling the thread when a clean DROP succeeds.
It never authorizes merging, closing someone else's PR, force-pushing shared or
default branches, deleting branches/worktrees that fail AGENTS.md cleanup
checks, or discarding uncommitted user work. If evidence is borderline, choose
CONTINUE or ask via the harness question tool with a recommendation first.

## 1. Check if the work is still needed

Fetch latest `origin` and verify against live GitHub and the current default
branch:

- Was our PR already merged or closed?
- Does the problem still exist on the default branch (not fixed, removed, or
  obsoleted by newer architecture)?
- Is another person or PR already further along (merged fix or further-along
  open PR)?
- Is it still significant enough to deserve the user's attention?

Choose **DROP** only when the evidence is clear. Choose **CONTINUE** when the
work is still needed or when dropping is a borderline call.

## 2A. DROP — close, clean up, settle

1. **Close:** Close this thread's own open PR(s) and obsolete issues we opened,
   with a one-line reason. Never close a teammate's PR. If closing in favor of
   someone else's open PR, leave the shared issue open for their PR to close.
2. **Clean up:** Stop task-started processes/resources strictly by recorded
   handle (task ID, PID after checking its command line, DB/branch name) — never
   by port, process name, or pattern. Leave shared data, unhandled items, and
   user-owned dirty worktree files untouched and note them. Follow AGENTS.md for
   any branch/worktree cleanup (never remove the current worktree; confirm
   content is on `main` before deleting branches). In T3 Code, call
   `unwatch_pull_request` if watching.
3. **Settle:** If every close and cleanup succeeded, call
   `t3_thread_organize` with `action: "settle"` as the last tool call, then post
   a brief receipt. On any failure, report the blocker and leave the thread
   unsettled.

## 2B. CONTINUE — modernize and ELI5

1. **Modernize:**
    - Check base-branch changes since divergence for conceptual conflicts
      (changed APIs, invariants, deleted/moved paths) — a clean rebase does not
      prove the implementation still fits.
    - If the goal still holds but the implementation no longer fits, stop before
      pushing and note the smallest credible rewrite in the ELI5.
    - Otherwise rebase onto the freshly fetched base (use a disposable worktree
      if the active checkout has uncommitted user edits; never touch dirty
      edits), verify intent with `git range-diff`, run focused checks for the
      touched area, and update this thread's branch/PR with
      `git push --force-with-lease=<branch>:<pre-rebase-sha>` only.
    - With no PR yet, rebase a clean local branch onto the latest base and leave
      dirty edits untouched.
2. **ELI5:** Leave the thread unsettled and summarize in plain English so the
   user can scan it in 15 seconds (no commit logs or diff play-by-play):
    - **What this is:** one sentence on the problem and why it still matters.
    - **Where it's at:** PR/issue link, what's built, rebase/rework status, and
      live CI/review state.
    - **What's left:** 1–3 bullets on actual blockers or remaining work.
    - **Next step:** one concrete action or single decision, recommendation
      first.
