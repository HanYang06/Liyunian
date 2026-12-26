//! 对比度自动检查：WCAG 2.x 相对亮度公式、sRGB 编码值上的 source-over 合成与矩阵报告。
//!
//! 门槛与配对来自 `color-surfaces.md` §6 与 §10：常规档正文/弱文本 ≥ 4.5:1、大字/必要图形/边框/
//! 焦点环 ≥ 3:1；高对比档正文 ≥ 7:1、大字/图形/边框/焦点环 ≥ 4.5:1。禁用态可以低于门槛，
//! 所以默认只测量并列出结果（`Exempt`），不计入失败。
//!
//! 检查矩阵（表面 `SURF` = `color.bg.canvas`、`surface`、`subtle`、`raised`、`overlay`、`modal`；
//! 文本 `TEXT` = `color.text.primary`、`secondary`、`muted`、`danger`；状态合成 `STATE` = 对每个表面依次叠
//! `state.hover`；`state.pressed`；`state.selected`；`state.selected` 再 `state.hover`；`state.selected` 再
//! `state.pressed`，全部按 source-over）：
//!
//! 1. `TEXT` × `SURF`，按文本门槛（`Text`）；
//! 2. `text.onaccent` × `accent.default/hover/pressed`；`danger.on` × `danger.default/hover/pressed`；
//!    `text.inverse` × `accent.default`；`warning.on` / `success.on` / `info.on` × 各自 `default`，按文本门槛（`FilledText`）；
//! 3. `accent.default`、`danger.default`、`warning.default`、`success.default`、`info.default` 作为前景
//!    落在 `SURF` 上，按文本门槛（`Emphasis`）；
//! 4. `border.subtle/default/strong` × `SURF`，按图形门槛（`Border`）；
//! 5. `focus.ring` × [`SURF`、`focus.ringoffset`、全部 `STATE` 合成表面、`bg.disabled`]，按图形门槛（`FocusRing`）；
//! 6. `TEXT` × `STATE` 合成表面，按文本门槛（`StateText`）；
//! 7. `selection.text` ×（`selection.background` 分别叠在 `SURF` 上的合成表面）按文本门槛（`SelectionText`）；
//!    `selection.background` 叠在 `SURF` 上后相对该表面，按图形门槛（`SelectionHighlight`）；
//! 8. `text.disabled` × [`bg.disabled`、`SURF`、`state.disabled` 分别叠在 `SURF` 上的合成表面]，按禁用门槛
//!    （默认无门槛，`Exempt`，只测量并列出；`ContrastThresholds::disabled_text` 可设下限，`DisabledText`）。
//!
//! 前景颜色带 alpha 时先按同一 source-over 叠在已解析的背景上再计算；直接作为背景的角色（表面、
//! 填充色、`ringoffset`）按其自身颜色计算，若填充色带 alpha 则先叠到每个 `SURF` 上再检查。

use std::fmt;

use gelv_token::{Color, ThemeSnapshot, Token, TokenValueError};

use crate::profile::{ContrastLevel, ThemeProfile};
use crate::role::{RoleInventory, RoleKind};

/// 颜色比较的数值误差容忍：只用于判断「达到门槛」，不改变报告里的精确比值。
const THRESHOLD_EPSILON: f64 = 1e-9;

/// 六个内容表面角色，按表面层级从低到高排列。
const SURFACES: [&str; 6] = [
    "color.bg.canvas",
    "color.bg.surface",
    "color.bg.subtle",
    "color.bg.raised",
    "color.bg.overlay",
    "color.bg.modal",
];

/// 需要在每个表面上受检的文本角色。
const TEXT_ROLES: [&str; 4] = [
    "color.text.primary",
    "color.text.secondary",
    "color.text.muted",
    "color.text.danger",
];

/// 作为前景文字/图标受检的语义色。
const EMPHASIS_ROLES: [&str; 5] = [
    "color.accent.default",
    "color.danger.default",
    "color.warning.default",
    "color.success.default",
    "color.info.default",
];

/// 需要在每个表面上受检的边框角色。
const BORDER_ROLES: [&str; 3] = [
    "color.border.subtle",
    "color.border.default",
    "color.border.strong",
];

/// 状态层叠加顺序：先叠前面的层，再叠后面的层（后者在上）。
const STATE_COMBOS: [&[&str]; 5] = [
    &["color.state.hover"],
    &["color.state.pressed"],
    &["color.state.selected"],
    &["color.state.selected", "color.state.hover"],
    &["color.state.selected", "color.state.pressed"],
];

