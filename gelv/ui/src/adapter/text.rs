//! 文本塑形、测量与 GPUI 排版适配（私有 GPUI 0.3.0 适配层）。
//!
//! 与排版核心（`typography`）的分工：排版核心负责字体目录/选择、emoji 呈现路由、断行、省略、对齐、
//! 行盒与基线；这里的 [`TextShaper`] 实现 `typography::Shaper`（用 GPUI 0.3.0 文本系统对单个簇、
//! 空串 strut 与省略号 U+2026 做真实塑形），并把排版结果（`contract::TextNode` 的显式行/run 计划）
//! 逐簇塑形成可绘制字形运行。
//!
//! 关键规则：
//! - 字体选择由排版核心按主题 FontStack 与覆盖决定（显式 family/weight）；打包字体作为主字体以显式
//!   `family` 生效（DirectWrite 先查 add_fonts 注册的自定义集合，再查系统集合；`Font.fallbacks` 只查
//!   系统集合，故不设它）。系统族仅作排版层判定后的最终缺字兜底（`fallback: true` 的 run 允许在
//!   文本系统中不存在，由 GPUI 的最后兜底解析）。
//! - emoji 呈现序列 run 标记 `emoji: true` 时固定 400 字重（M3 实测 DirectWrite 会对单字面字体模拟
//!   加粗）；排版层已把 emoji run 的 weight 固定为 400，这里再兜底强制一次。
//! - 测量/绘制一致性：排版核心按**每个 grapheme cluster** 累加推进宽度（width 不含字距；tracking 每簇
//!   相加）。适配层因此逐簇塑形与定位：`pen_x += cluster.width_dp + tracking`，每簇用 GPUI
//!   `ShapedLine::paint` 画在排版算出的行基线上（`y = 行顶 + 行基线 - 该簇自身基线偏移`），
//!   这样 tracking、省略号、对齐偏移与宽度/基线都与 `TextLayout` 完全一致；GPUI `TextRun` 没有
//!   tracking 字段，所以不用整行一次 `ShapedLine::paint`（那样既没有字距，也会引入跨簇 kerning）。
//! - 所有换算：`font_size_px = size_dp × app_scale`、`line_height_px = line_height_dp × app_scale`；
//!   测量结果除以 `app_scale` 回 dp（`app_scale = UiScale / 系统 DPI`，即 dp → 窗口逻辑像素）。
//! - 空串请求（排版核心的 strut）用同 family/weight 塑形一个空格取得行盒度量，返回 width=0、
//!   height=ascent+descent、baseline=ascent（与 GPUI 行布局同源；DirectWrite 的字体度量 `descent`
//!   符号与行布局相反，因此不用字体度量 API）。

use std::cell::RefCell;
use std::rc::Rc;

use gelv_token::{Color, Token};
use gpui::{
    Font, FontStyle, FontWeight, Hsla, Pixels, ShapedLine, SharedString, TextRun as GpuiTextRun,
    Window, WindowTextSystem, black, font, px,
};

use crate::UiError;
use crate::contract::{RenderContext, ShapeRequest, TextRunSpec};
use crate::typography::{self, MeasureShaper, TextLayout, TextRunPlan};

/// 一行里按实际字体运行分组的测量信息（平台无关）。
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ShapedRunInfo {
    /// 实际解析出的字体族名；`None` 表示 GPUI 未提供该 FontId 的字体信息（例如回退句柄）。
    pub(crate) family: Option<String>,
    /// 实际解析出的字重（整数）；`None` 同 `family`。
    pub(crate) weight: Option<u16>,
    /// 字形数。
    pub(crate) glyph_count: usize,
    /// 缺字形（`.notdef`，GlyphId 0）数。
    pub(crate) missing_glyph_count: usize,
    /// 彩色 emoji 字形数（DirectWrite `is_emoji`：COLR 等彩色字形）。
    pub(crate) emoji_glyph_count: usize,
}

