//! typography 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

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
    pub(super) ranges: Vec<(u32, u32)>,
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
    pub(super) family: String,
    pub(super) weight: u16,
    pub(super) coverage: FontCoverage,
    pub(super) keycap_ligature: bool,
    pub(super) color_layers: bool,
    pub(super) cjk_capable: bool,
    pub(super) source: FontSource,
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
    pub(super) faces: Vec<FontFace>,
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
    pub(super) faces: Vec<FontFace>,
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

    pub(super) fn push(&mut self, bytes: &[u8], source: FontSource) -> Result<(), TypographyError> {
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
