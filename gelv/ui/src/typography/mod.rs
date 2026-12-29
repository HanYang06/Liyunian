//! 排版核心：字体目录与覆盖、字体选择与 emoji 呈现路由、断行测量算法与 Text 原语。
//!
//! 本模块是 [typography.md](../../../docs/design/liyunian-gelv/typography.md) §2–§6 的平台无关实现：
//! 不接触 GPUI 塑形/绘制，不包含任何底座类型；字体目录在启动阶段由 assets/fonts/ 构建一次，
//! 排版与测量只读 [FontCatalog]、[Theme] 与 [Shaper]。适配层（gpui-scout 的文本切片）负责把
//! GPUI 的塑形与绘制接在 [Shaper] 与 [TextLayout] 上，见 README §12 与过程记录
//! docs/notes/2026-12-26/2026-12-26-typography-core.md。
//!
//! 关键规则（与 typography.md §2.2 一致）：
//! - 用户感知字符按扩展 grapheme cluster 切分；emoji 呈现序列（Emoji_Presentation=Yes、带 U+FE0F、
//!   keycap、区域指示符、肤色修饰符、含 ZWJ 的序列）作为一个整体先路由到 font.emoji 的字体栈；
//!   默认文字呈现的 ✓、不带 VS16 的 ❤ 仍走 UI/Mono 字体栈。
//! - 打包字体按脚本与字形覆盖在 FontStack 中选作主字体：中文簇只接受具备汉字覆盖的家族，
//!   不把中文塞进拉丁字体；系统字体只在没有打包族覆盖时作最终缺字兜底。
//! - 字重按同族最近可用值匹配（请求 ≤500 并列取轻、>500 并列取重），替代写进诊断；
//!   合成粗体不启用；emoji 运行固定 400 字重。
//! - 省略号使用真正的 U+2026 并计入行宽；不在 grapheme 内部断行；不修改输入文本语义。
#![allow(
    clippy::too_many_lines,
    clippy::module_name_repetitions,
    clippy::missing_errors_doc,
    clippy::missing_panics_doc,
    clippy::must_use_candidate,
    clippy::return_self_not_must_use
)]

use std::fmt;

use std::path::Path;

use std::sync::Arc;

use gelv_token::{Color, FontStack, TextStyle, Token};
use unicode_linebreak::linebreaks;

use unicode_segmentation::UnicodeSegmentation;

use crate::box_model::{Constraints, IntrinsicSize, LeafMeasure, MeasureResult, Overflow};
use crate::geometry::Size;

use crate::theme::Theme;

use crate::tokens;

