# 2026-12-27 · 最终闸门验证（verify-batch-4，快照 517568d）

> 过程记录/验证记录，2026-12-27。独立 verifier（gate-verify）在只读验证 worktree 上执行四项标准检查；不改代码、不合并、不 push。

## 快照与运行

- 快照：`517568dd66ff7073d4daccf06fae9084fd1ab3d1`（`integrate`；主题 `merge: task/m5-select-polish Select/Listbox 收尾（…）`）。
- 验证工作树：`D:/Project/Liyunian-worktrees/verify-batch-4`（分支 `verify/batch-4`，从快照切出；运行前 HEAD 等于快照、工作树干净）。本记录是运行结束后写在该工作树内的唯一新增文件，未提交。
- 命令：`powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -Snapshot 517568dd66ff7073d4daccf06fae9084fd1ab3d1 -TimeoutSec 2400 -Jobs 4`。
- 结果：**FAIL（gate exit 1）**；开始 2026-12-27 16:58:28，总耗时 2561.2 s（42.7 min）。
- 日志目录：`D:/Project/Liyunian-logs/gate-517568d-20261227-165828/`（`summary.md`、`fmt.log`、`clippy.log`、`test.log`、`deny.log`）；原始 wrapper 日志在 `D:/Project/Liyunian-logs/runs/`。
- wrapper run_id：fmt `20261227-165829-verifier-gate-0ead`；clippy `20261227-165833-verifier-gate-6222`；test `20261227-165947-verifier-gate-48ea`；deny `20261227-173949-verifier-gate-1bd2`。
- 环境：Windows 11 专业版 10.0.26300；PowerShell 5.1（wrapper shell）；rustc/cargo 1.101.0；桌面会话 console（Session 1，Active）。

## 四项结果

| # | 步骤 | 命令 | Exit | 耗时 (s) | 状态 |
| --- | --- | --- | --- | --- | --- |
| 1 | fmt | `cargo fmt --all -- --check` | 0 | 4.5 | PASS |
| 2 | clippy | `cargo clippy --workspace --all-targets --all-features --locked -- -D warnings` | 101 | 73.5 | FAIL |
| 3 | test | `cargo test --workspace --locked --no-fail-fast` | 124 | 2401.7 | TIMEOUT |
| 4 | deny | `cargo deny check` | 0 | 80.9 | PASS |

- **fmt**：通过。
- **clippy**：`gelv-ui` lib 报 11 个 `-D warnings` 错误，编译中止，后续 crate（components/gallery/samples 等）未被 lint。确定性 lint 失败，非抖动。明细见下。
- **test**：单步 2400 s 超时（124）。超时点在 `gelv-ui --test runtime_image_gate` 挂起（同一 paint 断言 panic 后进程不退出）。超时前 132/193 个测试目标已启动：73 个目标产出 `test result:` 行（passed=861, failed=5, ignored=0），58 个二进制以 `0xC0000409` 异常退出（无结果行），1 个挂起。其余 60 个 `gelv-ui` 集成测试目标及 doc-test 组未运行（清单见下）。
- **deny**：通过（`advisories ok, bans ok, licenses ok, sources ok`）。

## 稳定失败

### 1. 真实窗口渲染阶段调用 `Window::on_mouse_event`：GPUI paint 断言 panic → 进程 fastfail 崩溃 / 挂起

- 直接原因：`gelv/ui/src/adapter/view.rs:941` 与 `:950`（`ViewRoot::render`）在 render/request_layout 阶段调用 `window.on_mouse_event(...)`。GPUI 0.3.0 在 `Window::on_mouse_event` 入口调用 `self.invalidator.debug_assert_paint()`（`gpui-0.3.0/src/window.rs:6447`），非 paint 阶段触发 `panicked at ...: this method can only be called during paint`；panic 发生在 `gelv-view-session` 线程的 GPUI 回调边界内，进程以 `0xC0000409 STATUS_STACK_BUFFER_OVERRUN` 中止（或 panic 后不退出而挂起，如 `runtime_image_gate`）。
- 引入提交：`fb62bca feat(scroll): 滚动收尾余项（出窗指针捕获、ScrollView 语义/UIA、…）`（`git blame` 935–957 行均为该提交）；不是 `517568d` 的 Select 收尾引入。
- 受影响：58 个测试二进制在 `cargo test` 全量中以 `0xc0000409` 退出（stderr 无测试 panic 文本，仅 `process didn't exit successfully`），另 `runtime_image_gate` 同一 panic 后挂起 >60 s：
  - `gelv-ui`（18）：`fixtures_app`、`fixtures_app_layout`、`fixtures_runtime`、`overlays_wiring`、`overlays_wiring_content`、`overlays_wiring_content_gaps`、`overlays_wiring_content_media`、`overlays_wiring_content_nested`、`overlays_wiring_content_text`、`overlays_wiring_content_toast`、`overlays_wiring_content_toast_visual`、`overlays_wiring_reduced`、`runtime_icon`、`runtime_icon_dark`、`runtime_icon_dark_high`、`runtime_icon_light_high`、`runtime_image`、`runtime_image_frames`。
  - `gelv-components`（14）：`component_behavior`、`component_behavior_batch2`、`component_behavior_batch3`、`component_behavior_batch4`、`component_behavior_select`、`component_behavior_select_closed`、`component_behavior_select_virtual`、`component_icon_behavior`、`component_motion_feedback`、`component_motion_feedback_reduced`、`component_semantics`、`component_text_behavior`、`image_behavior`、`virtual_list_behavior`。
  - `gelv-gallery`（18）：`keyboard_light_100`、`matrix_dark_100/125/150/200`、`matrix_dark_high_100/125/150/200`、`matrix_light_100/125/150/200`、`matrix_light_high_100/125/150/200`、`sections_light_100`。
  - `gelv-samples`（8）：`confirm`、`editor`、`editor_zoom`、`form`、`mail`、`workspace`、`workspace_compact`、`workspace_scale`。
