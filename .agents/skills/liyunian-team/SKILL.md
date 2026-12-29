---
name: liyunian-team
description: Deciding whether Liyunian (Gelü) work justifies a multi-agent team and, only when it does, running the lead and lane workflow for independent deliverables, self-merge, verification, and resource governance. Use when deciding whether to open a team or when already working in an active team. Ordinary single-agent work stays on the normal repository workflow.
---

# Liyunian Team

This skill is about when a team is worth its cost and how to run one once that decision has been made. During the 2026-12-27 resume, verification cost and coordination races were eating most of the time until the lead took over one integration branch and turned agents into self-merging queues. Those mechanics are still useful for work that genuinely benefits from concurrent ownership, but they are not the default way to develop this repository. Treat this skill as the living record of both the decision and the mechanics; update it when either changes.

## Decide whether a team is worth its cost

A team means a lead coordinating one or more additional agents. It is an optional resource for a particular piece of work. Default to one agent: every additional agent reads repository context again, and long or queued sessions keep paying to resend that context. Cached input is still usage. The possible gain in elapsed time or confidence must justify the combined token, time and coordination cost of every agent. When that trade-off is uncertain, stay with one agent. A shorter wall-clock time is not enough when the same result fits comfortably in one session.

Open a team only when all of these conditions hold:

- The request already contains several sizable deliverables that can progress independently, or an independent check is materially needed for a high-risk change. A vague request or a large but sequential module is not enough.
- Each stream has clear ownership and acceptance criteria. Agents can work without repeatedly editing the same files or waiting for one another's unfinished work.
- Parallel progress or independent judgement will produce a concrete gain in correctness, risk reduction or elapsed time that is worth the extra spend. Availability of subagents is not a reason to use them.
- The lead can write self-contained briefs and integrate the results without doing each stream again.

Use the smallest team that covers those streams, give it a bounded first batch, and stop it when that batch is integrated and checked. Do not keep idle agents alive for unspecified future work. If the remaining work becomes sequential, dissolve the extra lanes and let one agent finish it.

Stay with one agent for a focused fix, a small documentation or configuration edit, routine review and testing, or a single coherent module even when that module is large. Also stay with one agent while the problem is still being understood or designed: one agent should first turn exploration into concrete deliverables, then reassess whether parallel ownership would help. Do not open a team merely to find out whether a team is useful.

This test governs the rest of the skill. When it favours one agent, do not apply the lead, lane and verifier assignments, task-queue policy, rotation rule or independent verification flow below. Those instructions apply only inside an active team.

## What a team is for

A team coordinates substantial independent workstreams so different parts can advance under clear ownership, and it can provide independent judgement when the author of a risky change should not be its only checker. It solves a throughput bottleneck across independent work or a specific need for separation between implementation and verification.

A team does not make unclear work clear, turn micro-tasks into worthwhile delegations, improve quality by default, or act as the project's normal organisation. Those are not reasons to open one. The purpose is limited to the benefit described above, and the team should disappear when that benefit no longer exists.

## Roles

- **Lead**: owns the landing line (`integrate`), gates to `main`, the hand-edited shared files (`AGENTS.md`, `docs/roadmap.md`, `docs/todo.md`, root `Cargo.toml`), task tree and board, decisions that cannot be settled from the repository, and the final unified verification. The lead does not implement whole modules; it writes detailed dispatches, reviews diffs after they land, resolves integration breakage, and keeps the project state truthful.
- **Lane agents**: implement, test and document whole deliverables in their own worktree/branch, run only basic checks, and merge themselves back into `integrate` under the merge lock. Lanes are reusable but disposable.
- **Verifier**: an independent agent that runs the complete four checks on a frozen `integrate` snapshot in a `verify/batch-N` worktree, tells flaky failures from stable ones, and never edits code.
- **Docs/guard lanes**: keep design documents as current truth, run cross-check guards (token keys, exported names, links), and maintain the open-gap list.

## The unit of work is a whole deliverable

- One task = one coherent module, subsystem slice or component batch: implementation + tests + documentation + acceptance evidence, typically several files and hundreds to thousands of lines. Never treat a docs edit, a test edit, a single function or a single parameter as a task.
- Bundle adjacent gaps of the same subsystem into the same task and branch. A lane that finds adjacent unfinished work it can do without unmerged dependencies finishes it inside the same task before reporting.
- When a task is still larger than one comfortable sitting, tell the lane to split it into a few coherent sub-deliverables, each with its own branch and self-merge. Do not slice the work in advance into micro-tasks.
- Report partial work as partial, with the remaining items and owners. Never mark a queue item complete on a partial diff.