/// Unicode 17.0 的 Emoji_Presentation 码位区间（闭区间，按升序合并）。
///
/// 生成自 Unicode 官方 emoji-data.txt（Version 17.0，Date 2025-07-25，
/// https://www.unicode.org/Public/17.0.0/ucd/emoji/emoji-data.txt ）。
/// 只用于判断单个码点是否默认为 emoji 呈现；带 VS16、keycap、ZWJ 等序列规则在
/// [is_emoji_presentation_cluster] 里单独处理。
const EMOJI_PRESENTATION_RANGES: &[(u32, u32)] = &[
    (0x231A, 0x231B),
    (0x23E9, 0x23EC),
    (0x23F0, 0x23F0),
    (0x23F3, 0x23F3),
    (0x25FD, 0x25FE),
    (0x2614, 0x2615),
    (0x2648, 0x2653),
    (0x267F, 0x267F),
    (0x2693, 0x2693),
    (0x26A1, 0x26A1),
    (0x26AA, 0x26AB),
    (0x26BD, 0x26BE),
    (0x26C4, 0x26C5),
    (0x26CE, 0x26CE),
    (0x26D4, 0x26D4),
    (0x26EA, 0x26EA),
    (0x26F2, 0x26F3),
    (0x26F5, 0x26F5),
    (0x26FA, 0x26FA),
    (0x26FD, 0x26FD),
    (0x2705, 0x2705),
    (0x270A, 0x270B),
    (0x2728, 0x2728),
    (0x274C, 0x274C),
    (0x274E, 0x274E),
    (0x2753, 0x2755),
    (0x2757, 0x2757),
    (0x2795, 0x2797),
    (0x27B0, 0x27B0),
    (0x27BF, 0x27BF),
    (0x2B1B, 0x2B1C),
    (0x2B50, 0x2B50),
    (0x2B55, 0x2B55),
    (0x1F004, 0x1F004),
    (0x1F0CF, 0x1F0CF),
    (0x1F18E, 0x1F18E),
    (0x1F191, 0x1F19A),
    (0x1F1E6, 0x1F1FF),
    (0x1F201, 0x1F201),
    (0x1F21A, 0x1F21A),
    (0x1F22F, 0x1F22F),
    (0x1F232, 0x1F236),
    (0x1F238, 0x1F23A),
    (0x1F250, 0x1F251),
    (0x1F300, 0x1F320),
    (0x1F32D, 0x1F335),
    (0x1F337, 0x1F37C),
    (0x1F37E, 0x1F393),
    (0x1F3A0, 0x1F3CA),
    (0x1F3CF, 0x1F3D3),
    (0x1F3E0, 0x1F3F0),
    (0x1F3F4, 0x1F3F4),
    (0x1F3F8, 0x1F43E),
    (0x1F440, 0x1F440),
    (0x1F442, 0x1F4FC),
    (0x1F4FF, 0x1F53D),
    (0x1F54B, 0x1F54E),
    (0x1F550, 0x1F567),
    (0x1F57A, 0x1F57A),
    (0x1F595, 0x1F596),
    (0x1F5A4, 0x1F5A4),
    (0x1F5FB, 0x1F64F),
    (0x1F680, 0x1F6C5),
    (0x1F6CC, 0x1F6CC),
    (0x1F6D0, 0x1F6D2),
    (0x1F6D5, 0x1F6D8),
    (0x1F6DC, 0x1F6DF),
    (0x1F6EB, 0x1F6EC),
    (0x1F6F4, 0x1F6FC),
    (0x1F7E0, 0x1F7EB),
    (0x1F7F0, 0x1F7F0),
    (0x1F90C, 0x1F93A),
    (0x1F93C, 0x1F945),
    (0x1F947, 0x1F9FF),
    (0x1FA70, 0x1FA7C),
    (0x1FA80, 0x1FA8A),
    (0x1FA8E, 0x1FAC6),
    (0x1FAC8, 0x1FAC8),
    (0x1FACD, 0x1FADC),
    (0x1FADF, 0x1FAEA),
    (0x1FAEF, 0x1FAF8),
];

/// 判断单个码点是否具有 Emoji_Presentation=Yes。
fn is_emoji_presentation(code: char) -> bool {
    let value = code as u32;
    EMOJI_PRESENTATION_RANGES
        .binary_search_by(|&(start, end)| {
            if value < start {
                std::cmp::Ordering::Greater
            } else if value > end {
                std::cmp::Ordering::Less
            } else {
                std::cmp::Ordering::Equal
            }
        })
        .is_ok()
}

/// 肤色修饰符（Emoji_Modifier）的码位范围。
fn is_skin_tone_modifier(code: char) -> bool {
    matches!(code as u32, 0x1F3FB..=0x1F3FF)
}

/// 区域指示符（旗帜的两个字母）的码位范围。
fn is_regional_indicator(code: char) -> bool {
    matches!(code as u32, 0x1F1E6..=0x1F1FF)
}

/// keycap 序列的基字符：数字 0–9、#、*。
fn is_keycap_base(code: char) -> bool {
    code.is_ascii_digit() || matches!(code, '#' | '*')
}