/// 一行塑形的测量信息（dp 口径）。
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ShapedLineInfo {
    /// 行宽（dp：簇推进宽度之和 + 每簇 tracking；不含 `offset_x`）。
    pub(crate) width_dp: f64,
    /// 行盒高（dp，等于请求的行高）。
    pub(crate) height_dp: f64,
    /// 用于基线计算的 ascent（dp；空行取首 run 字体度量）。
    pub(crate) ascent_dp: f64,
    /// 用于基线计算的 descent（dp）。
    pub(crate) descent_dp: f64,
    /// 字形总数。
    pub(crate) glyph_count: usize,
    /// 缺字（`.notdef`）总数。
    pub(crate) missing_glyph_count: usize,
    /// 彩色 emoji 字形总数。
    pub(crate) emoji_glyph_count: usize,
    /// 按实际字体运行分组的测量信息。
    pub(crate) runs: Vec<ShapedRunInfo>,
}

/// 整个文本块的测量信息（dp 口径）。
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ShapedTextInfo {
    /// 字号（dp）。
    pub(crate) font_size_dp: f64,
    /// 行高（dp）。
    pub(crate) line_height_dp: f64,
    /// 文本块宽（dp，`max(offset_x + 行宽)`；没有行时为 0）。
    pub(crate) width_dp: f64,
    /// 文本块高（dp，行数 × 行高）。
    pub(crate) height_dp: f64,
    /// 首行基线相对文本块顶部的位置（dp；没有行时为 0）。
    pub(crate) first_baseline_dp: f64,
    /// 每行测量信息（按输入顺序）。
    pub(crate) lines: Vec<ShapedLineInfo>,
}

/// 一个已塑形的簇字形运行：GPUI 行 + 相对文本节点原点的行盒左上角（dp，已含对齐偏移与基线对齐）。
pub(crate) struct ShapedGlyphRun {
    /// 该簇的 GPUI 可绘制字形运行。
    pub(crate) line: ShapedLine,
    /// 行盒左上角 x（dp，相对节点原点；已含 `offset_x` 与逐簇 tracking 推进）。
    pub(crate) x_dp: f64,
    /// 行盒左上角 y（dp，相对节点原点；已按排版行基线对齐该簇自身基线）。
    pub(crate) y_dp: f64,
}

/// 已塑形文本：逐簇可绘制字形运行 + 测量信息。
pub(crate) struct ShapedText {
    /// 按绘制顺序排列的逐簇字形运行（空行不产生簇）。
    pub(crate) glyph_runs: Vec<ShapedGlyphRun>,
    /// 测量信息（dp 口径，低级夹具测试读回用）。
    pub(crate) info: ShapedTextInfo,
}

/// 一次 `typography::Shaper::shape` 调用的留痕：请求与结果、解析出的字体与字形统计。
///
/// 供真实窗口测试验证 Shaper 与排版核心/适配层测量的一致性（逐簇、空串 strut、省略号、
/// 缺字/字重替代诊断输出）；不进入公共 API。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShapeTrace {
    /// 请求文本（单簇、空串 strut 或省略号 `…`）。
    pub(crate) text: String,
    /// 请求的字体族名（排版核心选中的主字体或兜底族）。
    pub(crate) family: String,
    /// 请求的字重（emoji run 为 400）。
    pub(crate) weight: u16,
    /// 请求的字号（dp）。
    pub(crate) size_dp: f64,
    /// 返回宽度（dp，不含字距）。
    pub(crate) width_dp: f64,
    /// 返回高度（dp）。
    pub(crate) height_dp: f64,
    /// 返回基线（dp）。
    pub(crate) baseline_dp: f64,
    /// `FontId` 解析出的实际字体族名（系统回退句柄可能为 `None`）。
    pub(crate) resolved_family: Option<String>,
    /// `FontId` 解析出的实际字重。
    pub(crate) resolved_weight: Option<u16>,
    /// 字形数（空串为 0）。
    pub(crate) glyph_count: usize,
    /// 缺字形（GlyphId 0）数。
    pub(crate) missing_glyph_count: usize,
    /// 彩色 emoji 字形数（DirectWrite `is_emoji`）。
    pub(crate) emoji_glyph_count: usize,
}

