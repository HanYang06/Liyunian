# 热载 / 延迟热载（dev-only）想法记录（2026-12-27）

## 结论（用户拍板方向）

- 定位：**讨巧、不追求高效，但开发够用**；dev-only，不进发布构建、不改公开 API。
- 三条路：A 普通热重启（watch→增量 build→带状态重启）；**A+ 延迟热载/重叠式双进程（主推）**；B dylib 热换（ABI/工具链风险大，暂不做，留作可选实验）。
- 资源热载（主题/token CSS、字体、图像、样例数据）成本最低，先做；主题按设计“重建宿主/换快照”即可。
- 不采用自造 UI IR/JSON schema 的路线（正式页面仍用 Rust API；编译产物/进程本身作为“中间态”）。

## A+ 延迟热载（重叠式双进程）协议

1. supervisor（常驻，gelv-dev watch）：watch 源码 → 增量构建新二进制；构建失败则旧进程照常跑。
2. 新进程预启动：按旧窗口**同一外框矩形**创建窗口（同 DPI/显示器/最大化状态；自绘边框或无原生标题栏最稳），不抢焦点（NOACTIVATE/SHOWNOACTIVATE），放在旧窗口**正下方**（SetWindowPos 插在旧窗口之后）——被旧窗口完全遮住用户看不见，但可见窗口能正常出帧/预热 GPU/恢复状态/画好首帧。
3. 安全点冻结：没有进行中的指针捕获/拖拽、无 IME 组字（或先提交/取消）、浮层无过渡；旧进程把“可转移状态清单”发给新进程：AppState 快照、焦点身份路径、roving/活动项、滚动偏移、选区/光标、悬停/按下、浮层状态、Toast 队列、窗口几何/DPI/主题/缩放。
4. 新进程应用增量、画好最终帧并 ack。
5. 换位（几十毫秒临界区）：旧进程（前台）`AllowSetForegroundWindow(new_pid)`/`SetForegroundWindow(new_hwnd)` → 新窗口 raise 到旧之上（同矩形，首帧已是新页面同状态）→ 旧窗口 hide/close 并停止 present。DWM 同一合成帧接续，无空窗/无闪。
6. 失败回退：新进程未 ready/首帧失败 → 旧进程继续跑；需要时退回 A（普通重启）。

## 三个难点与对策

- 位置控制：GetWindowRect/GetClientRect/GetDpiForWindow 交接；同屏内同矩形创建（GPUI 的 WindowOptions 屏外 bounds 会被拒绝，别甩屏外）；自绘边框免原生标题栏差异。
- 层叠：新窗口在旧窗口下方预渲染（不 cloaking 的 DWM cloaked 是否派帧需实测）；换位时 raise 新→隐藏旧；前台锁由旧进程（前台）让给新进程；焦点/IME/键盘布局随之转移。
- 事件路由：换位前输入只进旧窗口（新窗口不激活所以不收事件）；T0 快照预渲染 + 安全点最后增量 + 短临界区保证不丢输入、不双收；安全点迟迟不到就延迟到松开/空闲（“延迟”的含义）。指针捕获/拖拽/IME 组字进行中时等安全点。

## 验证顺序（先证伪再集成）

1. Win32 冒烟（不用 GPUI）：两个自绘无边框同矩形窗口，A 在前台、B 在下预渲染，脚本换位→高速截帧数空帧/闪动。
2. 接入 GPUI：新进程创建窗口放旧窗口下方、不激活时能否正常出帧（小 Win32 垫片，放 dev/实验 crate 或 adapter/app.rs 受控 unsafe）。
3. 状态交接：用 samples::workspace / samples::mail 做试验页（纯状态机），验焦点/滚动/输入/选区/浮层保持一致。
4. 再把 gelv-dev watch supervisor（构建 + 双进程生命周期 + 换位信号）做成 devtools；普通重启 A 作为回退。

## 与其它候选的关系

- 内置 Inspector（读 ViewGeometry/语义快照/FrameScene）是低风险、立刻有用的 devtools 第一项；热载在其后。
- 业务方向：先用一条真实业务页压测基座，再从摩擦处补 devtools。
- 本记录只是想法与方向，不阻塞当前 gate（tree-b3dc2acaf50a3ea5 的 final-gate-rerun / gate-merge-main）。
