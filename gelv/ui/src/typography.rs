//! 排版核心：字体目录与覆盖、字体选择与 emoji 呈现路由、断行测量算法与 Text 原语。
//!
//! 本模块是 [typography.md](../../../docs/design/liyunian-gelv/typography.md) §2–§6 的平台无关实现：
//! 不接触 GPUI 塑形/绘制，不包含任何底座类型；字体目录在启动阶段由 assets/fonts/ 构建一次，
//! 排版与测量只读 [FontCatalog]、[Theme] 与 [Shaper]。适配层（gpui-scout 的文本切片）负责把
//! GPUI 的塑形与绘制接在 [Shaper] 与 [TextLayout] 上，见 README §12 与过程记录
//! docs/notes/2026-12-26-typography-core.md。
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

/// 判断一个用户感知字符（grapheme cluster）是否应按 emoji 呈现整体路由到 font.emoji。
///
/// 规则顺序：
/// 1. keycap（基字符 + 可选 VS16 + U+20E3）→ emoji；
/// 2. 明确带文字呈现选择符 U+FE0E → 文字；
/// 3. 含 U+FE0F → emoji（如 ❤️、⚠️、☀️）；
/// 4. 含 ZWJ（U+200D）且至少一个基码点是 emoji 呈现或肤色修饰符 → emoji；
/// 5. 含肤色修饰符且基码点为 emoji 呈现 → emoji；
/// 6. 任一码点 Emoji_Presentation=Yes（含区域指示符、⭐、✅、❌、👍 等）→ emoji；
/// 7. 其余 → 文字（✓、不带 VS16 的 ❤、普通字母数字与标点）。
#[must_use]
pub fn is_emoji_presentation_cluster(cluster: &str) -> bool {
    let chars: Vec<char> = cluster.chars().collect();
    if chars.is_empty() {
        return false;
    }
    let has_vs15 = chars.contains(&'\u{FE0F}');
    let has_vs14 = chars.contains(&'\u{FE0E}');
    let has_zwj = chars.contains(&'\u{200D}');
    let has_keycap_mark = chars.contains(&'\u{20E3}');
    let has_modifier = chars.iter().any(|&code| is_skin_tone_modifier(code));
    let bases: Vec<char> = chars
        .iter()
        .copied()
        .filter(|&code| !matches!(code, '\u{FE0F}' | '\u{FE0E}' | '\u{200D}' | '\u{20E3}'))
        .collect();
    if bases.is_empty() {
        return false;
    }
    if has_keycap_mark {
        return bases.first().is_some_and(|&code| is_keycap_base(code));
    }
    if has_vs14 && !has_vs15 {
        return false;
    }
    if has_vs15 {
        return true;
    }
    if has_zwj {
        return bases
            .iter()
            .any(|&code| is_emoji_presentation(code) || is_skin_tone_modifier(code));
    }
    if has_modifier {
        return bases.iter().any(|&code| is_emoji_presentation(code));
    }
    bases.iter().any(|&code| is_emoji_presentation(code))
        || bases
            .iter()
            .filter(|&&code| is_regional_indicator(code))
            .count()
            >= 2
}

/// 单个用户感知字符：扩展 grapheme cluster + 是否按 emoji 呈现。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextCluster {
    /// 原文字节起点（闭）。
    pub start: usize,
    /// 原文字节终点（开）。
    pub end: usize,
    /// 原文切片。
    pub text: String,
    /// 是否是换行簇（\n、\r 或 \r\n）。
    pub newline: bool,
    /// 是否按 emoji 呈现整体路由。
    pub emoji: bool,
}

/// 按扩展 grapheme cluster 切分文本，并标出换行簇与 emoji 呈现。
///
/// 切分用 unicode-segmentation 的扩展字素簇规则：组合音标、ZWJ 序列、肤色修饰符、
/// 区域指示符对与 keycap 序列都会留在同一个簇里，不会在用户感知字符内部断开。
#[must_use]
pub fn segment_text(text: &str) -> Vec<TextCluster> {
    text.grapheme_indices(true)
        .map(|(start, slice)| {
            let end = start + slice.len();
            let newline = matches!(slice, "\n" | "\r" | "\r\n");
            let emoji = !newline && is_emoji_presentation_cluster(slice);
            TextCluster {
                start,
                end,
                text: slice.to_owned(),
                newline,
                emoji,
            }
        })
        .collect()
}

/// 排版层的错误（字体目录、约束与塑形度量）。
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TypographyError {
    /// 字体目录或字体文件读取失败。
    Io {
        /// 出错的路径。
        path: String,
        /// 底层错误文本。
        message: String,
    },
    /// 字体文件无法解析、缺少家族名或出现重复的族/字重。
    InvalidFont {
        /// 字体来源标签（相对路径或外部标签）。
        file: String,
        /// 失败原因。
        reason: String,
    },
    /// 字体目录里没有任何 .ttf 文件。
    NoFonts {
        /// 扫描的目录。
        dir: String,
    },
    /// 布局约束非法（例如负的或非有限的 max_width）。
    InvalidConstraint {
        /// 原因。
        reason: String,
    },
    /// Shaper 返回了非有限或不可能的度量。
    InvalidShape {
        /// 产生该度量的字体族。
        family: String,
        /// 原因。
        reason: String,
    },
}

impl fmt::Display for TypographyError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Io { path, message } => write!(formatter, "读取字体失败 {path}: {message}"),
            Self::InvalidFont { file, reason } => write!(formatter, "字体 {file} 无效: {reason}"),
            Self::NoFonts { dir } => write!(formatter, "字体目录 {dir} 里没有 .ttf 文件"),
            Self::InvalidConstraint { reason } => write!(formatter, "排版约束无效: {reason}"),
            Self::InvalidShape { family, reason } => {
                write!(formatter, "Shaper 对字体 {family} 返回了无效度量: {reason}")
            }
        }
    }
}

impl std::error::Error for TypographyError {}

/// 字体来源：随仓库打包的资产，或运行时以字节注册的外部字体。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FontSource {
    /// assets/fonts/ 下的打包字体；file 是相对 assets/fonts/ 的 POSIX 风格路径。
    Bundled {
        /// 相对路径，例如 inter/Inter-Regular.ttf。
        file: String,
    },
    /// 非打包的外部字体（运行时注册）；不参与“打包族优先”的主字体选择。
    External {
        /// 调用方给出的来源标签。
        label: String,
    },
}

impl FontSource {
    /// 是否属于随仓库打包的资产。
    #[must_use]
    pub fn is_bundled(&self) -> bool {
        matches!(self, Self::Bundled { .. })
    }

    /// 来源标签：打包文件相对路径或外部标签。
    #[must_use]
    pub fn label(&self) -> &str {
        match self {
            Self::Bundled { file } => file,
            Self::External { label } => label,
        }
    }
}

/// 字体的 cmap 码位覆盖（有序、合并成闭区间的码位集合）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FontCoverage {
    ranges: Vec<(u32, u32)>,
}

impl FontCoverage {
    /// 判断字符是否在 cmap 中。
    #[must_use]
    pub fn contains(&self, ch: char) -> bool {
        self.contains_codepoint(ch as u32)
    }

    /// 判断码位是否在 cmap 中。
    #[must_use]
    pub fn contains_codepoint(&self, codepoint: u32) -> bool {
        self.ranges
            .binary_search_by(|&(start, end)| {
                if codepoint < start {
                    std::cmp::Ordering::Greater
                } else if codepoint > end {
                    std::cmp::Ordering::Less
                } else {
                    std::cmp::Ordering::Equal
                }
            })
            .is_ok()
    }

