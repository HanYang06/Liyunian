//! 五个集成样例模块（各 lane 在 `samples/mod.rs` 登记自己的 `pub mod <name>;` 与 `src/samples/<name>.rs`）。

pub mod editor;
pub mod form;
pub mod workspace;

/// 删除确认模态流样例（Dialog 危险确认 + Menu/Popover/Toast、焦点陷阱/初始焦点/归还与键盘-only 操作）。
pub mod confirm;

/// 邮箱式多栏布局与虚拟列表示例（收件箱/已发送/归档 + 虚拟邮件列表 + 阅读栏；滚动、选中、键盘与浮层）。
pub mod mail;
