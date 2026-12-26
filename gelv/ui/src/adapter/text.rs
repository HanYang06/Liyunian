//! 文本塑形、测量与字体查询（私有 GPUI 0.3.0 适配层）。
//!
//! 职责边界：
//! - 适配层只按调用方**显式**给出的 font family / weight / 字号对 run 塑形与测量；不做字体选择、
//!   回退链遍历、emoji 呈现序列路由与断行——那些由排版层（`typography`，theme-font 任务接入）
//!   产出每行每段的 run 计划后交到这里（接口签名与集成步骤见 README §6）。
//! - 打包字体（`assets/fonts/`，开窗前由 `fonts::register_packaged_fonts` 注册）只能作为主字体：
//!   Windows DirectWrite 的 `Font.fallbacks` 只查系统字体集合（见 `docs/notes/2026-12-26-base-selection.md`），
//!   所以这里不设 `Font.fallbacks`；每个 run 的主字体由调用方按 FontStack 选定，缺字兜底交给
//!   GPUI/DirectWrite 的系统回退（系统字体只承担最终兜底，不冒充主题角色）。
//! - emoji 呈现序列 run 标记 `emoji: true` 时固定 400 字重：M3 COLR 预检（`docs/notes/2026-12-26-emoji-colr-probe.md`）
//!   观察到 DirectWrite 会对单字面字体按请求字重模拟加粗，彩色 emoji 变糊。
//! - 塑形结果（[`ShapedText`]）里的 `ShapedLine` 是 GPUI 可绘制字形运行；它只在适配层与 contract
//!   之间流转，不出现在公共 API 里。
//!
//! 测量口径（dp）：`width` 取各行 `ShapedLine::width()` 的最大值；`height` = 行数 × 请求行高；
//! 首行基线 = `(行高 - ascent - descent) / 2 + ascent`（与 GPUI `paint_line` 的基线公式一致），
//! 全部按 `RenderContext::app_scale()` 从窗口逻辑像素换算回 dp（`dp = 逻辑像素 / app_scale`）。
//! 空行（整行 0 字节）不产生字形：宽 0、字形数与缺字数均为 0；ascent/descent 取该行首 run 主字体
//! 在相同字号下塑形一个空格得到的行度量（与 GPUI 行布局同一来源；DirectWrite 的字体 `descent`
//! 符号与行布局相反，因此不用字体度量 API）；没有 run 时取 0，基线退化为行高一半。

use gpui::{
    Font, FontStyle, FontWeight, ShapedLine, SharedString, TextRun as GpuiTextRun, Window,
    WindowTextSystem, font, px,
};

use crate::UiError;
use crate::contract::{RenderContext, ShapeRequest, TextRunSpec};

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
    /// 行宽（dp）。
    pub(crate) width_dp: f64,
    /// 行盒高（dp，等于请求的行高）。
    pub(crate) height_dp: f64,
    /// 用于基线的 ascent（dp；空行取首 run 字体度量）。
    pub(crate) ascent_dp: f64,
    /// 用于基线的 descent（dp）。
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
    /// 文本块宽（dp，各行宽度的最大值；没有行时为 0）。
    pub(crate) width_dp: f64,
    /// 文本块高（dp，行数 × 行高）。
    pub(crate) height_dp: f64,
    /// 首行基线相对文本块顶部的位置（dp；没有行时为 0）。
    pub(crate) first_baseline_dp: f64,
    /// 每行测量信息（按输入顺序）。
    pub(crate) lines: Vec<ShapedLineInfo>,
}

/// 已塑形文本：可绘制字形运行 + 测量信息。
pub(crate) struct ShapedText {
    /// 每行的 GPUI 可绘制字形运行（与 `info.lines` 一一对应）。
    pub(crate) lines: Vec<ShapedLine>,
    /// 测量信息（dp 口径，测试与 Box 测量读回用）。
    pub(crate) info: ShapedTextInfo,
}

/// 校验塑形请求的显式不变量（不需要窗口，可在设置节点时尽早报错）。
///
/// 规则：字号与行高必须是有限正数；每个 run 的文本不得含换行符（`\n` / `\r`）、字体族名非空、
/// 字重落在 1..=1000。行与 run 允许为空（空行仍占一行行高）。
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
    for (line_index, line) in request.lines.iter().enumerate() {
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

/// 文本塑形入口（crate 私有）：排版层与适配层共用，不暴露 GPUI 类型。
///
/// 构造方式：适配器在渲染阶段用 `TextShaper::from_window` 创建并传给排版层；`TextShaper` 本身
/// 只是一个不透明的句柄（名字里没有 GPUI 类型），公共模块 `typography` 可以把它写进 crate 私有
/// 函数签名而不会违反 `tests/api_surface.rs` 的底座标识符守卫。
pub(crate) struct TextShaper<'a> {
    text_system: &'a WindowTextSystem,
}

