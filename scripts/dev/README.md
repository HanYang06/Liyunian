# `scripts/dev`：开发治理（构建锁 / 合并锁 / 进程治理 / 运行日志）

Windows-first 的开发基础设施脚本，Windows PowerShell 5.1 与 PowerShell 7 均可运行。脚本只做“治理与观察”，
实际执行的仍是标准 Cargo 命令（`cargo check/test/clippy/fmt…`），不改变构建语义；所有入口统一以英文 ASCII
输出，避免控制台代码页问题（日志文件统一 UTF-8）。

| 文件 | 作用 |
| --- | --- |
| `gelv-common.ps1` | 公共库：仓库/锁/日志根定位、锁状态与获取释放、进程归属匹配、受治理运行与日志聚合。可 dot-source 后在 lane 自己的 PowerShell 脚本里使用。 |
| `gelv-dev.ps1` | 入口：`-Run "<命令>"` 受治理运行；`-List/-Clean/-CleanStale` 进程治理；`-Lock/-Unlock/-LockStatus/-CleanStaleLock` 合并锁。 |
| `gelv-cargo.ps1` | `cargo` 包装：cargo 参数原样透传（避免 `-p` 等被 PowerShell 参数绑定吞掉），消费 `-Gelv*` 开关后走与 `-Run` 相同的受治理运行。 |
| `gelv-logs.ps1` | 日志查询与轮转：`-List`、`-Latest`、`-Tail N`、`-Lane`、`-Task`、`-RunId`、`-Path`、`-Grep`、`-Failures`、`-Clean`。 |
| `check-docs.ps1` | 文档交叉守卫（只读、不构建）：设计文档与 token key（精确边界）/ 根导出名 / 公开模块名 / 内核组件、全仓有效 Markdown 的本地链接（含引用式定义与引用核对）、设计 / 教程 / 过程记录索引与入口链接核对；退出码 0 通过、1 失败。 |
| `gelv-gate.ps1` | 闸门四项验证脚本：在 `-RepoRoot` 指定的快照工作树依次跑 fmt / clippy / test（`--no-fail-fast`）/ deny，每项经 `gelv-dev.ps1 -Run` 取构建锁并复制完整日志到 `-OutDir`，写 `summary.md`（快照、结果表、失败提取、耗时）；退出码 0 全过 / 1 有失败 / 75 锁等待超时 / 64 参数错误。运行手册见 `docs/notes/2026-12-27/2026-12-27-gate-runbook.md`。 |

所有脚本都可在任意工作目录下调用（建议用仓库/工作树根的相对路径 `scripts/dev/...`，或直接写绝对路径）。

## 1. 锁协议

两种锁都是**目录**（`New-Item -ItemType Directory` 原子创建，已存在则失败），目录内 `owner.txt` 记录：

```text
lane=<lane>
task=<task>
pid=<持有者调用方 PID>
locker_pid=<执行获取动作的进程 PID>
time=<ISO 8601>
purpose=<用途>
token=<随机 GUID>
```

陈旧判定：`owner.txt` 的 `pid` 对应进程已不存在，或锁龄（`owner.txt` 的 mtime）超过阈值（默认 10 分钟）；
缺少 `owner.txt` 时只有年龄超阈值才判陈旧（避免把正在写入标记的新锁当陈旧）。清理陈旧锁用目录原子改名到
`<lock>.stale-<随机>` 再删除，最大程度避免多个等待者互相误删；仍属尽力而为。

### 1.1 合并锁 `.git/integrate.lock`（与构建锁分离）

合并锁串行化对 `integrate` 的**短临界区**。它不由构建锁阻塞；持锁期间不跑构建/测试。

- 进入临界区前先在自己的 worktree 完成 `git rebase integrate` 与全部冲突解决、基本检查。
- 取锁（等待默认 60 秒；可用 `-LockTimeoutSec` 调整；拿不到返回退出码 75）：

  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 `
    -Lock -Lane runtime-core -Task task-76 -Purpose "merge silent test windows"
  ```

- 持锁期间只做：确认主工作树 `D:/Project/Liyunian` 干净且在 `integrate` 上、复核 `integrate` HEAD 未变、
  `git -C D:/Project/Liyunian merge --no-ff task/<name> -m "merge: task/<name> ..."`。