/// 焦点环角色。
const FOCUS_RING: &str = "color.focus.ring";
/// 文本选区背景角色。
const SELECTION_BACKGROUND: &str = "color.selection.background";
/// 文本选区文字角色。
const SELECTION_TEXT: &str = "color.selection.text";
/// 禁用文字角色。
const DISABLED_TEXT: &str = "color.text.disabled";
/// 禁用表面角色。
const DISABLED_SURFACE: &str = "color.bg.disabled";
/// 禁用状态层角色。
const STATE_DISABLED: &str = "color.state.disabled";

/// 填充色上的文字配对：`(文字角色, 填充色角色列表)`。
const FILLED_TEXT_PAIRS: [(&str, &[&str]); 6] = [
    (
        "color.text.onaccent",
        &[
            "color.accent.default",
            "color.accent.hover",
            "color.accent.pressed",
        ],
    ),
    (
        "color.danger.on",
        &[
            "color.danger.default",
            "color.danger.hover",
            "color.danger.pressed",
        ],
    ),
    ("color.text.inverse", &["color.accent.default"]),
    ("color.warning.on", &["color.warning.default"]),
    ("color.success.on", &["color.success.default"]),
    ("color.info.on", &["color.info.default"]),
];

/// 带 alpha 的 sRGB 颜色，供对比度与 source-over 合成计算；与 `gelv_token::Color` 可互转。
///
/// 分量归一化到 `0..=1`。对比度计算忽略 alpha；需要先按 [`Srgb::composite_over`] 合成出实际呈现的颜色。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Srgb {
    // 归一化的 sRGB 编码值分量（不是线性光分量）。
    r: f64,
    g: f64,
    b: f64,
    a: f64,
}

impl Srgb {
    /// 用归一化的 sRGB 分量构造颜色；任何分量不是 `0..=1` 内的有限数都报错，不做夹取。
    ///
    /// # Errors
    ///
    /// 任一分量非有限或超出 `0..=1` 时返回 [`TokenValueError`]。
    pub fn from_components(r: f64, g: f64, b: f64, a: f64) -> Result<Self, TokenValueError> {
        for (name, value) in [("r", r), ("g", g), ("b", b), ("a", a)] {
            if !value.is_finite() || !(0.0..=1.0).contains(&value) {
                return Err(TokenValueError::new(format!(
                    "color component `{name}` must be a finite number within 0..=1, got {value}"
                )));
            }
        }
        Ok(Self { r, g, b, a })
    }

    /// 从 `gelv-token` 的颜色值转换。
    #[must_use]
    pub fn from_color(color: Color) -> Self {
        Self {
            r: color.r(),
            g: color.g(),
            b: color.b(),
            a: color.a(),
        }
    }

    /// 解析与 token 相同的 `#RRGGBB` / `#RRGGBBAA` 十六进制写法。
    ///
    /// # Errors
    ///
    /// 写法不合法时返回 [`TokenValueError`]，规则与 `gelv_token::Color::from_hex` 一致。
    pub fn from_hex(text: &str) -> Result<Self, TokenValueError> {
        Color::from_hex(text).map(Self::from_color)
    }

    /// 红色分量，范围 `0..=1`。
    #[must_use]
    pub const fn r(self) -> f64 {
        self.r
    }

    /// 绿色分量，范围 `0..=1`。
    #[must_use]
    pub const fn g(self) -> f64 {
        self.g
    }

    /// 蓝色分量，范围 `0..=1`。
    #[must_use]
    pub const fn b(self) -> f64 {
        self.b
    }

    /// 透明度分量，范围 `0..=1`。
    #[must_use]
    pub const fn a(self) -> f64 {
        self.a
    }

    /// 把 `self` 作为源、`backdrop` 作为底，在 sRGB 编码值上做 source-over：
    /// `out = src * a + dst * (1 - a)`（`color-surfaces.md` §2）；输出 alpha 为
    /// `a_src + a_dst * (1 - a_src)`。底通常是不透明的已呈现表面。
    #[must_use]
    pub fn composite_over(self, backdrop: Self) -> Self {
        let alpha = self.a;
        let keep = 1.0 - alpha;
        Self {
            r: self.r * alpha + backdrop.r * keep,
            g: self.g * alpha + backdrop.g * keep,
            b: self.b * alpha + backdrop.b * keep,
            a: alpha + backdrop.a * keep,
        }
    }