impl<'a> TextShaper<'a> {
    /// 从窗口文本系统构造。
    ///
    /// 供排版层接入时在已有文本系统的上下文里构造；当前渲染路径用 [`Self::from_window`]。
    #[allow(dead_code)]
    pub(crate) fn new(text_system: &'a WindowTextSystem) -> Self {
        Self { text_system }
    }

    /// 从真实窗口构造（适配器内部用；`window.text_system()` 是 `&Rc<WindowTextSystem>`）。
    pub(crate) fn from_window(window: &'a Window) -> Self {
        Self {
            text_system: window.text_system().as_ref(),
        }
    }

    /// 当前文本系统里所有字体族名（系统字体 + 已注册的打包字体，排序去重）。
    ///
    /// 排版层接口的一部分（当前切片还没有调用者）：用于核对 FontStack 的主字体已就绪。
    #[allow(dead_code)]
    pub(crate) fn font_names(&self) -> Vec<String> {
        self.text_system.all_font_names()
    }

    /// 字体族是否可用（不 panic：先查文本系统列出的族名）。
    ///
    /// 排版层接口的一部分（当前切片还没有调用者）：选主字体前先确认字体族已注册。
    #[allow(dead_code)]
    pub(crate) fn family_available(&self, family: &str) -> bool {
        self.text_system
            .all_font_names()
            .iter()
            .any(|name| name == family)
    }

    /// 指定字体族/字重下某字符是否有字形：字体族可用且取得到该字符的字形才为 `true`。
    ///
    /// 供排版层按脚本/字形覆盖选择主字体与处理缺字时查询；适配层自身不做任何自动路由。
    #[allow(dead_code)]
    pub(crate) fn covers(&self, family: &str, weight: u16, ch: char) -> bool {
        if !(1..=1000).contains(&weight) || !self.family_available(family) {
            return false;
        }
        let font_id = self
            .text_system
            .resolve_font(&make_font(family, f32::from(weight)));
        self.text_system
            .typographic_bounds(font_id, px(16.0), ch)
            .is_ok()
    }