- 合并冲突：`git -C D:/Project/Liyunian merge --abort`，**立即**释放锁，再回自己的 worktree 解冲突并重试。
- 释放：

  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -Unlock -Lane runtime-core
  ```

  同名 lane、同一调用方进程（见下）或持有者进程已退出时允许释放；否则拒绝并返回退出码 4，确认后可 `-Force`。
- 查看/清理陈旧锁（同时覆盖合并锁与构建锁）：

  ```powershell
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -LockStatus
  powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -CleanStaleLock -StaleMinutes 10
  ```

  输出为固定字段单行：`merge_lock: path=... exists=True lane=... task=... pid=... alive=True age_sec=... stale=False reason= purpose=... time=...`。
  只有 `stale=True`（owner 进程退出，或年龄超过 `-StaleMinutes`）的锁会被删除；仍被存活持有者持有时只报告 `not stale, kept`。
- **推荐写法（在同一个 PowerShell 脚本里 try/finally）**：

  ```powershell
  . scripts/dev/gelv-common.ps1
  $lock = Enter-GelvMergeLock -Lane runtime-core -Task task-76 -Purpose "merge x" -TimeoutSec 60
  if (-not $lock.acquired) { exit 75 }
  try {
      git -C D:/Project/Liyunian merge --no-ff task/m4-dev-infra -m "merge: task/m4-dev-infra ..."
      if ($LASTEXITCODE -ne 0) { git -C D:/Project/Liyunian merge --abort }
  } finally {
      Exit-GelvMergeLock -Token $lock.Token
  }
  ```

  函数方式记录的 `pid` 是当前脚本进程（持锁期间存活，脚本崩溃即判陈旧），释放用 token 校验；
  跨命令行的 `-Lock` / `-Unlock` 记录的是**调用方父进程的父进程**（一次性工具 shell 之外仍存活的会话/终端进程，
  例如 DSH harness 的 node 进程或交互式终端宿主），因此分两条命令持锁期间不会因外层 shell 退出立刻变陈旧；
  该进程退出或锁龄超过 `-StaleMinutes` 时仍判陈旧。需要显式指定持有者时用 `Enter-GelvMergeLock -OwnerPid`。

### 1.2 构建锁 `.git/gelv-build.lock`（串行化重负载运行）

`gelv-dev.ps1 -Run` 与 `gelv-cargo.ps1` 默认在运行前原子获取构建锁，命令结束（含异常/超时）在 `finally` 里校验
token 后释放；等待默认 900 秒（`-LockTimeoutSec` / `-GelvLockTimeoutSec` 可调），等待超时返回退出码 75 且不执行命令。
`-NoBuildLock` / `-GelvNoBuildLock` 可跳过（只记日志，适合 `git status` 之类轻命令）。陈旧判定同上（默认 10 分钟）。

## 2. `gelv-dev.ps1`

### 2.1 受治理运行 `-Run`

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 `
  -Run "cargo test -p gelv-ui --test runtime_layout --locked" `
  -Lane runtime-core -Task task-76 -Label runtime_layout
```

- 命令在**当前工作目录**（`Get-Location`）执行；`-Run` 是一段 PowerShell 命令文本（可含 `;`），以子进程原样退出码返回。
- 子进程：同版本 shell（`pwsh` 或 `powershell.exe`）运行临时包装脚本 `command.ps1`，窗口隐藏（`-WindowStyle Hidden`），
  默认 `BelowNormal` 优先级（`-NormalPriority` 保持 Normal）；输出实时转发到控制台并完整落盘。
- 环境：对子进程设置 `CARGO_BUILD_JOBS` = `-Jobs` 或 `GELV_JOBS` 或已有 `CARGO_BUILD_JOBS` 或默认 **4**；
  `-SharedTarget` 或 `GELV_SHARED_TARGET=1` 时设置 `CARGO_TARGET_DIR=<git 公共目录>/gelv-shared-target`。运行结束后恢复原环境。