    /// 文本里每个字符是否都在 cmap 中（不做变体选择符或组合规则的特殊处理）。
    #[must_use]
    pub fn covers(&self, text: &str) -> bool {
        text.chars().all(|ch| self.contains(ch))
    }

    /// 文本中缺失的字符（按出现顺序，保留重复）。
    #[must_use]
    pub fn missing_chars(&self, text: &str) -> Vec<char> {
        text.chars().filter(|&ch| !self.contains(ch)).collect()
    }

    /// 覆盖的码位总数。
    #[must_use]
    pub fn codepoint_count(&self) -> usize {
        self.ranges
            .iter()
            .map(|&(start, end)| (end - start) as usize + 1)
            .sum()
    }

    /// 是否没有任何码位。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }
}

/// 单个字体面（family + weight）的目录条目：覆盖、能力与来源。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FontFace {
    family: String,
    weight: u16,
    coverage: FontCoverage,
    keycap_ligature: bool,
    color_layers: bool,
    cjk_capable: bool,
    source: FontSource,
}

impl FontFace {
    /// 排版家族名（优先 name ID 16，否则 name ID 1）。
    #[must_use]
    pub fn family(&self) -> &str {
        &self.family
    }

    /// OS/2.usWeightClass 字重。
    #[must_use]
    pub fn weight(&self) -> u16 {
        self.weight
    }

    /// cmap 码位覆盖。
    #[must_use]
    pub fn coverage(&self) -> &FontCoverage {
        &self.coverage
    }

    /// 字体来源。
    #[must_use]
    pub fn source(&self) -> &FontSource {
        &self.source
    }

    /// 是否随仓库打包。
    #[must_use]
    pub fn is_bundled(&self) -> bool {
        self.source.is_bundled()
    }

    /// 是否具备 keycap 序列所需的“无 VS16 中间项”的 GSUB 连字。
    ///
    /// GPUI 0.3.0 / DirectWrite 对 keycap 的应用会去掉 U+FE0F；Twemoji Mozilla 的连字是
    /// base + U+FE0F + U+20E3，因此在该路径下不能合成 keycap（实测无墨迹）；Noto Emoji 的连字是
    /// base + U+20E3，能合成。目录据此把 keycap 簇回退给 Noto Emoji。
    #[must_use]
    pub fn supports_keycap(&self) -> bool {
        self.keycap_ligature
    }

    /// 是否带 COLR 彩色层（彩色 emoji 字体；Noto Emoji 单色为 false）。
    #[must_use]
    pub fn has_color_layers(&self) -> bool {
        self.color_layers
    }

    /// 是否具备汉字覆盖（cmap 含“中”），用于中文簇的脚本分段。
    #[must_use]
    pub fn is_cjk_capable(&self) -> bool {
        self.cjk_capable
    }

    /// 该字体面是否覆盖一个 emoji 呈现簇。
    ///
    /// 除变体选择符 U+FE0F/U+FE0E 外所有码点都必须在 cmap 中；若簇是 keycap 序列
    /// （含 U+20E3），还要求字体具备无 VS16 的 keycap GSUB 连字（见 [Self::supports_keycap]）。
    #[must_use]
    pub fn covers_emoji_cluster(&self, cluster: &str) -> bool {
        let mut has_keycap_mark = false;
        for code in cluster.chars() {
            match code {
                '\u{FE0F}' | '\u{FE0E}' => {}
                '\u{20E3}' => {
                    has_keycap_mark = true;
                    if !self.coverage.contains(code) {
                        return false;
                    }
                }
                _ => {
                    if !self.coverage.contains(code) {
                        return false;
                    }
                }
            }
        }
        !has_keycap_mark || self.keycap_ligature
    }

    /// 该字体面是否覆盖一段文字簇（每个字符都在 cmap 中）。
    #[must_use]
    pub fn covers_text_cluster(&self, text: &str) -> bool {
        self.coverage.covers(text)
    }
}

/// 平台无关的字体目录：解析后的打包/外部字体面集合。
///
/// 由 [FontCatalog::from_bundled_dir] 在启动阶段扫描 assets/fonts/ 构建，或用
/// [FontCatalogBuilder] 从字节构建；排版与测量只读目录，不读文件。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct FontCatalog {
    faces: Vec<FontFace>,
}

impl FontCatalog {
    /// 构造空目录的 builder。
    #[must_use]
    pub fn builder() -> FontCatalogBuilder {
        FontCatalogBuilder::default()
    }

    /// 递归扫描目录下全部 .ttf 构建打包字体目录（按相对路径排序，确定性）。
    ///
    /// 每个文件解析家族名、字重、cmap 覆盖、keycap 连字能力与 COLR 彩色层；不加入任何系统字体。
    pub fn from_bundled_dir(dir: impl AsRef<Path>) -> Result<Self, TypographyError> {
        let root = dir.as_ref();
        let mut files = Vec::new();
        collect_ttf_files(root, root, &mut files)?;
        files.sort();
        if files.is_empty() {
            return Err(TypographyError::NoFonts {
                dir: root.display().to_string(),
            });
        }
        let mut builder = Self::builder();
        for relative in files {
            let path = root.join(relative.replace('/', std::path::MAIN_SEPARATOR_STR));
            let bytes = std::fs::read(&path).map_err(|error| TypographyError::Io {
                path: path.display().to_string(),
                message: error.to_string(),
            })?;
            builder = builder.add_bundled(&bytes, relative)?;
        }
        Ok(builder.build())
    }

    /// 全部字体面（打包与外部，按家族、字重、来源排序）。
    #[must_use]
    pub fn faces(&self) -> &[FontFace] {
        &self.faces
    }

    /// 字体面数量。
    #[must_use]
    pub fn len(&self) -> usize {
        self.faces.len()
    }

    /// 是否没有任何字体面。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.faces.is_empty()
    }

    /// 不重复的家族名（升序）。
    #[must_use]
    pub fn family_names(&self) -> Vec<&str> {
        let mut names: Vec<&str> = self.faces.iter().map(|face| face.family.as_str()).collect();
        names.sort_unstable();
        names.dedup();
        names
    }

    /// 目录里是否有某个家族（打包或外部）。
    #[must_use]
    pub fn contains_family(&self, family: &str) -> bool {
        self.faces.iter().any(|face| face.family == family)
    }

    /// 某个打包家族可用的字重（升序）。
    #[must_use]
    pub fn weights(&self, family: &str) -> Vec<u16> {
        let mut weights: Vec<u16> = self
            .faces
            .iter()
            .filter(|face| face.family == family && face.is_bundled())
            .map(|face| face.weight)
            .collect();
        weights.sort_unstable();
        weights.dedup();
        weights
    }

    /// 某个家族指定字重的打包字体面（找不到返回 None）。
    #[must_use]
    pub fn face(&self, family: &str, weight: u16) -> Option<&FontFace> {
        self.faces
            .iter()
            .find(|face| face.family == family && face.weight == weight && face.is_bundled())
    }

    /// 某族在缺失指定字重时按最近字重规则选出的字体面。
    ///
    /// 并列时请求 ≤500 取较轻、>500 取较重；不合成粗体。
    #[must_use]
    pub fn face_for_weight(&self, family: &str, requested_weight: u16) -> Option<&FontFace> {
        let weights = self.weights(family);
        let chosen = nearest_weight(&weights, requested_weight)?;
        self.face(family, chosen)
    }
}

