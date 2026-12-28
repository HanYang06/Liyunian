# `scripts/uia`：真实 Windows UIA 读回冒烟

`uia_readback.ps1` 用系统 `UIAutomationClient` 读取一个正在运行窗口的 UIA 树（ControlType、Name、AutomationId、
IsEnabled、BoundingRectangle、Invoke/Toggle/Value/SelectionItem/ExpandCollapse/RangeValue 模式、toggle/value/selection
状态），并可对指定名称节点执行 Focus / Invoke / Toggle / SetValue，输出 JSON 报告。它不创建窗口、不构建仓库代码。

## 依赖

- Windows 桌面会话；Windows PowerShell 5.1（`powershell.exe`，UIAutomationClient/UIAutomationTypes 在 .NET Framework
  GAC 中）。
- GPUI 0.3.0 只在 `window.is_a11y_active()`（有 UIA 客户端连接）时构建 AccessKit 树，且客户端连接后窗口还需再渲染
  一帧才会送出合成节点；被驱动的应用/测试需要在脚本等待期间继续出帧（`tests/uia_gate.rs` 通过 `capture()` 驱动）。

## 用法

```powershell
# 只读回（按进程 id；JSON 写到 stdout 与可选 -OutputPath）
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/uia/uia_readback.ps1 `
  -ProcessId 1234 -OutputPath target/gelv-ui-gate/uia-report.json

# 读回并执行动作（名称与可访问名称完全一致）
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/uia/uia_readback.ps1 `
  -ProcessId 1234 -FocusName 启用 -ToggleName 启用 -InvokeName 增加 `
  -SetValueName 姓名 -SetValueText 张三 -TimeoutSeconds 25 `
  -OutputPath target/gelv-ui-gate/uia-report.json
```

参数：`-ProcessId`（必填）、`-OutputPath`、`-InvokeName`、`-ToggleName`、`-SetValueName`、`-SetValueText`、
`-FocusName`、`-TimeoutSeconds`（默认 20）、`-MaxDepth`（默认 14）、`-AfterActionDelayMs`（默认 700）。

## 输出 JSON

- `window_found`、`window { name, control_type, rect }`；找不到窗口时 `error=window_not_found_for_process`；
- `nodes`：按 RawView 先序的节点数组（`depth`、`control_type`、`name`、`automation_id`、`class_name`、`framework_id`、
  `is_enabled`、`is_offscreen`、`is_keyboard_focusable`、`has_keyboard_focus`、`help_text`、`item_status`、`rect`、
  `patterns`，以及按可用模式附带的 `toggle_state`/`value`/`is_read_only`/`is_selected`/`expand_state`/`range`）；
- `actions`：`[{ action, target, outcome }]`，`outcome` 为 `ok` / `target_not_found` / `pattern_unavailable` / `error:…`；
- `nodes_after`：执行动作并等待后重读的树。

## 已知限制

- GPUI 的 `TreeUpdate.focus` 只跟随其自身焦点节点（根 div Window），合成节点不能成为 GPUI 焦点；UIA `SetFocus`/Focus
  动作会更新格律 `FocusModel`/语义快照，但 `HasKeyboardFocus` 不保证落在合成按钮上（平台限制，不是脚本错误）。
- 真实 UIA 读回需桌面会话与 UIA 客户端激活 a11y；无客户端的普通测试环境读不到节点。
- 主树 TextInput 语义节点与语义 `SetValue` 派发已接入；门禁测试在 UIA 树出现 Edit 节点时断言 SetValue `ok`
  且状态写回 `TextInputState`，读回不到 Edit 节点时把 `text_input_semantics=pending` 记入摘要。真实 UIA/Narrator
  读回尚未人工验收，模板与期望结果见 `docs/notes/2026-12-27/2026-12-27-a11y-gate.md`。

完整门禁清单、期望结果与验收记录/中文 IME 模板见 `docs/notes/2026-12-27/2026-12-27-a11y-gate.md`；自动冒烟测试为
`gelv/ui/tests/uia_gate.rs`（`#[ignore]`，运行命令见该记录 §2）。
