# AGENTS.md

Working rules for agents operating in this repository.

## Agent and skill documents are English-only (locked rule)

Every agent-facing instruction document in this repository — `AGENTS.md` and every skill under `.agents/skills/` (`SKILL.md` and any file it includes) — is written, added, edited, queried, and reviewed in English. This is a locked rule: any create, delete, modify, or read/query operation on these documents uses English. Do not translate them into another language or rewrite them in Chinese, even when the conversation with the user is in Chinese.

This rule covers only agent and skill documents. Design documents under `docs/`, the roadmap, the todo list, the README, and code comments keep their existing language rules.

## What this project is

Liyunian (理与念) is a personal open-source project. It has no company, budget, deadline, approval chain, or reporting line, and no intention or need to make it private. The project is open source by design; the license and copyright notice have not been chosen yet and will be added later.

The current focus is Gelü (格律, code and directory name `gelv`), Liyunian's closed-set UI foundation written in Rust. Its design documents live under `docs/design/liyunian-gelv/`. Gelü covers the token runtime, theme data, foundation primitives, and kernel components. Product pages and the domain runtime come after the foundation and have not started yet. The design documents are the authority on design constraints.

## How this project is developed

This is a one-person project driven by personal interest. It is not a company production task and does not need to pretend to be one.

- No big-company production process, no project development process, no group meetings or standups; no demos and no slide decks for reporting.
- Do not invent approval, review, reporting, stakeholder, sign-off, or delivery-commitment processes. The milestones and completion criteria in the roadmap are not something anyone needs to approve; they only say what comes first, what comes next, and when a piece is done.
- For an open technical question, read the design documents and existing code first. Decide it yourself when the repository supports a decision, write the decision into code, tests, or docs, and state what you chose. Ask the user only when a real blocker cannot be resolved from the repository.
- Finish the whole contract of a module: implementation, tests, public documentation, and the documented acceptance criteria. Report a partial result as partial, never as complete. Do not stop at a minimal loop, skeleton, or demo, and do not leave half a task to a later turn unless something outside your control genuinely blocks it.

## Working as a team

The lead dispatches tasks and reviews code; implementation is carried out by lane agents. A lane agent is kept alive and reused for later tasks in its lane; it is not discarded after a single task. Ready work is dispatched without a self-imposed concurrency cap; only the harness and machine limit concurrency.

Each task runs in its own git worktree and branch created from `main`. The worker commits its changes on that branch. Sync a task branch with `main` by rebasing it onto `main` (`git rebase main`); never merge `main` into a task branch, because every such sync leaves a merge node and tangles the history. When the lead has reviewed the diff and approved it, the branch must be linear on the current `main` (rebase it first if needed) and the worker merges it into `main` with `git merge --no-ff`: one merge commit per task, never squash, never rewrite `main`. Remove the worktree after merging; keep the branch. Do not open pull requests: there is no external reviewer, so the lead's local review is the review. Push `main` to `origin` at milestone gates.

Every task declares the files it owns before editing. Hand-edited shared files — the root manifest, `AGENTS.md`, `docs/roadmap.md`, and `docs/todo.md` — are changed by the lead; a worker that needs a change asks the lead. `Cargo.lock` follows the branch that caused the change; the merger resolves conflicts from actual dependencies. A task is complete only when implementation, tests, documentation, and acceptance checks are all present; partial work is reported as partial. The lead runs the standard Cargo checks on the integrated `main` at each gate. When implementation shows that a design rule cannot hold, update the design document first, then the code and tests.

## Current state