    /// WCAG 2.x 相对亮度（sRGB 线性化后按 0.2126 / 0.7152 / 0.0722 加权）。
    ///
    /// 线性化阈值取勘误后的 0.04045；对八位十六进制输入，与旧值 0.03928 的结果相同。
    #[must_use]
    pub fn relative_luminance(self) -> f64 {
        0.2126 * linearize(self.r) + 0.7152 * linearize(self.g) + 0.0722 * linearize(self.b)
    }

    /// WCAG 2.x 对比度：`(L_较亮 + 0.05) / (L_较暗 + 0.05)`，范围 `1.0..=21.0`。
    ///
    /// 两边的 alpha 不参与计算；带 alpha 的颜色应先合成出实际呈现的颜色。
    #[must_use]
    pub fn contrast_ratio(self, other: Self) -> f64 {
        let first = self.relative_luminance();
        let second = other.relative_luminance();
        let (lighter, darker) = if first >= second {
            (first, second)
        } else {
            (second, first)
        };
        (lighter + 0.05) / (darker + 0.05)
    }

    /// 规范化的小写十六进制 `#rrggbbaa`（始终 8 位，alpha 为 ff 时不省略）；供导出清单使用。
    #[must_use]
    pub fn to_hex(self) -> String {
        format!(
            "#{:02x}{:02x}{:02x}{:02x}",
            hex_channel(self.r),
            hex_channel(self.g),
            hex_channel(self.b),
            hex_channel(self.a)
        )
    }
}

/// 把 `0..=1` 的分量转成四舍五入后的 8 位通道值；输入来自已校验的颜色或合成结果。
#[allow(clippy::cast_possible_truncation, clippy::cast_sign_loss)]
fn hex_channel(value: f64) -> u8 {
    // 取值域是 0..=1，四舍五入后落在 0..=255，转换不会截断有效位或丢符号。
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

/// sRGB 通道线性化：低段为线性，高段为幂函数（WCAG 2.x 相对亮度公式）。
fn linearize(channel: f64) -> f64 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

/// 某个对比度档位的门槛集合。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContrastThresholds {
    // 普通文本门槛。
    text: f64,
    // 必要图形（边框、焦点环、选区高亮）门槛。
    graphics: f64,
    // 禁用文字门槛；`None` 表示只测量不判定。
    disabled_text: Option<f64>,
}

impl ContrastThresholds {
    /// 用文本、图形与禁用文字门槛构造门槛集合；门槛应为正数。
    #[must_use]
    pub const fn new(text: f64, graphics: f64, disabled_text: Option<f64>) -> Self {
        Self {
            text,
            graphics,
            disabled_text,
        }
    }

    /// 设计文档规定的 WCAG 2.x 门槛：常规档 4.5 / 3.0，高对比档 7.0 / 4.5，禁用文字默认只测量。
    #[must_use]
    pub const fn wcag(level: ContrastLevel) -> Self {
        match level {
            ContrastLevel::Normal => Self::new(4.5, 3.0, None),
            ContrastLevel::High => Self::new(7.0, 4.5, None),
        }
    }

    /// 文本门槛。
    #[must_use]
    pub const fn text(self) -> f64 {
        self.text
    }

    /// 必要图形门槛。
    #[must_use]
    pub const fn graphics(self) -> f64 {
        self.graphics
    }

    /// 禁用文字门槛；`None` 表示禁用态只测量不判定。
    #[must_use]
    pub const fn disabled_text(self) -> Option<f64> {
        self.disabled_text
    }
}

/// 两个对比度档位各自的门槛；默认就是设计文档的 WCAG 门槛。
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ContrastPolicy {
    // 常规档门槛。
    normal: ContrastThresholds,
    // 高对比档门槛。
    high: ContrastThresholds,
}

impl ContrastPolicy {
    /// 设计文档规定的默认策略。
    #[must_use]
    pub const fn wcag() -> Self {
        Self {
            normal: ContrastThresholds::wcag(ContrastLevel::Normal),
            high: ContrastThresholds::wcag(ContrastLevel::High),
        }
    }

