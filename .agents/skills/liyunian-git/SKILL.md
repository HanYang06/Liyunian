---
name: liyunian-git
description: Git, branch, worktree, merge and release-gate conventions for the Liyunian (Gelü) repository under the swarm workflow — integrate vs main, task/verify/fix branches, rebase-only sync, self-merge under .git/integrate.lock, conflict and trybuild-snapshot handling, worktree hygiene, milestone gates and push policy, and the recovery playbook for real incidents. Use whenever creating or syncing a branch/worktree, committing, rebasing, merging, resolving conflicts, cleaning up branches/worktrees, preparing a gate merge to main, or auditing repository history.
---

# Liyunian Git

Read this before touching branches, worktrees, merges or the remote in this repository. It records the house rules plus the problems actually hit while running the swarm, so the same incidents are not repeated. Update it when the mechanics change.

## Branch model

- `integrate` — lead-owned landing line for the current run. It is what the main worktree `D:/Project/Liyunian` is normally checked out on. Every finished deliverable lands here.
- `main` — gate line. It only moves when the lead has run the unified full checks (fmt, clippy workspace, cargo test workspace, cargo deny) on an `integrate` snapshot and they pass; then `integrate` is merged into `main` in one step and, at milestone gates, `main` is pushed to `origin`.
- `task/<name>` — one deliverable per branch/worktree, cut from the current `integrate`. `fix/<name>` is fine for small corrective work; `verify/batch-N` are read-only verification snapshots created by the verifier.
- Never check out `integrate` (or `main`) in a task worktree: there is exactly one worktree checked out on `integrate`, the main one. Merges into `integrate` are performed from that worktree with `git -C D:/Project/Liyunian merge --no-ff ...` while holding the merge lock.
- Worktrees live under `D:/Project/Liyunian-worktrees/<name>` (outside the repo). The harness's own worktrees under `.agents/worktrees/` belong to the tool, not to this workflow — leave them alone.

## History rules

- A task branch is cut from `integrate` and may stay based on an older `integrate`; that is normal and informative. **Do not rebase routinely.** Rebase onto the current `integrate` only when `integrate`'s changes actually affect the branch — a real conflict in files you touched, a changed API/dependency your code consumes, or a check that fails because of upstream changes — and then adapt only the affected parts. When upstream moved without touching your dependencies, merge the branch into `integrate` directly with `git merge --no-ff`: the merge commit stores the branch tip and the merge base records when development started and from which point; an unconditional rebase erases that and adds conflict churn. Never `git merge integrate` or `git merge main` into a task branch.
- A finished deliverable is merged with `git merge --no-ff task/<name> -m "merge: task/<name> …"`: exactly one merge commit per deliverable. Never squash, never rewrite `integrate` or `main`, never force-push.
- `main` and `integrate` are append-only locally. If a mistake lands, fix forward with a new commit/merge; do not rewrite shared history.
- Commit messages follow the repository style: `feat(scope): …, fix(scope): …, docs(…): …, test(scope): …, chore(scope): …, refactor(scope): …`, merge commits `merge: task/<name> <summary>` (Chinese summaries are normal in this repo). Lead's rule/shared-doc commits go directly on `integrate` as `docs: …` / `chore: …`.
- Do not commit build output (`target/`), logs (`D:/Project/Liyunian-logs` lives outside the repo), locks (`.git/integrate.lock`, `.git/gelv-build.lock` live inside `.git`), personal scratch files, or generated snapshots without inspecting the diff.

## Merge lock `.git/integrate.lock`

- Why: several lanes self-merge into the single `integrate` worktree. Without a lock, two merges race and one has to be reverted/replayed. The lock is cheap; take it for the short critical section only.
- How: `scripts/dev/gelv-dev.ps1 -Lock -Lane <lane> -Task <task> -Purpose "merge"` and `-Unlock -Lane <lane>`; or dot-source `scripts/dev/gelv-common.ps1` and use `Enter-GelvMergeLock` / `Exit-GelvMergeLock` in one `try/finally`. The lock is a directory with `owner.txt` (lane, task, pid, locker_pid, time, purpose, token). A manual fallback (`New-Item -ItemType Directory .git/integrate.lock` + owner file) is acceptable but keep the owner marker.
- Critical section: confirm `git -C D:/Project/Liyunian status --porcelain` is clean and branch is `integrate`; re-check HEAD; `git -C D:/Project/Liyunian merge --no-ff task/<name> -m "merge: …"`; then remove your worktree (`git worktree remove <path> --force`), keep the branch, release the lock.
- No rebase is needed to merge when upstream changes do not affect you — merge directly with `--no-ff`. If the merge conflicts (or upstream changes force adaptation): `git -C D:/Project/Liyunian merge --abort`, release the lock immediately, resolve in your own worktree by rebasing onto the latest `integrate` and adapting only the affected parts, retake the lock and retry. Never hold the lock while rebasing, resolving conflicts, or running builds/tests — one lane holding it for minutes blocks everyone (this actually happened).
- Stale handling: a lock whose owner PID is gone or whose age exceeds about ten minutes may be cleaned (`gelv-dev.ps1 -LockStatus`, `-CleanStaleLock`). Do not delete a live owner's lock (`-Unlock` refuses with exit 4 unless `-Force`).
- The lead takes the same lock for any command that changes `integrate` (committing shared docs, merging, resolving). Read-only inspection (`git log`, `git status`) needs no lock.