/// 递归收集 .ttf 文件，输出相对 root 的 POSIX 风格路径。
fn collect_ttf_files(
    root: &Path,
    dir: &Path,
    out: &mut Vec<String>,
) -> Result<(), TypographyError> {
    let entries = std::fs::read_dir(dir).map_err(|error| TypographyError::Io {
        path: dir.display().to_string(),
        message: error.to_string(),
    })?;
    for entry in entries {
        let entry = entry.map_err(|error| TypographyError::Io {
            path: dir.display().to_string(),
            message: error.to_string(),
        })?;
        let path = entry.path();
        if path.is_dir() {
            collect_ttf_files(root, &path, out)?;
        } else if path
            .extension()
            .and_then(|extension| extension.to_str())
            .is_some_and(|extension| extension.eq_ignore_ascii_case("ttf"))
        {
            let relative = path
                .strip_prefix(root)
                .map_err(|error| TypographyError::Io {
                    path: path.display().to_string(),
                    message: error.to_string(),
                })?;
            let label = relative
                .components()
                .map(|component| component.as_os_str().to_string_lossy().into_owned())
                .collect::<Vec<_>>()
                .join("/");
            out.push(label);
        }
    }
    Ok(())
}

/// 把码位集合归一化为升序、互不相交且已合并的闭区间。
fn coverage_from_codepoints(codepoints: impl IntoIterator<Item = u32>) -> FontCoverage {
    let mut sorted: Vec<u32> = codepoints.into_iter().collect();
    sorted.sort_unstable();
    sorted.dedup();
    let mut ranges: Vec<(u32, u32)> = Vec::new();
    for codepoint in sorted {
        if let Some(last) = ranges.last_mut()
            && codepoint == last.1.saturating_add(1)
        {
            last.1 = codepoint;
            continue;
        }
        ranges.push((codepoint, codepoint));
    }
    FontCoverage { ranges }
}

/// 用 ttf-parser 解析单个字体面。
fn parse_face(bytes: &[u8], source: FontSource) -> Result<FontFace, TypographyError> {
    let label = source.label().to_owned();
    let face = ttf_parser::Face::parse(bytes, 0).map_err(|error| TypographyError::InvalidFont {
        file: label.clone(),
        reason: format!("无法解析 sfnt: {error}"),
    })?;
    let family = face_family(&face).ok_or_else(|| TypographyError::InvalidFont {
        file: label.clone(),
        reason: "缺少家族名（name ID 16 或 1）".to_owned(),
    })?;
    let weight = face.weight().to_number();
    let mut codepoints = Vec::new();
    if let Some(cmap) = face.tables().cmap {
        for subtable in cmap.subtables {
            if !subtable.is_unicode() {
                continue;
            }
            subtable.codepoints(|codepoint| codepoints.push(codepoint));
        }
    }
    let coverage = coverage_from_codepoints(codepoints);
    let keycap_ligature = detect_keycap_ligature(&face);
    let color_layers = face.tables().colr.is_some();
    let cjk_capable = coverage.contains_codepoint(0x4E2D);
    Ok(FontFace {
        family,
        weight,
        coverage,
        keycap_ligature,
        color_layers,
        cjk_capable,
        source,
    })
}

/// 取家族名：优先排版家族 name ID 16，回退旧式 name ID 1。
fn face_family(face: &ttf_parser::Face<'_>) -> Option<String> {
    let mut typographic: Option<String> = None;
    let mut legacy: Option<String> = None;
    for name in face.names() {
        if !name.is_unicode() {
            continue;
        }
        let Some(value) = name.to_string() else {
            continue;
        };
        if value.trim().is_empty() {
            continue;
        }
        match name.name_id {
            16 if typographic.is_none() => typographic = Some(value),
            1 if legacy.is_none() => legacy = Some(value),
            _ => {}
        }
    }
    typographic.or(legacy)
}