/// 从字节构建 [FontCatalog] 的 builder（测试、适配层启动阶段注册字体用）。
#[derive(Clone, Debug, Default)]
pub struct FontCatalogBuilder {
    faces: Vec<FontFace>,
}

impl FontCatalogBuilder {
    /// 加入一个打包字体（来源记为 Bundled，标签是相对 assets/fonts/ 的路径）。
    pub fn add_bundled(
        mut self,
        bytes: &[u8],
        file: impl Into<String>,
    ) -> Result<Self, TypographyError> {
        self.push(bytes, FontSource::Bundled { file: file.into() })?;
        Ok(self)
    }

    /// 加入一个非打包的外部字体（来源记为 External；不参与打包族优先的主字体选择）。
    pub fn add_external(
        mut self,
        bytes: &[u8],
        label: impl Into<String>,
    ) -> Result<Self, TypographyError> {
        self.push(
            bytes,
            FontSource::External {
                label: label.into(),
            },
        )?;
        Ok(self)
    }

    /// 完成构建：按家族、字重、来源排序。
    #[must_use]
    pub fn build(mut self) -> FontCatalog {
        self.faces.sort_by(|left, right| {
            left.family
                .cmp(&right.family)
                .then(left.weight.cmp(&right.weight))
                .then(left.source.label().cmp(right.source.label()))
        });
        FontCatalog { faces: self.faces }
    }

    fn push(&mut self, bytes: &[u8], source: FontSource) -> Result<(), TypographyError> {
        let face = parse_face(bytes, source)?;
        if self
            .faces
            .iter()
            .any(|existing| existing.family == face.family && existing.weight == face.weight)
        {
            return Err(TypographyError::InvalidFont {
                file: face.source.label().to_owned(),
                reason: format!("duplicate family {} weight {}", face.family, face.weight),
            });
        }
        self.faces.push(face);
        Ok(())
    }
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

/// 排版角色：七个 type.* 复合 token 的闭集名字。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum TextRole {
    /// type.heading：页面或大区标题，22/32/600，UI 字体栈。
    Heading,
    /// type.title：面板、区块标题，16/24/600，UI 字体栈。
    Title,
    /// type.body：默认正文，14/22/400，UI 字体栈。
    Body,
    /// type.bodystrong：正文强调，14/22/600，UI 字体栈。
    BodyStrong,
    /// type.label：控件、表单标签，13/18/500，UI 字体栈。
    Label,
    /// type.caption：时间、元信息、说明，12/18/400，UI 字体栈。
    Caption,
    /// type.code：代码、等宽数据，13/20/400，Mono 字体栈。
    Code,
}

impl TextRole {
    /// 该角色对应的 TextStyle token 句柄。
    #[must_use]
    pub fn token(self) -> Token<TextStyle> {
        match self {
            Self::Heading => tokens::TYPE_HEADING,
            Self::Title => tokens::TYPE_TITLE,
            Self::Body => tokens::TYPE_BODY,
            Self::BodyStrong => tokens::TYPE_BODYSTRONG,
            Self::Label => tokens::TYPE_LABEL,
            Self::Caption => tokens::TYPE_CAPTION,
            Self::Code => tokens::TYPE_CODE,
        }
    }

    /// 七个角色（固定顺序）。
    #[must_use]
    pub fn all() -> [Self; 7] {
        [
            Self::Heading,
            Self::Title,
            Self::Body,
            Self::BodyStrong,
            Self::Label,
            Self::Caption,
            Self::Code,
        ]
    }
}

/// 文本 tone：只映射到 color.text.* 语义颜色角色，不接受裸颜色。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TextTone {
    /// 主要文本（color.text.primary）。
    Primary,
    /// 次要文本（color.text.secondary）。
    Secondary,
    /// 弱化说明（color.text.muted）。
    Muted,
    /// 禁用文本（color.text.disabled）。
    Disabled,
    /// 反色表面上的文字（color.text.inverse）。
    Inverse,
    /// 强调/品牌实心表面上的文字（color.text.onaccent）。
    OnAccent,
    /// 危险语义文字（color.text.danger）。
    Danger,
}

impl TextTone {
    /// 该 tone 对应的语义颜色 token 句柄。
    #[must_use]
    pub fn color_token(self) -> Token<Color> {
        match self {
            Self::Primary => tokens::TEXT_PRIMARY,
            Self::Secondary => tokens::TEXT_SECONDARY,
            Self::Muted => tokens::TEXT_MUTED,
            Self::Disabled => tokens::TEXT_DISABLED,
            Self::Inverse => tokens::TEXT_INVERSE,
            Self::OnAccent => tokens::TEXT_ONACCENT,
            Self::Danger => tokens::TEXT_DANGER,
        }
    }
}

/// 水平对齐（v0 不提供两端对齐）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TextAlign {
    /// 起始边对齐（左）。
    Start,
    /// 居中。
    Center,
    /// 结束边对齐（右）。
    End,
}

/// 换行策略。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TextWrap {
    /// 不换行；宽度不足时按溢出策略裁切或省略。
    NoWrap,
    /// 在 UAX #14 合法断点与 CJK 禁则允许处换行；不在不可断片段内部硬切。
    Word,
    /// 在每个用户感知字符（grapheme cluster）边界换行，仍不在簇内部切。
    Anywhere,
}

/// 溢出策略。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum TextOverflow {
    /// 在行/盒边界裁切，不修改显示文本。
    Clip,
    /// 用真正的省略号 U+2026 截断末行，省略号计入行宽。
    Ellipsis,
}

/// 行的来源类别：文字簇或 emoji 呈现簇。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum RunKind {
    /// 文字运行（走角色自己的 UI/Mono 字体栈）。
    Text,
    /// emoji 呈现运行（走 font.emoji 字体栈，固定 400 字重）。
    Emoji,
}

/// 从 Theme 解析出的排版样式值（平台无关 dp）。
#[derive(Clone, Debug, PartialEq)]
pub struct ResolvedTextStyle {
    /// 排版角色。
    pub role: TextRole,
    /// 语义 tone。
    pub tone: TextTone,
    /// 文字颜色语义 token 句柄（由 tone 映射，页面不传裸颜色）。
    pub color_token: Token<Color>,
    /// 字号（dp）。
    pub font_size: f64,
    /// 行高（dp）。
    pub line_height: f64,
    /// 字距（dp，可为负）。
    pub tracking: f64,
    /// token 请求的字重（1..=1000）。
    pub requested_weight: u16,
}

/// 解析一个排版角色的真实值（类型化 token 读取，不硬编码尺寸/字重/颜色）。
#[must_use]
pub fn resolve_text_style(theme: &Theme, role: TextRole, tone: TextTone) -> ResolvedTextStyle {
    let style: TextStyle = theme.snapshot().get(role.token());
    ResolvedTextStyle {
        role,
        tone,
        color_token: tone.color_token(),
        font_size: style.font_size.dp(),
        line_height: style.line_height.dp(),
        tracking: style.tracking.dp(),
        requested_weight: style.font_weight.value(),
    }
}