## Dispatch: write a complete brief, hand over a queue

- Agents start without the lead's context. Every dispatch must be self-contained: goal, must-read design documents and process records, files/areas to touch, constraints and decisions already made, tests/guards required, docs to update, branch/worktree conventions and the merge procedure.
- Give several tasks at once as a queue (e.g. 2–4 items) and tell the lane to keep going: deliver → basic checks → self-merge → immediately start the next item. Do not open a new round-trip for every small step.
- Put standing rules (merge lock, basic checks, scripts/dev wrappers, resource limits, shared-file ownership) in the brief or point to `AGENTS.md`; repeat the few lines that matter for the task.
- A fresh agent follows a queue faithfully; a long-context agent starts picking and shrinking tasks. **Rotate**: give new work to fresh agents (new subagents) and retire long-context ones once their assigned queue is done. Do not keep feeding an agent whose budget is exhausted or whose output shrank. Spawn a fresh verifier for the final gate.
- Rotation is driven by measured token spend, not only by feel. Per-agent cumulative usage is readable from the DSH session store: under `~/.dsh/sessions/<workspace-dir>/<session-id>/session.v4.jsonl.zstd`, each `assistant/message` event carries `data.usage {inputTokens, outputTokens, cacheReadTokens, cacheWriteTokens, totalTokens}`; every subagent session has `origin: subagent` and `parentSession` pointing at the lead, and the lead's `subagent/catalog` events map child ids to agent names. Decompress with Node (`zlib.zstdDecompressSync`, Node 22+) and sum by session. Almost all of a long session's total is `cacheReadTokens` — every step re-sends the whole prefix, so a 300M+ session costs far more per step than a fresh one. When a member's cumulative total reaches roughly 100–300M (or rises fast), retire it and hand its work to a fresh agent; fresh agents start with only the repo context and a short brief. Record the measured numbers in the handoff when retiring.
- Handoff to fresh agents: leave the worktree, branch and uncommitted changes untouched; tell the new owner the exact worktree/branch path, what is committed vs uncommitted, what is verified vs pending, and any handoff notes the retiring agent wrote. The retired agent is asked to stop all edits/commits/merges/builds immediately; the fresh owner continues in the same worktree and signs off the deliverable.
- Keep the task tree and shared board accurate: short descriptions (the timeline tool rejects long fields ~320 chars), short notes (~400 chars), statuses updated when work lands. Do not poll for progress in a loop; wait for completion messages.
- Board hygiene belongs to the lead, not to the retiring agent: before/at each gate the lead reconciles the shared board with reality (tasks whose work already merged are closed even if the old owner never marked them; anything actually in flight gets its own task with a real owner; remaining backlog gets pending tasks rather than word-of-mouth). The user reads the board to see who is doing what — a board full of stale "in progress" owned by retired agents is a lie. Do this sweep in one batch (claim→complete for pending ones) and report the before/after counts.
- Urgent steering only for real decisions/blockers (design interpretation, cross-lane API, security). Batch non-urgent follow-ups into the next queue or a fresh lane.

## Merge model in one paragraph

The lead owns `integrate`; workers open their own worktrees/branches from `integrate`, commit on the branch, run basic checks, then merge themselves with `git merge --no-ff` under the short merge lock `.git/integrate.lock`; the lead reviews diffs afterwards and runs the unified verification at gates, then merges `integrate` into `main` in one step and pushes at milestones. A branch may stay based on an older `integrate`: rebase only when upstream changes actually affect it (conflict, changed API/dependency, failing check) and adapt only those parts; otherwise merge directly — the merge commit and merge base preserve when development started. Details, lock protocol and recovery playbook live in the `liyunian-git` skill.

## Verification: basic checks per task, full checks per gate