/// 检测字体是否带“base + U+20E3（中间不含 VS16）”的 keycap GSUB 连字。
fn detect_keycap_ligature(face: &ttf_parser::Face<'_>) -> bool {
    let Some(gsub) = face.tables().gsub else {
        return false;
    };
    let Some(keycap_mark) = face.glyph_index('\u{20E3}') else {
        return false;
    };
    let bases: Vec<ttf_parser::GlyphId> =
        ['0', '1', '2', '3', '4', '5', '6', '7', '8', '9', '#', '*']
            .iter()
            .filter_map(|&ch| face.glyph_index(ch))
            .collect();
    if bases.is_empty() {
        return false;
    }
    let lookups = gsub.lookups;
    for index in 0..lookups.len() {
        let Some(lookup) = lookups.get(index) else {
            continue;
        };
        for subtable in lookup
            .subtables
            .into_iter::<ttf_parser::gsub::SubstitutionSubtable>()
        {
            let ttf_parser::gsub::SubstitutionSubtable::Ligature(ligature_subtable) = subtable
            else {
                continue;
            };
            for base in &bases {
                let Some(coverage_index) = ligature_subtable.coverage.get(*base) else {
                    continue;
                };
                let Some(set) = ligature_subtable.ligature_sets.get(coverage_index) else {
                    continue;
                };
                for ligature_index in 0..set.len() {
                    let Some(ligature) = set.get(ligature_index) else {
                        continue;
                    };
                    if ligature.components.len() == 1
                        && ligature.components.get(0) == Some(keycap_mark)
                    {
                        return true;
                    }
                }
            }
        }
    }
    false
}

/// 字重最近匹配：距离最小；并列时请求 ≤500 取较轻，>500 取较重。
fn nearest_weight(weights: &[u16], requested: u16) -> Option<u16> {
    let mut best: Option<(u16, u16)> = None;
    for &weight in weights {
        let distance = weight.abs_diff(requested);
        best = match best {
            None => Some((weight, distance)),
            Some((current, current_distance)) => {
                let better = distance < current_distance
                    || (distance == current_distance
                        && if requested <= 500 {
                            weight < current
                        } else {
                            weight > current
                        });
                if better {
                    Some((weight, distance))
                } else {
                    Some((current, current_distance))
                }
            }
        };
    }
    best.map(|(weight, _)| weight)
}

/// 诊断收集器：按 (族, 请求, 实际) 与 (簇, 兜底族) 去重，保持首次出现顺序。
#[derive(Default)]
struct DiagnosticSink {
    pub(super) diagnostics: Vec<TypographyDiagnostic>,
}

impl DiagnosticSink {
    pub(super) fn weight_substituted(&mut self, family: &str, requested: u16, used: u16) {
        if used == requested {
            return;
        }
        let diagnostic = TypographyDiagnostic::WeightSubstituted {
            family: family.to_owned(),
            requested,
            used,
        };
        if !self.diagnostics.contains(&diagnostic) {
            self.diagnostics.push(diagnostic);
        }
    }

    pub(super) fn missing_glyph(&mut self, cluster: &str, fallback_family: &str) {
        let diagnostic = TypographyDiagnostic::MissingGlyph {
            cluster: cluster.to_owned(),
            fallback_family: fallback_family.to_owned(),
        };
        if !self.diagnostics.contains(&diagnostic) {
            self.diagnostics.push(diagnostic);
        }
    }

    pub(super) fn into_vec(self) -> Vec<TypographyDiagnostic> {
        self.diagnostics
    }
}

/// 一个簇最终选中的字体与字重。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Selection {
    pub(super) family: String,
    pub(super) weight: u16,
    pub(super) requested_weight: u16,
    pub(super) bundled: bool,
    pub(super) fallback: bool,
}

/// 一个簇的字体选择结果；换行簇为 None。
struct PlannedCluster {
    pub(super) cluster: TextCluster,
    pub(super) selection: Option<Selection>,
}

