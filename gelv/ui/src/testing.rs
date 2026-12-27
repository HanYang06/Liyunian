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

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gelv_theme::{ThemeBundle, ThemeProfile};
use gelv_token::{Color, CssAdapter, KvAdapter, Length, Token};

use crate::UiError;
use crate::adapter::icon as raw_icon;
use crate::adapter::test_support as raw;
use crate::adapter::text::{RenderedTextItem, ShapeTrace};
use crate::adapter::text::{ShapedLineInfo, ShapedRunInfo, ShapedTextInfo};
use crate::adapter::view_perf as raw_perf;
use crate::adapter::view_session as raw_session;
use crate::box_model::{Box as GelvBox, Constraints, LaidOutBox, MeasureResult, Overflow};
use crate::contract::{
    RenderContext, ShapeRequest, TextLineSpec, TextNode, TextRunSpec, TextScene, TextSceneItem,
};
use crate::element::Element;
use crate::geometry::{Point, Rect, Size};
use crate::icons::{Icon, IconSize};
use crate::image::{
    ImageFit, ImageFormat, ImageNode, ImageScene, ImageSceneItem, ImageSource, ImageState,
    PixelSize,
};
use crate::metrics::UiScale;
use crate::motion::ReducedMotion;
use crate::runtime::MessageSender;
use crate::semantics::{ActionOutcome, ActionRequest, Snapshot};
use crate::theme::Theme;
use crate::time::ManualClock;
use crate::typography::{Text, TextLayout, TextRunPlan};

/// 用仓库真实 `themes/` 目录（`base.css` + profile）准备一份主题。
///
/// 走真实 `ThemeBundle::prepare`（角色清单、引用残留、类型化预热、语义与对比度检查全部执行）；
/// 失败时返回带原始错误信息的 [`UiError`]。
///
/// # Errors
///
/// 主题目录缺失或 prepare 任一阶段失败。
pub fn repository_theme(profile: ThemeProfile) -> Result<Theme, UiError> {
    let dir = repository_themes_dir();
    let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
    let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
    Theme::prepare(&bundle, profile)
        .map_err(|error| UiError::new(format!("准备仓库主题 {profile} 失败: {error}")))
}

/// 仓库 `themes/` 目录（`gelv/ui` 往上两级）。
#[must_use]
pub fn repository_themes_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes")
}

/// 一张读回的 RGBA 图像（测试环境值对象，不暴露底层图像库类型）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapturedImage {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl CapturedImage {
    /// 由 RGBA 缓冲构造图像。
    #[must_use]
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self {
            width,
            height,
            rgba,
        }
    }

    /// 图像宽度（物理像素）。
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// 图像高度（物理像素）。
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// 取某个像素的 RGBA；越界返回 `None`。
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let offset = ((y * self.width + x) as usize) * 4;
        let slice = self.rgba.get(offset..offset + 4)?;
        Some([slice[0], slice[1], slice[2], slice[3]])
    }

    /// 整张图的 RGBA 缓冲（行优先，每像素 4 字节）。
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.rgba
    }

    /// 转成内部图像库类型（写 PNG 用）。
    fn to_image(&self) -> Result<image::RgbaImage, UiError> {
        image::RgbaImage::from_raw(self.width, self.height, self.rgba.clone())
            .ok_or_else(|| UiError::new("图像缓冲长度与宽高不一致"))
    }

    /// 从内部图像库类型构造。
    pub(crate) fn from_image(image: image::RgbaImage) -> Self {
        let (width, height) = image.dimensions();
        Self {
            width,
            height,
            rgba: image.into_raw(),
        }
    }
}

/// 把图像写成 PNG 文件（父目录不存在时自动创建）。
///
/// # Errors
///
/// 缓冲不合法或写盘失败时返回 [`UiError`]。
pub fn save_png(path: impl AsRef<Path>, image: &CapturedImage) -> Result<(), UiError> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| UiError::new(format!("创建目录失败 {}: {error}", parent.display())))?;
    }
    image
        .to_image()?
        .save(path)
        .map_err(|error| UiError::new(format!("保存 PNG 失败 {}: {error}", path.display())))
}

/// 读取一张 PNG 作为 [`CapturedImage`]。
///
/// # Errors
///
/// 文件缺失或不是合法 PNG 时返回 [`UiError`]。
pub fn load_png(path: impl AsRef<Path>) -> Result<CapturedImage, UiError> {
    let path = path.as_ref();
    let image = image::open(path)
        .map_err(|error| UiError::new(format!("读取 PNG 失败 {}: {error}", path.display())))?
        .to_rgba8();
    Ok(CapturedImage::from_image(image))
}

/// 两张图的逐像素差异。
#[derive(Clone, Debug)]
pub struct ImageDiff {
    /// 两张图尺寸是否一致。
    pub same_size: bool,
    /// 不同的像素数；尺寸不一致时为较大一张的像素总数。
    pub diff_pixels: usize,
    /// 任一通道的最大差值。
    pub max_channel_diff: u8,
    /// 差异图：相同像素为黑，不同像素为亮红；尺寸不一致时为实际图。
    pub diff_image: CapturedImage,
}

/// 逐像素比较 `actual` 与 `expected`（同机逐字节基准用零容差断言）。
#[must_use]
pub fn diff_images(expected: &CapturedImage, actual: &CapturedImage) -> ImageDiff {
    if expected.width != actual.width || expected.height != actual.height {
        return ImageDiff {
            same_size: false,
            diff_pixels: expected
                .width
                .saturating_mul(expected.height)
                .max(actual.width.saturating_mul(actual.height)) as usize,
            max_channel_diff: u8::MAX,
            diff_image: actual.clone(),
        };
    }
    let mut diff_pixels = 0usize;
    let mut max_channel_diff = 0u8;
    let mut diff_rgba = vec![0u8; actual.rgba.len()];
    for (index, (expected_px, actual_px)) in expected
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(actual.rgba.as_chunks::<4>().0.iter())
        .enumerate()
    {
        if expected_px != actual_px {
            diff_pixels += 1;
            for channel in 0..4 {
                let delta = expected_px[channel].abs_diff(actual_px[channel]);
                max_channel_diff = max_channel_diff.max(delta);
            }
            diff_rgba[index * 4] = 255;
            diff_rgba[index * 4 + 3] = 255;
        }
    }
    ImageDiff {
        same_size: true,
        diff_pixels,
        max_channel_diff,
        diff_image: CapturedImage {
            width: actual.width,
            height: actual.height,
            rgba: diff_rgba,
        },
    }
}

/// 渲染一个基线用例：主题 + 有效 UiScale + Box 场景。
#[derive(Clone, Debug)]
pub struct RenderCase {
    /// 用例名（用于基准文件名与失败产物目录）。
    pub name: String,
    /// 已预热主题。
    pub theme: Theme,
    /// 有效 UiScale。
    pub ui_scale: UiScale,
    /// 场景根盒子。
    pub scene: GelvBox,
}

/// 物理像素矩形（整数，原点在窗口左上角）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PixelRect {
    /// 左边缘（物理像素）。
    pub x: i32,
    /// 上边缘（物理像素）。
    pub y: i32,
    /// 宽度（物理像素）。
    pub width: i32,
    /// 高度（物理像素）。
    pub height: i32,
}

impl PixelRect {
    /// 从内部物理像素矩形转换。
    fn from_internal(rect: crate::contract::PhysicalRect) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }

    /// 转换为 JSON 值：`{ "x", "y", "width", "height" }`。
    fn to_json(self) -> serde_json::Value {
        serde_json::json!({
            "x": self.x,
            "y": self.y,
            "width": self.width,
            "height": self.height,
        })
    }
}

/// 一个节点的物理像素几何（绘制时实际使用的取整结果）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PhysicalGeometry {
    /// 吸附到物理像素网格后的 border box。
    pub border_box: PixelRect,
    /// 吸附后的 padding box（裁剪容器位置）。
    pub padding_box: PixelRect,
    /// 吸附后的边框线宽（物理像素）。
    pub border_width_px: i32,
    /// 夹取并吸附后的圆角半径（物理像素）。
    pub radius_px: i32,
    /// 有效裁剪矩形（物理像素，祖先与本盒交集）；`None` 表示不裁剪。
    pub effective_clip: Option<PixelRect>,
}

/// 一个 Box 节点的几何快照（dp 逻辑几何 + 物理像素几何）。
#[derive(Clone, Debug, PartialEq)]
pub struct NodeGeometry {
    /// 节点路径：根为 `0`，子项为 `0.0`、`0.0.1` 等。
    pub path: String,
    /// border box（dp）。
    pub border_box: Rect,
    /// padding box（dp）。
    pub padding_box: Rect,
    /// content box（dp）。
    pub content_box: Rect,
    /// 本节点开启裁剪时的矩形（dp，等于 padding box）；否则 `None`。
    pub clip_rect: Option<Rect>,
    /// 本节点子树受到的有效裁剪（祖先裁剪与本盒 clip 的交集，dp）；`None` 表示不裁剪。
    pub effective_clip: Option<Rect>,
    /// 边框线宽（dp）。
    pub border_width: f64,
    /// 内边距（dp）。
    pub padding: f64,
    /// 夹取后的圆角（dp）。
    pub radius: f64,
    /// 是否裁剪子项。
    pub clip: bool,
    /// 背景颜色 token 的 key。
    pub background: Option<String>,
    /// 边框颜色 token 的 key。
    pub border_color: Option<String>,
    /// 物理像素几何。
    pub physical: PhysicalGeometry,
}

fn rect_json(rect: Rect) -> serde_json::Value {
    serde_json::json!({
        "x": rect.origin.x,
        "y": rect.origin.y,
        "width": rect.size.width,
        "height": rect.size.height,
    })
}

fn optional_rect_json(rect: Option<Rect>) -> serde_json::Value {
    rect.map_or(serde_json::Value::Null, rect_json)
}

impl NodeGeometry {
    fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "path": self.path,
            "border_box": rect_json(self.border_box),
            "padding_box": rect_json(self.padding_box),
            "content_box": rect_json(self.content_box),
            "clip_rect": optional_rect_json(self.clip_rect),
            "effective_clip": optional_rect_json(self.effective_clip),
            "border_width": self.border_width,
            "padding": self.padding,
            "radius": self.radius,
            "clip": self.clip,
            "background": self.background,
            "border_color": self.border_color,
            "physical": {
                "border_box": self.physical.border_box.to_json(),
                "padding_box": self.physical.padding_box.to_json(),
                "border_width_px": self.physical.border_width_px,
                "radius_px": self.physical.radius_px,
                "effective_clip": self
                    .physical
                    .effective_clip
                    .map_or(serde_json::Value::Null, PixelRect::to_json),
            },
        })
    }
}

/// 一个用例的几何快照：dp 逻辑几何与物理像素几何，可导出为 JSON 当基线。
#[derive(Clone, Debug, PartialEq)]
pub struct GeometryReport {
    /// 主题 profile 名（如 `light`）。
    pub profile: String,
    /// 有效 UiScale。
    pub ui_scale: f32,
    /// 系统 DPI 缩放（窗口 `scale_factor()`）。
    pub system_scale: f32,
    /// 窗口逻辑视口（逻辑像素）。
    pub viewport_logical: Size,
    /// 图像尺寸（物理像素）。
    pub image_size: (u32, u32),
    /// 全部节点，按先序排列。
    pub nodes: Vec<NodeGeometry>,
}

impl GeometryReport {
    /// 导出为稳定 JSON 值（基准文件用）。
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "profile": self.profile,
            "ui_scale": self.ui_scale,
            "system_scale": self.system_scale,
            "viewport_logical": {
                "width": self.viewport_logical.width,
                "height": self.viewport_logical.height,
            },
            "image_size": [self.image_size.0, self.image_size.1],
            "nodes": self.nodes.iter().map(NodeGeometry::to_json).collect::<Vec<_>>(),
        })
    }

    /// 按路径查找节点。
    #[must_use]
    pub fn node(&self, path: &str) -> Option<&NodeGeometry> {
        self.nodes.iter().find(|node| node.path == path)
    }
}