- Design baseline: 26 design documents under `docs/design/liyunian-gelv/`, including component specs for icons, images, fields, radio groups, listbox, and toast, plus `component-runtime.md` for the element tree and component runtime.
- Code: `gelv/token/` implements the full M1.5 token runtime and `gelv/theme/` the theme semantic layer (106 roles, checks, contrast, export); both passed independent acceptance. `themes/` holds `base.css` (64 declarations) and four color profiles; `assets/fonts/` holds the bundled OFL fonts. The UI base is **GPUI 0.3.0** (`gpui_platform = "=0.3.0"`, Windows D3D11 backend), selected in M3; the M3 selection report is `docs/notes/2026-12-26-base-selection.md` and the design documents reflect the decision and its mitigations. The root toolchain is Rust 1.101.0. M3 independent acceptance passed. On `main`, `gelv/ui` now has the private GPUI 0.3.0 adapter, API-surface/raw-style guards, deterministic screenshot and geometry baselines, an input script and controllable clock, the sRGB color/metrics layer, the Box core protocol, the motion runtime, the text-input editing kernel (`TextInputModel`), the typography core (`Text` primitive, font catalog and emoji routing), the integrated typography pipeline (`TextWrap` naming, `impl Into<String>` constructors, GPUI `TextShaper`, `Text`→`Node::Text` painting, `TextMeasure` leaf measurement and public-`Text` baselines), the platform-independent semantics model, the `Element<M>` element tree (`ElementNode` private protocol, `From<Box>`/`From<Text>`, `validate`/`diagnostic`, public `UiError::new`), the image resource core (`image`: `ImageSource`, background decoding with cancellation and cache, failure records, `fit_image`), the elevation and state layers, and the focus/keyboard/pointer pure model (`focus`: `FocusModel`, `KeyDispatcher`, `PointerModel`). The component API contract is frozen in `docs/notes/2026-12-26-component-api-contract.md`; the runtime contract is frozen in `docs/design/liyunian-gelv/component-runtime.md` and `docs/notes/2026-12-27-element-runtime-contract.md` (`Element<M>`, `Pressable`/`FocusScope`/`TextInput`, `ViewHost`/`MessageSender`). The release performance baseline exists with `budget.status = pending`. The remaining M4 work resumed (2026-12-27) after a pause caused by `ACCOUNT_QUOTA` (HTTP 402) subagent failures: the element tree, typography integration, the focus model, and the image core were merged into `main`, while layout primitives, interaction primitives (`Pressable`/`FocusScope`/`SemanticId`), scrolling/virtualization, the restricted SVG subset, and the host runtime are underway; text-input wiring, overlays, the UIA bridge, the testing extension, the performance-budget freeze, and the fixtures/acceptance work are unfinished and wait on those prerequisites. The pause and recovery record is `docs/notes/2026-12-27-pause-checkpoint.md`.
- Order from here: M4 foundation primitives (`gelv/ui` holds the private GPUI adapter and all M4 primitive modules; `gelv/components` and `gelv/gallery` come in M5; public APIs never expose GPUI types) → M5 kernel components and gallery → M6 integration samples and product pages. Settled technical conclusions: demands are collected explicitly through a builder (`DemandSet`), token value types live in `gelv-token` for v0, the token runtime depends on no UI framework, the root workspace keeps the `Liyunian` entry package, the canonical theme format is a restricted CSS custom-property dialect (JSON and TOML remain adapters), the target platform is Windows first, the UI base is GPUI 0.3.0 with Rust 1.101.0, screenshot tests use a real GPUI window plus `render_to_image` on a fixed Windows runner, and typography uses packaged fonts as primary runs with emoji presentation routed to `font.emoji`.
- `docs/roadmap.md` and `docs/todo.md` are the authoritative source for the development order and current actions. If the state above disagrees with them, follow the roadmap and todo and fix this section.

## Finish what you start

Never stop at a minimal loop, a skeleton, or a demo and call it done. When a module is announced — the token module, for example — finish the whole contract: implementation, tests, public documentation, and the documented acceptance criteria. A partial result is reported as partial, never as complete. Do not leave half of a task for a later turn unless something outside your control genuinely blocks it.

Do not ask the user to choose among options you can reasonably decide yourself. Make the best-supported decision from the repository's design documents and existing work, carry it through, and state what you chose. Ask only when a real blocker cannot be resolved from what is here.

## Use the resources you have been given

Everything the user has provided for this task is available to use. Within the DSH harness, tools, skills, subagents, terminals, files, configuration, and the running environment are yours to use unless the user has explicitly excluded them. Do not ask for permission that has already been granted, and do not refuse to use something merely because it was not mentioned by name. Use the available skills where they apply, delegate when it helps, and make full use of the context and tools in the session.

## Repository notes

- Design documents live under `docs/design/liyunian-gelv/`. Write and maintain documentation according to the `liyunian-docs` skill: result documents state current truth as narrative description, process belongs in separate notes.
- The development plan is `docs/roadmap.md`; current actions are `docs/todo.md`.
- The repository is a standard Cargo workspace rooted at `Cargo.toml` (the `Liyunian` entry package); subsystem crates live under the `gelv/` grouping directory as workspace members. Keep the root manifest so `cargo` commands and rust-analyzer work. The toolchain is pinned by `rust-toolchain.toml`.
- From the repository root, use standard Cargo commands: `cargo check`, `cargo test --workspace --locked`, `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`, `cargo fmt --all -- --check`, and `cargo deny check`. Do not replace them with ad-hoc shell scripts.
- Code comments and doc comments are written in Chinese; identifiers stay English. Every module, public item, and non-obvious private helper carries a comment that explains why or what it is for; do not leave parts of the code uncommented while others are documented.
