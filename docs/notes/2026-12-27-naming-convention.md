# 命名约定（2026-12-27，用户要求）

## 约定（已写入 AGENTS.md 与 component-api.md）

- 宁长勿晦：名字长一点没关系，把意思说清楚；不要用深奥、学术化、窄领域专有名词；不要试图用一个词/一个缩写压缩多个概念。
- 平实词优先：`dismiss_on_outside_press`、`leading_icon`、`focus_visible`；常见编程缩写 `id`/`ui`/`css`/`url` 可用，其余写全。
- 读名字应不需要词典就知道做什么；看不懂就改名。适用于公开/内部标识符、任务与记录命名、token key。
- v0 公开面已冻结的名字不立即大改：记录重命名提案，在里程碑 gate 统一决定；触碰代码时先改内部/可改的名字并记录。

## 既有名字中“圈内词/偏难词”候选（后续统一拍板，不阻塞当前 gate）

- `DismissReason` / `on_dismiss` → 可考虑 `CloseReason` / `on_close`（dismiss 是 UI 场域词，普通人未必知道）。
- `indeterminate`（Checkbox 部分选中）→ 可考虑 `mixed`（设计文档里已有“混合”的表述）并同步文档。
- `overscan`（列表预取行数）→ 可保留但在文档中写清“额外多实现的行数”；若改则 `extra_realized_rows`。
- `decorative`（图片 alt 装饰性）→ 文档已解释；可考虑 `decorative_for_accessibility` 或保留并在字段注释写清。
- `RovingFocus` / `FocusScope` / `Pressable` / `AccessibleName` / `SemanticId` / `inert` / `overlay_announcements` / `VirtualListState::PendingCorrection` / `reveal_rect` —— 属无障碍/焦点/浮层领域术语，设计文档均有中文解释；后续可在保留能力的前提下给更直白的名字。
- 新代码从现在起直接按新约定命名（函数名可以长，例如 `scroll_offset_to_keep_focused_item_visible` 之类），不要再引入需要翻译才能懂的词。
## 补充（2026-12-27）：大小写形态

- 大驼峰或小驼峰都可用（结构体/类型），长名字用驼峰更清爽；Rust 默认风格（类型 PascalCase、函数 snake_case）仍是默认。
- 若为可读性偏离 lint 的大小写规则，加局部 `#[allow(non_snake_case)]`/`#[allow(non_camel_case_types)]` 并写注释；同一模块内保持一致。
