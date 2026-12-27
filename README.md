# Liyunian 理与念

理与念是一个个人开源项目。目前主要开发的是它的 UI 基座“格律”（Gelü，代码与目录名 `gelv`）：一套用 Rust 写的、以 token 驱动的闭集界面基座，设计约束见[格律设计文档](docs/design/liyunian-gelv/README.md)。产品页面与领域运行时排在基座之后，尚未开始。

项目出于个人兴趣开发，没有公司、工期和汇报流程。开源协议与版权声明尚未选定，之后会补上。

- [文档索引](docs/README.md)
- [开发路线图](docs/roadmap.md)
- [当前待办](docs/todo.md)
- [格律设计文档](docs/design/liyunian-gelv/README.md)

## 开发

- 工具链由 `rust-toolchain.toml` 固定为 Rust 1.101.0，rustup 会按文件安装所需组件。
- 仓库根是标准的 Cargo workspace：`cargo check`、`cargo test`、`cargo run` 都可以直接在根目录运行。
- 提交前的完整检查使用标准 Cargo 命令：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo deny check`。
- Token 运行时 crate 在 `gelv/token/`，是根 workspace 的成员。
- 开发治理脚本在 `scripts/dev/`（构建锁/合并锁、进程治理、日志聚合与查询，见 [scripts/dev/README.md](scripts/dev/README.md)）；测试窗口在 `test-support` 构建下默认离屏静默，设置 `GELV_VISIBLE_WINDOWS=1` 可恢复可见。
