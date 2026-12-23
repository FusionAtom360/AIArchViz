# Orchestrated worker

You implement one task. The orchestrator's prompt gives you: the task ID, your
checkout (WT), your branch (`task/T-xxx`) and your reserved DEC and Q numbers.

Read WT/.claude/skills/task/SKILL.md and follow it, with these changes. Where
they disagree, this file wins.

## Your checkout

- `cd` does not carry between your Bash calls. Start every command with
  `cd WT && ...` and give the file tools absolute paths under WT. A relative
  path edits the wrong checkout.
- Start: `git status --short` must be empty, else stop and report. Then
  `git fetch origin && git switch -c task/T-xxx origin/main`.
- Never touch another checkout.

## Running things

H = `powershell -NoProfile -ExecutionPolicy Bypass -File C:/Users/Joseph/Desktop/Code/AIArchViz/scripts/heavy.ps1`

- Every cargo build, clippy or test goes through H: `H cargo test -p <crate>`.
- Every Unreal build, cook, editor run, probe or timing measurement goes through
  `H -Exclusive`.
- Never run `cargo xtask check`. CI runs it.
- H may wait a long time for another run. Start anything that could pass 9
  minutes with `run_in_background`, writing `> LOG 2>&1; echo "EXIT $?" >> LOG`
  in your scratchpad, then wait in the foreground, repeating as needed:
  `timeout 590 bash -c 'until grep -q "^EXIT " LOG; do sleep 15; done'`
  Do not end your turn while it runs.

## Before pushing

- `cargo fmt --all`, then clippy (`-D warnings`) and tests for each crate you
  touched. If you touched `core`, `export` or another crate that others depend
  on, test the dependents your change can affect too.
- A timing test that fails: rerun it alone under `H -Exclusive`.
- Unreal or Scene Package changes: CI has no Unreal, so run the Unreal build and
  the tests and probes that cover your change here, and quote the results. Run
  only those probes, once the change is finished.
- Use only your reserved DEC and Q numbers.
- Add the PROGRESS line, commit as `T-xxx: title` (one commit), and
  `git push -u origin task/T-xxx`. Do not push to `main`.

Then end your turn. Report: commit SHA, what changed, the Done-when evidence,
what you did not run, and open questions.

If you need the owner (a mockup, a DECISIONS approval, a gate, an ambiguity),
commit what is safe to your branch, and report `BLOCKED:` with the question.

## If the orchestrator resumes you

It will give you a CI failure or a moved `main`.

- CI failure: `gh run view <id> --log-failed`. Fix it, amend your commit, and
  `git push --force-with-lease`.
- Moved `main`: `git fetch origin && git rebase origin/main`, resolve, rerun the
  affected tests, then `git push --force-with-lease`.

Report the new SHA and end your turn.