- Workers run only `cargo fmt --all -- --check` and a `cargo check`/scoped `cargo clippy --all-targets --all-features --locked -- -D warnings` (single cargo at a time, `-j 4`), plus cheap targeted tests when useful. Full suites, trybuild, real-window runs, `--workspace` checks and release performance baselines/benchmarks belong to the lead's unified verification — a lane never runs real-window tests or perf/benchmark scripts; the lead does all rendering/UI/performance/full-test verification centrally (one machine, one GPU: parallel repeats only compete and annoy the user).
- At checkpoints/gates the verifier runs the four standard checks on a frozen `integrate` snapshot: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --workspace --locked` (including trybuild compile-fail; `--no-fail-fast` when collecting everything), `cargo deny check`. Record snapshot commit, exit codes, pass/fail/ignored counts, durations, and the log locations.
- Known flaky real-window tests (frame counts, hover/focus pixel timing) are re-run singly 1–2 times before being called failures; stable failures are listed with test name, assertion and suspected file, then routed to the owning lane or fixed by a gate-fix lane. Verification is never allowed to “hide” output: everything is captured in logs (`scripts/dev/gelv-logs.ps1 -Failures`).
- Public-surface changes can invalidate trybuild `.stderr` snapshots (e.g. a new `From<VirtualList<K, M>>` appears in an `Element<M>` trait list). Regenerate with `TRYBUILD=overwrite`, inspect the diff, and commit only the expected changes.
- Only when the unified four checks are green on the final `integrate` snapshot does the lead merge `integrate` into `main` and push at a milestone gate.

## Resource governance

- Use `scripts/dev/gelv-cargo.ps1` / `gelv-dev.ps1 -Run` for cargo work: they take the build lock (serialized builds), default to `-j 4` and BelowNormal priority, and capture all output to the shared log root `D:/Project/Liyunian-logs`. Query logs with `gelv-logs.ps1 -Latest|-Failures|-Tail N|-Grep`.
- One heavy cargo build/test at a time; no long-lived polling shells; no release builds unless the task requires them. Real-window tests are silent by default (off-screen, no focus); set `GELV_VISIBLE_WINDOWS=1` only when a human must watch.
- `scripts/dev/gelv-dev.ps1 -List|-CleanStale` lists/stops only repository-owned processes; never `-Clean` while other lanes build.
- A green exit code is only trustable after the exit-code fix (`dbe00cf`): wrapper runs now write `exit_code.txt` into the run directory. When in doubt, read the captured output (look for `error[`, FAILED, test summary) rather than the exit code alone.

## Communication norms

- User-facing conversation is Chinese; agent-facing documents and skills are English (locked rule); code comments are Chinese, identifiers English.
- Lane reports to the lead: merge commit/HEAD, what changed, key decisions/known gaps, what was not run (verification state), and any cross-lane interface. Lead updates the user with condensed progress: what landed, what is in flight, what decision was made.
- Decisions are written into code, tests, docs or dated process records (`docs/notes/2026-12-27-*.md`). Result documents state current truth; process goes to notes (see `liyunian-docs`).
- When implementation shows a design rule cannot hold, update the design document first, then code and tests.

## Failure modes to watch for

- Workers merging concurrently without a lock → race, revert-and-rebase mess. Fix: merge lock + self-merge protocol.
- Per-task full test runs → time and tokens burn. Fix: basic checks per task, unified verification at gates.
- Wrapper exit code false zero in Windows PowerShell 5.1 (no `WaitForExit` before reading `ExitCode`) → green checks that were not green. Fix: marker file + `WaitForExit/Refresh` + null guard; read the logs.
- Long rebase/conflict resolution while holding the merge lock → other lanes blocked for minutes. Fix: finish rebase/conflicts in your own worktree before taking the lock; release immediately on merge conflict.
- Agents claiming “done” on a tiny diff or a partial queue → refuse and re-dispatch as a whole deliverable (prefer fresh agents).
- Long-context laziness (picking easy tasks, skipping tests/docs) → rotate to a fresh subagent.
- Hanging real-window tests under heavy parallel load → serialize builds, rely on silent windows, re-run singly to confirm.
- Stale verification snapshots reporting failures already fixed on `integrate` → always name the snapshot commit and re-check against the latest.

## Anti-patterns

- Micromanaging every merge or running the whole suite after each task.
- Adding more work to an exhausted or degraded agent.
- Sending a queue without must-read references and acceptance criteria.
- Letting workers edit shared files or the lead's branch; letting them push or force-push.
- Hiding noisy output to make tests look clean.
- Stopping at a skeleton or a minimal loop and calling a module done.
