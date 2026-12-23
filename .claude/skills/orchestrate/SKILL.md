---
name: orchestrate
description: Run PLAN.md tasks with parallel workers in permanent worktrees, verified by CI. Use for /orchestrate, e.g. "/orchestrate phase 6" or "/orchestrate T-606 to T-610".
---

Orchestrate $ARGUMENTS from docs/PLAN.md. Invoking this skill is the owner's
request to spawn subagents, push task branches and fast-forward `main`.

You schedule, watch CI and merge. You do not write or debug code.

## Checkouts

- `C:/Users/Joseph/Desktop/Code/AIArchViz` (main), and `-w1`, `-w2`, `-w3`
  beside it. The worktrees are permanent: never remove them or their `target`.
- Never use the Agent tool's `isolation` option: it makes a cold checkout.
- At most two workers writing at once. The third worktree is the spare while a
  branch waits on CI.
- A worktree is free when its branch has merged and `git status` is clean.

## Start

1. `git fetch origin`. If local `main` has unpushed commits or the tree is
   dirty, tell the owner: another session's work may be there.
2. Read the tasks. For each, note its dependencies, the files or crates it will
   likely touch, whether it is Unreal work, and what it needs from the owner
   first (mockup, DECISIONS.md entry, gate, question). PLAN.md and PROGRESS.md
   on `origin/main` say what is done.
3. Show the owner the order and a single list of everything needed from them,
   so they can answer in one batch. Start the unblocked tasks without waiting.

## Choosing the next task

- Every dependency is merged to `origin/main`.
- It does not overlap heavily with a task that has not merged.
- A review task (such as T-646) gets a fresh agent, as every task does.
- One Unreal task at a time. It runs in the main checkout, which has the warm
  Unreal build, and only if that checkout is clean. It takes one of the two
  worker places.

## Starting a worker

One new agent per task, in the background. Before starting it, reserve five DEC
and five Q numbers above the highest on any branch or already reserved.

Prompt: "Read C:/Users/Joseph/Desktop/Code/AIArchViz/.claude/skills/orchestrate/worker.md
and follow it. Task: T-xxx. WT: <path>. Branch: task/T-xxx. DEC-a to DEC-b,
Q-c to Q-d." Add any owner answers the task needs.

## After a worker reports a pushed SHA

1. Start the next task in the free worktree.
2. Find the run: `gh run list --commit <sha> --json databaseId`.
3. Wait with `run_in_background`: `gh run watch <id> --exit-status --interval 60`.
   If it exits without a finished run, start it again.
4. Failed: send the run id to the same worker with SendMessage. Do not start a
   new agent; it has the context. After two failed fixes, stop and tell the owner.
5. Passed: `git fetch origin` in its checkout.
   - `origin/main` is an ancestor of the SHA: `git push origin <sha>:main`.
   - Otherwise send the worker "main moved". If only `docs/` changed on `main`
     since the branch point, rebase it yourself and push to `main` without
     another CI wait.
6. After merging, `git push origin --delete task/T-xxx`, then in that checkout
   `git switch --detach origin/main`. For the main checkout,
   `git switch main && git pull --ff-only`.

Merge one branch at a time.

## Stopping

Stop when every requested task is merged or blocked on the owner. Report merged
tasks, blocked tasks with their questions, and anything not verified, especially
Unreal work, which CI does not cover.