- 超时：`-TimeoutSec N`（默认 0 不限时）；超时用 `taskkill /PID <子进程> /T /F` 杀整棵进程树并返回 **124**。
- `-Quiet` 不转发子进程输出到控制台（日志仍完整）。
- 退出码：子进程原样退出码；调用参数错误 64；构建锁等待超时 75；运行超时 124。读取方式：生成的 `command.ps1` 在 `exit` 前把最终 `$LASTEXITCODE` 写入 `runs/<run_id>/exit_code.txt`，wrapper 优先读该 marker；无 marker 时回退到 `WaitForExit()`/`Refresh()` 后的 `Process.ExitCode`，仍为 `$null` 时按失败 `1` 处理并打印警告（不把 `$null` 转成 0）。`meta.json`、`log.txt` 尾部 `exit_code:`、`index.jsonl` 与 `-Failures` 均与真实退出码一致。（2026-12-27 补修：Windows PowerShell 5.1 的 `Start-Process -PassThru` 未等待时 `ExitCode` 可能为 `$null`，此前会显示假 `exit=0`。）

### 2.2 进程治理 `-List` / `-Clean` / `-CleanStale`

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -List
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -CleanStale -ProcessStaleMinutes 30
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-dev.ps1 -Clean   # 仅在确认无其他 lane 构建时使用
```

- 只**列出**（`-List`）或停止匹配的仓库进程：`cargo.exe`/`rustc.exe`/`rustdoc.exe`/`clippy-driver.exe`（命令行、
  可执行文件路径或祖先命令行含主仓库根 `D:/Project/Liyunian\` / `D:/Project/Liyunian-worktrees\`，或由本脚本登记），
  以及 `ExecutablePath` 位于仓库/worktree `target\...` 或 `.git\gelv-shared-target\...` 下的 `.exe`（测试可执行文件、
  示例、build script）。可通过 `GELV_EXTRA_ROOTS`（分号分隔）加入额外目录前缀。
- 排除当前进程及其全部祖先链；不匹配其它项目的 cargo/rustc；不杀 `pwsh`、agent、IDE 等进程。
- `-Clean` 停止所有匹配进程（对并发 lane 有破坏性）；`-CleanStale` 只停止 `AgeMinutes >= -ProcessStaleMinutes`（默认 30）
  或父进程已退出的孤儿进程。二者以 `taskkill /T /F` 结束进程树，失败再用 `Stop-Process -Force` 兜底。
- 通过 `-Run`/`gelv-cargo.ps1` 启动的子进程会在 `.git/gelv-processes/<pid>.json` 登记，退出即删除，死进程登记在扫描时清理。

### 2.3 合并锁维护

见 §1.1。`-CleanStaleLock` 同时检查 `.git/integrate.lock` 与 `.git/gelv-build.lock`；`-LockStatus` 同时打印两行状态。

## 3. `gelv-cargo.ps1`

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-cargo.ps1 `
  -GelvLane runtime-core -GelvTask task-76 -GelvLabel runtime_layout `
  test -p gelv-ui --test runtime_layout --locked
```

脚本没有 `param` 块：cargo 的 `-p`、`--test`、`-j` 等原样进入 `$args` 并传给 cargo。包装器只消费 `-Gelv*`：
`-GelvLane`、`-GelvTask`、`-GelvLabel`、`-GelvJobs`、`-GelvTimeoutSec`、`-GelvLockTimeoutSec`、`-GelvStaleMinutes`、
`-GelvSharedTarget`、`-GelvNormalPriority`、`-GelvNoBuildLock`、`-GelvQuiet`；也可用环境变量 `GELV_LANE`、`GELV_TASK`、
`GELV_JOBS`、`GELV_SHARED_TARGET`。示例 `scripts/dev/gelv-cargo.ps1 -GelvTask task-76 pkgid -p gelv-ui` 会走完整
受治理运行（构建锁 + 日志）。

## 4. `gelv-logs.ps1` 与日志布局

日志根：默认 `<主工作树根>-logs`，即 `D:/Project/Liyunian-logs`，可用 `GELV_LOG_DIR` 覆盖。目录布局：

