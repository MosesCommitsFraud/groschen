# Groschen

Read `docs/PLAN.md` first: what is being built, milestones, what is allowed without asking. Milestones in order, tick off finished items, keep the plan up to date when things change.

## Language
- The interface of the apps is German. Everything in the repo and on GitHub is English: commit messages, titles and descriptions of pull requests, branch names, code comments, names in the CI, release notes.
- Every document exists twice: `NAME.md` in English, `NAME.de.md` in German. Change both in the same pull request. If they differ, the English one applies. This file exists in English only.
- Talk to the user in the language they write in.

## Git
- One branch with a worktree per topic, pull request to `main`, merge it yourself as soon as the CI is green. Then delete branch and worktree. Push regularly.
- No Claude lines: no `Co-Authored-By`, no “Generated with”. Commits with the noreply address from the local Git configuration.
- Raise the version with every new state.
- The repo is public. No real receipts, company names, addresses, credentials. Local things belong in `*.local.md`, `.env*` or `testbelege/`.
- No names of other projects of our own or of companies in code, texts, commits and pull requests. Code taken over is renamed completely. Where it comes from is noted in `NOTIZEN.local.md`.
- Server image and Windows installer may be published, the installer as a full release on GitHub. TestFlight and App Store may not.
- Never rewrite the history of `main` without asking.

## Disk space
- All worktrees build into the same folder: set `CARGO_TARGET_DIR` to `target` in the main checkout.
- Before every milestone and after big builds, check `df -h /` and `du -sh target`. More than 10 GB or less than 20 GB free: `cargo clean`, in this project only.
- Dev profile with `debug = "line-tables-only"`, dependencies without debug info.

## Windows first
- Every pull request builds and tests on `windows-latest` and stores screenshots of the app as an artifact. Look at them before an interface counts as done.
- What the CI cannot show (Windows Hello, dragging from Outlook, microphone) goes into `docs/WINDOWS-TEST.md` and `docs/WINDOWS-TEST.de.md`.

## Interface
- German. Text only where it is needed. Phosphor icons, never Lucide. No sparkle symbols for AI.
- Look at it in the simulator or in the running app, light and dark.
- The icon is the row of coins in `assets/`. Do not change shape or colors without asking.
- Flat and calm: no decorative gradients, no gloss, no illustrations.