/// 整段文本的簇级规划（规划本身不塑形、不测宽）。
struct ClusterPlan {
    pub(super) style: ResolvedTextStyle,
    pub(super) text_stack: Vec<String>,
    pub(super) items: Vec<PlannedCluster>,
}

/// 取 FontStack token 的族名列表。
fn stack_families(theme: &Theme, token: Token<FontStack>) -> Vec<String> {
    let stack: FontStack = theme.snapshot().get(token);
    stack
        .families()
        .iter()
        .map(|family| family.name().to_owned())
        .collect()
}

/// 判断字符是否属于 CJK 脚本分组（汉字、假名、谚文、全角标点/字母与 CJK 符号等）。
fn is_cjk_char(code: char) -> bool {
    matches!(
        code as u32,
        0x2E80..=0x2FFF
            | 0x3000..=0x30FF
            | 0x3100..=0x312F
            | 0x3130..=0x318F
            | 0x31C0..=0x31EF
            | 0x3200..=0x32FF
            | 0x3300..=0x33FF
            | 0x3400..=0x4DBF
            | 0x4E00..=0x9FFF
            | 0xA000..=0xA4CF
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFFEF
            | 0x20000..=0x2FA1F
            | 0x1B000..=0x1B16F
    )
}

fn is_cjk_cluster(cluster: &str) -> bool {
    cluster.chars().any(is_cjk_char)
}

/// 为一个簇选择主字体：按 FontStack 顺序找第一个覆盖该簇的打包族，并在族内按最近字重规则选面。
fn select_for_cluster(
    catalog: &FontCatalog,
    stack: &[String],
    cluster: &str,
    emoji: bool,
    requested_weight: u16,
    sink: &mut DiagnosticSink,
) -> Selection {
    let require_cjk = !emoji && is_cjk_cluster(cluster);
    for family in stack {
        let mut weights: Vec<u16> = Vec::new();
        for face in catalog.faces() {
            if !face.is_bundled() || face.family != *family {
                continue;
            }
            if require_cjk && !face.is_cjk_capable() {
                continue;
            }
            let covered = if emoji {
                face.covers_emoji_cluster(cluster)
            } else {
                face.covers_text_cluster(cluster)
            };
            if covered {
                weights.push(face.weight);
            }
        }
        weights.sort_unstable();
        weights.dedup();
        if let Some(weight) = nearest_weight(&weights, requested_weight) {
            sink.weight_substituted(family, requested_weight, weight);
            return Selection {
                family: family.clone(),
                weight,
                requested_weight,
                bundled: true,
                fallback: false,
            };
        }
    }
    // 系统只作最终缺字兜底：取 FontStack 里第一个不在字体目录中的族（标准栈里是 Windows 系统族或末尾通用族）。
    let fallback_family = stack
        .iter()
        .find(|family| !catalog.contains_family(family))
        .cloned()
        .unwrap_or_else(|| stack.last().cloned().unwrap_or_default());
    sink.missing_glyph(cluster, &fallback_family);
    Selection {
        family: fallback_family,
        weight: requested_weight,
        requested_weight,
        bundled: false,
        fallback: true,
    }
}

/// 规划整段文本：切簇、决定 emoji 呈现与字体选择；不塑形。
fn plan_text(
    catalog: &FontCatalog,
    theme: &Theme,
    role: TextRole,
    tone: TextTone,
    text: &str,
    sink: &mut DiagnosticSink,
) -> ClusterPlan {
    let style = resolve_text_style(theme, role, tone);
    let style_value: TextStyle = theme.snapshot().get(role.token());
    let stack: FontStack = style_value.font_family;
    let text_stack: Vec<String> = stack
        .families()
        .iter()
        .map(|family| family.name().to_owned())
        .collect();
    let emoji_stack = stack_families(theme, tokens::FONT_EMOJI);
    let items = segment_text(text)
        .into_iter()
        .map(|cluster| {
            if cluster.newline {
                return PlannedCluster {
                    cluster,
                    selection: None,
                };
            }
            let (stack, requested) = if cluster.emoji {
                (&emoji_stack, 400)
            } else {
                (&text_stack, style.requested_weight)
            };
            let selection = select_for_cluster(
                catalog,
                stack,
                &cluster.text,
                cluster.emoji,
                requested,
                sink,
            );
            PlannedCluster {
                cluster,
                selection: Some(selection),
            }
        })
        .collect();
    ClusterPlan {
        style,
        text_stack,
        items,
    }
}