## Commit hygiene on a task branch

- Commit at coherent points; don't leave uncommitted work in a worktree you are about to remove, and don't leave WIP commits behind when reporting.
- Keep generated-but-tracked artifacts honest: baseline images/JSON in `gelv/gallery` and screenshot baselines are committed; `TRYBUILD=overwrite` regenerations must be inspected (expected diffs only), never blind.
- `Cargo.lock` follows the branch that changed dependencies (new crate/feature). The merger resolves conflicts from actual dependencies by running `cargo check`/`cargo metadata --offline` rather than hand-editing.
- Shared hand-edited files — root `Cargo.toml`, `AGENTS.md`, `docs/roadmap.md`, `docs/todo.md`, and `.agents/skills/` — change only through the lead. Workers request changes in their report.
- A task is complete only with implementation, tests, documentation and acceptance evidence present. Partial work is reported as partial.

## Conflict resolution that actually works here

- Conflicts in `gelv/ui/src/runtime.rs`, `adapter/view.rs`, `README.md`, `samples/mod.rs`, `api_surface.rs`, `compile_fail.rs`, `component_tokens.rs` are frequent because many lanes touch the same files. When a conflict or dependent change forces a rebase, resolving means keeping both sides' semantics and adapting only what the upstream change actually affects; when there is no such interaction, skip the rebase and merge directly (a `--no-ff` merge of an older-based branch is expected and keeps provenance).
- Runtime tests at the end of a module are a classic false conflict (two lanes each appended a `#[test]` fn): keep both test functions, each closed properly.
- Export/snapshot files (component export counts, PUBLIC_FILES, STYLE_SURFACE_FILES, whitelist entries) must be recomputed as the union, not copied from one side; run the crate's `api_surface`/`component_tokens` checks after merging.
- For generated snapshots (trybuild `.stderr`): regenerate with `TRYBUILD=overwrite`, inspect the diff; when a new public conversion lands, old stderr files legitimately gain a line (e.g. `From<VirtualList<K, M>>`).
- After a rebase that touched runtime/ui code, run `cargo fmt --all -- --check`, `cargo check` (or scoped clippy) on the affected crates before reporting.

## Worktree and branch lifecycle