/// 一个用例的渲染结果。
#[derive(Clone, Debug)]
pub struct RenderedCase {
    /// 用例名。
    pub name: String,
    /// profile 名。
    pub profile: String,
    /// 有效 UiScale。
    pub ui_scale: UiScale,
    /// 读回的 RGBA 图像。
    pub image: CapturedImage,
    /// 几何快照。
    pub geometry: GeometryReport,
    /// 从改主题/UiScale/场景到下一帧回调的毫秒数（含该帧渲染与调度，不含读回截图）。
    pub switch_ms: f64,
}

/// 一次渲染会话的结果。
#[derive(Clone, Debug)]
pub struct RenderSession {
    /// 系统 DPI 缩放。
    pub system_scale: f32,
    /// 窗口逻辑视口。
    pub viewport_logical: Size,
    /// 进程内起点到首个 `on_next_frame` 回调的毫秒数。
    pub first_frame_ms: f64,
    /// 按输入顺序排列的用例结果。
    pub cases: Vec<RenderedCase>,
}

fn collect_geometry(
    render: &RenderContext<'_>,
    node: &LaidOutBox,
    path: &str,
    out: &mut Vec<NodeGeometry>,
) {
    let border_px = render.physical_rect(node.geometry.border_box);
    let padding_px = render.physical_rect(node.geometry.padding_box);
    let radius_px = render
        .physical_len(node.paint.radius)
        .min(border_px.width.min(border_px.height) / 2);
    out.push(NodeGeometry {
        path: path.to_string(),
        border_box: node.geometry.border_box,
        padding_box: node.geometry.padding_box,
        content_box: node.geometry.content_box,
        clip_rect: node.geometry.clip_rect,
        effective_clip: node.geometry.effective_clip,
        border_width: node.paint.border_width,
        padding: node.paint.padding,
        radius: node.paint.radius,
        clip: node.geometry.clip_rect.is_some(),
        background: node.paint.background.map(|token| token.key().to_string()),
        border_color: node.paint.border_color.map(|token| token.key().to_string()),
        physical: PhysicalGeometry {
            border_box: PixelRect::from_internal(border_px),
            padding_box: PixelRect::from_internal(padding_px),
            border_width_px: render.physical_len(node.paint.border_width),
            radius_px,
            effective_clip: node
                .geometry
                .effective_clip
                .map(|rect| PixelRect::from_internal(render.physical_rect(rect))),
        },
    });
    for (index, child) in node.children.iter().enumerate() {
        collect_geometry(render, child, &format!("{path}.{index}"), out);
    }
}

/// 打开一个真实窗口，按顺序渲染全部用例并读回图像、几何与切换耗时。
///
/// 会话开始时注册 13 个打包字体；每个用例复用同一窗口，改根视图状态后等下一帧回调再截图。
///
/// # Errors
///
/// 字体缺失、窗口创建、帧等待或截图读回失败时返回 [`UiError`]。
pub fn render_cases(cases: Vec<RenderCase>) -> Result<RenderSession, UiError> {
    let names: Vec<String> = cases.iter().map(|case| case.name.clone()).collect();
    let inputs: Vec<raw::RenderCaseRaw> = cases
        .into_iter()
        .map(|case| raw::RenderCaseRaw {
            theme: case.theme,
            ui_scale: case.ui_scale,
            scene: case.scene,
            text: None,
            text_scene: None,
        })
        .collect();
    let session = raw::run_render_session(inputs)?;
    let mut rendered = Vec::with_capacity(session.cases.len());
    for (name, case) in names.into_iter().zip(session.cases) {
        let image = CapturedImage::from_image(case.image);
        let image_size = (image.width(), image.height());
        let profile = case.theme.profile();
        let render = RenderContext::new(
            &case.theme,
            case.ui_scale,
            session.system_scale,
            session.viewport_logical,
        );
        let mut nodes = Vec::new();
        collect_geometry(&render, &case.layout, "0", &mut nodes);
        let geometry = GeometryReport {
            profile: profile.name().to_string(),
            ui_scale: case.ui_scale.effective(),
            system_scale: session.system_scale,
            viewport_logical: session.viewport_logical,
            image_size,
            nodes,
        };
        rendered.push(RenderedCase {
            name,
            profile: profile.name().to_string(),
            ui_scale: case.ui_scale,
            image,
            geometry,
            switch_ms: case.switch_ms,
        });
    }
    Ok(RenderSession {
        system_scale: session.system_scale,
        viewport_logical: session.viewport_logical,
        first_frame_ms: session.first_frame_ms,
        cases: rendered,
    })
}

/// 文本 run 测试夹具：显式主字体族名 + 字重 + 语义颜色 token（+ 是否 emoji 呈现序列 run）。
///
/// 这是测试环境的输入夹具，**不是**公共样式入口：字体选择、回退链、emoji 路由与断行由排版层
/// （typography）负责；公共 `Text` 原语接入前，测试用显式 run 计划验证适配层塑形/测量/绘制。
#[derive(Clone, Debug)]
pub struct TextRunFixture {
    /// run 文本（不得含换行符）。
    pub text: String,
    /// 显式主字体族名（来自主题 FontStack 的某一项，如 `Inter`、`Noto Sans SC`、`Twemoji Mozilla`）。
    pub family: String,
    /// 字重数值（1..=1000）；`emoji = true` 的 run 固定按 400 塑形。
    pub weight: u16,
    /// 语义颜色 token。
    pub color: Token<Color>,
    /// 是否 emoji 呈现序列 run（路由到 `font.emoji` 后由排版层标记）；为 `true` 时固定 400 字重。
    pub emoji: bool,
}

/// 文本一行测试夹具：显式 run 列表（不自动断行）。
#[derive(Clone, Debug)]
pub struct TextLineFixture {
    /// 从左到右的 run。
    pub runs: Vec<TextRunFixture>,
}

/// 渲染一个文本用例：主题 + 有效 UiScale + 背景 Box 场景 + 文本节点（行计划/字号/行高/位置/裁剪）。
#[derive(Clone, Debug)]
pub struct TextRenderCase {
    /// 用例名（用于基准文件名与失败产物目录）。
    pub name: String,
    /// 已预热主题。
    pub theme: Theme,
    /// 有效 UiScale。
    pub ui_scale: UiScale,
    /// 背景场景（通常只有根盒 `BG_CANVAS`；文本画在它之上）。
    pub scene: GelvBox,
    /// 显式行计划（每行 run 列表）。
    pub lines: Vec<TextLineFixture>,
    /// 字号（dp；真实排版由 TextStyle token 换算，测试夹具显式给出）。
    pub font_size: f64,
    /// 行高（dp）。
    pub line_height: f64,
    /// 首行行盒左上角（dp，窗口坐标）。
    pub origin: Point,
    /// 矩形裁剪（dp，窗口坐标）；`None` 不裁剪。
    pub clip: Option<Rect>,
}

/// 一个塑形后的字形运行报告（按实际解析出的字体运行分组）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextRunReport {
    /// 实际解析出的字体族名；`None` 表示 GPUI 未提供该 FontId 的字体信息（例如系统回退句柄）。
    pub family: Option<String>,
    /// 实际解析出的字重；`None` 同 `family`。
    pub weight: Option<u16>,
    /// 字形数。
    pub glyph_count: usize,
    /// 缺字形（缺字方框 `.notdef`，GlyphId 0）数。
    pub missing_glyph_count: usize,
    /// 彩色 emoji 字形数（DirectWrite `is_emoji`：COLR 等彩色字形）。
    pub emoji_glyph_count: usize,
}

/// 一行文本的塑形测量报告（dp 口径）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextLineReport {
    /// 行宽（dp）。
    pub width_dp: f64,
    /// 行盒高（dp，等于请求行高）。
    pub height_dp: f64,
    /// 用于基线计算的 ascent（dp；空行取首 run 字体度量）。
    pub ascent_dp: f64,
    /// 用于基线计算的 descent（dp）。
    pub descent_dp: f64,
    /// 字形总数。
    pub glyph_count: usize,
    /// 缺字（`.notdef`）总数。
    pub missing_glyph_count: usize,
    /// 彩色 emoji 字形总数。
    pub emoji_glyph_count: usize,
    /// 按实际字体运行分组的报告。
    pub runs: Vec<TextRunReport>,
}

/// 文本塑形的测量报告（dp 口径）。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextReport {
    /// 字号（dp）。
    pub font_size_dp: f64,
    /// 行高（dp）。
    pub line_height_dp: f64,
    /// 文本块宽（dp，各行宽度的最大值；没有行时为 0）。
    pub width_dp: f64,
    /// 文本块高（dp，行数 × 行高）。
    pub height_dp: f64,
    /// 首行基线相对文本块顶部的位置（dp；没有行时为 0）。
    pub first_baseline_dp: f64,
    /// 每行报告（按输入顺序）。
    pub lines: Vec<TextLineReport>,
}

/// 一个文本用例的渲染结果。
#[derive(Clone, Debug)]
pub struct RenderedTextCase {
    /// 用例名。
    pub name: String,
    /// profile 名。
    pub profile: String,
    /// 有效 UiScale。
    pub ui_scale: UiScale,
    /// 读回的 RGBA 图像。
    pub image: CapturedImage,
    /// 文本塑形测量报告。
    pub text: TextReport,
    /// 从改主题/UiScale/场景/文本到下一帧回调的毫秒数（不含读回截图）。
    pub switch_ms: f64,
}

/// 一次文本渲染会话的结果。
#[derive(Clone, Debug)]
pub struct TextRenderSession {
    /// 系统 DPI 缩放。
    pub system_scale: f32,
    /// 窗口逻辑视口。
    pub viewport_logical: Size,
    /// 进程内起点到首个 `on_next_frame` 回调的毫秒数。
    pub first_frame_ms: f64,
    /// 按输入顺序排列的用例结果。
    pub cases: Vec<RenderedTextCase>,
}

fn text_run_report(info: &ShapedRunInfo) -> TextRunReport {
    TextRunReport {
        family: info.family.clone(),
        weight: info.weight,
        glyph_count: info.glyph_count,
        missing_glyph_count: info.missing_glyph_count,
        emoji_glyph_count: info.emoji_glyph_count,
    }
}

fn text_line_report(info: &ShapedLineInfo) -> TextLineReport {
    TextLineReport {
        width_dp: info.width_dp,
        height_dp: info.height_dp,
        ascent_dp: info.ascent_dp,
        descent_dp: info.descent_dp,
        glyph_count: info.glyph_count,
        missing_glyph_count: info.missing_glyph_count,
        emoji_glyph_count: info.emoji_glyph_count,
        runs: info.runs.iter().map(text_run_report).collect(),
    }
}

fn text_report(info: &ShapedTextInfo) -> TextReport {
    TextReport {
        font_size_dp: info.font_size_dp,
        line_height_dp: info.line_height_dp,
        width_dp: info.width_dp,
        height_dp: info.height_dp,
        first_baseline_dp: info.first_baseline_dp,
        lines: info.lines.iter().map(text_line_report).collect(),
    }
}

