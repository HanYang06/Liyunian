# UI 底座超级文件拆分与结构整理（2026-12-30）

## 范围与做法

先按 `artifacts/liyunian-review` 的检查结果确认问题：`gelv/ui/src` 存在 14k 行的 `runtime.rs` 以及一批 1.3k–5k 行的模块；同时 `gelv/components`、`gelv/token` 与 `gelv/ui` 的集成测试也有超过 1200 行的文件，另有死代码候选与重复代码报告。

本次按最小成本、可验证的方式处理：以机械剪切粘贴为第一原则，把原文件中的顶层项、内嵌 `mod tests` 整段搬到目录模块的子文件（`src/foo.rs` → `src/foo/mod.rs` + 子模块），只写必要的 `mod`、`pub use`/`pub(crate) use`、`use super::*` 与 `pub(super)` 可见性修补，随后用 `cargo check` 收敛编译错误；不重写实现。公开模块路径、根重导出与对外 API 保持不变。

## 结果

- 源码：`runtime`、`layout`、`box_model`、`overlays`、`overlays_wiring`、`focus`、`interaction`、`state`、`scroll`、`scroll_wiring`、`runtime_scroll`、`virtual_list`、`semantics`、`semantics_runtime`、`text_input`、`text_input_wiring`、`typography`、`motion`、`image`、`svg`、`testing` 以及 `adapter/view`、`adapter/overlays` 均已拆为目录模块，单个 Rust 文件控制在 1200 行以内。
- 测试与示例：`gelv/ui/tests/api_surface.rs`、`overlays_host.rs`、`semantics.rs`，`gelv/components/tests/component_api_samples.rs`、`component_semantics.rs`，`gelv/token/tests/m15_acceptance_values.rs` 与 `gelv/ui/examples/perf_baseline.rs` 拆为根文件加模块目录（测试/示例根文件用 `#[path = ...]` 指向子模块）。
- 守卫：`gelv/ui/tests/api_surface.rs` 的源文件读取改为递归读取目录模块，存在性检查改为按模块路径解析；新增 `gelv/ui/tests/source_layout.rs`，对 `gelv` 下全部 `.rs` 强制 1200 行上限。
- 基线修复：`main` 合入 resvg 0.51 后 `gelv/ui/src/svg.rs` 的 `usvg::Tree::from_data` 需要第三个 `Resolvers` 参数导致 `gelv-ui` 无法编译；已最小修复（`a6f938e`）。
- 文档：同步更新了 `gelv/ui/README.md`、设计文档与教程中指向已移动源文件的链接；文档守卫通过。

## 验证与剩余

- 在最终 `integrate` 上执行 `cargo fmt --all -- --check`、`cargo check -p gelv-ui --all-targets --all-features --locked` 及轻量的 `api_surface`/`source_layout` 定向测试；未按用户要求运行全量测试、真实窗口测试与性能脚本。
- 各子系统内的少量死代码与重复代码清理随拆分进行；`liyunian-review` 的全量复核（死代码候选逐项确认、jscpd 重复率对比）列为后续动作，当前不宣称两者已全部清零。