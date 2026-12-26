# AGENTS.md

Working rules for agents operating in this repository.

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
