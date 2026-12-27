# gelv-samples

格律 M6 的五个薄集成样例（engineering-foundation.md §4.5）：

| 样例 | 模块 | 验证 |
| --- | --- | --- |
| 邮箱式多栏 + 虚拟列表 | `samples::mail` | 滚动、选中、键盘、浮层 |
| 工作区三栏与面板 | `samples::workspace` | SplitPane、Adaptive、主题 |
| 设置/表单页 | `samples::form` | 输入、校验、加载与提交 |
| 删除确认模态流 | `samples::confirm` | 焦点陷阱、归还与危险操作 |
| 大文本与中文编辑 | `samples::editor` | IME、排版与缩放 |

样例只验证原语组合与公开 API 成立，不引入业务存储、网络或真实邮件协议。
