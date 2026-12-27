# gelv-samples

格律 M6 的五个薄集成样例（engineering-foundation.md §4.5）：

| 样例 | 模块 | 验证 |
| --- | --- | --- |
| 邮箱式多栏 + 虚拟列表 | `samples::mail` | 滚动、选中、键盘、浮层 |
| 工作区三栏与面板 | `samples::workspace` | SplitPane、Adaptive、主题 |
| 设置/表单页 | `samples::form` | 输入、校验、加载与提交（已交付：TextField/TextArea/Select/RadioGroup/Checkbox/Switch/Button + 错误/加载/Toast；真实窗口 `tests/form.rs`） |
| 删除确认模态流 | `samples::confirm` | 焦点陷阱、归还与危险操作 |
| 大文本与中文编辑 | `samples::editor` | IME、排版与缩放 |

样例只验证原语组合与公开 API 成立，不引入业务存储、网络或真实邮件协议。

## samples::form（设置/表单页，2026-12-27 交付）

- 状态/消息：`FormState`（名称/备注 `TextInputState`、`digest: Option<Digest>` + `digest_open`、`plan: Option<Plan>`、`notifications`/`sound`、`saving`、三处字段错误、`submitted`、`last_toast_end`）与 `Msg`（NameChanged/NotesChanged/DigestChanged/DigestOpenChanged/PlanChanged/NotificationsChanged/SoundChanged/Save/Saved/SaveFailed/Undo/Reset/ToastRemoved）；`update` 是纯状态机（异步完成由页面投递 `Saved`/`SaveFailed`）。
- 校验：显示名称去空白后必填且 ≤32 字符（`显示名称不能为空`/`显示名称最多 32 个字符`）；备注 ≤120 字符（`备注最多 120 个字符`）；摘要频率必选（`请选择摘要频率`）；首错由「保存」产生，之后字段变化即时重校验；错误非空即 invalid 并取代说明。
- 保存：校验失败时字段错误 + 危险 Toast；通过后记录保存前快照、进入加载（全部字段 disabled、保存按钮 loading、重复 Save 忽略）、名称去首尾空白；`Saved` → 计数并弹成功 Toast（动作「撤销」+ 关闭）；`SaveFailed` → 结束加载并弹危险 Toast；「撤销」恢复保存前快照（含未去空白名称、digest/plan/开关）；「恢复默认」清空值/错误/加载并保留保存次数。
- 实现：`src/samples/form.rs`；测试 `tests/form.rs`（CPU 状态机 + 真实窗口 `ViewSession` 1 项：键盘输入/校验/加载/Enter 提交/成功与失败 Toast/撤销动作/关闭按钮/重置）。
- 缺口：Select 展开列表的真实窗口交互依赖尚未合入的 m4-overlays-content（测试用 `Msg::DigestChanged` 模拟已选）；详情见 `docs/notes/2026-12-27-samples-form.md`。
