Implement task $ARGUMENTS from docs/PLAN.md.

1. Read CLAUDE.md, the task entry, and each spec section it cites in docs/SPEC.md. Confirm every dependency task appears in docs/PROGRESS.md. Check that each line of the task's Done when can be met as written. If one cannot, stop and write docs/QUESTIONS.md before any code.
2. State the files you will create or change and the tests you will write, with each file's current line count. Plan where new code goes so that no file passes 500 lines and no file already over it grows.
3. Write the failing tests first. Run them and quote the failing output before you implement. If you wrote code first, say so in the PROGRESS line.
4. Implement. While iterating, work on the touched crate only: `cargo fmt --all`, `cargo clippy -p <crate> --all-targets -- -D warnings`, `cargo test -p <crate>`. Run the full `cargo xtask check` once at the end, and again only if code changed after it.
5. For each line of the task's Done when, quote the command output that proves it. Quote the default-case result of any proptest. A longer run (more cases) is optional: run it in the background with a 10 minute limit and do not wait on it.
6. Append the line to docs/PROGRESS.md last, right before committing, so parallel sessions do not conflict. Commit by naming paths (`git add <paths>`), never `git add -A` or `git add .`. Never commit `.claude/settings.local.json`. Commit as `T-xxx: title`, push to origin, and stop. Report what changed, the evidence, and any open questions.

Working rules
- Edit source with the Edit tool. Do not use sed, perl, or python heredocs on source files.
- Never run a command that can wait for stdin. Put a time limit on every test run (3 minutes for a single crate's tests; the full check may take longer).
- One session at a time per checkout. If another cargo build is running here, wait for it to finish. Never set `CARGO_TARGET_DIR`: a new target folder is a cold build of about 15 minutes.
- Keep cargo runs cheap. No workspace-wide build, test or clippy outside the final full check. Do not repeat a build to read its output again: log it to a file and read the file. Run long commands in the background and do other work meanwhile. Pass fmt and clippy on the touched crates before the full check; if one test fails in it, rerun that test alone, and the full check only if code changed.
- When other sessions work in other worktrees, start the full check only when no other `cargo xtask` is running: timing budgets fail under load.
- Never change `RUSTFLAGS`, `build.rustflags` or `--cap-lints`, and never run `cargo clean`. Each forces a rebuild of the workspace or of every dependency. If unfinished code fails on warnings, add a temporary `#[allow(...)]` and remove it before the check.
- Test one crate per command (`cargo test -p <crate> <filter>`), and run the full `cargo xtask check` once at the end.
- Run the full `cargo xtask check` as a background command (`run_in_background`) with `timeout 1800`, writing its output to a log file in the scratchpad, and wait for its notification. Never run it in the foreground or under `timeout 590` or `timeout 595`: the check needs 10 to 13 minutes, so that timeout kills it partway and the run is wasted.
- Never delete `target/debug/incremental` or any other folder in `target/`. A stale build is fixed by editing the source and rebuilding, not by clearing caches.
- If the full check fails with a linker error (for example 0xc0000142), confirm no other build is running, then rerun once.
- If a shell command is refused by the permission classifier, retry once, then give the user the exact command. Do not widen it (for example to `git add -A`) to get it through.
- For app changes, say plainly whether you looked at the result in the running window.

Stop and ask if: the spec is ambiguous, a dependency falls outside the license list, a test fails and you cannot explain why, or the task reaches a human gate.