```text
<logRoot>/
  index.jsonl                       # 每次运行一行 JSON 摘要（run_id/started_at/duration_sec/lane/task/label/command/cwd/exit_code/timed_out/jobs/shared_target/log_path）
  latest.txt                        # 最近一次运行的 log.txt 路径
  runs/<run_id>/                    # run_id = <yyyyMMdd-HHmmss>-<lane>-<task|label>-<4位随机>
    log.txt                         # 头（时间/lane/task/cwd/command/jobs/shared_target/priority/build_lock/timeout）+ 合并输出 + 尾（exit_code/timed_out/duration/log 路径）+ 失败尾部
    stdout.out / stderr.err         # 分离的完整输出（UTF-8，子进程重定向）
    meta.json                       # 本次运行全部元数据（含 pid、stdout/stderr 路径、run_dir 等）
    command.ps1                     # 本次实际执行的包装脚本（可复现）
```

查询：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -List -Limit 20
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Latest
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Tail 60
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Lane runtime-core -Task task-76 -Tail 40
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Failures -Limit 5      # 失败运行表 + 每个失败的最后 20 行（-Tail 调整，0 只看表）
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Grep "error\[E" -Lane runtime-core   # 正则搜索，输出 run_id:行号: 文本
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -RunId <run_id> -Tail 100
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Path D:\some\log.txt -Grep foo
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-logs.ps1 -Clean -MaxFiles 200 -MaxTotalMB 512
```

- 无参数默认：最近一次运行日志的最后 80 行。`-Latest` 单独使用打印最近一次运行的元数据与路径（配合 `-Tail` 才输出内容）。
- `-Lane`/`-Task` 是精确匹配过滤，同时作用于 `-List`、`-Failures`、默认尾读与 `-Grep`；`-Limit` 默认 20（0 表示全部）。
- `-Clean` 从最旧运行目录开始删除，直到保留数量 ≤ `-MaxFiles`（默认 200）且总大小 ≤ `-MaxTotalMB`（默认 512）；
  同步重写 `index.jsonl`（去掉已删除运行与损坏行）并在必要时更新 `latest.txt`。日志根由所有 lane 共享，不要手工删除其他 lane 的运行记录。

## 5. 并发与取舍

- **默认并发 4**（`CARGO_BUILD_JOBS`）给多 lane 并行留余量；可用 `-Jobs`/`GELV_JOBS` 提高。
- **默认子进程 BelowNormal**，降低多个 lane 同时编译时对交互与测试进程的抢占；`-NormalPriority` 关闭。
- **默认每 worktree 独立 `target/`**：无共享锁竞争、可用 `cargo` 自带的增量缓存，磁盘占用大。`-SharedTarget`/
  `GELV_SHARED_TARGET=1` 将 `CARGO_TARGET_DIR` 指向 `.git/gelv-shared-target`：跨 lane 共享编译产物、节省磁盘与重复编译，
  但共享 target 的 Cargo 文件锁会让构建阻塞在 Cargo 内部（与构建锁叠加），且不同分支同时构建时指纹频繁失效；按需启用。
- 构建锁串行化**所有**经包装器的运行（即便 `-Run` 是轻命令）；轻命令可加 `-NoBuildLock` 或直接运行。

## 6. 已知限制

- 进程归属匹配基于 `Win32_Process` 的 `CommandLine`/`ExecutablePath` 与登记表：直接由其它 shell 启动、命令行与路径都
  不含仓库根且未登记的 `cargo` 无法归属（不会误杀，只是不可见）；其子 `rustc`/测试可执行文件通常仍可被识别。
- 陈旧锁清理与释放存在极小的竞态窗口（检查→改名/删除之间）；协议上临界区很短，避免手工长时间占锁。
- `-Lock` 的持有者 PID 取调用方父进程的父进程：若从极短的临时 shell 启动且父进程随即退出，锁会因 PID 消失被判陈旧；
  这种情况请在同一个脚本里用 `Enter-GelvMergeLock`/`Exit-GelvMergeLock`，或给 `-OwnerPid` 传一个存活进程 PID。
- 脚本不做构建缓存管理、不自动合并、不替换 Cargo 命令；日志不自动清理，需要时手动执行 `gelv-logs.ps1 -Clean`。
- 测试窗口静默（`gelv/ui` 的 `test-support` 默认）不在本目录文档展开：见 `docs/notes/2026-12-27/2026-12-27-dev-infra.md`。

## 7. 自测（2026-12-27 实测）

以下均在分支 `task/m4-dev-infra-scripts` 上实测（日志根 `D:/Project/Liyunian-logs`）：

- PowerShell 7.7.1 与 Windows PowerShell 5.1.26100 下 `gelv-dev.ps1` / `gelv-logs.ps1` / `gelv-cargo.ps1` 均可运行；
  中文输出在日志与查询结果中为正确 UTF-8。
- 并发构建锁：同时启动 A（sleep 3s）与 B（sleep 2s），两者 `started` 同为 15:52:42；日志内 A start 15:52:43.022 →
  A end 15:52:46.040，B start 15:52:47.066 → B end 15:52:49.082；B 控制台打印 `waiting for lock ... held by lane=runtime-core task=task-76`；
  运行时长 A=4.151s、B=7.115s（B 等待后才执行）。
- 超时：`-TimeoutSec 4` 运行 `Start-Sleep -Seconds 30` 返回退出码 124（约 6s 内结束并杀掉进程树）。
- 失败捕获：退出码 7 的运行在日志与控制台输出 `FAILED exit=7` 与 stderr 失败尾部；`gelv-logs.ps1 -Failures`、`-Grep`、`-List`、`-Tail` 工作正常。
- 合并锁：取锁后另一 lane 名在 1s 内拿不到（退出码 75 并打印持有者）；`-Unlock` 被不同 lane 拒绝（退出码 4，`-Force` 可释放）；
  死亡 PID 的锁在 `-LockStatus` 显示 `stale=True reason=owner_pid_not_alive`，随后被等待者自动清理后成功获取；
  存活 PID 但锁龄 20 分钟的锁在 `-StaleMinutes 10` 下 `stale=True reason=age_exceeds_threshold` 并被 `-CleanStaleLock` 删除。
- 环境传递：`-Jobs 6 -SharedTarget` 时命令内读到 `CARGO_BUILD_JOBS=6`、`CARGO_TARGET_DIR=<git>\gelv-shared-target`、
  `PriorityClass=BelowNormal`；`-NormalPriority -NoBuildLock` 时为 `Normal` 且日志 `build_lock: False`。
- 轮转：隔离 `GELV_LOG_DIR` 下 4 次运行执行 `-Clean -MaxFiles 2` 删除最早的 2 次，保留最新 2 次并重写索引。
- 进程列表：`-List` 在他 lane 正在编译时列出其 cargo/rustc 与 target 下测试可执行文件（`matched_by` 为 ancestor-path/own-path/target-exe/registry），
  不列出当前 shell/agent 进程。

## 8. `check-docs.ps1`（文档交叉守卫）

把设计文档与公开导出名、公开模块名、必需 token key、内核组件名、仓库内有效 Markdown 文档的本地链接（含引用式链接）、教程与过程记录索引及入口链接的核对固化为可重复运行的工具（engineering-foundation.md §6 与 §10）。只读仓库文本，不调用 Cargo、不取构建锁，可在任意工作目录运行：

```powershell
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/check-docs.ps1
# 或在特定 worktree: powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/check-docs.ps1 -RepoRoot D:/Project/Liyunian-worktrees/<name>
```

检查项与失败信息（ASCII 输出，退出码 0/1）：

- 106 个必需 token key：从 `gelv/theme/src/role.rs` 的 `STANDARD_ROLES` 解析完整 key（断言 106），与 `gelv/ui/src/tokens.rs` 的 106 个句柄 key 集合相等，并要求每个 key 以完整 key 边界出现在 `docs/design/liyunian-gelv/*.md`——前一个与后一个字符都不得是字母、数字、`.`、`_` 或 `-`，所以 `space.1` 不会被 `space.10` 满足，`type.body` 不会被 `type.bodystrong` 满足，`color.focus.ring` 不会被 `color.focus.ringoffset` 满足。
- `gelv/ui/src/lib.rs` 与 `gelv/components/src/lib.rs` 的根 `pub use` 名字：每个导出名必须出现在设计文档的「反引号标识符集合」中；脚本内的 `$ExportAliases`（导出名 → 文档别名）与 `$ExportAllowMissing` 是显式逃生口，默认空，优先修文档或加别名。
- `gelv/ui/src/lib.rs` 与 `gelv/components/src/lib.rs` 的 `pub mod` 公开模块名：每个模块名同样必须出现在设计文档的「反引号标识符集合」中；缺失时报告 `[check-docs] FAIL: <crate> public module '<name>' is not a backticked identifier in design docs`。
- 26 个内核组件名（Text、Icon、Image、Surface、Divider、Button、IconButton、TextField、TextArea、Checkbox、RadioGroup、Switch、Select、Tabs、ListRow、ScrollArea、VirtualList、SplitPane、Tooltip、Menu、Popover、Dialog、Toast、Spinner、Progress、Badge）：必须是 `gelv_ui`/`gelv_components` 根导出、`kernel-components.md` 中有对应 `### <name>` 小节且文档中以反引号出现；出现额外组件标题也失败。
- 本地链接：覆盖仓库内全部有效 Markdown 文档（所有 `*.md`，排除 `target/`、`.git/`、`.agents/worktrees/` 与 `experiments/`）：设计文档与设计入口 README、根 `README.md`、`docs/README.md`、`docs/roadmap.md`、`docs/todo.md`、全部教程与过程记录，以及各 crate/脚本/资产/基线 README、`AGENTS.md` 与 `.agents/skills` 文档。扫描前先剥离代码围栏（反引号围栏与 `~~~` 围栏）与行内代码 span（`` `...` `` 及更长反引号串），再解析内联 Markdown 链接与引用式链接定义（`[label]: target`）；外链（`http:`/`https:`/`mailto:` 等）、纯 `#锚点` 与协议相对链接不检查；支持 `<...>` 包裹并剥除 `#fragment`，相对路径解析后的目标必须存在。内联链接失败报告 `[check-docs] FAIL: broken link in <文件>: <链接>`；引用定义失败报告 `[check-docs] FAIL: broken reference link in <文件>: [<label>]: <目标>`。
- 引用式链接：显式引用 `[text][label]` 与折叠引用 `[label][]` 必须指向本文件内已定义的引用标签；标签按 CommonMark 简化规则比较（不区分大小写，内部空白折叠为单个空格）。未定义时报告 `[check-docs] FAIL: undefined reference in <文件>: [<text>][<label>]`。引用定义自身也校验相对目标是否存在；外链与纯锚点定义只登记标签，不做文件存在性检查。
- 索引完整性：设计入口 README 必须相对链接全部设计文档，`docs/guides/README.md` 必须相对链接全部教程，`docs/notes/README.md` 必须相对链接全部过程记录（份数按目录内实际文件自动核对，不写死在 README 里）；缺失时报告 `[check-docs] FAIL: <索引文件> index does not link <类别> <文件名>`。
- 入口可发现性：根 `README.md` 必须链接 `docs/README.md`、设计/教程/过程记录三个入口 README、`docs/roadmap.md` 与 `docs/todo.md`；`docs/README.md` 必须链接设计/教程/过程记录三个入口 README、`docs/roadmap.md` 与 `docs/todo.md`。链接按剥除 `#fragment` 后的完整目标路径（Windows 下不区分大小写）比较，缺失时报告 `[check-docs] FAIL: <文件> does not link entry <目标>`。

运行输出的汇总行格式为 `[check-docs] checked <design docs> design docs, <token keys> token keys, <gelv_ui exports> gelv_ui exports, <gelv_components exports> gelv_components exports, <gelv_ui modules> gelv_ui modules, <gelv_components modules> gelv_components modules, <kernel components> kernel components, <local links> local links in <link-checked docs> link-checked docs, <guides> guides, <notes> notes`，通过时后跟 `[check-docs] PASS`；各计数依次是被检查的设计文档份数（设计文档与设计入口 README）、角色清单中必需的 token key 数、两个 crate 的根导出名数、两个 crate 的公开模块（`pub mod`）数、内核组件名数、解析到的本地相对链接数（内联链接与本地引用定义目标之和）与参与链接检查的 Markdown 文档份数、教程索引覆盖的教程数、过程记录索引覆盖的过程记录数，均随仓库文档与导出变化，不在本 README 写死。失败时在汇总行之后逐条打印 `[check-docs] FAIL: ...`，最后打印 `[check-docs] FAILED with N problem(s)` 并以 1 退出（通过为 0）。新增公开导出、公开模块或 token 角色时，先补设计文档（含反引号）再更新本守卫的期望计数/别名表；新增教程或过程记录时在对应索引 README 中补链接。

## 9. `gelv-gate.ps1`（闸门四项验证）

把“冻结快照 → 四项标准检查 → 失败提取 → 摘要”固化为一条命令，配合运行手册 `docs/notes/2026-12-27/2026-12-27-gate-runbook.md` 使用。Windows PowerShell 5.1 与 PowerShell 7 兼容，任意工作目录可调用。

```powershell
# 在 verify/batch-N 快照工作树内（脚本随工作树版本走）
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -DryRun -Snapshot <commit>   # 只解析快照/输出目录并打印四项命令
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -Snapshot <commit> -TimeoutSec 2400
powershell -NoProfile -ExecutionPolicy Bypass -File scripts/dev/gelv-gate.ps1 -Help
```

- 参数：`-RepoRoot`（默认脚本所在仓库/工作树根）、`-Snapshot`（默认当前 HEAD；写进摘要并核对与 HEAD 是否一致）、`-OutDir`（默认 `<日志根>/gate-<shortsha>-<yyyyMMdd-HHmmss>`）、`-Jobs`（默认 4）、`-NoBuildLock`（透传给 wrapper；仅轻量不编译时使用）、`-TimeoutSec`（单步超时透传，0=不限，到点 124）、`-LockTimeoutSec`（构建锁等待，默认 900）、`-DryRun`、`-Help`。
- 四项按顺序执行，均经 `scripts/dev/gelv-dev.ps1 -Run`（`-Lane verifier -Task gate -Label gate-<sha>-<ts>-<step>`）：`cargo fmt --all -- --check`、`cargo clippy --workspace --all-targets --all-features --locked -- -D warnings`、`cargo test --workspace --locked --no-fail-fast`、`cargo deny check`。每步自动取/释放构建锁；除锁等待超时（75）外，某步失败不会跳过后续步骤。
- 输出：`<OutDir>/fmt.log`、`clippy.log`、`test.log`、`deny.log`（各步 wrapper `log.txt` 的完整副本，含头/尾与 failure tail；原始文件仍在 `<日志根>/runs/<run_id>/`）；`<OutDir>/summary.md`（Result、Snapshot/HEAD/dirty、版本与环境、四项表、test 合计、每步 run_id、失败目标/测试名提取、已知抖动提醒、日志清单）。控制台打印摘要（含失败片段）。
- 失败提取（`FAILED` 大小写敏感）：`FAILED`、`test result: FAILED`、`^error\[`、`^error: `、`panicked at `；fmt 加 `^Diff in `；deny 加 `^error`；无命中时回退到日志末 8 行。
- 退出码：`0` 四项全过；`1` 任一步失败或超时；`75` 构建锁等待超时（该步未执行、后续标 `NOT_RUN`）；`64` 参数/仓库/快照错误；`-Help`/`-DryRun` 为 0。
- 自测（2026-12-27，`task/gate-runbook`）：PS 5.1.26100 与 7.7.1 的 AST 解析无错误；PS 5.1 `-Help` exit 0；PS 5.1/7 `-DryRun`（含其它 cwd 调用）解析正确且不执行；无效快照 exit 64；在临时 git 仓库（无 Cargo.toml）用 `-NoBuildLock -TimeoutSec 60` + 隔离 `GELV_LOG_DIR` 冒烟：四项真实失败退出码（1/101/101/1）传递正确，日志复制与 `summary.md`（失败提取 + 末尾回退）正常，gate exit 1，~10 s，无编译、不占锁。真实全量 gate 待 lead 通知后在最新 `integrate` 快照上首次使用。