/// 字体选择或回退时产生的诊断（调试构建由适配层输出；不改变渲染结果）。
#[derive(Clone, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum TypographyDiagnostic {
    /// 同族没有请求的字重，使用了最近可用字重（合成粗体不启用）。
    WeightSubstituted {
        /// 字体族。
        family: String,
        /// 请求的字重。
        requested: u16,
        /// 实际使用的字重。
        used: u16,
    },
    /// 所有打包族都不覆盖该簇，运行交给 FontStack 里的系统/通用族兜底。
    MissingGlyph {
        /// 没有打包族覆盖的簇文本。
        cluster: String,
        /// 兜底的 FontStack 条目（不在字体目录中的族）。
        fallback_family: String,
    },
}

/// 诊断收集器：按 (族, 请求, 实际) 与 (簇, 兜底族) 去重，保持首次出现顺序。
#[derive(Default)]
struct DiagnosticSink {
    diagnostics: Vec<TypographyDiagnostic>,
}

impl DiagnosticSink {
    fn weight_substituted(&mut self, family: &str, requested: u16, used: u16) {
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

    fn missing_glyph(&mut self, cluster: &str, fallback_family: &str) {
        let diagnostic = TypographyDiagnostic::MissingGlyph {
            cluster: cluster.to_owned(),
            fallback_family: fallback_family.to_owned(),
        };
        if !self.diagnostics.contains(&diagnostic) {
            self.diagnostics.push(diagnostic);
        }
    }

    fn into_vec(self) -> Vec<TypographyDiagnostic> {
        self.diagnostics
    }
}

/// 一个簇最终选中的字体与字重。
#[derive(Clone, Debug, PartialEq, Eq)]
struct Selection {
    family: String,
    weight: u16,
    requested_weight: u16,
    bundled: bool,
    fallback: bool,
}

/// 一个簇的字体选择结果；换行簇为 None。
struct PlannedCluster {
    cluster: TextCluster,
    selection: Option<Selection>,
}

/// 整段文本的簇级规划（规划本身不塑形、不测宽）。
struct ClusterPlan {
    style: ResolvedTextStyle,
    text_stack: Vec<String>,
    items: Vec<PlannedCluster>,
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

/// 一个可测试的字体运行（run plan 元素）：范围、族名、字重、字号/行高/字距与语义颜色。
#[derive(Clone, Debug, PartialEq)]
pub struct PlannedRun {
    /// 原文字节起点（闭）。
    pub start: usize,
    /// 原文字节终点（开）。
    pub end: usize,
    /// 原文切片。
    pub text: String,
    /// 选中的字体族名（系统兜底时是 FontStack 里的族名）。
    pub family: String,
    /// 实际使用的字重。
    pub weight: u16,
    /// 请求的字重（emoji 运行固定为 400）。
    pub requested_weight: u16,
    /// 字号（dp）。
    pub size: f64,
    /// 行高（dp）。
    pub line_height: f64,
    /// 字距（dp）。
    pub tracking: f64,
    /// 文字颜色语义 token 句柄（tone 映射）。
    pub color_token: Token<Color>,
    /// 文字或 emoji 运行。
    pub kind: RunKind,
    /// 是否选中了打包字体。
    pub bundled: bool,
    /// 是否是系统/通用族兜底。
    pub fallback: bool,
}

/// 字体选择与 emoji 呈现路由的完整 run plan。
#[derive(Clone, Debug, PartialEq)]
pub struct TextRunPlan {
    /// 解析后的排版样式。
    pub style: ResolvedTextStyle,
    /// 按原文顺序的字体运行（换行簇不产生运行）。
    pub runs: Vec<PlannedRun>,
    /// 字重替代与缺字兜底诊断。
    pub diagnostics: Vec<TypographyDiagnostic>,
}

/// 给整段文本生成字体运行计划（不塑形、不测宽）。
///
/// emoji 呈现簇整体走 font.emoji 栈并固定 400 字重；默认文字呈现的 ✓、不带 VS16 的 ❤ 走
/// 角色自己的 UI/Mono 栈。连续且字体属性相同的簇合并为一个运行。
#[must_use]
pub fn plan_text_runs(
    catalog: &FontCatalog,
    theme: &Theme,
    role: TextRole,
    tone: TextTone,
    text: &str,
) -> TextRunPlan {
    let mut sink = DiagnosticSink::default();
    let plan = plan_text(catalog, theme, role, tone, text, &mut sink);
    let style = plan.style.clone();
    let mut runs: Vec<PlannedRun> = Vec::new();
    for item in &plan.items {
        let Some(selection) = &item.selection else {
            continue;
        };
        let cluster = &item.cluster;
        let kind = if cluster.emoji {
            RunKind::Emoji
        } else {
            RunKind::Text
        };
        let extend = runs.last().is_some_and(|last| {
            last.end == cluster.start
                && last.family == selection.family
                && last.weight == selection.weight
                && last.requested_weight == selection.requested_weight
                && last.kind == kind
                && last.bundled == selection.bundled
                && last.fallback == selection.fallback
        });
        if extend {
            if let Some(last) = runs.last_mut() {
                last.end = cluster.end;
                last.text.push_str(&cluster.text);
            }
        } else {
            runs.push(PlannedRun {
                start: cluster.start,
                end: cluster.end,
                text: cluster.text.clone(),
                family: selection.family.clone(),
                weight: selection.weight,
                requested_weight: selection.requested_weight,
                size: style.font_size,
                line_height: style.line_height,
                tracking: style.tracking,
                color_token: style.color_token,
                kind,
                bundled: selection.bundled,
                fallback: selection.fallback,
            });
        }
    }
    TextRunPlan {
        style,
        runs,
        diagnostics: sink.into_vec(),
    }
}

/// 抽象塑形器：适配层用真实底座塑形单 run，测试用确定性 mock。
///
/// 约定：
/// - 每次调用传入一段连续文本（布局层按 grapheme cluster 调用；空串用于取行盒 strut 度量）与字体参数；
/// - 返回的 width 是这段文本的字形推进宽度（不含字距；字距由排版核心按每个簇加 tracking）；
/// - height 与 baseline 描述该 run 的行盒度量：baseline 是 run 顶到基线的距离，height 是 run 顶到 run 底；
/// - 结果必须有限、width 与 height 非负，否则排版返回 [TypographyError::InvalidShape]。
pub trait Shaper {
    /// 塑形一个单 run 的文本片段。
    fn shape(&mut self, request: &ShapeRequest<'_>) -> ShapeResult;
}

/// 单 run 塑形请求（平台无关值，不含 GPUI 类型）。
#[derive(Clone, Copy, Debug)]
pub struct ShapeRequest<'a> {
    /// 待塑形文本（一个簇、空串或省略号；绝不跨行/跨 run）。
    pub text: &'a str,
    /// 选中的字体族名。
    pub family: &'a str,
    /// 实际使用的字重。
    pub weight: u16,
    /// 字号（dp）。
    pub size_dp: f64,
}

/// 单 run 塑形结果：推进宽度、行盒高度与基线（相对 run 顶）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ShapeResult {
    /// 字形推进宽度（dp，不含字距）。
    pub width: f64,
    /// run 高度（dp）。
    pub height: f64,
    /// 从 run 顶到基线的距离（dp）。
    pub baseline: f64,
}

/// 行内一段连续同字体文本的塑形运行。
#[derive(Clone, Debug, PartialEq)]
pub struct LaidOutRun {
    /// 原文字节起点（闭）；省略号运行等于行尾位置。
    pub start: usize,
    /// 原文字节终点（开）。
    pub end: usize,
    /// 显示文本（省略号运行时是 U+2026）。
    pub text: String,
    /// 字体族名。
    pub family: String,
    /// 实际字重。
    pub weight: u16,
    /// 请求字重（emoji 运行固定 400）。
    pub requested_weight: u16,
    /// 字号（dp）。
    pub size: f64,
    /// 行高（dp）。
    pub line_height: f64,
    /// 字距（dp）。
    pub tracking: f64,
    /// 该运行推进宽度（dp，含每个簇的字距）。
    pub width: f64,
    /// 文字或 emoji。
    pub kind: RunKind,
    /// 是否打包字体。
    pub bundled: bool,
    /// 是否系统/通用族兜底。
    pub fallback: bool,
    /// 是否是省略号运行。
    pub ellipsis: bool,
}

/// 一个行盒：来源范围、显示文本、行宽/行高/基线、对齐偏移与塑形运行。
#[derive(Clone, Debug, PartialEq)]
pub struct LineBox {
    /// 行号（0 起）。
    pub index: usize,
    /// 行内保留原文的字节起点（闭）；空行等于锚点。
    pub source_start: usize,
    /// 行内保留原文的字节终点（开）；省略号不计入来源范围。
    pub source_end: usize,
    /// 显示文本（保留的行内原文；省略号时为原文 + U+2026）。
    pub text: String,
    /// 行实际推进宽度（dp，含字距与省略号，不含对齐偏移）。
    pub width: f64,
    /// 行高（dp，等于样式 line_height）。
    pub height: f64,
    /// 行顶到基线的距离（dp；半行距 + 最大基线，空行用 strut）。
    pub baseline: f64,
    /// 行顶在布局坐标中的 y（dp；相对排版原点）。
    pub top: f64,
    /// 对齐偏移（dp；相对排版参考宽度）。
    pub offset_x: f64,
    /// 行内塑形运行（按原文顺序；省略号运行在末尾）。
    pub runs: Vec<LaidOutRun>,
    /// 该行是否被省略号截断。
    pub ellipsized: bool,
}

/// 文本排版结果：测量尺寸、首行基线、行盒与诊断。
#[derive(Clone, Debug, PartialEq)]
pub struct TextLayout {
    /// 测量尺寸：有 max_width 时宽度等于 max_width，否则等于最宽行宽；高度 = 行数 × line_height；
    /// 空文本为 0×0。最宽行的实际字形宽度见 content_width。
    pub size: Size,
    /// 最宽行的实际推进宽度（不含对齐偏移）。
    pub content_width: f64,
    /// 首行基线相对排版原点的 y（dp）；空文本为 None。
    pub first_baseline: Option<f64>,
    /// 行盒（从上到下）。
    pub lines: Vec<LineBox>,
    /// 是否有内容被截断（max_lines 丢行、省略号裁字，或省略号放不下清空行）。
    pub truncated: bool,
    /// 字体诊断（字重替代、缺字兜底）。
    pub diagnostics: Vec<TypographyDiagnostic>,
}

impl TextLayout {
    /// 行数。
    #[must_use]
    pub fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// 是否没有任何行（空文本）。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.lines.is_empty()
    }
}