/// 公开 `Text` 场景在渲染期的单个文本项读回：排版结果、字体计划、语义颜色 token 与 GPUI 塑形留痕。
#[derive(Clone, Debug)]
pub(crate) struct RenderedTextItem {
    /// 该文本项的 `TextLayout`（尺寸、首行基线、行盒、run、诊断与截断标记）。
    pub(crate) layout: TextLayout,
    /// 该文本项的字体运行计划（`plan_text_runs`：族/字重/emoji 路由/诊断）。
    pub(crate) plan: TextRunPlan,
    /// tone 映射出的语义颜色 token（`color.text.*`）。
    pub(crate) color_token: Token<Color>,
    /// 渲染期 `TextShaper` 的逐簇/空串/省略号塑形留痕。
    pub(crate) shaping: Vec<ShapeTrace>,
}

/// 校验塑形请求的显式不变量（不需要窗口，可在设置节点时尽早报错）。
///
/// 规则：字号与行高必须是有限正数；字距与每行 `offset_x`/`baseline` 必须有限；每个 run 的文本不得
/// 含换行符（`\n` / `\r`）、字体族名非空、字重落在 1..=1000。行与 run 允许为空（空行仍占一行行高）。
///
/// # Errors
///
/// 任一不变量不满足时返回带位置（行号/run 序号）的 [`UiError`]。
pub(crate) fn validate_request(request: &ShapeRequest) -> Result<(), UiError> {
    if !request.font_size.is_finite() || request.font_size <= 0.0 {
        return Err(UiError::new(format!(
            "文本字号必须是有限正数（dp），实际: {}",
            request.font_size
        )));
    }
    if !request.line_height.is_finite() || request.line_height <= 0.0 {
        return Err(UiError::new(format!(
            "文本行高必须是有限正数（dp），实际: {}",
            request.line_height
        )));
    }
    if !request.tracking.is_finite() {
        return Err(UiError::new(format!(
            "文本字距必须是有限数（dp），实际: {}",
            request.tracking
        )));
    }
    for (line_index, line) in request.lines.iter().enumerate() {
        if !line.offset_x.is_finite() {
            return Err(UiError::new(format!(
                "第 {line_index} 行的对齐偏移必须是有限数（dp），实际: {}",
                line.offset_x
            )));
        }
        if let Some(baseline) = line.baseline
            && !baseline.is_finite()
        {
            return Err(UiError::new(format!(
                "第 {line_index} 行的基线必须是有限数（dp），实际: {baseline}"
            )));
        }
        for (run_index, run) in line.runs.iter().enumerate() {
            if run.text.contains('\n') || run.text.contains('\r') {
                return Err(UiError::new(format!(
                    "文本 run 不得含换行符（第 {line_index} 行第 {run_index} 个 run）；换行由排版层的行计划负责"
                )));
            }
            if run.family.trim().is_empty() {
                return Err(UiError::new(format!(
                    "文本 run 的主字体族名不得为空（第 {line_index} 行第 {run_index} 个 run）"
                )));
            }
            if !(1..=1000).contains(&run.weight) {
                return Err(UiError::new(format!(
                    "文本 run 的字重必须在 1..=1000（第 {line_index} 行第 {run_index} 个 run），实际: {}",
                    run.weight
                )));
            }
        }
    }
    Ok(())
}

/// 一个簇（或空串 strut）的 GPUI 塑形结果。
struct ClusterShape {
    shaped: ShapedLine,
    width_dp: f64,
    ascent_dp: f64,
    descent_dp: f64,
    glyph_count: usize,
    missing_glyph_count: usize,
    emoji_glyph_count: usize,
    resolved_family: Option<String>,
    resolved_weight: Option<u16>,
}