- 单跑复现（用验证 worktree 已编译的二进制直接运行，不重新编译、不占构建锁）：
  - `target/debug/build/gelv-ui/b682d1c61c956650/out/runtime_icon-b682d1c61c956650.exe --nocapture --test-threads=1`：连续 2 次均 `exit 0xC0000409`，stderr 均为 `thread 'gelv-view-session' panicked at gpui-0.3.0/src/window.rs:6447:26: this method can only be called during paint`；`RUST_BACKTRACE=1` 栈帧：`WindowInvalidator::debug_assert_paint` → `Window::on_mouse_event<MouseMoveEvent, ...>` → `gelv_ui::adapter::view::…::render`（`view.rs:941`）；测试名 `runtime_icon_light_scene`。
  - `target/debug/build/gelv-components/b3930b8a859b4997/out/component_behavior-b3930b8a859b4997.exe --nocapture --test-threads=1`：`exit 0xC0000409`，同一 panic（测试 `button_and_icon_button_behave_over_real_window_input_and_pixels`）。
  - `target/debug/build/gelv-ui/90446b5d50f2c9a6/out/runtime_image_gate-90446b5d50f2c9a6.exe --nocapture --test-threads=1`：先打印同一 panic，随后挂起 >75 s（被手动终止）。
  - 环境变量/线程变体：`GELV_VISIBLE_WINDOWS=0` 与不设置该变量结果相同（均 `0xC0000409`）；`--test-threads=1` 无差别。与窗口是否可见、线程并发无关；单线程稳定崩溃。

### 2. `gelv-ui` lib 纯模型测试 3 项失败（稳定）

- `runtime::tests::closed_overlay_content_is_not_lowered_until_open`（`gelv/ui/src/runtime.rs:11450`）：`.expect_err("打开的浮层内容含 VirtualList 仍报可读诊断")` panic，实际 `layout_frame` 返回 `Ok`（输出 `…: true`），即打开的浮层内容含 `VirtualList` 未报诊断。
- `runtime::tests::overlay_content_split_pane_keyboard_and_pointer_drag`（`gelv/ui/src/runtime.rs:14348`）：拖动内容内分隔条 8dp 后断言 `split.first_fraction() > after_key + 0.05` 失败，实际 `0.6631579`。
- `runtime::tests::text_input_cpu_text_area_internal_scroll_follows_caret_and_wheel`（`gelv/ui/src/runtime.rs:12743`）：`Ctrl+End` 后内部滚动偏移 `0`，期望贴底 `66`（`(bottom - max_offset).abs() < 1.0` 失败）。
- 复现：直接运行已编译 lib 测试二进制 `target/debug/build/gelv-ui/da12794361c569d4/out/gelv_ui-da12794361c569d4.exe` 两次，均 `352 passed; 3 failed; 0 ignored`，exit 101。稳定失败，非抖动。

### 3. `gelv-ui` `api_surface` 守卫 2 项失败（稳定）

- `public_code_never_mentions_backend_types_or_draw_entrypoints`（`gelv/ui/tests/api_surface.rs:536`）：公共代码 `runtime.rs` 出现禁用底座标识符 `[App]` 共 18 处。
- `style_surface_builders_only_accept_token_handles_and_closed_types`（`gelv/ui/tests/api_surface.rs:700`）：`interaction.rs` 的 `fn collection` 暴露非白名单标识符 `[Collection]`、`fn range` 暴露 `[RangeValue]`（各 2 处）。
- 复现：直接运行已编译 `target/debug/build/gelv-ui/b7283420766d59ce/out/api_surface-b7283420766d59ce.exe` 两次，均 `19 passed; 2 failed`，exit 101。稳定失败。

### 4. clippy 11 个错误（`gelv-ui` lib，`-D warnings`）