/// 排版请求：低层布局输入（Text 构建器是它的语义封装）。
#[derive(Clone, Debug, PartialEq)]
pub struct TextLayoutRequest {
    /// 排版角色。
    pub role: TextRole,
    /// 语义 tone。
    pub tone: TextTone,
    /// 输入文本（纯文本，不修改语义）。
    pub text: String,
    /// 水平对齐。
    pub align: TextAlign,
    /// 换行策略。
    pub wrap: TextWrap,
    /// 最大行数（None 表示不限；至少 1 行）。
    pub max_lines: Option<usize>,
    /// 溢出策略。
    pub overflow: TextOverflow,
    /// 是否保留换行符为硬换行；false 时换行被丢弃并只作为可选断点。
    pub preserve_newlines: bool,
    /// 可用宽度（dp）；None 表示不按宽度换行且对齐参考宽度取最宽行。
    pub max_width: Option<f64>,
}

impl TextLayoutRequest {
    /// 用角色与文本构造请求：tone=Primary、align=Start、wrap=Word、overflow=Clip、
    /// preserve_newlines=true、无 max_lines 与 max_width。
    #[must_use]
    pub fn new(role: TextRole, text: &str) -> Self {
        Self {
            role,
            tone: TextTone::Primary,
            text: text.to_owned(),
            align: TextAlign::Start,
            wrap: TextWrap::Word,
            max_lines: None,
            overflow: TextOverflow::Clip,
            preserve_newlines: true,
            max_width: None,
        }
    }

    /// 设置语义 tone。
    #[must_use]
    pub fn tone(mut self, tone: TextTone) -> Self {
        self.tone = tone;
        self
    }

    /// 设置对齐。
    #[must_use]
    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    /// 设置换行策略。
    #[must_use]
    pub fn wrap(mut self, wrap: TextWrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// 设置最大行数（0 按 1 行处理）。
    #[must_use]
    pub fn max_lines(mut self, lines: usize) -> Self {
        self.max_lines = Some(lines.max(1));
        self
    }

    /// 设置溢出策略。
    #[must_use]
    pub fn overflow(mut self, overflow: TextOverflow) -> Self {
        self.overflow = overflow;
        self
    }

    /// 设置是否保留换行符为硬换行。
    #[must_use]
    pub fn preserve_newlines(mut self, keep: bool) -> Self {
        self.preserve_newlines = keep;
        self
    }

    /// 设置可用宽度（dp）。
    #[must_use]
    pub fn max_width(mut self, width: f64) -> Self {
        self.max_width = Some(width);
        self
    }
}

/// 文本展示原语（排版层，typography.md §6）：只含语义构造器与组件契约冻结的可调项。
///
/// 语义构造器：Text::heading / title / body / bodystrong / label / caption / code，内容接受 `impl Into<String>`。
/// 可调项只限 tone、align、wrap、max_lines、overflow 与 decorative；不暴露字体族、字号、字重、行高、字距或裸颜色。
/// 构造与测量都是纯值操作；节点树里的 Node::Text 与绘制由适配层集成任务接入。
///
/// 示例：
///
///     use gelv_ui::{Text, TextAlign, TextOverflow, TextRole, TextTone, TextWrap};
///     let title = Text::heading("理与念")
///         .tone(TextTone::Primary)
///         .align(TextAlign::Start)
///         .wrap(TextWrap::Word)
///         .max_lines(2)
///         .overflow(TextOverflow::Ellipsis);
///     assert_eq!(title.role(), TextRole::Heading);
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    role: TextRole,
    content: String,
    tone: TextTone,
    align: TextAlign,
    wrap: TextWrap,
    max_lines: Option<usize>,
    overflow: TextOverflow,
    decorative: bool,
}

impl Text {
    /// type.heading 角色（22/32/600，UI 栈）的语义构造器。
    #[must_use]
    pub fn heading(text: impl Into<String>) -> Self {
        Self::new(TextRole::Heading, text)
    }

    /// type.title 角色（16/24/600，UI 栈）的语义构造器。
    #[must_use]
    pub fn title(text: impl Into<String>) -> Self {
        Self::new(TextRole::Title, text)
    }

    /// type.body 角色（14/22/400，UI 栈）的语义构造器。
    #[must_use]
    pub fn body(text: impl Into<String>) -> Self {
        Self::new(TextRole::Body, text)
    }

