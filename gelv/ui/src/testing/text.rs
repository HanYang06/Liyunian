//! 显式 run 文本渲染用例与塑形测量报告（TextRenderCase / TextReport / render_text_cases）。
#[allow(clippy::wildcard_imports)]
use super::*;

use gelv_token::{Color, Token};

use crate::UiError;
use crate::adapter::test_support as raw;
use crate::adapter::text::{ShapedLineInfo, ShapedRunInfo, ShapedTextInfo};
use crate::box_model::Box as GelvBox;
use crate::contract::{ShapeRequest, TextLineSpec, TextNode, TextRunSpec};
use crate::geometry::{Point, Rect, Size};
use crate::metrics::UiScale;
use crate::theme::Theme;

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
