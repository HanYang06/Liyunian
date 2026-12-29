# CI 测试分布检查与周期性全量测试（2026-12-30）

## 检查结果

- 原 `tests.yml`：PR/push 到 `main` 时按变更路径决定是否运行轻量任务；`gelv-token`、`gelv-theme`、`p99` 各自按变更运行，但 `light-libs` 在任一 UI/组件/陈列室/样例变更时都会运行 `cargo test --workspace --lib --locked`，范围偏大。
- 原真实窗口与基线重测试只在手动 `workflow_dispatch` 勾选 `heavy` 时运行，且没有周期性全量测试、也没有失败自动建 issue。
- `build.yml`、`machine-checks.yml`、`governance.yml`、`docs.yml`、`codeql.yml` 的触发与职责没有重复的全量测试问题。

## 调整

- `tests.yml`：把 `light-libs` 拆成 `light-ui`、`light-components`、`light-gallery`、`light-samples`，各自按自身及依赖 crate 的变更条件运行 `cargo test -p <crate> --lib --locked`；保留 `gelv-token`、`gelv-theme`、`p99` 的轻量任务与手动 `heavy` 重测试。
- 新增 `full-tests.yml`：每周一 00:00 UTC 定时（也支持手动触发）在 `vars.HEAVY_RUNNER || windows-latest` 上运行 `cargo test --workspace --locked --no-fail-fast`；失败时由 `report-failure` 任务创建或评论带 `ci-failure` 标签的 issue，包含运行链接、提交与运行器信息。
- `labels.yml`：新增 `ci-failure` 标签；`AGENTS.md` 同步工作流分布说明。
- 本地不运行 CI 全量测试；只做 YAML 语法校验（docs 环境中的 PyYAML 解析全部 workflow 与 labels 文件）。