/// 文本塑形入口（crate 私有）：实现 `typography::Shaper` 并为 `Node::Text` 逐簇生成可绘制字形。
///
/// 构造方式：适配器在渲染阶段用 `TextShaper::from_window(window, app_scale)` 创建；记录留痕时用
/// `from_window_recording`。它是一个不透明的 crate 私有句柄（名字里没有 GPUI 类型）。
pub(crate) struct TextShaper<'a> {
    text_system: &'a WindowTextSystem,
    app_scale: f64,
    trace: Option<Rc<RefCell<Vec<ShapeTrace>>>>,
}

impl<'a> TextShaper<'a> {
    /// 从真实窗口构造（`window.text_system()` 是 `&Rc<WindowTextSystem>`）。
    pub(crate) fn from_window(window: &'a Window, app_scale: f64) -> Self {
        Self {
            text_system: window.text_system().as_ref(),
            app_scale,
            trace: None,
        }
    }

    /// 从真实窗口构造并记录每次 `typography::Shaper::shape` 调用的留痕（测试用）。
    pub(crate) fn from_window_recording(
        window: &'a Window,
        app_scale: f64,
        trace: Rc<RefCell<Vec<ShapeTrace>>>,
    ) -> Self {
        Self {
            text_system: window.text_system().as_ref(),
            app_scale,
            trace: Some(trace),
        }
    }

    fn font_size_px(&self, size_dp: f64) -> Pixels {
        px((size_dp * self.app_scale) as f32)
    }

    /// 解析一个已塑形行的 `FontId` 为字体族/字重（回退句柄可能得到 `None`）。
    fn resolve_font_info(&self, shaped: &ShapedLine) -> (Option<String>, Option<u16>) {
        for run in &shaped.runs {
            if let Some(font) = self.text_system.get_font_for_id(run.font_id) {
                return (
                    Some(font.family.to_string()),
                    Some((font.weight.0.round() as u16).clamp(1, 1000)),
                );
            }
        }
        (None, None)
    }

    fn count_glyphs(shaped: &ShapedLine) -> (usize, usize, usize) {
        let mut glyph_count = 0usize;
        let mut missing_glyph_count = 0usize;
        let mut emoji_glyph_count = 0usize;
        for run in &shaped.runs {
            for glyph in &run.glyphs {
                glyph_count += 1;
                if glyph.id.0 == 0 {
                    missing_glyph_count += 1;
                }
                if glyph.is_emoji {
                    emoji_glyph_count += 1;
                }
            }
        }
        (glyph_count, missing_glyph_count, emoji_glyph_count)
    }

    /// 用显式 family/weight/字号塑形一段文本（单簇、空串或省略号）。
    ///
    /// 空串用同字体一个空格探针取行盒度量，返回 width=0、height=ascent+descent、baseline=ascent；
    /// 非空串返回 GPUI 行宽与行盒度量。所有值按 `app_scale` 换算为 dp。
    fn shape_cluster_text(
        &self,
        text: &str,
        family: &str,
        weight: u16,
        size_dp: f64,
        color: Hsla,
    ) -> ClusterShape {
        let font_size = self.font_size_px(size_dp);
        let clamped_weight = f32::from(weight.clamp(1, 1000));
        if text.is_empty() {
            let probe_run = GpuiTextRun {
                len: 1,
                font: make_font(family, clamped_weight),
                color,
                background_color: None,
                underline: None,
                strikethrough: None,
            };
            let probe =
                self.text_system
                    .shape_line(SharedString::from(" "), font_size, &[probe_run], None);
            let (resolved_family, resolved_weight) = self.resolve_font_info(&probe);
            return ClusterShape {
                width_dp: 0.0,
                ascent_dp: f64::from(probe.ascent.as_f32()) / self.app_scale,
                descent_dp: f64::from(probe.descent.as_f32()) / self.app_scale,
                glyph_count: 0,
                missing_glyph_count: 0,
                emoji_glyph_count: 0,
                resolved_family,
                resolved_weight,
                shaped: probe,
            };
        }
        let run = GpuiTextRun {
            len: text.len(),
            font: make_font(family, clamped_weight),
            color,
            background_color: None,
            underline: None,
            strikethrough: None,
        };
        let shaped = self.text_system.shape_line(
            SharedString::from(text.to_string()),
            font_size,
            &[run],
            None,
        );
        let (glyph_count, missing_glyph_count, emoji_glyph_count) = Self::count_glyphs(&shaped);
        let (resolved_family, resolved_weight) = self.resolve_font_info(&shaped);
        ClusterShape {
            width_dp: f64::from(shaped.width().as_f32()) / self.app_scale,
            ascent_dp: f64::from(shaped.ascent.as_f32()) / self.app_scale,
            descent_dp: f64::from(shaped.descent.as_f32()) / self.app_scale,
            glyph_count,
            missing_glyph_count,
            emoji_glyph_count,
            resolved_family,
            resolved_weight,
            shaped,
        }
    }