/// 打开一个真实窗口，按顺序渲染全部文本用例并读回图像、塑形测量报告与切换耗时。
///
/// 会话开始时注册打包字体；每个用例设置主题 / UiScale / 背景盒与文本节点，等下一帧后读回图像。
/// 文本按显式 run（family / weight / color token）塑形，适配层不自动选字体、路由 emoji 或断行。
///
/// # Errors
///
/// 文本请求不变量不合法（run 含换行、字重越界、字号/行高非正等）、主字体族不可用、字体缺失、
/// 窗口创建、帧等待或截图读回失败时返回 [`UiError`]。
pub fn render_text_cases(cases: Vec<TextRenderCase>) -> Result<TextRenderSession, UiError> {
    let names: Vec<String> = cases.iter().map(|case| case.name.clone()).collect();
    let mut inputs: Vec<raw::RenderCaseRaw> = Vec::with_capacity(cases.len());
    for case in cases {
        let request = ShapeRequest {
            lines: case
                .lines
                .into_iter()
                .map(|line| TextLineSpec {
                    runs: line
                        .runs
                        .into_iter()
                        .map(|run| TextRunSpec {
                            text: run.text,
                            family: run.family,
                            weight: run.weight,
                            color: run.color,
                            emoji: run.emoji,
                            ellipsis: false,
                            fallback: false,
                        })
                        .collect(),
                    offset_x: 0.0,
                    baseline: None,
                })
                .collect(),
            font_size: case.font_size,
            line_height: case.line_height,
            tracking: 0.0,
        };
        // 请求不变量在开窗前校验：非法输入直接报错，不打开真实窗口。
        crate::adapter::text::validate_request(&request)?;
        inputs.push(raw::RenderCaseRaw {
            theme: case.theme,
            ui_scale: case.ui_scale,
            scene: case.scene,
            text: Some(TextNode::new(request, case.origin, case.clip)),
            text_scene: None,
        });
    }
    let session = raw::run_render_session(inputs)?;
    let mut rendered = Vec::with_capacity(session.cases.len());
    for (name, case) in names.into_iter().zip(session.cases) {
        let text = case
            .text
            .as_ref()
            .ok_or_else(|| UiError::new(format!("文本用例 {name} 没有测量报告")))?;
        rendered.push(RenderedTextCase {
            name,
            profile: case.theme.profile().name().to_string(),
            ui_scale: case.ui_scale,
            image: CapturedImage::from_image(case.image),
            text: text_report(text),
            switch_ms: case.switch_ms,
        });
    }
    Ok(TextRenderSession {
        system_scale: session.system_scale,
        viewport_logical: session.viewport_logical,
        first_frame_ms: session.first_frame_ms,
        cases: rendered,
    })
}

/// 由公开 `Text` 原语驱动的文本绘制项：文本 + 首行行盒左上角（dp）+ 可用宽度 + 可选矩形裁剪。
#[derive(Clone, Debug)]
pub struct TextItem {
    /// 公开 `Text` 原语（语义构造器 + tone/align/wrap/max_lines/overflow）。
    pub text: Text,
    /// 首行行盒左上角（dp，窗口坐标；与 Box 同一坐标体系）。
    pub origin: Point,
    /// 可用宽度（dp）；`None` 表示不按宽度换行、对齐参考宽度取最宽行。
    pub max_width: Option<f64>,
    /// 本项的矩形裁剪（dp，窗口坐标）；`None` 表示不裁剪。
    pub clip: Option<Rect>,
}

/// 一个由公开 `Text` 驱动的真实窗口渲染用例：主题 + 有效 UiScale + 背景 Box 场景 + 文本项列表。
#[derive(Clone, Debug)]
pub struct TypographyCase {
    /// 用例名（用于基准文件名与失败产物目录）。
    pub name: String,
    /// 已预热主题。
    pub theme: Theme,
    /// 有效 UiScale。
    pub ui_scale: UiScale,
    /// 背景场景（通常只有根盒 `BG_CANVAS`，也可放色块；文本项画在它之上）。
    pub scene: GelvBox,
    /// 文本项（按绘制顺序）。
    pub items: Vec<TextItem>,
}

/// 真实窗口 GPUI 塑形留痕：一次 `typography::Shaper::shape` 调用的请求、结果与解析出的字体/字形统计。
#[derive(Clone, Debug, PartialEq)]
pub struct TextShapeReport {
    /// 请求文本（单簇、空串 strut 或省略号 `…`）。
    pub text: String,
    /// 请求的字体族名（排版核心选中的主字体或兜底族）。
    pub family: String,
    /// 请求的字重（emoji run 固定 400）。
    pub weight: u16,
    /// 请求的字号（dp）。
    pub size_dp: f64,
    /// 返回宽度（dp，不含字距）。
    pub width_dp: f64,
    /// 返回高度（dp）。
    pub height_dp: f64,
    /// 返回基线（dp）。
    pub baseline_dp: f64,
    /// `FontId` 解析出的实际字体族名（系统回退句柄可能为 `None`）。
    pub resolved_family: Option<String>,
    /// `FontId` 解析出的实际字重。
    pub resolved_weight: Option<u16>,
    /// 字形数（空串为 0）。
    pub glyph_count: usize,
    /// 缺字形（缺字方框 `.notdef`，GlyphId 0）数。
    pub missing_glyph_count: usize,
    /// 彩色 emoji 字形数（DirectWrite `is_emoji`：COLR 等彩色字形）。
    pub emoji_glyph_count: usize,
}

/// 一个公开 `Text` 文本项的渲染读回：排版结果 + 字体运行计划 + 语义颜色 token key + 塑形留痕。
#[derive(Clone, Debug)]
pub struct TextItemReport {
    /// 排版核心对该项在给定 `max_width` 下的完整排版结果（尺寸、首行基线、行盒、run、诊断、截断）。
    pub layout: TextLayout,
    /// 字体选择与 emoji 呈现路由的运行计划（`plan_text_runs`：族、字重、emoji、诊断）。
    pub plan: TextRunPlan,
    /// 文本 tone 映射出的语义颜色 token key（如 `color.text.primary`）。
    pub color_token: String,
    /// 渲染期 GPUI 塑形的逐簇/空串/省略号留痕（按请求顺序）。
    pub shaping: Vec<TextShapeReport>,
}

/// 一个公开 `Text` 驱动用例的渲染结果。
#[derive(Clone, Debug)]
pub struct RenderedTypographyCase {
    /// 用例名。
    pub name: String,
    /// profile 名。
    pub profile: String,
    /// 有效 UiScale。
    pub ui_scale: UiScale,
    /// 读回的 RGBA 图像。
    pub image: CapturedImage,
    /// 按输入顺序排列的文本项读回。
    pub items: Vec<TextItemReport>,
    /// 从改主题/UiScale/场景/文本到下一帧回调的毫秒数（不含读回截图）。
    pub switch_ms: f64,
}

/// 一次公开 `Text` 驱动渲染会话的结果。
#[derive(Clone, Debug)]
pub struct TypographySession {
    /// 系统 DPI 缩放。
    pub system_scale: f32,
    /// 窗口逻辑视口。
    pub viewport_logical: Size,
    /// 进程内起点到首个 `on_next_frame` 回调的毫秒数。
    pub first_frame_ms: f64,
    /// 按输入顺序排列的用例结果。
    pub cases: Vec<RenderedTypographyCase>,
}

fn text_shape_report(trace: &ShapeTrace) -> TextShapeReport {
    TextShapeReport {
        text: trace.text.clone(),
        family: trace.family.clone(),
        weight: trace.weight,
        size_dp: trace.size_dp,
        width_dp: trace.width_dp,
        height_dp: trace.height_dp,
        baseline_dp: trace.baseline_dp,
        resolved_family: trace.resolved_family.clone(),
        resolved_weight: trace.resolved_weight,
        glyph_count: trace.glyph_count,
        missing_glyph_count: trace.missing_glyph_count,
        emoji_glyph_count: trace.emoji_glyph_count,
    }
}

fn text_item_report(item: RenderedTextItem) -> TextItemReport {
    let RenderedTextItem {
        layout,
        plan,
        color_token,
        shaping,
    } = item;
    TextItemReport {
        layout,
        plan,
        color_token: color_token.key().to_string(),
        shaping: shaping.iter().map(text_shape_report).collect(),
    }
}

/// 打开一个真实窗口，按顺序渲染全部公开 `Text` 用例并读回图像、排版报告与切换耗时。
///
/// 会话开始时注册打包字体；每个用例设置主题 / UiScale / 背景盒与文本场景，等下一帧后读回图像。
/// 每个文本项由公开 `Text` 经排版核心（`plan_text_runs`/`layout_text`，GPUI `Shaper`）得到
/// `TextLayout`，再映射到 `Node::Text` 逐簇绘制；字体选择、emoji 路由、断行、省略、对齐、字距
/// 全部由排版核心决定，测试不再手写 run/字号/字体夹具。
///
/// # Errors
///
/// 文本项参数非法（原点/宽度/裁剪矩形非有限或宽度为负）、字体目录构建失败、排版/塑形失败、字体缺失、
/// 窗口创建、帧等待或截图读回失败时返回 [`UiError`]。
pub fn render_typography_cases(cases: Vec<TypographyCase>) -> Result<TypographySession, UiError> {
    let names: Vec<String> = cases.iter().map(|case| case.name.clone()).collect();
    let mut inputs: Vec<raw::RenderCaseRaw> = Vec::with_capacity(cases.len());
    for case in cases {
        let mut items: Vec<TextSceneItem> = Vec::with_capacity(case.items.len());
        for (index, item) in case.items.into_iter().enumerate() {
            if !item.origin.x.is_finite() || !item.origin.y.is_finite() {
                return Err(UiError::new(format!(
                    "{}: 第 {index} 个文本项的原点必须是有限数（dp），实际: ({}, {})",
                    case.name, item.origin.x, item.origin.y
                )));
            }
            if let Some(width) = item.max_width
                && (!width.is_finite() || width < 0.0)
            {
                return Err(UiError::new(format!(
                    "{}: 第 {index} 个文本项的可用宽度必须是有限非负数（dp），实际: {width}",
                    case.name
                )));
            }
            if let Some(clip) = item.clip
                && (!clip.origin.x.is_finite()
                    || !clip.origin.y.is_finite()
                    || !clip.size.width.is_finite()
                    || !clip.size.height.is_finite()
                    || clip.size.width < 0.0
                    || clip.size.height < 0.0)
            {
                return Err(UiError::new(format!(
                    "{}: 第 {index} 个文本项的裁剪矩形必须是有限非负矩形（dp），实际: {clip:?}",
                    case.name
                )));
            }
            items.push(TextSceneItem {
                text: item.text,
                origin: item.origin,
                max_width: item.max_width,
                clip: item.clip,
            });
        }
        inputs.push(raw::RenderCaseRaw {
            theme: case.theme,
            ui_scale: case.ui_scale,
            scene: case.scene,
            text: None,
            text_scene: Some(TextScene { items }),
        });
    }
    let session = raw::run_render_session(inputs)?;
    let mut rendered = Vec::with_capacity(session.cases.len());
    for (name, case) in names.into_iter().zip(session.cases) {
        let reports = case
            .typography
            .ok_or_else(|| UiError::new(format!("文本用例 {name} 没有排版报告")))?;
        rendered.push(RenderedTypographyCase {
            name,
            profile: case.theme.profile().name().to_string(),
            ui_scale: case.ui_scale,
            image: CapturedImage::from_image(case.image),
            items: reports.into_iter().map(text_item_report).collect(),
            switch_ms: case.switch_ms,
        });
    }
    Ok(TypographySession {
        system_scale: session.system_scale,
        viewport_logical: session.viewport_logical,
        first_frame_ms: session.first_frame_ms,
        cases: rendered,
    })
}

/// 文本叶测量用例：主题 + 有效 UiScale + 公开 `Text` + 内容区约束（dp）。
#[derive(Clone, Debug)]
pub struct TextLeafCase {
    /// 用例名。
    pub name: String,
    /// 已预热主题。
    pub theme: Theme,
    /// 有效 UiScale。
    pub ui_scale: UiScale,
    /// 公开 `Text` 原语。
    pub text: Text,
    /// Box 叶内容的约束（内容区坐标，已扣 border/padding）。
    pub constraints: Constraints,
}

