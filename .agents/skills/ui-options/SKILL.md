---
name: ui-options
description: Compare layout or interaction alternatives with real data — seed demo data, implement two to four variants in isolation, optionally capture phone/tablet screenshots for web or window-size screenshots for native desktop when screenshots or visual verification are requested, and present a pick-one comparison with a recommendation. Use when the user asks for UI options/alternatives, says "make an alternate version", "I want to compare these two options", "Plan ways to display…", "Find multiple ways, implement them, make screenshots and show them to me", or "show me ways to display or design X". Always use this skill for UI layout/interaction variants, screenshot comparisons, or alternate-version requests instead of council plan mode.
---

# UI options

Use when a layout or interaction decision is open, not for a single requested
fix. The goal is a decision the operator can make from screenshots or clear
code-level tradeoffs.

1. **Frame the options.** Name the target surface (Nuxt web or native
   `desktop/`) and its rules (`AGENTS.md` for web, `desktop/AGENTS.md` for
   native). Write two to four distinct approaches, each with a one-line
   tradeoff: density, reachability, extra taps/clicks, horizontal scroll, or
   discoverability. Name the data and states the comparison needs: many rows,
   long names, zero and low stock, several sales, an active preorder form. Do
   not write production code before the options are framed.
2. **Seed real-looking data.** Confirm `.env.local` targets the dev deployment
   (never production) per AGENTS.md; seeding requires
   `ENABLE_DEV_TOOLS=true` on that deployment. Run `bun run seed:dev:reset`
   (this resets prior demo rows and recreates the dev operator plus `[demo] `
   rows, `dev-seed-` checkout ids, and the `dev-demo` form slug). If more rows
   are needed, extend `convex/devSeed.ts` on the throwaway branch. Never
   hand-insert rows in production or shape data only for the screenshot.
3. **Implement each variant in isolation.** Use one branch/worktree per variant
   named deterministically (e.g. `ui-option/<topic>-1`, `...-2`), or a single
   throwaway branch with a dev-only switch; never leave alternative code on
   `main`. Record the exact variant branch/worktree names created for this
   comparison. Set up each fresh worktree per README Setup: run
   `bun install --frozen-lockfile`, copy only `.env.local` from the primary
   checkout, and never copy `node_modules`. For native `desktop/` variants,
   also build `desktop/.env` with `./desktop/scripts/sync-env.sh` and never copy
   `desktop/target/`. Shared helpers may move, but variants stay separate.
4. **Verify and capture when requested.** Only when the request explicitly asks
   for screenshots, visual verification, or a named page, verify each variant
   on the chosen surface:
    - **Nuxt web:** start the app per README Setup if needed (`bunx convex dev`
      in its own terminal, `bun run dev` on port 3001), open it with the T3
      preview tools per the browser guidance, and check each variant at 390×844
      (phone) and 1024×768 (tablet) including overflow, tap targets, empty
      state, and loading state.
    - **Native desktop:** launch `cargo run` from `desktop/` (see
      `desktop/README.md`) and check the affected pages at the relevant desktop
      window sizes, including empty, loading, error, and disabled states and
      button/touch-target sizing per `desktop/AGENTS.md`. The native app has no
      browser surface.

    Capture one screenshot per variant on the same data and viewport/window size
    (crop/resize with `magick` when available). For native desktop variants,
    capture the app window with the host's screenshot tool using a
    non-interactive command (on this Linux/Wayland host, `grim <path>` captures
    the full output; crop with `magick`; avoid interactive `slurp` selection,
    which blocks an agent run). Adapt to the local compositor and do not use
    browser preview tools for native work. If this host cannot capture, say so
    and ask via the harness question tool for the shot; never describe a
    screenshot you did not take. If no screenshots were taken, state that. Stop
    any dev server or app process you started when finished unless the user
    asked to leave it running.

5. **Present the comparison.** Render inline HTML with `html_preview`, then
   `html_render`: one section per variant with its screenshot (or state that no
   screenshots were taken), one-line tradeoff, and cost in extra taps, code, or
   accessibility risk. End with one recommendation and ask with the harness
   question tool which to adopt.
6. **After the pick.** Keep only the chosen variant branch/worktree and exclude
   it explicitly from cleanup. If variants shared one throwaway branch, remove
   unchosen variant code and the dev-only switch before adopting, and verify
   only the chosen variant remains. Only the exact recorded variant branches and
   worktrees from step 3 (matching the recorded `ui-option/<topic>-<n>` names)
   are eligible for automatic cleanup; any other branch needs confirmation.
   Before deleting each eligible variant, verify it is clean
   (`git status --short`), verify no other checkout uses its branch
   (`git worktree list`), and verify `git log origin/main..<branch>` contains
   only commits created for this comparison; record each branch name and SHA,
   and if anything is dirty or unexpected, keep it and report instead. After
   the pick, clean recorded variant branches are explicitly exempted from the
   merged-only rule in AGENTS.md: remove their worktrees with non-force
   `git worktree remove` (report failures), then delete the branches with
   `git branch -D`. Never remove the worktree the thread is running in. If the
   user asks to adopt or ship the chosen variant, commit or stash chosen
   uncommitted edits, rebase onto `origin/main`, and resolve conflicts;
   otherwise stop after cleanup and report the kept branch/worktree. For a
   stash, use `git stash push -m chosen-variant`, find it with `git stash list`,
   and restore that exact entry with `git stash pop stash@{n}` after rebasing,
   resolving any conflicts first. Run checks when continuing; stop unless the
   user asked to push, then continue with `ship-change`.