    /// 按显式行/run 计划逐簇塑形并定位；返回可绘制字形运行与 dp 口径测量信息。
    ///
    /// 每簇推进宽度 = GPUI 塑形宽度 + `request.tracking`；簇的绘制位置由排版行 `offset_x`、行基线
    /// 与该簇自身基线偏移共同决定（见模块文档）。
    ///
    /// # Errors
    ///
    /// 请求不变量不合法，或某个非 fallback run 的主字体族在文本系统里不存在时返回 [`UiError`]
    /// （fallback run 交给 GPUI 的最后兜底解析，不静默换成系统字体去冒充主字体）。
    #[allow(clippy::too_many_lines)]
    pub(crate) fn shape_lines(
        &self,
        request: &ShapeRequest,
        render: &RenderContext<'_>,
    ) -> Result<ShapedText, UiError> {
        validate_request(request)?;
        let available = self.text_system.all_font_names();
        for (line_index, line) in request.lines.iter().enumerate() {
            for (run_index, run) in line.runs.iter().enumerate() {
                if !run.fallback && !available.iter().any(|name| name == &run.family) {
                    return Err(UiError::new(format!(
                        "第 {line_index} 行第 {run_index} 个 run 的字体族不可用: {}",
                        run.family
                    )));
                }
            }
        }
        let font_size = request.font_size;
        let line_height = request.line_height;
        let mut glyph_runs: Vec<ShapedGlyphRun> = Vec::new();
        let mut infos: Vec<ShapedLineInfo> = Vec::with_capacity(request.lines.len());
        let mut first_baseline_dp = 0.0_f64;
        for (line_index, line) in request.lines.iter().enumerate() {
            // 1) 逐簇塑形（含颜色）。空 run 不产生簇；空格等可见字符按簇计数。
            let mut clusters: Vec<ClusterShape> = Vec::new();
            for run in &line.runs {
                if run.text.is_empty() {
                    continue;
                }
                let color = super::paint::to_hsla(render.color(run.color));
                let weight = effective_weight(run);
                for cluster in crate::typography::segment_text(&run.text) {
                    if cluster.text.is_empty() {
                        continue;
                    }
                    clusters.push(self.shape_cluster_text(
                        &cluster.text,
                        &run.family,
                        weight,
                        font_size,
                        color,
                    ));
                }
            }
            // 2) 行基线：排版层给出时直接采用；否则按簇/strut 行度量推导（低级夹具兼容）。
            let mut ascent_dp = 0.0_f64;
            let mut descent_dp = 0.0_f64;
            for cluster in &clusters {
                ascent_dp = ascent_dp.max(cluster.ascent_dp);
                descent_dp = descent_dp.max(cluster.descent_dp);
            }
            if clusters.is_empty()
                && let Some(run) = line.runs.first()
            {
                let probe = self.shape_cluster_text(
                    "",
                    &run.family,
                    effective_weight(run),
                    font_size,
                    black(),
                );
                ascent_dp = probe.ascent_dp;
                descent_dp = probe.descent_dp;
            }
            let line_baseline_dp = match line.baseline {
                Some(baseline) => baseline,
                None => (line_height - ascent_dp - descent_dp) / 2.0 + ascent_dp,
            };
            if line_index == 0 {
                first_baseline_dp = line_baseline_dp;
            }
            // 3) 逐簇定位与运行聚合。
            let mut pen_x = line.offset_x;
            let mut line_glyph_count = 0usize;
            let mut line_missing = 0usize;
            let mut line_emoji = 0usize;
            let mut run_infos: Vec<ShapedRunInfo> = Vec::new();
            for cluster in &clusters {
                let own_baseline_dp = (line_height - cluster.ascent_dp - cluster.descent_dp) / 2.0
                    + cluster.ascent_dp;
                glyph_runs.push(ShapedGlyphRun {
                    x_dp: pen_x,
                    y_dp: line_index as f64 * line_height + line_baseline_dp - own_baseline_dp,
                    line: cluster.shaped.clone(),
                });
                pen_x += cluster.width_dp + request.tracking;
                line_glyph_count += cluster.glyph_count;
                line_missing += cluster.missing_glyph_count;
                line_emoji += cluster.emoji_glyph_count;
                let merge = run_infos.last().is_some_and(|last| {
                    last.family == cluster.resolved_family && last.weight == cluster.resolved_weight
                });
                if merge {
                    if let Some(last) = run_infos.last_mut() {
                        last.glyph_count += cluster.glyph_count;
                        last.missing_glyph_count += cluster.missing_glyph_count;
                        last.emoji_glyph_count += cluster.emoji_glyph_count;
                    }
                } else {
                    run_infos.push(ShapedRunInfo {
                        family: cluster.resolved_family.clone(),
                        weight: cluster.resolved_weight,
                        glyph_count: cluster.glyph_count,
                        missing_glyph_count: cluster.missing_glyph_count,
                        emoji_glyph_count: cluster.emoji_glyph_count,
                    });
                }
            }
            let line_width_dp = pen_x - line.offset_x;
            infos.push(ShapedLineInfo {
                width_dp: line_width_dp,
                height_dp: line_height,
                ascent_dp,
                descent_dp,
                glyph_count: line_glyph_count,
                missing_glyph_count: line_missing,
                emoji_glyph_count: line_emoji,
                runs: run_infos,
            });
        }
        let width_dp = request
            .lines
            .iter()
            .zip(infos.iter())
            .map(|(line, info)| line.offset_x + info.width_dp)
            .fold(0.0_f64, f64::max);
        let height_dp = request.lines.len() as f64 * line_height;
        Ok(ShapedText {
            glyph_runs,
            info: ShapedTextInfo {
                font_size_dp: font_size,
                line_height_dp: line_height,
                width_dp,
                height_dp,
                first_baseline_dp,
                lines: infos,
            },
        })
    }
}