/// 一个文本叶测量用例的读回：Box 叶测量结果 + 对应 `TextLayout` + 真实 GPUI 塑形留痕。
#[derive(Clone, Debug)]
pub struct TextLeafReport {
    /// 用例名。
    pub name: String,
    /// 原样回显的内容区约束。
    pub constraints: Constraints,
    /// `TextMeasure` 作为 `LeafMeasure` 返回的测量结果（内容尺寸、基线、固有宽度、溢出）。
    pub measured: MeasureResult,
    /// 同一文本叶挂在 `Box::width(hug).height(hug).content(...)` 下、以同一约束测得的盒子结果。
    pub box_measured: MeasureResult,
    /// `TextMeasure::layout_for(constraints)` 的完整排版结果。
    pub layout: TextLayout,
    /// 用于记录快照的真实 GPUI 塑形留痕。
    pub shaping: Vec<TextShapeReport>,
}

/// 一次文本叶测量会话的结果。
#[derive(Clone, Debug)]
pub struct TextLeafSession {
    /// 系统 DPI 缩放。
    pub system_scale: f32,
    /// 按输入顺序排列的用例结果。
    pub cases: Vec<TextLeafReport>,
}

/// 用真实窗口里的 GPUI 塑形验证公开 `TextMeasure`（Box 的 `LeafMeasure`）测量：
/// 先在窗口会话中把 GPUI `Shaper` 的逐簇/空串/省略号度量记录为纯值快照，再用它对每个用例的
/// `Constraints` 做无窗口的 `TextMeasure` 测量并读回 `MeasureResult`、`TextLayout` 与塑形留痕。
///
/// # Errors
///
/// 字体目录构建、窗口创建、帧等待、真实塑形或 `TextMeasure` 排版失败时返回 [`UiError`]。
pub fn measure_text_leaf_cases(cases: Vec<TextLeafCase>) -> Result<TextLeafSession, UiError> {
    let metas: Vec<(String, Constraints)> = cases
        .iter()
        .map(|case| (case.name.clone(), case.constraints))
        .collect();
    let inputs: Vec<raw::TextLeafCaseRaw> = cases
        .into_iter()
        .map(|case| raw::TextLeafCaseRaw {
            theme: case.theme,
            ui_scale: case.ui_scale,
            text: case.text,
            constraints: case.constraints,
        })
        .collect();
    let session = raw::run_text_leaf_session(inputs)?;
    let mut reports = Vec::with_capacity(session.cases.len());
    for ((name, constraints), case) in metas.into_iter().zip(session.cases) {
        reports.push(TextLeafReport {
            name,
            constraints,
            measured: case.measured,
            box_measured: case.box_measured,
            layout: case.layout,
            shaping: case.shaping.iter().map(text_shape_report).collect(),
        });
    }
    Ok(TextLeafSession {
        system_scale: session.system_scale,
        cases: reports,
    })
}

/// 输入脚本的一步。
#[derive(Clone, Debug, PartialEq)]
#[non_exhaustive]
pub enum InputStep {
    /// 一个完整按键：先按下、再释放同一击键（`Keystroke::parse` 语法，如 `a`、`ctrl-a`、`space`）；
    /// 探针窗口只绑定了 `a`。释放阶段让 Space 激活（按钮/组合框/选项按下挂起、释放激活）可被真实窗口测试覆盖。
    Key(&'static str),
    /// 在给定 dp 坐标左键点击（先移动、按下、再释放）。
    Click {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
    },
    /// 在给定 dp 坐标滚动（`dy` 为 dp，负值向上）。
    Scroll {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
        /// 纵向滚动量（dp）。
        dy: f64,
    },
    /// 移动指针到给定 dp 坐标（真实 MouseMove；悬停由运行时指针模型处理）。
    MoveTo {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
    },
    /// 悬停到给定 dp 坐标（与 [`ViewSession`] 中移动指针同一真实 MouseMove 路径；可读别名）。
    Hover {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
    },
    /// 在给定 dp 坐标按下左键（真实 MouseDown；不抬起）。
    PointerDown {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
    },
    /// 在给定 dp 坐标释放左键（真实 MouseUp）。
    PointerUp {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
    },
    /// IME 组字更新（preedit 文本）；输入脚本不模拟平台 IME 事件，派发为显式 no-op（handled=false）；真实 IME 走适配层 `EntityInputHandler`。
    ImeSetComposition(String),
    /// IME 提交文本；输入脚本不模拟平台 IME 事件，派发为显式 no-op（handled=false）；真实 IME 走适配层 `EntityInputHandler`。
    ImeCommit(String),
    /// IME 取消组字；输入脚本不模拟平台 IME 事件，派发为显式 no-op（handled=false）；真实 IME 走适配层 `EntityInputHandler`。
    ImeCancel,
}

/// 统一输入事件脚本：一串按键、点击与滚轮步骤，交给 [`run_input_script`] 派发。
#[derive(Clone, Debug, Default)]
pub struct InputScript {
    steps: Vec<InputStep>,
}

impl InputScript {
    /// 空脚本。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 追加一个按键步骤。
    #[must_use]
    pub fn key(mut self, keystroke: &'static str) -> Self {
        self.steps.push(InputStep::Key(keystroke));
        self
    }

    /// 追加一个点击步骤（dp 坐标）。
    #[must_use]
    pub fn click(mut self, x: f64, y: f64) -> Self {
        self.steps.push(InputStep::Click { x, y });
        self
    }

    /// 追加一个滚轮步骤（dp 坐标与纵向增量）。
    #[must_use]
    pub fn scroll(mut self, x: f64, y: f64, dy: f64) -> Self {
        self.steps.push(InputStep::Scroll { x, y, dy });
        self
    }

    /// 追加一个指针移动步骤（dp 坐标）。
    #[must_use]
    pub fn move_to(mut self, x: f64, y: f64) -> Self {
        self.steps.push(InputStep::MoveTo { x, y });
        self
    }

    /// 追加一个悬停步骤（真实 MouseMove；与 [`move_to`](Self::move_to) 同路径）。
    #[must_use]
    pub fn hover(mut self, x: f64, y: f64) -> Self {
        self.steps.push(InputStep::Hover { x, y });
        self
    }

    /// 追加一个左键按下步骤（不抬起）。
    #[must_use]
    pub fn pointer_down(mut self, x: f64, y: f64) -> Self {
        self.steps.push(InputStep::PointerDown { x, y });
        self
    }

    /// 追加一个左键释放步骤。
    #[must_use]
    pub fn pointer_up(mut self, x: f64, y: f64) -> Self {
        self.steps.push(InputStep::PointerUp { x, y });
        self
    }

    /// 追加一个 IME 组字更新步骤（纯输入表示；输入脚本派发为显式 no-op）。
    #[must_use]
    pub fn ime_set_composition(mut self, text: impl Into<String>) -> Self {
        self.steps.push(InputStep::ImeSetComposition(text.into()));
        self
    }

    /// 追加一个 IME 提交步骤（纯输入表示；输入脚本派发为显式 no-op）。
    #[must_use]
    pub fn ime_commit(mut self, text: impl Into<String>) -> Self {
        self.steps.push(InputStep::ImeCommit(text.into()));
        self
    }

    /// 追加一个 IME 取消组字步骤（纯输入表示；输入脚本派发为显式 no-op）。
    #[must_use]
    pub fn ime_cancel(mut self) -> Self {
        self.steps.push(InputStep::ImeCancel);
        self
    }

