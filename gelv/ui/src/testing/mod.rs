//! 确定性测试环境（`test-support` 特性）：真实窗口截图与几何、统一输入脚本、驻留测量入口。
//!
//! 只在测试与示例（含陈列室基线测试）启用（`test-support` 特性不在默认构建里）。这里的公开类型
//! 全部是平台无关的值对象；GPUI 的窗口、图像读回与事件派发封在私有适配层里。
//!
//! 用法要点：
//! - [`render_cases`] 打开一个真实窗口，按顺序切主题 / UiScale / 场景并读回图像与几何；
//! - [`render_text_cases`] 同一个真实窗口渲染显式 run 文本节点，读回图像、塑形/测量报告与耗时；
//! - [`render_icon_probes`] 同一个真实窗口按用例渲染图标矩阵（主题/有效 UiScale/背景/图标项），
//!   读回 RGBA 图像供像素探针核对矢量绘制、tone 颜色、裁切、居中与缩放重画；
//! - [`run_input_script`] 在探针窗口上派发键盘 / 指针 / 滚轮脚本并采集事件日志、延迟与帧节拍；
//! - [`run_hold`] 保持窗口运行指定秒数（空闲或持续重绘），供外部进程采样内存；
//! - [`save_png`] / [`load_png`] / [`diff_images`] 负责基准图的读写与逐像素比较；
//! - [`repository_theme`] 用仓库真实 `themes/` 目录准备一个 profile 的主题。
//!
//! 真实窗口截图需要可用的交互桌面（Windows 上没有无头渲染器）；同机同配置下两次独立进程的
//! 同一画面逐像素一致，失败诊断文件与基准更新流程见 `gelv/ui/README.md`。

mod hold;
mod icon_probes;
mod image_files;
mod image_script;
mod input_script;
mod render_cases;
mod repository_theme;
mod text;
mod typography;
mod view_capture;
mod view_geometry;
mod view_perf;
mod view_run_script;
mod view_session;

pub(crate) use image_script::build_image_scene;

pub use hold::{HoldReport, run_hold};
pub use icon_probes::{
    IconProbeCase, IconProbeItem, IconProbeRendered, IconProbeSession, render_icon_probes,
};
pub use image_files::{CapturedImage, ImageDiff, diff_images, load_png, save_png};
pub use image_script::{
    ImageItemReport, ImagePaintItem, ImageRenderCapture, ImageRenderSession, ImageRunStep,
    run_image_script,
};
pub use input_script::{InputReport, InputScript, InputStep, StepOutcome, run_input_script};
pub use render_cases::{
    GeometryReport, NodeGeometry, PhysicalGeometry, PixelRect, RenderCase, RenderSession,
    RenderedCase, render_cases,
};
pub use repository_theme::{repository_theme, repository_themes_dir};
pub use text::{
    RenderedTextCase, TextLineFixture, TextLineReport, TextRenderCase, TextRenderSession,
    TextReport, TextRunFixture, TextRunReport, render_text_cases,
};
pub use typography::{
    RenderedTypographyCase, TextItem, TextItemReport, TextLeafCase, TextLeafReport,
    TextLeafSession, TextShapeReport, TypographyCase, TypographySession,
    measure_text_leaf_cases, render_typography_cases,
};
pub use view_capture::ViewCapture;
pub use view_geometry::{
    ViewGeometry, ViewNodeGeometry, ViewNodeKind, ViewOverlayGeometry, ViewScrollbarGeometry,
};
pub use view_perf::{
    ViewPerfReport, ViewPerfStep, ViewPerfStepReport, ViewReflowCase, ViewReflowReport,
    measure_view_reflow, run_view_perf,
};
pub use view_run_script::{
    ViewRunCapture, ViewRunReport, ViewRunStep, ViewRunStepReport, run_view_script,
};
pub use view_session::{ViewScriptReport, ViewSession, ViewStepReport};
