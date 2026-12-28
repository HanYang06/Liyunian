# 鼠标点击只在一个窗口生效的事故与排查（2026-12-27）

## 症状

用户整机鼠标点击除 DSH 窗口外全部无效（VSCode、任务管理器等点不动），键盘正常；鼠标指针本身可移动。此前桌面还出现过 perf_baseline 的幽灵窗口（已单独立案修复：view_perf 窗口离屏 + 脚本清理）。

## 排查（按文档化的 Win32 手段，不猜）

- `WindowFromPoint` 采样：点下方是 DeepSeek Harness 的 `Chrome_RenderWidgetHostHWND`（前台窗口 = DSH）；屏幕 1536×864（125%），采样点无误。
- `GetGUIThreadInfo` 全线程扫描：**无任何线程持有 hwndCapture**；前台线程 flags=0、无 moveSize/menuOwner。
- `GetAsyncKeyState`：左右键均未按下；`GetCursorInfo`：光标可见；`GetClipCursor`：全屏（0,0,1536,864）。
- 已杀掉的 `text_wiring_window` 挂起测试进程（verify/batch-5）曾是可疑对象（它抓过鼠标/长时间挂起），杀掉后未立即恢复，说明并非（仅）它持有捕获。
- Web 检索到同类 Microsoft Q&A："Mouse only works on one window ... how to restore normal operation"——症状一致，指为 Windows 11 shell 层鼠标输入误路由的 bug（用户的案例同样键盘正常、任务栏/开始菜单点不动、重启/取消对话框后恢复）。

## 处置与结果

- 先重启 explorer.exe（任务栏重建）→ 暂未恢复；
- 用户 **Win+L 锁屏 → 解锁** 后恢复正常（与 Q&A 中“重置 shell 输入状态”一致）。

## 教训 / 测试侧后患

- 真实窗口测试（尤其带 pointer_down→move→up 拖选的 `text_wiring_window`）在挂起时可能长时间占着输入/窗口状态；它在本轮 gate 中挂起 >60s 且无法自然结束——需修挂起原因、给真实窗口测试加合理超时兜底，并确保 test-support 下不触发真实 OS 鼠标捕获（或在结束时 ReleaseCapture）。
- gate 脚本单步超时 2400s 对“测试二进制挂起”太宽；可给 `cargo test` 加更细的超时/挂起检测（例如每个测试目标单独限时，或日志 60s 无进展告警）。
- 开发期“幽灵窗口/输入被抢”类问题优先用系统工具排查（WindowFromPoint、GetGUIThreadInfo、GetAsyncKeyState、GetClipCursor、GetCursorInfo），并查同类公开记录；常见恢复：重启 explorer.exe、Win+L、注销/重启。