/// 实现排版核心的 [`typography::Shaper`]：真实 GPUI 塑形单簇/空串/省略号，返回 dp 口径的
/// `ShapeResult`（`width` 不含字距，`height`=ascent+descent，`baseline`=ascent）。
///
/// 非法度量（非有限/负数）由 `typography::layout_text` 的校验映射为 `TypographyError::InvalidShape`；
/// 本实现本身不对度量做夹取。构造时若带留痕记录器，会记录每次调用的请求、结果、解析字体与字形统计。
impl typography::Shaper for TextShaper<'_> {
    fn shape(&mut self, request: &typography::ShapeRequest<'_>) -> typography::ShapeResult {
        let cluster = self.shape_cluster_text(
            request.text,
            request.family,
            request.weight,
            request.size_dp,
            black(),
        );
        let result = typography::ShapeResult {
            width: cluster.width_dp,
            height: cluster.ascent_dp + cluster.descent_dp,
            baseline: cluster.ascent_dp,
        };
        if let Some(trace) = &self.trace {
            trace.borrow_mut().push(ShapeTrace {
                text: request.text.to_owned(),
                family: request.family.to_owned(),
                weight: request.weight,
                size_dp: request.size_dp,
                width_dp: result.width,
                height_dp: result.height,
                baseline_dp: result.baseline,
                resolved_family: cluster.resolved_family,
                resolved_weight: cluster.resolved_weight,
                glyph_count: cluster.glyph_count,
                missing_glyph_count: cluster.missing_glyph_count,
                emoji_glyph_count: cluster.emoji_glyph_count,
            });
        }
        result
    }
}

