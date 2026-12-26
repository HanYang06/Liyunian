# Liyunian 理与念

- [文档索引](docs/README.md)
- [开发路线图](docs/roadmap.md)
- [格律设计文档](docs/design/liyunian-gelv/README.md)

## 开发

- 工具链由 `rust-toolchain.toml` 固定为 Rust 1.99.0，rustup 会按文件安装所需组件。
- 仓库根是标准的 Cargo workspace：`cargo check`、`cargo test`、`cargo run` 都可以直接在根目录运行。
- 提交前的完整检查使用标准 Cargo 命令：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo deny check`。
- Token 运行时 crate 在 `gelv/token/`，是根 workspace 的成员。