    /// type.bodystrong 角色（14/22/600，UI 栈）的语义构造器。
    #[must_use]
    pub fn bodystrong(text: impl Into<String>) -> Self {
        Self::new(TextRole::BodyStrong, text)
    }

    /// type.label 角色（13/18/500，UI 栈）的语义构造器。
    #[must_use]
    pub fn label(text: impl Into<String>) -> Self {
        Self::new(TextRole::Label, text)
    }

    /// type.caption 角色（12/18/400，UI 栈）的语义构造器。
    #[must_use]
    pub fn caption(text: impl Into<String>) -> Self {
        Self::new(TextRole::Caption, text)
    }

    /// type.code 角色（13/20/400，Mono 栈）的语义构造器。
    #[must_use]
    pub fn code(text: impl Into<String>) -> Self {
        Self::new(TextRole::Code, text)
    }

    fn new(role: TextRole, text: impl Into<String>) -> Self {
        Self {
            role,
            content: text.into(),
            tone: TextTone::Primary,
            align: TextAlign::Start,
            wrap: TextWrap::Word,
            max_lines: None,
            overflow: TextOverflow::Clip,
            decorative: false,
        }
    }

    /// 设置语义 tone（映射到 color.text.* 角色）。
    #[must_use]
    pub fn tone(mut self, tone: TextTone) -> Self {
        self.tone = tone;
        self
    }

    /// 设置水平对齐。
    #[must_use]
    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    /// 设置换行策略。
    ///
    /// NoWrap 视为单行标签：从 [Self::request] 得到的请求不保留换行符；
    /// Word / Anywhere 视为段落，保留换行符为硬换行。
    #[must_use]
    pub fn wrap(mut self, wrap: TextWrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// 设置最大行数（0 按 1 行处理）。
    #[must_use]
    pub fn max_lines(mut self, lines: usize) -> Self {
        self.max_lines = Some(lines.max(1));
        self
    }

    /// 设置溢出策略。
    #[must_use]
    pub fn overflow(mut self, overflow: TextOverflow) -> Self {
        self.overflow = overflow;
        self
    }

    /// 设置是否是装饰性文字（`true` 时对辅助技术隐藏；默认 `false`）。
    ///
    /// 语义树/无障碍接线由后续任务读取 [`Self::is_decorative`]；本方法只承载契约字段。
    #[must_use]
    pub fn decorative(mut self, decorative: bool) -> Self {
        self.decorative = decorative;
        self
    }

    /// 是否是装饰性文字（默认 `false`）。
    #[must_use]
    pub fn is_decorative(&self) -> bool {
        self.decorative
    }

    /// 文本内容。
    #[must_use]
    pub fn content(&self) -> &str {
        &self.content
    }

    /// 排版角色。
    #[must_use]
    pub fn role(&self) -> TextRole {
        self.role
    }

    /// 转为低层排版请求；max_width 是可用宽度（dp）。
    ///
    /// preserve_newlines 由 wrap 推导：NoWrap 为 false（单行标签不保留换行符），
    /// Word / Anywhere 为 true（段落保留硬换行）。
    #[must_use]
    pub fn request(&self, max_width: Option<f64>) -> TextLayoutRequest {
        TextLayoutRequest {
            role: self.role,
            tone: self.tone,
            text: self.content.clone(),
            align: self.align,
            wrap: self.wrap,
            max_lines: self.max_lines,
            overflow: self.overflow,
            preserve_newlines: !matches!(self.wrap, TextWrap::NoWrap),
            max_width,
        }
    }

    /// 生成该文本的字体运行计划（不塑形）。
    #[must_use]
    pub fn plan(&self, catalog: &FontCatalog, theme: &Theme) -> TextRunPlan {
        plan_text_runs(catalog, theme, self.role, self.tone, &self.content)
    }

    /// 用给定 Shaper、字体目录与主题测量并排版该文本。
    pub fn layout(
        &self,
        shaper: &mut dyn Shaper,
        catalog: &FontCatalog,
        theme: &Theme,
        max_width: Option<f64>,
    ) -> Result<TextLayout, TypographyError> {
        layout_text(shaper, catalog, theme, &self.request(max_width))
    }
}

/// 可共享的测量 Shaper（`Send + Sync`）：`TextMeasure` 在 Box 的 `LeafMeasure::measure(&self, ...)`
/// 中用 `&self` 反复取簇度量；真实 GPUI 塑形快照与测试 mock 都可实现它。
///
/// 约定与 [`Shaper::shape`] 相同：每次传入单簇文本、空串（取 strut 度量）或省略号 `…`；`width` 是
/// 字形推进宽度（不含字距，字距由排版核心按簇添加）；`height`/`baseline` 是该 run 的行盒度量
///（`baseline` 是 run 顶到基线的距离）；结果必须有限且 `width/height` 非负，否则 `layout_text` 返回
/// [`TypographyError::InvalidShape`]。
pub trait MeasureShaper: Send + Sync {
    /// 测量一个单 run 片段。
    fn shape(&self, request: &ShapeRequest<'_>) -> ShapeResult;
}

/// 把共享测量 Shaper 转发成 `layout_text` 需要的 `&mut dyn Shaper`（零开销借用）。
struct SharedShaper<'a>(&'a dyn MeasureShaper);

impl Shaper for SharedShaper<'_> {
    fn shape(&mut self, request: &ShapeRequest<'_>) -> ShapeResult {
        self.0.shape(request)
    }
}

/// 文本的 Box 叶内容测量（[`LeafMeasure`]）实现：公开 [`Text`] + 字体目录 + 主题 + 可共享测量 Shaper。
///
/// `LeafMeasure::measure(&self, constraints)` 是纯函数、无窗口：在内容区约束下调用 [`layout_text`]
/// （Word/Anywhere 以 `min(max_width, available_width)` 为换行上界，NoWrap 不按宽度换行；固定 `Text`
/// 原语的 wrap/align/max_lines/overflow 语义不变），返回内容宽高、首行基线（相对内容区顶边）、
/// 固有宽度（自然宽 / 最小内容宽）与溢出诊断。`TextMeasure` 不读 GPUI、全局状态、时间或文件。
///
/// 真实 GPUI 塑形如何进入无窗口的 Box 测量：在窗口会话里用真实 [`Shaper`] 先跑一次 `layout_text`，
/// 记录全部簇/空串/省略号度量，得到实现 [`MeasureShaper`] 的纯值快照；`TextMeasure` 的测量结果
/// 与该快照一致（见 `tests/typography_leaf.rs`）。运行时跨主题/缩放/字体变化时应重建快照。
pub struct TextMeasure {
    text: Text,
    catalog: Arc<FontCatalog>,
    theme: Theme,
    shaper: Arc<dyn MeasureShaper>,
}

impl TextMeasure {
    /// 构造文本叶测量器（文本 + 字体目录 + 主题 + 可共享测量 Shaper）。
    #[must_use]
    pub fn new(
        text: Text,
        catalog: Arc<FontCatalog>,
        theme: Theme,
        shaper: Arc<dyn MeasureShaper>,
    ) -> Self {
        Self {
            text,
            catalog,
            theme,
            shaper,
        }
    }

    /// 被测量的公开文本原语。
    #[must_use]
    pub fn text(&self) -> &Text {
        &self.text
    }