    /// 已追加的步骤。
    #[must_use]
    pub fn steps(&self) -> &[InputStep] {
        &self.steps
    }
}

/// 输入脚本一步的执行结果。
#[derive(Clone, Debug)]
pub struct StepOutcome {
    /// 步骤的可读描述（如 `key:a`、`click@24.0,32.0`）。
    pub description: String,
    /// 派发到下一帧回调的毫秒数。
    pub latency_ms: f64,
    /// 事件是否被处理（按键被绑定消费，或探针记录了事件）。
    pub handled: bool,
    /// 该步在下一帧前新增的探针事件数。
    pub events_added: usize,
}

/// 输入探针会话的结果。
#[derive(Clone, Debug)]
pub struct InputReport {
    /// 进程内起点到首个 `on_next_frame` 回调的毫秒数。
    pub first_frame_ms: f64,
    /// 系统 DPI 缩放。
    pub system_scale: f32,
    /// 窗口逻辑视口。
    pub viewport_logical: Size,
    /// 探针记录的完整事件日志（key / mouse_down / mouse_up / scroll，坐标为 dp）。
    pub events: Vec<String>,
    /// 各步骤结果。
    pub steps: Vec<StepOutcome>,
    /// 连续刷新 48 帧的相邻帧回调间隔（毫秒）。
    pub frame_intervals_ms: Vec<f64>,
}

/// 在真实探针窗口上派发输入脚本，采集事件日志、每步延迟与帧节拍。
///
/// # Errors
///
/// 字体、窗口、`Keystroke::parse` 或等待帧失败时返回 [`UiError`]。
pub fn run_input_script(
    theme: Theme,
    ui_scale: UiScale,
    script: &InputScript,
) -> Result<InputReport, UiError> {
    let raw = raw::run_input_session(theme, ui_scale, script)?;
    Ok(InputReport {
        first_frame_ms: raw.first_frame_ms,
        system_scale: raw.system_scale,
        viewport_logical: raw.viewport_logical,
        events: raw.events,
        steps: raw
            .steps
            .into_iter()
            .map(|step| StepOutcome {
                description: step.description,
                latency_ms: step.latency_ms,
                handled: step.handled,
                events_added: step.events_added,
            })
            .collect(),
        frame_intervals_ms: raw.frame_intervals_ms,
    })
}

/// 驻留会话的结果。
#[derive(Clone, Debug)]
pub struct HoldReport {
    /// 进程内起点到首个 `on_next_frame` 回调的毫秒数。
    pub first_frame_ms: f64,
    /// `heavy` 时实际发生的帧数；空闲时为 0。
    pub frames: u64,
    /// 系统 DPI 缩放。
    pub system_scale: f32,
    /// 窗口逻辑视口。
    pub viewport_logical: Size,
}

/// 保持真实窗口运行 `seconds` 秒（`heavy` 时每帧刷新重绘），供外部进程采样内存。
///
/// 本函数会真实等待指定秒数（性能测量用途，不是确定性测试的时间推进）；确定性测试使用
/// `Clock` 而不是等待真实时间。
///
/// # Errors
///
/// 字体、窗口或持续刷新启动失败时返回 [`UiError`]。
pub fn run_hold(
    theme: Theme,
    ui_scale: UiScale,
    scene: GelvBox,
    heavy: bool,
    seconds: u64,
) -> Result<HoldReport, UiError> {
    let raw = raw::run_hold_session(theme, ui_scale, scene, heavy, seconds)?;
    Ok(HoldReport {
        first_frame_ms: raw.first_frame_ms,
        frames: raw.frames,
        system_scale: raw.system_scale,
        viewport_logical: raw.viewport_logical,
    })
}

// ===== 视图宿主（`ViewHost`）真实窗口测试脚本（轻量版；完整会话见 `ViewSession`） =====

/// 视图宿主测试脚本的一步。
///
/// 这是 [`run_view_script`] 的真实窗口驱动步骤：[`run_view_script`] 与 `ViewHost::run`
/// 共用同一 `RuntimeCore`/`ViewRoot`/消息唤醒泵，只把“发消息、真实输入、推进时钟、截图、关闭窗口”
/// 写成脚本由测试驱动。需要多次脚本/捕获/几何读回的完整会话使用 `ViewSession`。

#[derive(Clone, Debug)]
pub enum ViewRunStep<M> {
    /// 在 UI 线程经 `MessageSender::send` 投递一条消息。
    Send(M),
    /// 在后台线程经 `MessageSender::send` 投递一条消息（验证跨线程队列与唤醒）。
    SendFromThread(M),
    /// 派发一个真实按键（`Keystroke::parse` 语法，如 `tab`、`enter`、`space`、`a`）。
    Key(&'static str),
    /// 在 dp 坐标左键点击（真实指针输入路径：移动→按下→释放）。
    Click {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
    },
    /// 在 dp 坐标滚动（`dy` 为 dp，负值向上）。
    Scroll {
        /// 横坐标（dp）。
        x: f64,
        /// 纵坐标（dp）。
        y: f64,
        /// 纵向滚动量（dp）。
        dy: f64,
    },
    /// 推进注入的 `ManualClock`（不真实等待；不强制刷新帧）。
    AdvanceClock(Duration),
    /// 等待宿主空闲（消息队列清空且帧计数稳定）。
    WaitIdle,
    /// 读回当前帧图像。
    Capture(String),
    /// 取出状态并移除窗口（模拟用户关闭窗口；作为最后一步）。
    CloseWindow,
}

/// 视图宿主测试会话的一次截图读回。
pub struct ViewRunCapture {
    /// 读回名（对应 [`ViewRunStep::Capture`] 的名字）。
    pub name: String,
    /// 当前帧图像。
    pub image: CapturedImage,
}

/// 视图宿主测试脚本一步的报告。
#[derive(Clone, Debug)]
pub struct ViewRunStepReport {
    /// 步骤描述（`send`、`key:tab`、`click@…`、`capture:name` 等）。
    pub description: String,
    /// 该步开始前已渲染的帧数。
    pub frames_before: u64,
    /// 该步空闲后已渲染的帧数（差值 = 这一步触发的帧数）。
    pub frames_after: u64,
    /// 真实输入步骤是否被分发/处理（非输入步骤恒为 true）。
    pub handled: bool,
}

/// 一次视图宿主测试会话的读回。
pub struct ViewRunReport<S> {
    /// 会话结束时的应用状态（`CloseWindow` 或正常结束时取出）。
    pub state: Option<S>,
    /// 窗口系统缩放（DPI）。
    pub system_scale: f32,
    /// 窗口逻辑视口。
    pub viewport_logical: Size,
    /// 首帧回调耗时（毫秒，含窗口创建后的等待；不是性能数字）。
    pub first_frame_ms: f64,
    /// 整个会话渲染的总帧数（`ViewRoot::render` 调用次数）。
    pub frames: u64,
    /// 脚本里 `Capture` 步骤的截图。
    pub captures: Vec<ViewRunCapture>,
    /// 逐步报告（顺序与脚本一致）。
    pub steps: Vec<ViewRunStepReport>,
}

/// 跑一次 `ViewHost` 真实窗口测试脚本（轻量驱动；一个测试二进制只能调用一次）。
///
/// 会话与 `ViewHost::run` 共用 `RuntimeCore`、`ViewRoot`（基础绘制与焦点/键盘/指针模型入口）
/// 与 `MessageSender` 唤醒泵；窗口固定 1280×800 逻辑视口，测试显式注入主题、有效 `UiScale`、
/// `ReducedMotion` 与 `ManualClock`。脚本在 UI 线程逐步驱动：消息经真实 `MessageSender` 入队并
/// 由唤醒泵请求帧，输入走真实 GPUI 分发路径，`WaitIdle` 不主动刷新窗口（空闲 0 帧可信）。
///
/// # Errors
///
/// 字体/窗口/渲染失败、初始视图或重建的校验失败（运行时报错也返回 `Err`）、等待空闲超时、
/// 状态读回失败时返回 [`UiError`]。
#[allow(clippy::too_many_arguments)]
pub fn run_view_script<S: 'static, M: Clone + Send + 'static>(
    theme: Theme,
    ui_scale: UiScale,
    reduced_motion: ReducedMotion,
    clock: Arc<ManualClock>,
    state: S,
    view: impl Fn(&S) -> Element<M> + 'static,
    update: impl FnMut(&mut S, M, &MessageSender<M>) + 'static,
    steps: Vec<ViewRunStep<M>>,
) -> Result<ViewRunReport<S>, UiError> {
    let steps = steps
        .into_iter()
        .map(|step| match step {
            ViewRunStep::Send(message) => raw::ViewScriptStepRaw::Send(message),
            ViewRunStep::SendFromThread(message) => raw::ViewScriptStepRaw::SendFromThread(message),
            ViewRunStep::Key(key) => raw::ViewScriptStepRaw::Key(key),
            ViewRunStep::Click { x, y } => raw::ViewScriptStepRaw::Click { x, y },
            ViewRunStep::Scroll { x, y, dy } => raw::ViewScriptStepRaw::Scroll { x, y, dy },
            ViewRunStep::AdvanceClock(by) => raw::ViewScriptStepRaw::AdvanceClock(by),
            ViewRunStep::WaitIdle => raw::ViewScriptStepRaw::WaitIdle,
            ViewRunStep::Capture(name) => raw::ViewScriptStepRaw::Capture(name),
            ViewRunStep::CloseWindow => raw::ViewScriptStepRaw::CloseWindow,
        })
        .collect();
    let report = raw::run_view_script(
        theme,
        ui_scale,
        reduced_motion,
        clock,
        state,
        Box::new(view),
        Box::new(update),
        steps,
    )?;
    let captures = report
        .captures
        .into_iter()
        .map(|capture| ViewRunCapture {
            name: capture.name,
            image: CapturedImage::from_image(capture.image),
        })
        .collect();
    let steps = report
        .steps
        .into_iter()
        .map(|step| ViewRunStepReport {
            description: step.description,
            frames_before: step.frames_before,
            frames_after: step.frames_after,
            handled: step.handled,
        })
        .collect();
    Ok(ViewRunReport {
        state: report.state,
        system_scale: report.system_scale,
        viewport_logical: report.viewport_logical,
        first_frame_ms: report.first_frame_ms,
        frames: report.frames,
        captures,
        steps,
    })
}
// ===== ViewSession / ViewGeometry / ViewCapture（真实窗口 + 运行时闭环） =====

/// 视图元素几何节点的类别。
///
/// `Box` 覆盖 Box 元素以及布局/交互原语（HStack/VStack/Grid/Spacer/Adaptive/SplitPane、Pressable、
/// FocusScope 与透明语义包装下的被包装元素）；`Text` 是排版文本叶或 Text 根；`Divider` 是 SplitPane
/// 的合成视觉分隔条（非元素子项，但运行时为其登记独立身份）。`Image`/`Icon`/`Scroll` 已有对应变体；
/// 虚拟列表实现项按 Box 节点与 `/@<id>` 路径报告。枚举标 `#[non_exhaustive]`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ViewNodeKind {
    /// Box / 布局原语 / 交互原语节点（按元素身份路径报告最终盒几何）。
    Box,
    /// 文本节点：Text 根（按排版尺寸与首行基线）或布局中的 Text 叶（按 lowering 后 laid 盒/基线/裁剪）。
    Text,
    /// SplitPane 的合成视觉分隔条（`<split-key>#divider` 身份，另提供 div 的 border box 几何）。
    Divider,
    /// 图像叶节点（`ImageView` 元素；几何为 lowering 后的图像盒）。
    Image,
    /// 图标字形节点（`IconGlyph` 元素；几何为 lowering 后的图标盒）。
    Icon,
    /// 滚动区域节点（`ScrollArea` 占位盒；内容子树按 laid 子项 0 继续，滚动条见 `ViewGeometry::scrollbars`）。
    Scroll,
}

/// 一个视图元素的几何（逻辑 dp）：路径身份、border/padding/content box、基线、裁剪与溢出。
///
/// 路径约定与运行时元素身份一致（根为 "/"）：
/// - 布局/Box 子项按声明顺序追加 "/index"（如 "/0"、"/0/2"）；
/// - `Pressable`/`FocusScope` 的内容子树追加 "/c"（如 "/0/c"、"/0/c/1"）；语义包装
///   `Element::semantic_id`/`semantic_scope` 等透明，不增加路径段（被包装元素占用同一路径）；
/// - `Adaptive` 只报告选中方案的子树，路径使用该方案在 Adaptive 子项中的声明序号（未选方案不出现）；
/// - `SplitPane` 两个窗格为 "/0"、"/1"，合成视觉分隔条为 `<SplitPane 路径>#divider`（如 "/2#divider"，
///   与运行时身份表/语义记录中的分隔条键一致）；
/// - 虚拟列表实现项追加 `/@<id>` 稳定段（如 "/0/@7"），与运行时身份/焦点/语义路径一致。
///
/// 节点按先序（根 → 子项声明顺序；交互节点的内容紧随其交互父节点）排列，同一路径唯一。Text 根按
/// `TextLayout.size` 与首行基线报告；布局中的 Text 叶按 lowering 后的 laid 盒（内容框、基线、clip、
/// overflow）报告；Box/布局/交互节点与分隔条按最终布局几何报告。
#[derive(Clone, Debug, PartialEq)]
pub struct ViewNodeGeometry {
    /// 元素身份路径（与运行时 FocusId/SemanticRecord 键一致；详见类型文档的路径约定）。
    pub path: String,
    /// 节点类别。
    pub kind: ViewNodeKind,
    /// border box（逻辑 dp）。
    pub border_box: Rect,
    /// padding box（逻辑 dp）。
    pub padding_box: Rect,
    /// content box（逻辑 dp）。
    pub content_box: Rect,
    /// 基线绝对 y（dp；没有内容基线时为 border box 底边）。
    pub baseline: f64,
    /// 基线是否来自内容。
    pub has_baseline: bool,
    /// 本盒开启 clip 时的裁剪矩形（padding box）；未开启为 None。
    pub clip_rect: Option<Rect>,
    /// 本盒及其子树受到的有效裁剪（祖先裁剪与本盒 clip 的交集）。
    pub effective_clip: Option<Rect>,
    /// 测量阶段的溢出与诊断（Text 根当前为零）。
    pub overflow: Overflow,
}

impl ViewNodeGeometry {
    /// 导出为稳定 JSON 值（几何失败产物用）。
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "path": self.path,
            "kind": match self.kind {
                ViewNodeKind::Box => "box",
                ViewNodeKind::Text => "text",
                ViewNodeKind::Divider => "divider",
                ViewNodeKind::Image => "image",
                ViewNodeKind::Icon => "icon",
                ViewNodeKind::Scroll => "scroll",
            },
            "border_box": view_rect_json(self.border_box),
            "padding_box": view_rect_json(self.padding_box),
            "content_box": view_rect_json(self.content_box),
            "baseline": self.baseline,
            "has_baseline": self.has_baseline,
            "clip_rect": self.clip_rect.map_or(serde_json::Value::Null, view_rect_json),
            "effective_clip": self.effective_clip.map_or(serde_json::Value::Null, view_rect_json),
            "overflow": {
                "width": self.overflow.width,
                "height": self.overflow.height,
                "unbounded_fill": self.overflow.unbounded_fill,
            },
        })
    }
}

/// 浮层区域几何：浮层宿主条目（Popup/Modal/Tooltip 的声明键，如 `root/3`）、Toast 堆叠条目
/// （`toast-item:<id>`）与已定位浮层内容的元素几何（元素树身份路径，如 `/3/0/1`；内容内访问路径
/// 与语义 origin 同一编码，Popup 内容子项下标 1、Modal 为 0）；矩形为窗口 dp。
#[derive(Clone, Debug, PartialEq)]
pub struct ViewOverlayGeometry {
    /// 浮层宿主/节点的身份路径。
    pub path: String,
    /// 浮层在窗口中的矩形（逻辑 dp）。
    pub rect: Rect,
}

