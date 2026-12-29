//! 公开 Text 原语驱动的排版渲染与文本叶测量用例（TypographyCase / TextLeafCase 等）。
#[allow(clippy::wildcard_imports)]
use super::*;

use crate::UiError;
use crate::adapter::test_support as raw;
use crate::adapter::text::{RenderedTextItem, ShapeTrace};
use crate::box_model::{Box as GelvBox, Constraints, MeasureResult};
use crate::contract::{TextScene, TextSceneItem};
use crate::geometry::{Point, Rect, Size};
use crate::metrics::UiScale;
use crate::theme::Theme;
use crate::typography::{Text, TextLayout, TextRunPlan};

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