/// 把共享测量 Shaper 转发成 `layout_text` 需要的 `&mut dyn Shaper`（零开销借用）。
struct SharedShaper<'a>(&'a dyn MeasureShaper);

impl Shaper for SharedShaper<'_> {
    fn shape(&mut self, request: &ShapeRequest<'_>) -> ShapeResult {
        self.0.shape(request)
    }
}

/// 单个簇的塑形度量。
#[derive(Clone, Copy)]
struct ClusterMetric {
    pub(super) advance: f64,
    pub(super) height: f64,
    pub(super) baseline: f64,
}

/// 一个段落：可见簇的条目索引（按原文顺序）与段内断点。
struct Paragraph {
    pub(super) items: Vec<usize>,
    pub(super) anchor_start: usize,
    pub(super) anchor_end: usize,
    pub(super) break_before: Vec<bool>,
}

/// 一行在省略号处理前的原始分配。
#[derive(Clone)]
struct LineSpec {
    pub(super) items: Vec<usize>,
    pub(super) anchor_start: usize,
    pub(super) anchor_end: usize,
}

/// 省略号处理后的行：显示条目与是否加了省略号。
struct RenderedLine {
    pub(super) spec: LineSpec,
    pub(super) ellipsized: bool,
}

/// 校验 Shaper 度量并返回。
fn validated_shape(result: ShapeResult, family: &str) -> Result<ShapeResult, TypographyError> {
    if !result.width.is_finite()
        || !result.height.is_finite()
        || !result.baseline.is_finite()
        || result.width < 0.0
        || result.height < 0.0
    {
        return Err(TypographyError::InvalidShape {
            family: family.to_owned(),
            reason: format!(
                "width={}, height={}, baseline={}",
                result.width, result.height, result.baseline
            ),
        });
    }
    Ok(result)
}

/// 用一个簇所属的字体运行调用 Shaper；返回推进宽度（已加字距）、高度与基线。
fn shape_cluster(
    shaper: &mut dyn Shaper,
    style: &ResolvedTextStyle,
    selection: &Selection,
    text: &str,
) -> Result<ClusterMetric, TypographyError> {
    let raw = shaper.shape(&ShapeRequest {
        text,
        family: &selection.family,
        weight: selection.weight,
        size_dp: style.font_size,
    });
    let measured = validated_shape(raw, &selection.family)?;
    Ok(ClusterMetric {
        advance: measured.width + style.tracking,
        height: measured.height,
        baseline: measured.baseline,
    })
}

/// 选 strut 字体：角色的第一个打包族（无论覆盖），用于空行的行盒度量与稳定基线。
fn select_strut(
    catalog: &FontCatalog,
    text_stack: &[String],
    requested_weight: u16,
    sink: &mut DiagnosticSink,
) -> Selection {
    for family in text_stack {
        let weights = catalog.weights(family);
        if let Some(weight) = nearest_weight(&weights, requested_weight) {
            sink.weight_substituted(family, requested_weight, weight);
            return Selection {
                family: family.clone(),
                weight,
                requested_weight,
                bundled: true,
                fallback: false,
            };
        }
    }
    let family = text_stack.first().cloned().unwrap_or_default();
    Selection {
        family,
        weight: requested_weight,
        requested_weight,
        bundled: false,
        fallback: true,
    }
}

