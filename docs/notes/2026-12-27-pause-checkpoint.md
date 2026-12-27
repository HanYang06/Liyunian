# M4 暂停检查点记录（2026-12-27）

## 1. 暂停原因

2026-12-27 多个 subagent 在任务执行中先后因账户配额（`ACCOUNT_QUOTA`，HTTP 402）失败中断；同时收到 Timeline 暂停请求（annotation `note-4b3cb27cf7ba4c41`）。在安全节点检查了 `main` 与各 worktree 的状态，先合入已完成并通过检查的分支，再对其余进行中/待开始的任务做检查点保存并暂停；暂停期间不派发新实现任务。

## 2. 合并到 main 的已完成工作（本检查点内）

- `task/m4-elevation`（task-36，theme-base）：merge `e0a7803`；四级 elevation 解析/配对、`Box::elevation(Token<Elevation>)`、GPUI `BoxShadow` 多层外阴影、16 张抬升截图基线（`tests/baselines/elevation/`）。lead 审查后独立复跑 worktree 与 main 的 `cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked`、`cargo deny check` 全绿；worktree 已清理，分支保留。
- `task/m4-state`（task-33，theme-tools）：merge `289746b`；crate 私有交互状态层 `src/state.rs`（`InteractionState`、`StateWeights`、`paint_state`、`StateLayer`，40 项单测）与 `state_layer_stays_crate_private` 守卫、README 状态层说明。lead 在 main 上解决了 README.md 与 `tests/api_surface.rs` 的合并冲突（双方事实与守卫均保留），独立复跑 main 上四项标准检查全绿；worktree 已清理，分支保留。
- 此前已合入并验证：适配层/Box 核心/颜色与度量/动效运行时/文本输入内核（`TextInputModel`）/排版核心与适配层文本/无障碍语义模型/组件 API 与组件运行时契约/文本适配层与排版契约（详见各 `docs/notes/2026-12-26-*.md`、`2026-12-27-*.md` 记录）。

当前 main HEAD：`289746b`（本地，尚未 push；M4 未完成，按里程碑约定在 M4 完成后推送）。main 工作树干净。

## 3. 暂停时保留的进行中工作（WIP 检查点，未合入 main、未审查）

以下任务因 subagent 配额中断未完成；在各自 worktree 分支上提交了 `wip(checkpoint)` 检查点，worktree 保留，恢复后从该提交继续。检查点代码不代表完成或通过验收。

| 任务 | 分支 / 检查点 HEAD | worktree | 已保存的 WIP 内容 | 未完成部分 |
| --- | --- | --- | --- | --- |
| m4-typography-integration（task-37，gpui-scout） | `task/m4-typography-integration` @ `107d441` | `D:/Project/Liyunian-worktrees/m4-typography-integration` | `adapter/{text,app,paint,test_support}.rs`、`contract/mod.rs`、`testing.rs`、`typography.rs`、`lib.rs`、README、typography 测试与 `typography_leaf.rs`/`typography_shaper.rs`、命名对齐尝试（旧名 `WrapStrategy` fail 样例）等改动 | 未完成未审查：`TextWrap`/`Text` 命名对齐、GPUI `Shaper`、`Text`→`Node::Text`、Box 文本 `LeafMeasure`、真实场景基线与全部检查 |
| m4-element（task-39，iced-scout） | `task/m4-element` @ `29a1f7c` | `D:/Project/Liyunian-worktrees/m4-element` | `src/element.rs`、`error.rs`、`lib.rs`、`tests/element.rs`、`api_surface.rs`、trybuild 样例（element 私有节点/协议/非 Clone 消息等）与 `.stderr` | worker 在生成/审查 trybuild stderr 时中断；未完成未审查（element 6/6 与单元测试据其最后报告曾通过，需恢复后复核） |
| m4-focus-model（task-38，theme-font） | `task/m4-focus-model` @ `0e61194` | `D:/Project/Liyunian-worktrees/m4-focus-model` | `src/focus.rs`、`lib.rs` 模块声明、`tests/focus.rs`、`tests/focus_keyboard.rs` | 模型未完成未审查；适配接线未开始 |
| m4-image（task-34，theme-color） | `task/m4-image` @ `9f734c0` | `D:/Project/Liyunian-worktrees/m4-image` | `src/image.rs`、`tests/image_{source,geometry,runtime}.rs`、`Cargo.toml`/README/`lib.rs`/`api_surface.rs` 改动 | 资源核心未完成未审查；SVG 受限子集另列后续 |
| m4-scroll（task-40，token-core） | `task/m4-scroll` @ `dd639a2`（无改动） | `D:/Project/Liyunian-worktrees/m4-scroll` | 仅创建 worktree/分支 | 尚未开始 |

其他状态：`m4-text-input` 内核（`TextInputModel`）已合入 main，尚未接线；`m4-a11y` 平台无关语义模型已合入 main，UIA/AccessKit 桥尚未开始；`m4-element-runtime` 契约已合入 main，`m4-layout`/`m4-interaction`/`m4-host-runtime`/`m4-testing-extension`/`m4-uia`/`m4-overlays`/`m4-fixtures` 尚未开始；M5/M6 均未开始（M5 仅有图标资产）。

## 4. 暂停后的恢复顺序建议

1. 恢复后先逐个复核 WIP 检查点：`m4-element`（接近完成，先审 `Element<M>` 与守卫）、`m4-typography-integration`、`m4-focus-model`、`m4-image`；每个分支先 `git merge main`、跑四项标准检查、解决问题并审查后再合并。
2. `m4-element` 合并后派 `m4-layout`（HStack/VStack/Grid/Spacer/Adaptive/SplitPane，基于 `ChildLayout`/`allocate_fill` 与 `Element<M>`）；随后 `m4-interaction`（Pressable/FocusScope）、`m4-text-wiring`（TextInputState 共享句柄与 TextInput 原语）、`m4-host-runtime`/`m4-testing-extension`（ViewHost/MessageSender/ViewSession）、`m4-uia`。
3. `m4-scroll` 模型恢复；`m4-overlays` 依赖焦点/语义/运行时/滚动；完成后做 M4 fixtures 薄样例与独立验收（verifier），通过后才进入 M5。

## 5. 环境与阻塞

- 阻塞条件：subagent 模型调用返回 `ACCOUNT_QUOTA`（HTTP 402）；lead 工具仍可用，但无法派发 agent 实现任务。任务树已标 paused；未恢复前不派新任务。
- 检查点日期：2026-12-27。