    /// 内容区约束下用于换行的宽度（dp）：`min(max_width, available_width)`；都为无限时 `None`。
    fn wrap_width(constraints: Constraints) -> Option<f64> {
        let bound = constraints.max_width.min(constraints.available_width);
        bound.is_finite().then(|| bound.max(0.0))
    }

    fn layout_with(&self, request: &TextLayoutRequest) -> Result<TextLayout, TypographyError> {
        let mut shaper = SharedShaper(self.shaper.as_ref());
        layout_text(&mut shaper, &self.catalog, &self.theme, request)
    }

    /// 在内容区约束下排版文本并返回完整 [`TextLayout`]（可失败，调用方可读原始排版错误）。
    ///
    /// # Errors
    ///
    /// 换行上界非法或测量 Shaper 返回非法度量时返回 [`TypographyError`]。
    pub fn layout_for(&self, constraints: Constraints) -> Result<TextLayout, TypographyError> {
        let wrap_width = Self::wrap_width(constraints);
        self.layout_with(&self.text.request(wrap_width))
    }

    fn measure_leaf(&self, constraints: Constraints) -> Result<MeasureResult, TypographyError> {
        let bound = Self::wrap_width(constraints);
        let layout = self.layout_for(constraints)?;
        // 固有宽度：自然宽（不按宽度换行、不截断）与最小内容宽（Anywhere 每簇一行、不截断）。
        let mut natural_request = self.text.request(None);
        natural_request.max_lines = None;
        natural_request.overflow = TextOverflow::Clip;
        natural_request.align = TextAlign::Start;
        let natural = self.layout_with(&natural_request)?;
        let mut min_request = natural_request;
        min_request.wrap = TextWrap::Anywhere;
        min_request.preserve_newlines = true;
        min_request.max_width = Some(0.0);
        let min_layout = self.layout_with(&min_request)?;
        let width = layout.content_width;
        let height = layout.size.height;
        let width_limit = bound.unwrap_or(f64::INFINITY);
        let height_limit = constraints.max_height.min(constraints.available_height);
        Ok(MeasureResult {
            size: Size::new(width, height),
            baseline: layout.first_baseline.unwrap_or(height),
            has_baseline: layout.first_baseline.is_some(),
            intrinsic: IntrinsicSize {
                min_width: min_layout.content_width,
                max_width: natural.content_width.max(min_layout.content_width),
            },
            overflow: Overflow {
                width: if width_limit.is_finite() {
                    (width - width_limit).max(0.0)
                } else {
                    0.0
                },
                height: if height_limit.is_finite() {
                    (height - height_limit).max(0.0)
                } else {
                    0.0
                },
                unbounded_fill: false,
            },
        })
    }
}

impl LeafMeasure for TextMeasure {
    /// 在内容区约束下测量文本；排版错误（非法约束/非法 Shaper 度量）按 0×0 无基线内容返回，
    /// 需要错误细节时用 [`TextMeasure::layout_for`]。
    fn measure(&self, constraints: Constraints) -> MeasureResult {
        self.measure_leaf(constraints).unwrap_or(MeasureResult {
            size: Size::default(),
            baseline: 0.0,
            has_baseline: false,
            intrinsic: IntrinsicSize::default(),
            overflow: Overflow::default(),
        })
    }
}

/// 单个簇的塑形度量。
#[derive(Clone, Copy)]
struct ClusterMetric {
    advance: f64,
    height: f64,
    baseline: f64,
}

/// 一个段落：可见簇的条目索引（按原文顺序）与段内断点。
struct Paragraph {
    items: Vec<usize>,
    anchor_start: usize,
    anchor_end: usize,
    break_before: Vec<bool>,
}

/// 一行在省略号处理前的原始分配。
#[derive(Clone)]
struct LineSpec {
    items: Vec<usize>,
    anchor_start: usize,
    anchor_end: usize,
}