/// 给没有可见字符的布局构造 0×0 结果。
fn empty_layout(sink: DiagnosticSink) -> TextLayout {
    TextLayout {
        size: Size::new(0.0, 0.0),
        content_width: 0.0,
        first_baseline: None,
        lines: Vec::new(),
        truncated: false,
        diagnostics: sink.into_vec(),
    }
}

/// 构造一个段落的可见条目、flatten 文本（用于 UAX #14）与断点表。
fn build_paragraph(
    items: &[PlannedCluster],
    para_items: Vec<usize>,
    anchor_start: usize,
    anchor_end: usize,
    wrap: TextWrap,
) -> Paragraph {
    // 把段落内可见簇拼成 flat 文本；被丢弃的换行（不保留模式）用一个空格占位，
    // 让 UAX #14 在换行位置给出可选断点，同时保持条目起点映射。
    let mut flat = String::new();
    let mut starts: Vec<usize> = vec![0; items.len()];
    let mut previous_end: Option<usize> = None;
    for &idx in &para_items {
        if let Some(end) = previous_end
            && end < items[idx].cluster.start
        {
            flat.push(' ');
        }
        starts[idx] = flat.len();
        flat.push_str(&items[idx].cluster.text);
        previous_end = Some(items[idx].cluster.end);
    }
    let mut break_before = vec![false; para_items.len()];
    match wrap {
        TextWrap::Word => {
            for (position, _) in linebreaks(&flat) {
                if position == 0 || position >= flat.len() {
                    continue;
                }
                if let Some(index) = para_items.iter().position(|&item| starts[item] == position) {
                    break_before[index] = true;
                }
            }
            // 被丢弃的换行即使没有命中 UAX #14 断点，也作为可选断点。
            for index in 1..para_items.len() {
                if items[para_items[index - 1]].cluster.end < items[para_items[index]].cluster.start
                {
                    break_before[index] = true;
                }
            }
        }
        TextWrap::Anywhere => {
            for value in break_before.iter_mut().skip(1) {
                *value = true;
            }
        }
        TextWrap::NoWrap => {}
    }
    Paragraph {
        items: para_items,
        anchor_start,
        anchor_end,
        break_before,
    }
}

/// 由条目索引切片生成一行（空切片用段落锚点）。
fn line_from(
    plan_items: &[PlannedCluster],
    slice: &[usize],
    anchor_start: usize,
    anchor_end: usize,
) -> LineSpec {
    if slice.is_empty() {
        return LineSpec {
            items: Vec::new(),
            anchor_start,
            anchor_end,
        };
    }
    let first = &plan_items[slice[0]].cluster;
    let last = &plan_items[*slice.last().unwrap_or(&slice[0])].cluster;
    LineSpec {
        items: slice.to_vec(),
        anchor_start: first.start,
        anchor_end: last.end,
    }
}

/// 取条目推进宽度；换行条目为 0。
fn advance_of(metrics: &[Option<ClusterMetric>], item: usize) -> f64 {
    metrics[item].map_or(0.0, |metric| metric.advance)
}