/// 滚动条几何：某个滚动区域当前帧的纵向/横向 overlay 滚动条（窗口坐标 dp）。
///
/// `path` 为 `<滚动区域身份路径>#scrollbar-v` 或 `#scrollbar-h`（`area` 为滚动区域元素身份路径）；
/// `track`/`thumb` 为滚动条轨道与 thumb 矩形，`clip_rect` 为该区域有效可见区域；`visible`/`opacity`
/// 是本帧的显隐策略结果（`Hidden`/`Auto` 淡出）。纵向在前、横向在后；不可滚动轴没有条目；
/// 浮层内容内的滚动条不在此报告（见 `overlays()` 与浮层内容几何）。
#[derive(Clone, Debug, PartialEq)]
pub struct ViewScrollbarGeometry {
    /// 滚动条条目身份路径（`<area>#scrollbar-v` / `<area>#scrollbar-h`）。
    pub path: String,
    /// 所属滚动区域元素身份路径。
    pub area: String,
    /// 滚动条方向。
    pub orientation: crate::scroll::ScrollBarOrientation,
    /// 轨道矩形（dp，窗口坐标）。
    pub track: Rect,
    /// thumb 矩形（dp，窗口坐标）。
    pub thumb: Rect,
    /// 滚动区域有效可见区域（dp，窗口坐标）。
    pub clip_rect: Rect,
    /// 本帧是否应绘制/可命中。
    pub visible: bool,
    /// 本帧透明度 `0.0..=1.0`（淡出中按主题曲线递减）。
    pub opacity: f64,
}

/// 视图元素树几何报告：按元素身份路径报告 Box/Text/Divider/Image/Icon/Scroll 几何（布局原语、交互子树、
/// Text 叶、图像/图标叶与滚动区域）；
/// 与既有 Box 场景的 GeometryReport 完全独立，不改变其字段或 16 张基线。几何单位为逻辑 dp；
/// 捕获图像为物理像素（`image_size`），物理像素与 dp 的换算沿用既有 `UiScale`/系统 DPI 口径。
/// `overlays` 报告浮层宿主条目、Toast 条目与已定位浮层内容元素几何（见 [`ViewOverlayGeometry`]）；
/// 语义快照由 `ViewCapture::semantics` 单独提供。
#[derive(Clone, Debug, PartialEq)]
pub struct ViewGeometry {
    pub(crate) profile: String,
    pub(crate) ui_scale: f32,
    pub(crate) system_scale: f32,
    pub(crate) viewport_logical: Size,
    pub(crate) image_size: (u32, u32),
    pub(crate) nodes: Vec<ViewNodeGeometry>,
    pub(crate) overlays: Vec<ViewOverlayGeometry>,
    pub(crate) scrollbars: Vec<ViewScrollbarGeometry>,
}

impl ViewGeometry {
    /// 主题 profile 名（如 light）。
    #[must_use]
    pub fn profile(&self) -> &str {
        &self.profile
    }

    /// 有效 UiScale。
    #[must_use]
    pub fn ui_scale(&self) -> f32 {
        self.ui_scale
    }

    /// 系统 DPI 缩放（窗口 scale_factor）。
    #[must_use]
    pub fn system_scale(&self) -> f32 {
        self.system_scale
    }

    /// 窗口逻辑视口（逻辑像素）。
    #[must_use]
    pub fn viewport_logical(&self) -> Size {
        self.viewport_logical
    }

    /// 截图图像尺寸（物理像素）。
    #[must_use]
    pub fn image_size(&self) -> (u32, u32) {
        self.image_size
    }

    /// 全部节点，按先序（根 → 子项声明顺序）排列。
    #[must_use]
    pub fn nodes(&self) -> &[ViewNodeGeometry] {
        &self.nodes
    }

    /// 按身份路径查找节点。
    #[must_use]
    pub fn node(&self, path: &str) -> Option<&ViewNodeGeometry> {
        self.nodes.iter().find(|node| node.path == path)
    }

    /// 浮层区域（宿主条目、Toast 条目与已定位浮层内容元素几何，按报告顺序；无浮层时为空）。
    #[must_use]
    pub fn overlays(&self) -> &[ViewOverlayGeometry] {
        &self.overlays
    }

    /// 滚动条几何（基础树滚动区域的纵向/横向 overlay 滚动条，按滚动区域先序、纵向在前）。
    #[must_use]
    pub fn scrollbars(&self) -> &[ViewScrollbarGeometry] {
        &self.scrollbars
    }

    /// 按身份路径查找滚动条条目（`<area>#scrollbar-v` / `#scrollbar-h`）。
    #[must_use]
    pub fn scrollbar(&self, path: &str) -> Option<&ViewScrollbarGeometry> {
        self.scrollbars.iter().find(|bar| bar.path == path)
    }

    /// 导出为稳定 JSON 值（几何失败产物用）。
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "profile": self.profile,
            "ui_scale": self.ui_scale,
            "system_scale": self.system_scale,
            "viewport_logical": {
                "width": self.viewport_logical.width,
                "height": self.viewport_logical.height,
            },
            "image_size": [self.image_size.0, self.image_size.1],
            "nodes": self.nodes.iter().map(ViewNodeGeometry::to_json).collect::<Vec<_>>(),
            "overlays": self.overlays.iter().map(|overlay| {
                serde_json::json!({
                    "path": overlay.path,
                    "rect": view_rect_json(overlay.rect),
                })
            }).collect::<Vec<_>>(),
            "scrollbars": self.scrollbars.iter().map(|bar| {
                serde_json::json!({
                    "path": bar.path,
                    "area": bar.area,
                    "orientation": match bar.orientation {
                        crate::scroll::ScrollBarOrientation::Vertical => "vertical",
                        _ => "horizontal",
                    },
                    "track": view_rect_json(bar.track),
                    "thumb": view_rect_json(bar.thumb),
                    "clip_rect": view_rect_json(bar.clip_rect),
                    "visible": bar.visible,
                    "opacity": bar.opacity,
                })
            }).collect::<Vec<_>>(),
        })
    }

    /// 导出为稳定 JSON 文本（失败产物 geometry.json 用）。
    #[must_use]
    pub fn to_json_string(&self) -> String {
        serde_json::to_string_pretty(&self.to_json()).unwrap_or_else(|_| "{}".to_owned())
    }
}

/// 几何矩形的 JSON 表示（x/y/width/height，dp）。
fn view_rect_json(rect: Rect) -> serde_json::Value {
    serde_json::json!({
        "x": rect.origin.x,
        "y": rect.origin.y,
        "width": rect.size.width,
        "height": rect.size.height,
    })
}

/// 一次视图捕获：当前帧图像、元素几何与语义树快照。
#[derive(Clone, Debug, PartialEq)]
pub struct ViewCapture {
    /// 当前帧的真实窗口截图。
    pub image: CapturedImage,
    /// 按元素身份路径报告的几何。
    pub geometry: ViewGeometry,
    /// 运行时每帧构建的确定性语义树快照（Box/Text 根也有最小语义树：Window 根 + 静态 Text 节点）。
    pub semantics: Option<Snapshot>,
}

impl ViewCapture {
    /// 与期望图像比较，并把失败诊断写成文件（父目录自动创建）。
    ///
    /// 写入：actual.png（实际图）、diff.png（差异图）、geometry.json（元素几何）、
    /// semantics.json（语义快照；不可得时为 null）、report.txt（差异统计、几何/语义可用性
    /// 与调用方提供的消息/事件日志）。返回 ImageDiff 供调用方断言。
    ///
    /// # Errors
    ///
    /// 目录创建、PNG 写盘或 JSON 写盘失败时返回 UiError。
    pub fn write_failure_artifacts(
        &self,
        dir: impl AsRef<Path>,
        expected: &CapturedImage,
        log: &[String],
    ) -> Result<ImageDiff, UiError> {
        use std::fmt::Write as _;

        let dir = dir.as_ref();
        std::fs::create_dir_all(dir).map_err(|error| {
            UiError::new(format!("创建失败产物目录失败 {}: {error}", dir.display()))
        })?;
        let diff = diff_images(expected, &self.image);
        save_png(dir.join("actual.png"), &self.image)?;
        save_png(dir.join("diff.png"), &diff.diff_image)?;
        std::fs::write(dir.join("geometry.json"), self.geometry.to_json_string())
            .map_err(|error| UiError::new(format!("写入 geometry.json 失败: {error}")))?;
        let semantics = self
            .semantics
            .as_ref()
            .map_or_else(|| "null".to_owned(), Snapshot::to_json_string);
        std::fs::write(dir.join("semantics.json"), semantics)
            .map_err(|error| UiError::new(format!("写入 semantics.json 失败: {error}")))?;
        let mut report = String::new();
        let _ = writeln!(
            report,
            "expected: {}x{}",
            expected.width(),
            expected.height()
        );
        let _ = writeln!(
            report,
            "actual: {}x{}",
            self.image.width(),
            self.image.height()
        );
        let _ = writeln!(report, "same_size: {}", diff.same_size);
        let _ = writeln!(report, "diff_pixels: {}", diff.diff_pixels);
        let _ = writeln!(report, "max_channel_diff: {}", diff.max_channel_diff);
        let _ = writeln!(report, "geometry_nodes: {}", self.geometry.nodes.len());
        let _ = writeln!(
            report,
            "semantics: {}",
            if self.semantics.is_some() {
                "present"
            } else {
                "unavailable"
            }
        );
        let _ = writeln!(report, "log:");
        for line in log {
            let _ = writeln!(report, "- {line}");
        }
        std::fs::write(dir.join("report.txt"), report)
            .map_err(|error| UiError::new(format!("写入 report.txt 失败: {error}")))?;
        Ok(diff)
    }
}

/// 视图脚本一步的报告。
#[derive(Clone, Debug)]
pub struct ViewStepReport {
    /// 步骤的可读描述（如 key:a、click@24.0,32.0、ime_commit:…）。
    pub description: String,
    /// 真实输入是否被分发/消费（IME no-op 步骤为 false）。
    pub handled: bool,
    /// 该步开始前已渲染的帧数。
    pub frames_before: u64,
    /// 该步空闲后已渲染的帧数（差值 = 这一步触发的帧数）。
    pub frames_after: u64,
}

/// 一次 ViewSession::run_script 的结果：逐步报告与脚本结束时总帧数。
#[derive(Clone, Debug, Default)]
pub struct ViewScriptReport {
    /// 逐步报告（顺序与脚本一致）。
    pub steps: Vec<ViewStepReport>,
    /// 脚本结束时的总帧数（ViewRoot::render 调用次数）。
    pub frames: u64,
}

/// 真实窗口视图会话（`ViewHost` 运行时闭环的确定性测试入口；仅 test-support）。
///
/// 会话在一个独立 UI 线程上运行与 ViewHost::run 相同的 RuntimeCore/ViewRoot/消息唤醒泵，
/// 测试线程经通道驱动多次 run_script/advance_clock/capture；窗口固定 1280×800 逻辑视口，
/// 显式注入主题、有效 UiScale、ReducedMotion 与 Arc<ManualClock>。一个测试二进制只能创建
/// 一个会话（application().run 不重入）；多次脚本/捕获复用同一窗口。
///
/// 测试专用约束：因 UI 线程与测试线程分离，状态与消息需跨线程移动，S: Clone + Send + 'static、
/// M: Clone + Send + 'static，view/update 闭包要求 Send + 'static。ViewHost/MessageSender 的
/// 生产约束保持契约（非 Send 页面走 ViewHost，自行在同线程驱动）。state() 返回会话内最近一次
/// 命令后的克隆快照；sender() 在 M: Send 时可交给后台线程投递消息。
pub struct ViewSession<S: Clone + Send + 'static, M: Clone + Send + 'static> {
    raw: raw_session::ViewSessionRaw<S, M>,
    state: S,
    log: Vec<String>,
}