    /// 取某个对比度档位的门槛。
    #[must_use]
    pub const fn thresholds(self, level: ContrastLevel) -> ContrastThresholds {
        match level {
            ContrastLevel::Normal => self.normal,
            ContrastLevel::High => self.high,
        }
    }

    /// 替换某一档的门槛，返回新策略；用于在默认 WCAG 之上追加验收要求（例如给禁用态设下限）。
    #[must_use]
    pub const fn with_level(
        mut self,
        level: ContrastLevel,
        thresholds: ContrastThresholds,
    ) -> Self {
        match level {
            ContrastLevel::Normal => self.normal = thresholds,
            ContrastLevel::High => self.high = thresholds,
        }
        self
    }
}

impl Default for ContrastPolicy {
    fn default() -> Self {
        Self::wcag()
    }
}

/// 对比度检查的矩阵行分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum ContrastCategory {
    /// 文本角色落在表面上。
    Text,
    /// 语义前景色（强调/危险/状态色）落在表面上。
    Emphasis,
    /// 边框角色落在表面上。
    Border,
    /// 焦点环与相邻颜色。
    FocusRing,
    /// 状态层合成表面上的文本。
    StateText,
    /// 填充色上的文字与图标。
    FilledText,
    /// 选区文字落在选区背景上。
    SelectionText,
    /// 选区高亮相对表面可辨。
    SelectionHighlight,
    /// 禁用文字（默认只测量不判定）。
    DisabledText,
}

impl ContrastCategory {
    /// 报告里使用的稳定小写名称。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Text => "text",
            Self::Emphasis => "emphasis",
            Self::Border => "border",
            Self::FocusRing => "focus-ring",
            Self::StateText => "state-text",
            Self::FilledText => "filled-text",
            Self::SelectionText => "selection-text",
            Self::SelectionHighlight => "selection-highlight",
            Self::DisabledText => "disabled-text",
        }
    }
}

impl fmt::Display for ContrastCategory {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// 一条对比度检查的背景：直接的角色颜色，或若干状态层叠在表面上的合成结果。
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum ContrastBackground {
    /// 直接使用某个颜色角色作为背景。
    Role(&'static str),
    /// 先把 `layers` 依次 source-over 叠在 `surface` 角色上（`layers` 的最后一项在最上层）。
    Layered {
        /// 底部的表面角色。
        surface: &'static str,
        /// 从下到上依次叠加的状态层/选区背景角色。
        layers: Vec<&'static str>,
    },
}

impl ContrastBackground {
    /// 背景的底部表面角色；`Role` 变体返回该角色本身。
    #[must_use]
    pub fn surface(&self) -> &'static str {
        match self {
            Self::Role(role) => role,
            Self::Layered { surface, .. } => surface,
        }
    }

    /// 从下到上叠加在表面上的层角色；`Role` 变体为空。
    #[must_use]
    pub fn layers(&self) -> &[&'static str] {
        match self {
            Self::Role(_) => &[],
            Self::Layered { layers, .. } => layers,
        }
    }
}

impl fmt::Display for ContrastBackground {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Role(role) => formatter.write_str(role),
            Self::Layered { surface, layers } => {
                write!(formatter, "{surface}")?;
                for layer in layers {
                    write!(formatter, " + {layer}")?;
                }
                Ok(())
            }
        }
    }
}

/// 一条对比度检查的判定结果。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ContrastStatus {
    /// 达到门槛。
    Pass,
    /// 未达门槛。
    Fail,
    /// 豁免项（禁用态默认如此）：只测量并列出，不计入失败。
    Exempt,
}

impl ContrastStatus {
    /// 报告里使用的稳定小写名称。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Pass => "pass",
            Self::Fail => "fail",
            Self::Exempt => "exempt",
        }
    }
}

impl fmt::Display for ContrastStatus {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// 矩阵里的一条对比度检查及其测量结果。
#[derive(Debug, Clone, PartialEq)]
pub struct ContrastCheck {
    // 所属 profile。
    profile: ThemeProfile,
    // 矩阵行分类。
    category: ContrastCategory,
    // 前景角色 key。
    foreground: &'static str,
    // 背景描述：角色或层叠合成。
    background: ContrastBackground,
    // 前景实际呈现颜色（已按 alpha 叠在背景上）。
    foreground_color: Srgb,
    // 背景实际呈现颜色（已解析层叠合成）。
    background_color: Srgb,
    // 测得对比度。
    ratio: f64,
    // 门槛；`None` 表示豁免。
    required: Option<f64>,
    // 判定结果。
    status: ContrastStatus,
}

impl ContrastCheck {
    /// 所属 profile。
    #[must_use]
    pub const fn profile(&self) -> ThemeProfile {
        self.profile
    }