/// 按换行策略把段落切成行（贪心；不切 grapheme；Word 不在不可断片段内硬切）。
fn wrap_paragraph(
    paragraph: &Paragraph,
    plan_items: &[PlannedCluster],
    metrics: &[Option<ClusterMetric>],
    wrap: TextWrap,
    max_width: Option<f64>,
) -> Vec<LineSpec> {
    let items = &paragraph.items;
    if items.is_empty() {
        return vec![LineSpec {
            items: Vec::new(),
            anchor_start: paragraph.anchor_start,
            anchor_end: paragraph.anchor_end,
        }];
    }
    let Some(limit) = max_width.filter(|_| !matches!(wrap, TextWrap::NoWrap)) else {
        return vec![line_from(
            plan_items,
            items,
            paragraph.anchor_start,
            paragraph.anchor_end,
        )];
    };
    let mut lines: Vec<LineSpec> = Vec::new();
    let mut line_start = 0usize;
    let mut cursor = 0usize;
    let mut width = 0.0f64;
    while cursor < items.len() {
        let advance = advance_of(metrics, items[cursor]);
        let overflows = width + advance > limit && cursor > line_start;
        if !overflows {
            width += advance;
            cursor += 1;
            continue;
        }
        match wrap {
            TextWrap::Word => {
                let mut break_at: Option<usize> = None;
                for candidate in (line_start + 1..=cursor).rev() {
                    if paragraph.break_before[candidate] {
                        break_at = Some(candidate);
                        break;
                    }
                }
                if let Some(index) = break_at {
                    lines.push(line_from(
                        plan_items,
                        &items[line_start..index],
                        paragraph.anchor_start,
                        paragraph.anchor_end,
                    ));
                    line_start = index;
                    cursor = index;
                    width = 0.0;
                } else {
                    // 当前行内没有合法断点（长 URL/长数字等不可断片段）：继续吞入直到越过一个断点或行尾。
                    width += advance;
                    cursor += 1;
                    if cursor < items.len() && paragraph.break_before[cursor] {
                        lines.push(line_from(
                            plan_items,
                            &items[line_start..cursor],
                            paragraph.anchor_start,
                            paragraph.anchor_end,
                        ));
                        line_start = cursor;
                        width = 0.0;
                    }
                }
            }
            TextWrap::Anywhere => {
                lines.push(line_from(
                    plan_items,
                    &items[line_start..cursor],
                    paragraph.anchor_start,
                    paragraph.anchor_end,
                ));
                line_start = cursor;
                width = 0.0;
            }
            TextWrap::NoWrap => {}
        }
    }
    if line_start < items.len() || lines.is_empty() {
        lines.push(line_from(
            plan_items,
            &items[line_start..],
            paragraph.anchor_start,
            paragraph.anchor_end,
        ));
    }
    lines
}

mod is_emoji_presentation_cluster;
mod text_layout_request;
pub use is_emoji_presentation_cluster::FontCatalog;
pub use is_emoji_presentation_cluster::FontCatalogBuilder;
pub use is_emoji_presentation_cluster::FontCoverage;
pub use is_emoji_presentation_cluster::FontFace;
pub use is_emoji_presentation_cluster::FontSource;
pub use is_emoji_presentation_cluster::LaidOutRun;
pub use is_emoji_presentation_cluster::LineBox;
pub use is_emoji_presentation_cluster::PlannedRun;
pub use is_emoji_presentation_cluster::ResolvedTextStyle;
pub use is_emoji_presentation_cluster::RunKind;
pub use is_emoji_presentation_cluster::ShapeRequest;
pub use is_emoji_presentation_cluster::ShapeResult;
pub use is_emoji_presentation_cluster::Shaper;
pub use is_emoji_presentation_cluster::TextAlign;
pub use is_emoji_presentation_cluster::TextCluster;
pub use is_emoji_presentation_cluster::TextLayout;
pub use is_emoji_presentation_cluster::TextOverflow;
pub use is_emoji_presentation_cluster::TextRole;
pub use is_emoji_presentation_cluster::TextRunPlan;
pub use is_emoji_presentation_cluster::TextTone;
pub use is_emoji_presentation_cluster::TextWrap;
pub use is_emoji_presentation_cluster::TypographyDiagnostic;
pub use is_emoji_presentation_cluster::TypographyError;
pub use is_emoji_presentation_cluster::is_emoji_presentation_cluster;
pub use is_emoji_presentation_cluster::plan_text_runs;
pub use is_emoji_presentation_cluster::resolve_text_style;
pub use is_emoji_presentation_cluster::segment_text;
pub use text_layout_request::MeasureShaper;
pub use text_layout_request::Text;
pub use text_layout_request::TextLayoutRequest;
pub use text_layout_request::TextMeasure;
pub use text_layout_request::layout_text;