- After self-merge: `git worktree remove D:/Project/Liyunian-worktrees/<name> --force` (Windows handles sometimes make plain remove fail; then `Remove-Item -Recurse -Force` + `git worktree prune`). Keep the task branch — merge messages and `git worktree list` history reference it.
- Verification worktrees (`verify/batch-N`) are snapshots at a commit; keep the worktree while the batch is being analysed, remove it when superseded. Remove `verify-batch-*` worktrees when a new batch starts to avoid a pile of stale snapshots.
- Branch cleanup sweeps are wanted, not optional hoarding: keep-branch-per-task is only for recovery while the task is fresh. At/after a gate, delete old merged branches (`git branch -d`, only merged ones are safe; all are reachable through their merge commits in `integrate`). A practical keep set: `main`, `integrate`, the harness branch under `.agents/worktrees`, any `verify/batch-*` currently running, and the most recent wave of task branches (roughly one gate's worth, ~10–15). Everything older (merged task/fix/verify branches) can go. On 2026-12-27 the sweep took 115 branches down to 17 (98 deleted, `git branch -d`, no failures) and pruned worktrees.
- Create annotated tags at gate points to have durable references independent of branch names (`git tag -a gate/m4-m5 -m "..."` on the gate commit) — currently there are none, which makes “where were we at M4/M5” depend on reflog.

## Gate: integrate → main and push

1. Freeze: all lanes for the milestone are done or paused; `integrate` is clean; no lock held. Record the snapshot commit.
2. Verifier runs the four standard checks on that snapshot in a `verify/batch-N` worktree (or on a clean worktree at the snapshot) with scripts/dev wrappers / captured logs: `cargo fmt --all -- --check`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo test --workspace --locked` (trybuild included; `--no-fail-fast` to collect all), `cargo deny check`. Known flaky real-window tests are re-run singly.
3. Fix stable failures (gate-fix lane or owning lane), re-run the affected checks, repeat until green on the final snapshot.
4. Lead merges into `main` in one step (`git switch main && git merge --ff-only integrate` or `git merge --no-ff integrate` as history allows; the main worktree returns to `integrate` afterwards for continued work), creates the gate tag if useful, and pushes `main` to `origin` (`git push origin main`). Never force-push. `origin/main` sitting far behind `integrate` between gates is normal (74 commits at the time of the 2026-12-27 audit) — do not “fix” it by pushing mid-gate.
5. Record the gate result in a dated note (snapshot commit, four results, stable failures and fixes, flaky list, leftover gaps).

## CI (GitHub Actions) is optional, not the default

- Default is local: the lead merges `integrate` into `main` after the local unified gate (`scripts/dev/gelv-gate.ps1`) and pushes at milestone gates. Do not introduce PR-based flow (and its waiting/queueing delays) just to get CI; the lead's local review is the review.
- GitHub Actions is a resource to use **when it adds something local cannot**: a clean-machine check that the repo builds/tests without this machine's state (fmt, clippy, `cargo deny`, token/theme tests, non-window crates, docs cross-check), or scheduled/manual verification. Trigger it by `workflow_dispatch` or on push/tags (not only PRs) so it fits the local-merge flow; GitHub-hosted runners have no interactive desktop/GPU, so GPUI real-window screenshot/rendering tests and the UIA/Narrator/IME human gates do not run there — those stay local and human.
- Keep CI jobs small and cache-aware (`cargo` cache, per-crate selection) because runner capacity has been queueing; do not make CI a required gate for every small task. If CI findings disagree with local, treat them as evidence to reconcile (clean-machine failures often expose environment assumptions).
- Record the decision here or in a dated note whenever CI usage policy changes.

## Recovery playbook (real incidents)

- **Merge lock held too long / looks stuck**: inspect `.git/integrate.lock/owner.txt`; check whether the owner PID is alive and whether the main worktree has a merge in progress (`Test-Path .git/MERGE_HEAD`) or a worktree has an in-progress rebase (`.git/worktrees/<name>/rebase-merge`). A lane resolving a large rebase can legitimately hold it briefly; otherwise `-LockStatus` / `-CleanStaleLock`. Do not delete another live lane's lock; message the owner or the lead.
- **Two merges raced / a merge has to be reverted**: revert the extra merge commit on `integrate` (`git revert -m 1 <merge>` as a fix-forward), or reset only if the lead confirms no lane has based work on it; the usual case was a worker merging while another merge was in flight — reinstate the lock discipline.
- **`git merge` in progress and abandoned**: `git -C D:/Project/Liyunian merge --abort`; main worktree must be clean before the next lock holder proceeds.
- **`worktree remove` fails on Windows (access denied)**: close processes holding files (a lane's cargo/test), then `Remove-Item -Recurse -Force <path>` + `git worktree prune`.
- **Branch/worktree was removed but the lane still had local-only commits**: they are on the task branch (branches are kept). If a worktree was deleted with uncommitted work, it is gone — avoid removing worktrees of active lanes; only the owner or the lead removes them after merge.
- **Wrong commit on wrong branch / accidentally committed generated files**: fix forward on the branch; on `integrate` only the lead touches shared files; for generated files, `git rm --cached` + commit (do not rewrite shared history).
- **Wrapper reported success but cargo failed** (Windows PowerShell 5.1 `Start-Process -PassThru` `ExitCode` null → `[int]$null` = 0): fixed in `scripts/dev/gelv-common.ps1` by writing `exit_code.txt` in the run directory and preferring it, plus `WaitForExit()/Refresh()` and null guard. Always read captured output (`-Failures`) when in doubt.
- **Stale trybuild `.stderr`** (e.g. after adding a public `From<…>` conversion): `TRYBUILD=overwrite cargo test -p <crate> --test compile_fail` in your worktree, inspect the diff, commit.
- **Stale verification snapshot** reporting long-fixed failures: note the snapshot commit in every verification report; re-run on the latest `integrate` before acting.

## Current repository facts worth remembering (as of 2026-12-27)

- Remote: `origin` = `git@github.com:HanYang06/Liyunian.git`; local `main` at old gate, `integrate` ahead by dozens of merges; 125 merge commits on `integrate`; no tags; no stash; user `HanYang06 <206431259+HanYang06@users.noreply.github.com>`; `core.autocrlf=true` (Windows).
- `.gitignore` contains only `target/`. Logs go to `D:/Project/Liyunian-logs` (outside the repo); the shared cargo target, locks and worktree metadata live in `.git`; `.agents/worktrees/` is the harness's own area.
- The root workspace is `Liyunian` with members `gelv/*`; new crates (`gelv/components`, `gelv/gallery`, `gelv/samples`) are auto-included; a new crate requires updating `Cargo.lock` on the same branch (build `--offline` to refresh it) and check-docs/guard updates when its public names count.
- Handy commands: `git -C D:/Project/Liyunian log --oneline -5`; `git branch --no-merged integrate`; `git worktree list`; `git worktree prune --dry-run`; `scripts/dev/check-docs.ps1`; `scripts/dev/gelv-logs.ps1 -Failures`; `git rev-list --left-right --count origin/main...integrate`.