    /// 矩阵行分类。
    #[must_use]
    pub const fn category(&self) -> ContrastCategory {
        self.category
    }

    /// 前景角色 key。
    #[must_use]
    pub const fn foreground(&self) -> &'static str {
        self.foreground
    }

    /// 背景描述（角色或层叠合成）。
    #[must_use]
    pub const fn background(&self) -> &ContrastBackground {
        &self.background
    }

    /// 前景实际呈现的颜色（带 alpha 的前景已叠在背景上）。
    #[must_use]
    pub const fn foreground_color(&self) -> Srgb {
        self.foreground_color
    }

    /// 背景实际呈现的颜色（已解析层叠合成）。
    #[must_use]
    pub const fn background_color(&self) -> Srgb {
        self.background_color
    }

    /// 测得的 WCAG 对比度。
    #[must_use]
    pub const fn ratio(&self) -> f64 {
        self.ratio
    }

    /// 要求达到的门槛；`None` 表示豁免项。
    #[must_use]
    pub const fn required(&self) -> Option<f64> {
        self.required
    }

    /// 判定结果。
    #[must_use]
    pub const fn status(&self) -> ContrastStatus {
        self.status
    }

    /// 是否不通过。
    #[must_use]
    pub fn is_failure(&self) -> bool {
        self.status == ContrastStatus::Fail
    }
}

impl fmt::Display for ContrastCheck {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "[{}/{}] {} ({}) on {} ({}) = {:.2}:1",
            self.profile,
            self.category,
            self.foreground,
            self.foreground_color.to_hex(),
            self.background,
            self.background_color.to_hex(),
            self.ratio
        )?;
        match self.required {
            Some(required) => write!(formatter, "，需要 ≥ {required:.2}:1，{}", self.status),
            None => write!(formatter, "，豁免（无硬门槛，仅列出）"),
        }
    }
}

/// 一个 profile 的完整对比度检查报告。
#[derive(Debug, Clone, PartialEq)]
pub struct ContrastReport {
    // 被检查的 profile。
    profile: ThemeProfile,
    // 全部检查，按 (分类, 前景, 背景) 稳定排序。
    checks: Vec<ContrastCheck>,
}

impl ContrastReport {
    /// 被检查的 profile。
    #[must_use]
    pub const fn profile(&self) -> ThemeProfile {
        self.profile
    }

    /// 全部检查结果。
    #[must_use]
    pub fn checks(&self) -> &[ContrastCheck] {
        &self.checks
    }

    /// 不通过的检查项。
    pub fn failures(&self) -> impl Iterator<Item = &ContrastCheck> {
        self.checks.iter().filter(|check| check.is_failure())
    }

    /// 是否存在不通过项。
    #[must_use]
    pub fn is_ok(&self) -> bool {
        self.failures().next().is_none()
    }

    /// 不通过项数量。
    #[must_use]
    pub fn failure_count(&self) -> usize {
        self.failures().count()
    }

    /// 豁免项数量（默认只有禁用态检查）。
    #[must_use]
    pub fn exempt_count(&self) -> usize {
        self.checks
            .iter()
            .filter(|check| check.status == ContrastStatus::Exempt)
            .count()
    }
}

impl fmt::Display for ContrastReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.is_ok() {
            return write!(
                formatter,
                "对比度检查通过：[{}] 共 {} 项检查，{} 项豁免",
                self.profile,
                self.checks.len(),
                self.exempt_count()
            );
        }
        write!(
            formatter,
            "对比度检查失败：[{}] {} / {} 项未达门槛",
            self.profile,
            self.failure_count(),
            self.checks.len()
        )?;
        for check in self.failures() {
            write!(formatter, "\n  - {check}")?;
        }
        Ok(())
    }
}

impl std::error::Error for ContrastReport {}