/// 由真实塑形留痕固化的纯值 `MeasureShaper` 快照（`Send + Sync`）：按 (text, family, weight,
/// size_dp) 查表返回与真实 GPUI 塑形一致的 `ShapeResult`；未记录的请求返回 NaN 度量（排版核心
/// 会映射为 `InvalidShape`）。
#[derive(Clone, Debug, Default)]
pub(crate) struct RecordedShaper {
    entries: Vec<(ShapeKey, typography::ShapeResult)>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct ShapeKey {
    text: String,
    family: String,
    weight: u16,
    size_bits: u64,
}

impl ShapeKey {
    fn new(text: &str, family: &str, weight: u16, size_dp: f64) -> Self {
        Self {
            text: text.to_owned(),
            family: family.to_owned(),
            weight,
            size_bits: size_dp.to_bits(),
        }
    }
}

impl RecordedShaper {
    /// 从一次真实排版会话的留痕构造快照（同键去重，保留首次结果）。
    pub(crate) fn from_trace(trace: &[ShapeTrace]) -> Self {
        let mut entries: Vec<(ShapeKey, typography::ShapeResult)> = Vec::new();
        for entry in trace {
            let key = ShapeKey::new(&entry.text, &entry.family, entry.weight, entry.size_dp);
            if entries.iter().any(|(existing, _)| *existing == key) {
                continue;
            }
            entries.push((
                key,
                typography::ShapeResult {
                    width: entry.width_dp,
                    height: entry.height_dp,
                    baseline: entry.baseline_dp,
                },
            ));
        }
        Self { entries }
    }
}

impl MeasureShaper for RecordedShaper {
    fn shape(&self, request: &typography::ShapeRequest<'_>) -> typography::ShapeResult {
        let key = ShapeKey::new(
            request.text,
            request.family,
            request.weight,
            request.size_dp,
        );
        self.entries
            .iter()
            .find_map(|(existing, result)| (*existing == key).then_some(*result))
            .unwrap_or(typography::ShapeResult {
                width: f64::NAN,
                height: f64::NAN,
                baseline: f64::NAN,
            })
    }
}

/// 构造显式 primary family + 字重的 GPUI 字体（不设 `Font.fallbacks`：打包字体不能靠它承载）。
fn make_font(family: &str, weight: f32) -> Font {
    let mut font = font(family.to_string());
    font.weight = FontWeight(weight);
    font.style = FontStyle::Normal;
    font
}

/// 实际塑形用的字重：emoji 呈现序列 run 固定 400（避免 DirectWrite 对单字面字体模拟加粗）。
fn effective_weight(run: &TextRunSpec) -> u16 {
    if run.emoji {
        EMOJI_RUN_WEIGHT
    } else {
        run.weight
    }
}

/// emoji 呈现序列 run 的固定字重（M3 实测：DirectWrite 模拟加粗会让彩色字形发糊）。
pub(crate) const EMOJI_RUN_WEIGHT: u16 = 400;

#[cfg(test)]
mod tests {
    #[allow(clippy::wildcard_imports)]
    use super::*;
    use crate::contract::{TextLineSpec, TextRunSpec};
    use crate::tokens;

