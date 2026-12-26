//! 文本塑形、字体回退与断行探针。
//!
//! 使用真实 Windows 平台（DirectWrite 文本系统）+ `VisualTestAppContext` 的离屏窗口，
//! 调用 `WindowTextSystem::shape_line` / `shape_text` 并记录字形、字体归属、断行位置。

use gpui::{
    Context, Font, FontFallbacks, Render, SharedString, TextRun, VisualTestAppContext, Window,
    WindowOptions, div, font, hsla, prelude::*, px, size,
};
use gpui_platform::current_platform;
use gpui_precheck::{FIXED_FONT_FAMILY, SYSTEM_CJK_FAMILY, evidence_dir, load_fixed_font};
use serde_json::json;
use std::collections::HashMap;

struct EmptyView;

impl Render for EmptyView {
    fn render(&mut self, _window: &mut Window, _cx: &mut Context<Self>) -> impl IntoElement {
        div()
    }
}

fn make_run(text: &str, font: Font) -> TextRun {
    TextRun {
        len: text.len(),
        font,
        color: hsla(0.0, 0.0, 0.0, 1.0),
        background_color: None,
        underline: None,
        strikethrough: None,
    }
}

fn main() -> anyhow::Result<()> {
    let out_dir = evidence_dir("analysis");
    let platform = current_platform(false);
    let mut cx = VisualTestAppContext::new(platform);
    load_fixed_font(cx.app.borrow().as_ref().map(|_| ()).map_or(&(), |_| &())) /* placeholder */;
    Ok(())
}
