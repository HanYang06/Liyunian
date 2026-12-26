//! iced 0.14 能力预检实验 crate。
//!
//! 这里只放预检探针、取证页面与可复用的擂台素材，不是产品代码；
//! 模块职责：`harness` 提供可指定后端与缩放的无头截图，`widgets` 放自定义绘制探针，
//! `pages` 放逐项验证用的页面。

pub mod harness;
pub mod pages;
pub mod widgets;

/// 预检默认字体：iced 在 `fira-sans` 特性打开时自带该字体；中文由 cosmic-text 走系统回退。
pub const DEFAULT_FONT: &str = "Fira Sans";

/// 探针页面之间共用的最小消息类型。
/// 只用于验证交互通路，不承担任何业务语义。
#[derive(Debug, Clone, PartialEq)]
pub enum ProbeMessage {
    /// 文本输入控件上报的完整文本。
    Input(String),
    /// 粘贴专用回调上报的文本。
    Paste(String),
    /// 提交（Enter）。
    Submit,
    /// 通用按钮点击。
    Pressed,
    /// 滚动视口上报的纵向偏移（逻辑像素）。
    Scrolled(f32),
    /// 触发一次平台剪贴板读取（真实窗口自检用）。
    RequestClipboardRead,
    /// 从平台剪贴板读回的文本（真实窗口自检用）。
    ClipboardRead(Option<String>),
}