    fn run(text: &str, family: &str, weight: u16) -> TextRunSpec {
        TextRunSpec {
            text: text.to_string(),
            family: family.to_string(),
            weight,
            color: tokens::TEXT_PRIMARY,
            emoji: false,
            ellipsis: false,
            fallback: false,
        }
    }

    fn line(runs: Vec<TextRunSpec>) -> TextLineSpec {
        TextLineSpec {
            runs,
            offset_x: 0.0,
            baseline: None,
        }
    }

    fn request(lines: Vec<TextLineSpec>, font_size: f64, line_height: f64) -> ShapeRequest {
        ShapeRequest {
            lines,
            font_size,
            line_height,
            tracking: 0.0,
        }
    }

    #[test]
    fn validate_accepts_empty_and_multirun_lines() {
        let req = request(
            vec![
                line(vec![
                    run("Hello", "Inter", 400),
                    run("理与念", "Noto Sans SC", 500),
                ]),
                line(Vec::new()),
                line(vec![run("", "Inter", 400)]),
            ],
            14.0,
            22.0,
        );
        assert!(validate_request(&req).is_ok());
    }

    #[test]
    fn validate_rejects_newlines_in_runs() {
        for text in ["a\nb", "a\rb"] {
            let req = request(vec![line(vec![run(text, "Inter", 400)])], 14.0, 22.0);
            let error = validate_request(&req).expect_err("run 内换行必须被拒绝");
            assert!(error.to_string().contains("换行"), "{error}");
        }
    }

    #[test]
    fn validate_rejects_bad_sizes_families_weights_and_positions() {
        let make = |r: TextRunSpec| request(vec![line(vec![r])], 14.0, 22.0);
        let mut bad_offset = request(vec![line(vec![run("a", "Inter", 400)])], 14.0, 22.0);
        bad_offset.lines[0].offset_x = f64::NAN;
        let mut bad_baseline = request(vec![line(vec![run("a", "Inter", 400)])], 14.0, 22.0);
        bad_baseline.lines[0].baseline = Some(f64::INFINITY);
        let mut bad_tracking = request(vec![line(vec![run("a", "Inter", 400)])], 14.0, 22.0);
        bad_tracking.tracking = f64::NAN;
        for (req, needle) in [
            (make(run("a", "", 400)), "字体族名不得为空"),
            (make(run("a", "  ", 400)), "字体族名不得为空"),
            (make(run("a", "Inter", 0)), "字重"),
            (make(run("a", "Inter", 1001)), "字重"),
            (
                request(vec![line(vec![run("a", "Inter", 400)])], 0.0, 22.0),
                "字号",
            ),
            (
                request(vec![line(vec![run("a", "Inter", 400)])], f64::NAN, 22.0),
                "字号",
            ),
            (
                request(vec![line(vec![run("a", "Inter", 400)])], 14.0, -1.0),
                "行高",
            ),
            (
                request(
                    vec![line(vec![run("a", "Inter", 400)])],
                    14.0,
                    f64::INFINITY,
                ),
                "行高",
            ),
            (bad_offset, "对齐偏移"),
            (bad_baseline, "基线"),
            (bad_tracking, "字距"),
        ] {
            let error = validate_request(&req).expect_err("非法请求必须被拒绝");
            assert!(error.to_string().contains(needle), "{needle}: {error}");
        }
    }

    #[test]
    fn empty_request_is_valid_and_emoji_weight_is_forced_to_400() {
        let req = request(Vec::new(), 14.0, 22.0);
        assert!(validate_request(&req).is_ok());
        let mut emoji = run("😀", "Twemoji Mozilla", 600);
        emoji.emoji = true;
        assert_eq!(effective_weight(&emoji), 400);
        let text_run = run("Hello", "Inter", 600);
        assert_eq!(effective_weight(&text_run), 600);
    }
}