impl<S: Clone + Send + 'static, M: Clone + Send + 'static> ViewSession<S, M> {
    /// 创建真实窗口会话并等待首帧稳定；初始视图的 validate()/可挂载检查在开窗前完成，失败返回
    /// UiError（不留下窗口或 UI 线程）。
    ///
    /// # Errors
    ///
    /// 字体注册、初始视图校验/挂载检查、窗口打开、首帧等待或状态读回失败时返回 UiError。
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        theme: Theme,
        ui_scale: UiScale,
        reduced_motion: ReducedMotion,
        clock: Arc<ManualClock>,
        state: S,
        view: impl Fn(&S) -> Element<M> + Send + 'static,
        update: impl FnMut(&mut S, M, &MessageSender<M>) + Send + 'static,
    ) -> Result<Self, UiError> {
        let snapshot = state.clone();
        let raw = raw_session::ViewSessionRaw::new(
            theme,
            ui_scale,
            reduced_motion,
            clock,
            state,
            Box::new(view),
            Box::new(update),
        )?;
        Ok(Self {
            raw,
            state: snapshot,
            log: Vec::new(),
        })
    }

    /// 消息发送句柄（克隆；M: Send 时可从后台线程投递，消息在下一帧/下一次脚本/捕获前生效）。
    #[must_use]
    pub fn sender(&self) -> MessageSender<M> {
        self.raw.sender()
    }

    /// 最近一次命令后的应用状态快照（会话内克隆；不阻塞 UI 线程）。
    #[must_use]
    pub fn state(&self) -> &S {
        &self.state
    }

    /// 会话的命令/脚本步骤日志（失败产物 report.txt 的消息/事件日志来源之一）。
    #[must_use]
    pub fn event_log(&self) -> &[String] {
        &self.log
    }

    /// 以真实窗口输入路径派发脚本（按键/点击/滚轮/指针移动/悬停/按下/释放/IME）；每步后等待运行时
    /// 空闲并记录帧数。IME 步骤是显式 no-op（handled=false；输入脚本不模拟平台 IME 事件，真实 IME 走
    /// 适配层 `EntityInputHandler`）；实际事件派发与既有 run_input_script 共用同一真实路径。
    ///
    /// # Errors
    ///
    /// 按键语法无效、等待空闲超时或运行时/绘制失败时返回 UiError。
    pub fn run_script(&mut self, script: &InputScript) -> Result<ViewScriptReport, UiError> {
        let (report, state) = self.raw.run_script(script)?;
        self.state = state;
        for step in &report.steps {
            self.log.push(format!(
                "{} handled={} frames={}->{}",
                step.description, step.handled, step.frames_before, step.frames_after
            ));
        }
        Ok(report)
    }

    /// 推进注入的 ManualClock 并让运行时处理到期工作（消息与 `next_deadline` 到期项）；不真实等待。
    /// 空闲且无到期工作时（`next_deadline` 为 `None` 且无消息）不产生帧。
    ///
    /// # Errors
    ///
    /// 运行时/绘制失败或等待空闲超时时返回 UiError。
    pub fn advance_clock(&mut self, by: Duration) -> Result<(), UiError> {
        let state = self.raw.advance_clock(by)?;
        self.state = state;
        self.log.push(format!("advance_clock:{}ms", by.as_millis()));
        Ok(())
    }

    /// 捕获当前帧图像、元素几何与语义快照；先等待已排队消息/帧稳定，不修改应用状态（除非有待处理消息）。
    /// `capture().semantics` 是运行时上一帧构建的确定性语义树快照（含 Text/Heading、Pressable、
    /// FocusScope 组、SplitPane 分隔条、bounds、焦点/模态/inert 与语义动作）。
    ///
    /// # Errors
    ///
    /// 等待空闲超时、截图失败、几何/文本测量失败或运行时报错时返回 UiError。
    pub fn capture(&mut self) -> Result<ViewCapture, UiError> {
        let (capture, state) = self.raw.capture()?;
        self.state = state;
        self.log.push("capture".to_owned());
        Ok(capture)
    }

    /// 在 UI 线程派发一条语义动作请求（与真实窗口 AccessKit/UIA 动作同一个入口：
    /// `RuntimeCore::dispatch_semantic_action` → 语义树校验 → 与指针/键盘相同的命令路径）。
    /// 返回 `Handled`（激活消息已入队/焦点已变化，并已等待下一帧稳定）或 `Rejected`（不可达/inert/
    /// 禁用/未声明动作/非法值/当前未支持的命令，例如滑块数值/步进），随后更新 `state()`；下一次 `capture().semantics` 反映
    /// 新的语义快照。请求目标使用语义 `NodeId`（见 `Snapshot::nodes()`）。
    ///
    /// # Errors
    ///
    /// 会话 UI 线程已退出、等待空闲超时或运行时/绘制失败时返回 `UiError`。
    pub fn dispatch_action(&mut self, request: &ActionRequest) -> Result<ActionOutcome, UiError> {
        let (outcome, state) = self.raw.dispatch_action(request)?;
        self.state = state;
        self.log.push(format!(
            "dispatch_action:{}@{}",
            request.action.as_str(),
            request.target.as_str()
        ));
        Ok(outcome)
    }
}

// ---------- 图像节点绘制脚本（真实窗口；只经 crate 私有的图像适配层入口） ----------

/// 图像绘制脚本的一项：来源 + 适合模式 + 圆角 token + 绝对 dp 盒子 + 可选祖先裁剪。
///
/// 测试夹具（不是公共样式入口）：来源为 None 表示 Empty（保留盒子、不画占位）；宽高缺省时由
/// 来源声明逻辑尺寸或已缓存元数据给出固有尺寸。装饰性默认开启；信息性图像设置
/// `decorative = false` 与 `alt = Some(...)`。
#[derive(Clone, Debug)]
pub struct ImagePaintItem {
    /// 来源；None 表示 Empty。
    pub source: Option<ImageSource>,
    /// 适合模式（默认 Cover）。
    pub fit: ImageFit,
    /// 圆角 token；None 表示直角。
    pub radius: Option<Token<Length>>,
    /// 盒子左上角（dp，窗口坐标）。
    pub origin: Point,
    /// 显式宽（dp）；None 由固有逻辑尺寸决定。
    pub width: Option<f64>,
    /// 显式高（dp）；None 由固有逻辑尺寸决定。
    pub height: Option<f64>,
    /// 祖先裁剪矩形（dp，窗口坐标）；None 不裁剪。
    pub clip: Option<Rect>,
    /// 显式装饰性（默认 true）；与 alt 二选一。
    pub decorative: bool,
    /// 信息性 alt（非空）。
    pub alt: Option<String>,
}

impl ImagePaintItem {
    /// 以来源与原点构造：默认 Cover、无圆角、无显式尺寸、无裁剪、装饰性。
    #[must_use]
    pub fn new(source: ImageSource, origin: Point) -> Self {
        Self {
            source: Some(source),
            fit: ImageFit::Cover,
            radius: None,
            origin,
            width: None,
            height: None,
            clip: None,
            decorative: true,
            alt: None,
        }
    }

    /// 以空来源与显式盒子构造 Empty 项（保留盒子，不画占位）。
    #[must_use]
    pub fn empty(origin: Point, width: f64, height: f64) -> Self {
        Self {
            source: None,
            fit: ImageFit::Cover,
            radius: None,
            origin,
            width: Some(width),
            height: Some(height),
            clip: None,
            decorative: true,
            alt: None,
        }
    }
}

/// 图像绘制脚本的一步（一个真实窗口依次执行）。
///
/// Show 携带 Box 场景与图像项（最大的变体）；测试脚本步骤数量少、一次性构造，不做装箱。
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
pub enum ImageRunStep {
    /// 设置主题与有效 UiScale（不改变图像项；之后切换主题可验证占位随主题变、图像像素不变）。
    Theme {
        /// 已预热主题。
        theme: Theme,
        /// 有效 UiScale。
        ui_scale: UiScale,
    },
    /// 设置背景 Box 场景与图像项：按索引对账挂载/卸载/来源切换（保留既有项运行时状态与缓存）。
    Show {
        /// 背景/周边 Box 场景（先于图像绘制）。
        scene: GelvBox,
        /// 图像项（按顺序；Show 之前必须已用 Theme 设置主题与 UiScale）。
        items: Vec<ImagePaintItem>,
    },
    /// 等待场景内全部图像项离开 Loading（Loaded/Error/Empty；超时返回 UiError）。
    WaitSettled,
    /// 只等下一帧渲染（配合 CloseGate 捕获 Loading 占位）。
    NextFrame,
    /// 关闭解码闸门：之后进入解码/栅格化的任务停在闸门前（用于稳定的 Loading 帧）。
    CloseGate,
    /// 释放解码闸门：放行被挡住的解码任务。
    ReleaseGate,
    /// 清空运行时内存缓存（显示中的条目保留固定）。
    ClearCache,
    /// 等一帧后截图并读回图像项状态、盒子/内容矩形与纹理/缓存统计。
    Capture(String),
}

/// 截图读回的一项（图像项状态 + 物理像素几何 + 像素/格式元数据）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageItemReport {
    /// 当前状态（Empty/Loading/Loaded/Error）。
    pub state: ImageState,
    /// 吸附到物理像素网格后的盒子（border box）。
    pub border_box: PixelRect,
    /// Loaded 时 fit_image 求出的内容矩形（物理像素，Cover 可超出盒子）；其它状态为 None。
    pub content_box: Option<PixelRect>,
    /// Loaded 时的位图像素尺寸。
    pub pixel_size: Option<PixelSize>,
    /// Loaded 时的格式。
    pub format: Option<ImageFormat>,
    /// 本次挂载/切换来源后是否曾观察到 Loading（缓存命中应为 false）。
    pub ever_loading: bool,
}

/// 一次 Capture 的读回：截图 + 每项报告 + 纹理/缓存计数。
#[derive(Clone, Debug)]
pub struct ImageRenderCapture {
    /// 截图名称。
    pub name: String,
    /// 主题 profile 名。
    pub profile: String,
    /// 有效 UiScale。
    pub ui_scale: UiScale,
    /// 窗口截图（物理像素）。
    pub image: CapturedImage,
    /// 每个图像项的报告（顺序与 Show 的 items 一致）。
    pub items: Vec<ImageItemReport>,
    /// 当前纹理缓存条目数（卸载/切源后旧纹理释放）。
    pub texture_count: usize,
    /// 累计纹理上传次数（每次新建 RenderImage 计一次）。
    pub upload_count: u64,
    /// 运行时已解码缓存条目数。
    pub runtime_cache_entries: usize,
    /// 运行时已解码缓存字节数。
    pub runtime_cache_bytes: usize,
}

/// 图像绘制脚本会话的结果。
#[derive(Clone, Debug)]
pub struct ImageRenderSession {
    /// 系统 DPI 缩放。
    pub system_scale: f32,
    /// 窗口逻辑视口。
    pub viewport_logical: Size,
    /// 进程内起点到首个 on_next_frame 回调的毫秒数。
    pub first_frame_ms: f64,
    /// 按顺序的截图读回。
    pub captures: Vec<ImageRenderCapture>,
}

/// 在真实窗口运行图像绘制脚本（一次应用运行，按步骤装配/等待/闸门/截图）。
///
/// # Errors
///
/// 字体/窗口/渲染失败、Show 前未设置 Theme、盒子无法确定、等待加载或落定超时、读取截图失败时
/// 返回 [`UiError`]。
pub fn run_image_script(steps: Vec<ImageRunStep>) -> Result<ImageRenderSession, UiError> {
    crate::adapter::image_test_support::run_image_script(steps)
}