/// 用给定门槛检查一个已预热快照的对比度矩阵。
///
/// 清单里缺少矩阵用到的颜色角色时，对应检查项直接跳过，不会因为自定义清单而 panic；标准清单包含
/// 全部矩阵角色，所以正式验收的检查项是完整的。
pub(crate) fn evaluate(
    profile: ThemeProfile,
    snapshot: &ThemeSnapshot,
    thresholds: ContrastThresholds,
    inventory: &RoleInventory,
) -> ContrastReport {
    let context = Context {
        snapshot,
        profile,
        thresholds,
        inventory,
    };
    let mut checks = Vec::new();
    for surface in SURFACES {
        push_surface_checks(&mut checks, &context, surface);
    }
    push_filled_text_checks(&mut checks, &context);
    push_focus_ring_extra_checks(&mut checks, &context);
    push_check(
        &mut checks,
        &context,
        ContrastCategory::DisabledText,
        DISABLED_TEXT,
        ContrastBackground::Role(DISABLED_SURFACE),
    );
    checks.sort_by(|left, right| {
        (left.category, left.foreground, left.background.to_string()).cmp(&(
            right.category,
            right.foreground,
            right.background.to_string(),
        ))
    });
    ContrastReport { profile, checks }
}

/// 一次矩阵评估共享的只读上下文，避免每个辅助函数都传一长串参数。
struct Context<'a> {
    // 已预热快照，颜色值从它读取。
    snapshot: &'a ThemeSnapshot,
    // 当前检查的 profile。
    profile: ThemeProfile,
    // 当前对比度档位的门槛。
    thresholds: ContrastThresholds,
    // 当前角色清单；缺少矩阵角色时跳过对应检查。
    inventory: &'a RoleInventory,
}

/// 一个表面上的全部检查：文本、语义前景、边框、焦点环、选区与状态层合成。
fn push_surface_checks(
    checks: &mut Vec<ContrastCheck>,
    context: &Context<'_>,
    surface: &'static str,
) {
    let surface_background = ContrastBackground::Role(surface);
    for foreground in TEXT_ROLES {
        push_check(
            checks,
            context,
            ContrastCategory::Text,
            foreground,
            surface_background.clone(),
        );
    }
    for foreground in EMPHASIS_ROLES {
        push_check(
            checks,
            context,
            ContrastCategory::Emphasis,
            foreground,
            surface_background.clone(),
        );
    }
    for foreground in BORDER_ROLES {
        push_check(
            checks,
            context,
            ContrastCategory::Border,
            foreground,
            surface_background.clone(),
        );
    }
    push_check(
        checks,
        context,
        ContrastCategory::FocusRing,
        FOCUS_RING,
        surface_background.clone(),
    );
    // 选区文字落在「选区背景叠在本表面」的合成结果上；选区高亮相对本表面可辨。
    push_check(
        checks,
        context,
        ContrastCategory::SelectionText,
        SELECTION_TEXT,
        ContrastBackground::Layered {
            surface,
            layers: vec![SELECTION_BACKGROUND],
        },
    );
    push_check(
        checks,
        context,
        ContrastCategory::SelectionHighlight,
        SELECTION_BACKGROUND,
        surface_background.clone(),
    );
    // 状态层合成：焦点环与文本都要在每个组合上成立。
    for layers in STATE_COMBOS {
        let background = ContrastBackground::Layered {
            surface,
            layers: layers.to_vec(),
        };
        push_check(
            checks,
            context,
            ContrastCategory::FocusRing,
            FOCUS_RING,
            background.clone(),
        );
        for foreground in TEXT_ROLES {
            push_check(
                checks,
                context,
                ContrastCategory::StateText,
                foreground,
                background.clone(),
            );
        }
    }
    // 禁用态：直接表面与叠加禁用状态层后的表面，默认只测量不判定。
    push_check(
        checks,
        context,
        ContrastCategory::DisabledText,
        DISABLED_TEXT,
        surface_background,
    );
    push_check(
        checks,
        context,
        ContrastCategory::DisabledText,
        DISABLED_TEXT,
        ContrastBackground::Layered {
            surface,
            layers: vec![STATE_DISABLED],
        },
    );
}

/// 填充色上的文字检查；填充色带 alpha 时先叠到每个内容表面上再检查。
fn push_filled_text_checks(checks: &mut Vec<ContrastCheck>, context: &Context<'_>) {
    for (on_role, fills) in FILLED_TEXT_PAIRS {
        if !is_color_role(context.inventory, on_role) {
            continue;
        }
        for fill in fills {
            if !is_color_role(context.inventory, fill) {
                continue;
            }
            for background in fill_backgrounds(fill, context.snapshot) {
                push_check(
                    checks,
                    context,
                    ContrastCategory::FilledText,
                    on_role,
                    background,
                );
            }
        }
    }
}

