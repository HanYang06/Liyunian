//! 五个集成样例模块（各 lane 在 `samples/mod.rs` 登记自己的 `pub mod <name>;` 与 `src/samples/<name>.rs`）。

pub mod editor;
pub mod form;
pub mod workspace;

/// 删除确认模态流样例（Dialog 危险确认 + Menu/Popover/Toast、焦点陷阱/初始焦点/归还与键盘-only 操作）。
pub mod confirm;