/// 把公开测试夹具项转换成 crate 内的图像场景（供适配层脚本使用）。
pub(crate) fn build_image_scene(items: &[ImagePaintItem]) -> Result<ImageScene, UiError> {
    let mut scene_items = Vec::with_capacity(items.len());
    for item in items {
        if !item.decorative && item.alt.as_deref().is_none_or(|alt| alt.trim().is_empty()) {
            return Err(UiError::new(
                "ImagePaintItem 必须提供非空 alt 或显式声明为装饰性",
            ));
        }
        let mut node: ImageNode<()> = match &item.source {
            Some(source) => ImageNode::new(source.clone()),
            None => ImageNode::empty(),
        };
        node.fit = item.fit;
        node.radius = item.radius;
        node.width = item.width;
        node.height = item.height;
        if item.decorative {
            node.decorative = true;
            node.alt = None;
        } else {
            node.decorative = false;
            node.alt.clone_from(&item.alt);
        }
        scene_items.push(ImageSceneItem {
            node,
            origin: item.origin,
            clip: item.clip,
        });
    }
    Ok(ImageScene { items: scene_items })
}

/// 图标渲染探针中的一个图标项（仅 `test-support` 特性）。
///
/// `origin` 是图标正方形布局盒左上角（dp，相对视口左上角）；边长由 `size` 对应的 `size.icon.*`
/// token 决定；`tone` 是语义前景色 token（如 `color.text.primary`、`color.info.default`）。
#[derive(Clone, Copy, Debug)]
pub struct IconProbeItem {
    /// 图标标识（闭集）。
    pub icon: Icon,
    /// 尺寸档（映射到 `size.icon.sm/md/lg`）。
    pub size: IconSize,
    /// 语义 tone token（只接受语义颜色角色，不是裸颜色）。
    pub tone: Token<Color>,
    /// 图标盒左上角（dp）。
    pub origin: Point,
}

/// 一个图标渲染探针用例：主题、有效 UiScale、背景 token 与图标项。
#[derive(Clone)]
pub struct IconProbeCase {
    /// 用例名（读回结果按此对照）。
    pub name: String,
    /// 已预热主题。
    pub theme: Theme,
    /// 有效 UiScale（dp → 物理像素的倍数）。
    pub ui_scale: UiScale,
    /// 全视口背景 token（图标绘制在其上）。
    pub background: Token<Color>,
    /// 图标项（位置为 dp）。
    pub items: Vec<IconProbeItem>,
}

/// 一个图标探针用例的读回结果：名字、有效 UiScale 与 RGBA 图像。
#[derive(Clone)]
pub struct IconProbeRendered {
    /// 用例名。
    pub name: String,
    /// 该用例的有效 UiScale。
    pub ui_scale: UiScale,
    /// 读回的 RGBA 图像（物理像素；`pixel(x, y)` 取四通道）。
    pub image: CapturedImage,
}

/// 一次图标探针会话的结果：系统 DPI 缩放、逻辑视口与各用例图像。
#[derive(Clone)]
pub struct IconProbeSession {
    /// 窗口系统 DPI 缩放（`window.scale_factor()`）。
    pub system_scale: f32,
    /// 窗口逻辑视口尺寸（dp 布局换算前的窗口逻辑像素）。
    pub viewport_logical: Size,
    /// 各用例的读回图像（顺序与输入一致）。
    pub cases: Vec<IconProbeRendered>,
}

/// 在一个真实窗口里渲染图标探针矩阵并读回图像（仅 `test-support` 特性）。
///
/// 每个用例依次切换主题、有效 `UiScale`、背景与图标项；图标经 `adapter::icon` 的 GPUI 路径
/// 绘制按物理像素吸附、从 24 单位网格矢量重画（不预栅格化、不拉伸）。返回 `CapturedImage`，
/// 测试可按 `origin × ui_scale` 与 `size.icon.* × ui_scale` 定位物理像素并核对墨迹、tone 颜色、
/// 裁切、居中与不同 UiScale 下的重画结果。真实窗口需要可用的交互桌面。
///
/// # Errors
///
/// 打开窗口、切换用例、等待帧或读回图像失败时返回 [`UiError`]。
pub fn render_icon_probes(cases: Vec<IconProbeCase>) -> Result<IconProbeSession, UiError> {
    let raw_cases: Vec<raw_icon::IconProbeCaseRaw> = cases
        .into_iter()
        .map(|case| raw_icon::IconProbeCaseRaw {
            name: case.name,
            theme: case.theme,
            ui_scale: case.ui_scale,
            background: case.background,
            items: case
                .items
                .into_iter()
                .map(|item| raw_icon::IconProbeItemRaw {
                    icon: item.icon,
                    size: item.size,
                    tone: item.tone,
                    origin: item.origin,
                })
                .collect(),
        })
        .collect();
    let raw = raw_icon::run_icon_probe_session(raw_cases)?;
    Ok(IconProbeSession {
        system_scale: raw.system_scale,
        viewport_logical: raw.viewport_logical,
        cases: raw
            .cases
            .into_iter()
            .map(|case| IconProbeRendered {
                name: case.name,
                ui_scale: case.ui_scale,
                image: CapturedImage::from_image(case.image),
            })
            .collect(),
    })
}

// ---------- 视图性能脚本（真实窗口 + ViewRoot + 真实输入路径；release 性能基线用，仅 test-support） ----------

/// 视图性能脚本的一步（见 [`run_view_perf`]）。
#[derive(Clone, Debug)]
pub enum ViewPerfStep<M> {
    /// 派发一个真实输入步骤（键/点击/滚轮/指针/IME），测「派发 → 下一帧回调」延迟与触发的帧数。
    Input(InputStep),
    /// 经真实 `MessageSender` 投递一条消息（状态/页面切换），测「投递 → 下一帧回调」延迟。
    Send(M),
    /// 实时等待 `ms` 毫秒且不主动刷新窗口；`ViewPerfStepReport::frames` 为期间渲染的帧数（空闲硬约束应为 0）。
    IdleMs(u64),
    /// 连续 `window.refresh()` 采样 `count` 帧的相邻帧回调间隔（累积到 `ViewPerfReport::frame_intervals_ms`）。
    Frames(u32),
    /// 推进注入的 `ManualClock`：核心有到期工作/截止时间时刷新并测「推进 → 下一帧」；否则不发帧（frames=0）。
    AdvanceClock(Duration),
}

/// 视图性能脚本的一步报告。
#[derive(Clone, Debug)]
pub struct ViewPerfStepReport {
    /// 步骤描述（如 `click@24.0,16.0`、`scroll@200.0,300.0:600.0`、`send`、`idle:500ms`、`frames:30`、`advance_clock:16ms`）。
    pub description: String,
    /// 派发/投递/推进到下一帧回调的毫秒数；IdleMs 与无帧的 AdvanceClock 为 0；Frames 为该批首帧到末帧的总时长。
    pub latency_ms: f64,
    /// 输入是否被真实路径处理 / 消息是否投递 / 推进时钟是否请求了帧；IdleMs 与 Frames 恒为 true。
    pub handled: bool,
    /// 该步期间（到空闲）触发的 `ViewRoot::render` 帧数；IdleMs 为等待期间渲染的帧数。
    pub frames: u32,
}

/// 一次视图性能脚本的报告。
#[derive(Clone, Debug)]
pub struct ViewPerfReport {
    /// 函数入口到首次 `on_next_frame` 回调的毫秒数。
    pub first_frame_ms: f64,
    /// 函数入口到首帧稳定（首帧后运行时空闲）的毫秒数：首个可交互帧时间。
    pub ready_ms: f64,
    /// 窗口系统 DPI 缩放。
    pub system_scale: f32,
    /// 窗口逻辑视口。
    pub viewport_logical: Size,
    /// 会话渲染的总帧数。
    pub frames: u64,
    /// 逐步报告（顺序与输入一致）。
    pub steps: Vec<ViewPerfStepReport>,
    /// 各 `Frames` 步骤采样的相邻帧回调间隔（毫秒，按步骤顺序拼接）。
    pub frame_intervals_ms: Vec<f64>,
}

/// 在真实窗口里对 `ViewHost` 视图运行性能脚本：打开窗口并等首帧稳定后，逐步执行 `steps`，逐步测
/// 「真实输入/消息投递/推进时钟 → 下一帧回调」延迟与触发帧数、连续刷新帧间隔，以及空闲窗口（不主动刷新）
/// 期间渲染的帧数。窗口固定 1280×800 逻辑视口；`ViewPerfStep::IdleMs` 不调用刷新，所以空闲帧数可信。
///
/// 这是测试/示例用的测量入口（`test-support`）：不改应用状态机、不读取页面内部；`S`/`M` 与
/// [`ViewSession`] 同约束（`Clone + Send + 'static` 用于跨线程会话），本入口在同一调用线程内驱动。
///
/// # Errors
///
/// 字体/窗口/初始视图校验、输入步骤派发、等待帧超时（约 8 秒）或运行时/绘制失败时返回 [`UiError`]。
#[allow(clippy::too_many_arguments)]
pub fn run_view_perf<S: 'static, M: Clone + Send + 'static>(
    theme: Theme,
    ui_scale: UiScale,
    reduced_motion: ReducedMotion,
    clock: Arc<ManualClock>,
    state: S,
    view: impl Fn(&S) -> Element<M> + 'static,
    update: impl FnMut(&mut S, M, &MessageSender<M>) + 'static,
    steps: &[ViewPerfStep<M>],
) -> Result<ViewPerfReport, UiError> {
    raw_perf::run_view_perf(
        theme,
        ui_scale,
        reduced_motion,
        clock,
        state,
        Box::new(view),
        Box::new(update),
        steps.to_vec(),
    )
}

/// 单个目标视口的重排测量。
#[derive(Clone, Debug)]
pub struct ViewReflowCase {
    /// 目标 dp 视口。
    pub viewport: Size,
    /// 该视口下完整重排（求值/降层/布局/场景重建，含文本预排版）的耗时毫秒数。
    pub layout_ms: f64,
}

/// 视口重排测量报告。
#[derive(Clone, Debug)]
pub struct ViewReflowReport {
    /// 函数入口到首次 `on_next_frame` 回调的毫秒数。
    pub first_frame_ms: f64,
    /// 函数入口到首帧稳定的毫秒数。
    pub ready_ms: f64,
    /// 窗口系统 DPI 缩放。
    pub system_scale: f32,
    /// 窗口逻辑视口（真实窗口视口；各测量视口见 `cases`）。
    pub viewport_logical: Size,
    /// 各目标视口的重排耗时（顺序与 `viewports` 一致）。
    pub cases: Vec<ViewReflowCase>,
}

/// 在真实窗口里测量视图在多个目标视口下的重排耗时：打开窗口并等首帧稳定后，逐个视口做一次完整
/// 求值/布局/场景重建（与 `ViewRoot::render` 的布局段同口径，不绘制、不真正改变窗口尺寸），每次
/// 测量后强制刷新恢复真实窗口视口。用于窗口 resize 与大列表可变高度重排的 release 采样。
///
/// # Errors
///
/// 字体/窗口/初始视图校验、布局/场景重建失败或恢复渲染失败时返回 [`UiError`]。
#[allow(clippy::too_many_arguments)]
pub fn measure_view_reflow<S: 'static, M: Clone + Send + 'static>(
    theme: Theme,
    ui_scale: UiScale,
    reduced_motion: ReducedMotion,
    clock: Arc<ManualClock>,
    state: S,
    view: impl Fn(&S) -> Element<M> + 'static,
    update: impl FnMut(&mut S, M, &MessageSender<M>) + 'static,
    viewports: &[Size],
) -> Result<ViewReflowReport, UiError> {
    raw_perf::run_view_reflow(
        theme,
        ui_scale,
        reduced_motion,
        clock,
        state,
        Box::new(view),
        Box::new(update),
        viewports.to_vec(),
    )
}