/// 省略号处理后的行：显示条目与是否加了省略号。
struct RenderedLine {
    spec: LineSpec,
    ellipsized: bool,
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

/// 排版并测量文本：字体选择、断行、省略号、对齐、行盒与基线。
///
/// max_width 是可用宽度（dp）：Some 时用于按宽度换行与对齐参考（size.width 等于该值），
/// None 时只按换行符/段落分行且对齐参考宽度取最宽行。max_width 必须有限且非负。
/// 空文本（或 NoWrap 下只剩被丢弃的换行）得到 0 行、0×0 的空布局。
pub fn layout_text(
    shaper: &mut dyn Shaper,
    catalog: &FontCatalog,
    theme: &Theme,
    request: &TextLayoutRequest,
) -> Result<TextLayout, TypographyError> {
    if let Some(width) = request.max_width
        && (!width.is_finite() || width < 0.0)
    {
        return Err(TypographyError::InvalidConstraint {
            reason: format!("max_width 必须是有限非负数，收到 {width}"),
        });
    }
    let mut sink = DiagnosticSink::default();
    let plan = plan_text(
        catalog,
        theme,
        request.role,
        request.tone,
        &request.text,
        &mut sink,
    );
    let style = plan.style.clone();
    if plan.items.is_empty() {
        return Ok(empty_layout(sink));
    }
    // 逐簇塑形度量（换行簇不塑形）。
    let mut metrics: Vec<Option<ClusterMetric>> = Vec::with_capacity(plan.items.len());
    for item in &plan.items {
        match &item.selection {
            None => metrics.push(None),
            Some(selection) => {
                let metric = shape_cluster(shaper, &style, selection, &item.cluster.text)?;
                metrics.push(Some(metric));
            }
        }
    }
    // strut：取角色字体栈第一个打包族的空串度量，保证空行与短行基线稳定。
    let strut_selection =
        select_strut(catalog, &plan.text_stack, style.requested_weight, &mut sink);
    let strut = shape_cluster(shaper, &style, &strut_selection, "")?;

    // 构造段落：保留换行时换行簇分隔段落；不保留时整体成一段，换行簇被丢弃并只作为可选断点。
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    if request.preserve_newlines {
        let mut start = 0usize;
        let mut index = 0usize;
        loop {
            if index == plan.items.len() || plan.items[index].cluster.newline {
                let para_items: Vec<usize> = (start..index).collect();
                let anchor = if start < index {
                    plan.items[start].cluster.start
                } else if index < plan.items.len() {
                    plan.items[index].cluster.start
                } else {
                    request.text.len()
                };
                let anchor_end = if start < index {
                    plan.items[index - 1].cluster.end
                } else {
                    anchor
                };
                paragraphs.push(build_paragraph(
                    &plan.items,
                    para_items,
                    anchor,
                    anchor_end,
                    request.wrap,
                ));
                if index == plan.items.len() {
                    break;
                }
                start = index + 1;
                index += 1;
            } else {
                index += 1;
            }
        }
    } else {
        let para_items: Vec<usize> = (0..plan.items.len())
            .filter(|&index| !plan.items[index].cluster.newline)
            .collect();
        if para_items.is_empty() {
            return Ok(empty_layout(sink));
        }
        let anchor_start = plan.items[para_items[0]].cluster.start;
        let anchor_end = plan.items[*para_items.last().unwrap_or(&para_items[0])]
            .cluster
            .end;
        paragraphs.push(build_paragraph(
            &plan.items,
            para_items,
            anchor_start,
            anchor_end,
            request.wrap,
        ));
    }

    let mut line_specs: Vec<LineSpec> = Vec::new();
    for paragraph in &paragraphs {
        line_specs.extend(wrap_paragraph(
            paragraph,
            &plan.items,
            &metrics,
            request.wrap,
            request.max_width,
        ));
    }
    let mut truncated = false;
    if let Some(limit) = request.max_lines {
        let limit = limit.max(1);
        if line_specs.len() > limit {
            line_specs.truncate(limit);
            truncated = true;
        }
    }

    // 省略号运行：按角色文字栈选择“…”的字体，权重按角色请求字重匹配；属于文字运行（非 emoji）。
    let ellipsis_ready = if request.overflow == TextOverflow::Ellipsis {
        let selection = select_for_cluster(
            catalog,
            &plan.text_stack,
            "…",
            false,
            style.requested_weight,
            &mut sink,
        );
        let metric = shape_cluster(shaper, &style, &selection, "…")?;
        Some((selection, metric))
    } else {
        None
    };

    // 逐行处理省略号（超越宽度预算的行，或 max_lines 截断后的末行）。
    let last_line_index = line_specs.len().saturating_sub(1);
    // max_lines 是否真的丢了行；行内溢出另行把 truncated 置真，但不应让末行无故加省略号。
    let lines_truncated = truncated;
    let mut rendered: Vec<RenderedLine> = Vec::with_capacity(line_specs.len());
    for (line_index, spec) in line_specs.into_iter().enumerate() {
        let mut items = spec.items;
        let mut ellipsized = false;
        if let Some((_, ellipsis_metric)) = &ellipsis_ready {
            let line_width: f64 = items.iter().map(|&item| advance_of(&metrics, item)).sum();
            let exceeds = request.max_width.is_some_and(|limit| line_width > limit);
            let is_last = line_index == last_line_index;
            let must_ellipsize = exceeds || (lines_truncated && is_last);
            if must_ellipsize {
                if let Some(limit) = request.max_width {
                    let mut width = line_width;
                    while !items.is_empty() && width + ellipsis_metric.advance > limit {
                        if let Some(removed) = items.pop() {
                            width -= advance_of(&metrics, removed);
                        }
                    }
                    truncated = true;
                    if ellipsis_metric.advance <= limit {
                        ellipsized = true;
                    }
                } else {
                    // 没有宽度预算时只有 max_lines 截断会走到这里，直接追加省略号。
                    ellipsized = true;
                    truncated = true;
                }
            }
        }
        let (anchor_start, anchor_end) = if items.is_empty() {
            (spec.anchor_start, spec.anchor_start)
        } else {
            (
                plan.items[items[0]].cluster.start,
                plan.items[*items.last().unwrap_or(&items[0])].cluster.end,
            )
        };
        rendered.push(RenderedLine {
            spec: LineSpec {
                items,
                anchor_start,
                anchor_end,
            },
            ellipsized,
        });
    }

    // 计算行宽、内容宽度与对齐参考宽度。
    let mut widths: Vec<f64> = Vec::with_capacity(rendered.len());
    let mut content_width = 0.0f64;
    for line in &rendered {
        let mut width: f64 = line
            .spec
            .items
            .iter()
            .map(|&item| advance_of(&metrics, item))
            .sum();
        if line.ellipsized
            && let Some((_, metric)) = &ellipsis_ready
        {
            width += metric.advance;
        }
        content_width = content_width.max(width);
        widths.push(width);
    }
    let reference_width = request.max_width.unwrap_or(content_width);
    let line_height = style.line_height;

    // 构造行盒与行内运行。
    let mut lines: Vec<LineBox> = Vec::with_capacity(rendered.len());
    for (line_index, (line, width)) in rendered.iter().zip(widths.iter()).enumerate() {
        struct RunDraft {
            start: usize,
            end: usize,
            selection: Selection,
            width: f64,
            kind: RunKind,
        }
        let mut drafts: Vec<RunDraft> = Vec::new();
        let mut ascent = strut.baseline;
        let mut descent = strut.height - strut.baseline;
        let mut display_text = String::new();
        for &item_index in &line.spec.items {
            let item = &plan.items[item_index];
            let Some(selection) = &item.selection else {
                continue;
            };
            let cluster = &item.cluster;
            display_text.push_str(&cluster.text);
            if let Some(metric) = &metrics[item_index] {
                ascent = ascent.max(metric.baseline);
                descent = descent.max(metric.height - metric.baseline);
            }
            let kind = if cluster.emoji {
                RunKind::Emoji
            } else {
                RunKind::Text
            };
            let advance = advance_of(&metrics, item_index);
            let same_run = drafts.last().is_some_and(|draft| {
                draft.end == cluster.start
                    && draft.selection.family == selection.family
                    && draft.selection.weight == selection.weight
                    && draft.selection.requested_weight == selection.requested_weight
                    && draft.selection.bundled == selection.bundled
                    && draft.selection.fallback == selection.fallback
                    && draft.kind == kind
            });
            if same_run {
                if let Some(draft) = drafts.last_mut() {
                    draft.end = cluster.end;
                    draft.width += advance;
                }
            } else {
                drafts.push(RunDraft {
                    start: cluster.start,
                    end: cluster.end,
                    selection: selection.clone(),
                    width: advance,
                    kind,
                });
            }
        }
        let mut runs: Vec<LaidOutRun> =
            Vec::with_capacity(drafts.len() + usize::from(line.ellipsized));
        for draft in drafts {
            runs.push(LaidOutRun {
                start: draft.start,
                end: draft.end,
                text: request
                    .text
                    .get(draft.start..draft.end)
                    .unwrap_or_default()
                    .to_owned(),
                family: draft.selection.family,
                weight: draft.selection.weight,
                requested_weight: draft.selection.requested_weight,
                size: style.font_size,
                line_height,
                tracking: style.tracking,
                width: draft.width,
                kind: draft.kind,
                bundled: draft.selection.bundled,
                fallback: draft.selection.fallback,
                ellipsis: false,
            });
        }
        if line.ellipsized
            && let Some((selection, metric)) = &ellipsis_ready
        {
            display_text.push('…');
            ascent = ascent.max(metric.baseline);
            descent = descent.max(metric.height - metric.baseline);
            runs.push(LaidOutRun {
                start: line.spec.anchor_end,
                end: line.spec.anchor_end,
                text: "…".to_owned(),
                family: selection.family.clone(),
                weight: selection.weight,
                requested_weight: selection.requested_weight,
                size: style.font_size,
                line_height,
                tracking: style.tracking,
                width: metric.advance,
                kind: RunKind::Text,
                bundled: selection.bundled,
                fallback: selection.fallback,
                ellipsis: true,
            });
        }
        let baseline = (line_height - (ascent + descent)) / 2.0 + ascent;
        let offset_x = match request.align {
            TextAlign::Start => 0.0,
            TextAlign::Center => (reference_width - width) / 2.0,
            TextAlign::End => reference_width - width,
        };
        lines.push(LineBox {
            index: line_index,
            source_start: line.spec.anchor_start,
            source_end: line.spec.anchor_end,
            text: display_text,
            width: *width,
            height: line_height,
            baseline,
            top: line_index as f64 * line_height,
            offset_x,
            runs,
            ellipsized: line.ellipsized,
        });
    }
    let first_baseline = lines.first().map(|line| line.top + line.baseline);
    let size = Size::new(reference_width, lines.len() as f64 * line_height);
    Ok(TextLayout {
        size,
        content_width,
        first_baseline,
        lines,
        truncated,
        diagnostics: sink.into_vec(),
    })
}