- `gelv/ui/src/adapter/view.rs:220` `match` 可改 `?`（`question_mark`）；`:946` / `:955` 各 2 个：`let _ = view.update(...)` 的 `let_unit_value` 与 `ignored_unit_patterns`。
- `gelv/ui/src/runtime.rs:2681` `struct` 超过 3 个 `bool`（`struct_excessive_bools`）；`:5219` 缺分号（`semicolon_if_nothing_returned`）；`:5411` `let _scroll_synced` 单元绑定（`let_unit_value`）；`:7158` match 分支体相同（`match_same_arms`）；`:9333` 对 `Copy` 类型 `SplitGeometry` 调 `clone`（`clone_on_copy`）。
- `gelv/ui/src/semantics.rs:429` match 分支体相同（`match_same_arms`）。
- 合计 11 个错误（`error: could not compile gelv-ui (lib) due to 11 previous errors`）。确定性失败，无需重跑确认。

## 抖动项

无。所有观测到的失败均稳定复现；未发现已知易抖动测试的偶发通过/失败。说明：`input_script` 在全量中通过（1 passed，1.95 s）；`component_behavior*`、`overlays_wiring*` 等的失败归入上述 paint panic 稳定崩溃；`runtime_window`、`runtime_window_text`、`runtime_interaction`、`view_geometry_interaction`、`scroll_wiring*`、`text_wiring_window*` 等 60 个 `gelv-ui` 目标因 test 步骤超时未运行，无法判定抖动。

## trybuild

通过。三组 `compile_fail` 均运行并通过：`gelv-token --test compile_fail`（`typed_get_rejects_a_mismatched_value_type`，ok）、`gelv-ui --test compile_fail`（`api_sealing_compile_failures_hold`，ok，81.86 s）、`gelv-components --test compile_fail`（`batch1_component_compile_surface`，ok，156.96 s）。未出现 `.stderr` mismatch。

## 未运行的目标与覆盖缺口

`cargo test` 在 `runtime_image_gate` 处触发 2400 s 单步超时，余下 60 个 `gelv-ui` 集成测试目标未运行：`runtime_image_layout`、`runtime_image_layout_size`、`runtime_image_scale`、`runtime_interaction`、`runtime_layout`、`runtime_polish`、`runtime_window`、`runtime_window_text`、`screenshots`、`scroll`、`scroll_area`、`scroll_bar`、`scroll_bar_dark_100/125/150/200`、`scroll_bar_dark_high_100/125/150/200`、`scroll_bar_light_100/125/150/200`、`scroll_bar_light_high_100/125/150/200`、`scroll_chain`、`scroll_list`、`scroll_pointer_capture`、`scroll_stress`、`scroll_wiring`、`scroll_wiring_interaction`、`scroll_wiring_nested`、`scroll_wiring_pointer`、`semantics_snapshot`、`text_draw`、`text_errors`、`text_input`、`text_input_history`、`text_input_ime`、`text_input_properties`、`text_shape`、`text_wiring_primitive`、`text_wiring_state`、`text_wiring_window`、`text_wiring_window_binding`、`text_wrap_consistency`、`typography`、`typography_layout`、`typography_leaf`、`typography_shaper`、`uia_gate`、`uia_overlay`、`uia_runtime`、`view_geometry_interaction`、`view_geometry_layout`、`view_session`、`view_session_text`。doc-test 组同样未运行。

## 人工门禁与约束

真实 UIA/Narrator/中文 IME 人工门禁未运行，保持 Pending。本次未运行 perf-baseline/benchmark，未启动可见窗口（测试窗口保持默认静默离屏）。

## 结束状态

单跑诊断启动的测试进程均在超时后终止；gate 结束后检查 `Get-Process` 无本验证遗留的 cargo/rustc/测试 exe 或「格律」测试窗口。构建锁 `.git/gelv-build.lock` 在 deny 步骤开始时被 `gate-fix-2` 持有（wrapper 报 `owner token mismatch … not releasing` 后 deny 等待并正常完成），该锁归属修复 lane，不属于本次验证遗留。

## 建议（不代修）

1. `view.rs:941/950` 的窗口级指针监听只能在 paint 阶段注册（或改用 GPUI 允许的注册/转发路径）；修复这一处即可消除 58 个崩溃与 `runtime_image_gate` 挂起。
2. 修复 3 个 `runtime::tests` 断言（闭合浮层 VirtualList 诊断、内容内 SplitPane 拖动、TextArea `Ctrl+End` 内部滚动）。
3. 修复 2 个 `api_surface` 守卫违规（`runtime.rs` 公共代码 `App` 暴露、`interaction.rs` 的 `Collection`/`RangeValue` 裸类型）与 11 个 clippy 错误。
4. 修复合回 `integrate` 后冻结新快照，以 `verify/batch-5` 复跑完整四项；届时还需覆盖本次未运行的 60 个 `gelv-ui` 目标与 doc-test。