/// 焦点环额外需要对比的相邻颜色：偏移间隙色与禁用表面色。
fn push_focus_ring_extra_checks(checks: &mut Vec<ContrastCheck>, context: &Context<'_>) {
    for background in ["color.focus.ringoffset", DISABLED_SURFACE] {
        push_check(
            checks,
            context,
            ContrastCategory::FocusRing,
            FOCUS_RING,
            ContrastBackground::Role(background),
        );
    }
}

/// 填充色的背景解析：不透明时就是该角色本身；带 alpha 时叠到每个内容表面上分别检查。
fn fill_backgrounds(fill: &'static str, snapshot: &ThemeSnapshot) -> Vec<ContrastBackground> {
    if color(snapshot, fill).a() >= 1.0 {
        vec![ContrastBackground::Role(fill)]
    } else {
        SURFACES
            .iter()
            .map(|surface| ContrastBackground::Layered {
                surface,
                layers: vec![fill],
            })
            .collect()
    }
}

/// 判断清单里是否存在这个颜色角色；缺少时跳过对应检查而不是 panic。
fn is_color_role(inventory: &RoleInventory, key: &str) -> bool {
    inventory
        .get(key)
        .is_some_and(|role| role.kind() == RoleKind::Color)
}

/// 判断一条检查涉及的全部角色都在清单里且是颜色角色；否则该检查不适用于当前清单。
fn roles_available(
    inventory: &RoleInventory,
    foreground: &str,
    background: &ContrastBackground,
) -> bool {
    if !is_color_role(inventory, foreground) {
        return false;
    }
    match background {
        ContrastBackground::Role(role) => is_color_role(inventory, role),
        ContrastBackground::Layered { surface, layers } => {
            is_color_role(inventory, surface)
                && layers.iter().all(|layer| is_color_role(inventory, layer))
        }
    }
}

/// 从已预热快照取出一个颜色角色的值；调用前已确认角色在清单里并被 demand。
fn color(snapshot: &ThemeSnapshot, key: &'static str) -> Srgb {
    Srgb::from_color(snapshot.get(Token::<Color>::new(key)))
}

/// 解析背景的实际呈现颜色：角色本身，或按顺序把层叠在表面上（source-over）。
fn resolve_background(background: &ContrastBackground, snapshot: &ThemeSnapshot) -> Srgb {
    match background {
        ContrastBackground::Role(role) => color(snapshot, role),
        ContrastBackground::Layered { surface, layers } => {
            let mut result = color(snapshot, surface);
            for layer in layers {
                result = color(snapshot, layer).composite_over(result);
            }
            result
        }
    }
}

/// 计算并追加一条检查：前景按 alpha 叠在背景上，再与背景计算 WCAG 对比度。
fn push_check(
    checks: &mut Vec<ContrastCheck>,
    context: &Context<'_>,
    category: ContrastCategory,
    foreground: &'static str,
    background: ContrastBackground,
) {
    // 自定义清单缺少矩阵角色时跳过该检查，避免从快照取出未 demand 的角色而 panic。
    if !roles_available(context.inventory, foreground, &background) {
        return;
    }
    let background_color = resolve_background(&background, context.snapshot);
    let foreground_color = color(context.snapshot, foreground).composite_over(background_color);
    let ratio = foreground_color.contrast_ratio(background_color);
    let required = match category {
        ContrastCategory::Border
        | ContrastCategory::FocusRing
        | ContrastCategory::SelectionHighlight => Some(context.thresholds.graphics()),
        ContrastCategory::DisabledText => context.thresholds.disabled_text(),
        ContrastCategory::Text
        | ContrastCategory::Emphasis
        | ContrastCategory::StateText
        | ContrastCategory::FilledText
        | ContrastCategory::SelectionText => Some(context.thresholds.text()),
    };
    let status = match required {
        None => ContrastStatus::Exempt,
        Some(limit) if ratio + THRESHOLD_EPSILON >= limit => ContrastStatus::Pass,
        Some(_) => ContrastStatus::Fail,
    };
    checks.push(ContrastCheck {
        profile: context.profile,
        category,
        foreground,
        background,
        foreground_color,
        background_color,
        ratio,
        required,
        status,
    });
}