    /// 按显式 run 计划塑形并测量；返回可绘制字形运行与 dp 口径测量信息。
    ///
    /// # Errors
    ///
    /// 请求不变量不合法，或某个 run 的主字体族在文本系统里不存在时返回 [`UiError`]
    /// （后者不会 panic，也不会静默换成系统字体）。
    #[allow(clippy::too_many_lines)]
    pub(crate) fn shape(
        &self,
        request: &ShapeRequest,
        render: &RenderContext<'_>,
    ) -> Result<ShapedText, UiError> {
        validate_request(request)?;
        let available = self.text_system.all_font_names();
        for (line_index, line) in request.lines.iter().enumerate() {
            for (run_index, run) in line.runs.iter().enumerate() {
                if !available.iter().any(|name| name == &run.family) {
                    return Err(UiError::new(format!(
                        "第 {line_index} 行第 {run_index} 个 run 的字体族不可用: {}",
                        run.family
                    )));
                }
            }
        }
        let app_scale = render.app_scale();
        let font_size = px((request.font_size * app_scale) as f32);
        let line_height_logical = (request.line_height * app_scale) as f32;
        let mut lines = Vec::with_capacity(request.lines.len());
        let mut infos = Vec::with_capacity(request.lines.len());
        let mut first_baseline_dp = 0.0_f64;
        for (line_index, line) in request.lines.iter().enumerate() {
            let mut text = String::new();
            let mut gpui_runs = Vec::with_capacity(line.runs.len());
            for run in &line.runs {
                text.push_str(&run.text);
                if run.text.is_empty() {
                    // 空 run 没有字形；过滤掉避免 GPUI 收到零长度字体 run。
                    continue;
                }
                gpui_runs.push(GpuiTextRun {
                    len: run.text.len(),
                    font: make_font(&run.family, effective_weight(run)),
                    color: super::paint::to_hsla(render.color(run.color)),
                    background_color: None,
                    underline: None,
                    strikethrough: None,
                });
            }
            let shaped =
                self.text_system
                    .shape_line(SharedString::from(text), font_size, &gpui_runs, None);
            let empty_line = line.runs.iter().all(|run| run.text.is_empty());
            // 空行只借同一字体的行度量算基线：用一个空格探针行塑形，ascent/descent 与 GPUI 行布局同源。
            let probe = if empty_line {
                line.runs.first().map(|run| {
                    let probe_run = GpuiTextRun {
                        len: 1,
                        font: make_font(&run.family, effective_weight(run)),
                        color: super::paint::to_hsla(render.color(run.color)),
                        background_color: None,
                        underline: None,
                        strikethrough: None,
                    };
                    self.text_system.shape_line(
                        SharedString::from(" "),
                        font_size,
                        &[probe_run],
                        None,
                    )
                })
            } else {
                None
            };
            let (ascent_logical, descent_logical) = match &probe {
                Some(probe) => (probe.ascent.as_f32(), probe.descent.as_f32()),
                None => (shaped.ascent.as_f32(), shaped.descent.as_f32()),
            };
            let width_dp = if empty_line {
                0.0
            } else {
                f64::from(shaped.width().as_f32()) / app_scale
            };
            if line_index == 0 {
                first_baseline_dp = f64::from(
                    (line_height_logical - ascent_logical - descent_logical) / 2.0 + ascent_logical,
                ) / app_scale;
            }
            let mut line_info = ShapedLineInfo {
                width_dp,
                height_dp: request.line_height,
                ascent_dp: f64::from(ascent_logical) / app_scale,
                descent_dp: f64::from(descent_logical) / app_scale,
                ..ShapedLineInfo::default()
            };
            for run in &shaped.runs {
                let mut run_info = ShapedRunInfo::default();
                if let Some(font) = self.text_system.get_font_for_id(run.font_id) {
                    run_info.family = Some(font.family.to_string());
                    run_info.weight = Some((font.weight.0.round() as u16).clamp(1, 1000));
                }
                for glyph in &run.glyphs {
                    run_info.glyph_count += 1;
                    if glyph.id.0 == 0 {
                        run_info.missing_glyph_count += 1;
                    }
                    if glyph.is_emoji {
                        run_info.emoji_glyph_count += 1;
                    }
                }
                line_info.glyph_count += run_info.glyph_count;
                line_info.missing_glyph_count += run_info.missing_glyph_count;
                line_info.emoji_glyph_count += run_info.emoji_glyph_count;
                line_info.runs.push(run_info);
            }
            lines.push(shaped);
            infos.push(line_info);
        }
        let width_dp = infos
            .iter()
            .map(|info| info.width_dp)
            .fold(0.0_f64, f64::max);
        let height_dp = request.lines.len() as f64 * request.line_height;
        Ok(ShapedText {
            lines,
            info: ShapedTextInfo {
                font_size_dp: request.font_size,
                line_height_dp: request.line_height,
                width_dp,
                height_dp,
                first_baseline_dp,
                lines: infos,
            },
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
fn effective_weight(run: &TextRunSpec) -> f32 {
    if run.emoji {
        f32::from(EMOJI_RUN_WEIGHT)
    } else {
        f32::from(run.weight)
    }
}

/// emoji 呈现序列 run 的固定字重（M3 实测：DirectWrite 模拟加粗会让彩色字形发糊）。
pub(crate) const EMOJI_RUN_WEIGHT: u16 = 400;

#[cfg(test)]
mod tests {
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
        }
    }

    fn request(lines: Vec<TextLineSpec>, font_size: f64, line_height: f64) -> ShapeRequest {
        ShapeRequest {
            lines,
            font_size,
            line_height,
        }
    }

    #[test]
    fn validate_accepts_empty_and_multirun_lines() {
        let req = request(
            vec![
                TextLineSpec {
                    runs: vec![
                        run("Hello", "Inter", 400),
                        run("理与念", "Noto Sans SC", 500),
                    ],
                },
                TextLineSpec { runs: Vec::new() },
                TextLineSpec {
                    runs: vec![run("", "Inter", 400)],
                },
            ],
            14.0,
            22.0,
        );
        assert!(validate_request(&req).is_ok());
    }

    #[test]
    fn validate_rejects_newlines_in_runs() {
        for text in ["a\nb", "a\rb"] {
            let req = request(
                vec![TextLineSpec {
                    runs: vec![run(text, "Inter", 400)],
                }],
                14.0,
                22.0,
            );
            let error = validate_request(&req).expect_err("run 内换行必须被拒绝");
            assert!(error.to_string().contains("换行"), "{error}");
        }
    }

    #[test]
    fn validate_rejects_bad_sizes_families_and_weights() {
        let line = |r: TextRunSpec| TextLineSpec { runs: vec![r] };
        for (req, needle) in [
            (
                request(vec![line(run("a", "", 400))], 14.0, 22.0),
                "字体族名不得为空",
            ),
            (
                request(vec![line(run("a", "  ", 400))], 14.0, 22.0),
                "字体族名不得为空",
            ),
            (
                request(vec![line(run("a", "Inter", 0))], 14.0, 22.0),
                "字重",
            ),
            (
                request(vec![line(run("a", "Inter", 1001))], 14.0, 22.0),
                "字重",
            ),
            (
                request(vec![line(run("a", "Inter", 400))], 0.0, 22.0),
                "字号",
            ),
            (
                request(vec![line(run("a", "Inter", 400))], f64::NAN, 22.0),
                "字号",
            ),
            (
                request(vec![line(run("a", "Inter", 400))], 14.0, -1.0),
                "行高",
            ),
            (
                request(vec![line(run("a", "Inter", 400))], 14.0, f64::INFINITY),
                "行高",
            ),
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
        assert!((effective_weight(&emoji) - 400.0).abs() < f32::EPSILON);
        let text_run = run("Hello", "Inter", 600);
        assert!((effective_weight(&text_run) - 600.0).abs() < f32::EPSILON);
    }
}
