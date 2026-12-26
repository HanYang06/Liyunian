//! 必需语义角色清单：文档要求的 token 族、角色 key、值种类与声明作用域。
//!
//! 清单是主题验收的唯一角色来源：四个 profile 必须一一对应地声明这些角色，任何落在语义族命名空间
//! （`color`、`space`、`size`、`radius`、`border`、`opacity`、`motion`、`layer`、`layout`、`font`、`type`、
//! `elevation`）里却不在清单中的 key 都会被当作未登记角色报错——角色改名后的残留多半就长这样。
//! 调色板等主题实现用的原料不属于语义角色，必须放在其它命名空间（例如 `palette.*`）。
//!
//! 清单对应的设计依据：
//! - `color-surfaces.md` §3：42 个 `color.*` 角色（与 theme-color lane 对齐；token key 只允许小写，
//!   所以文档里的 `onAccent` / `ringOffset` 落成 `onaccent` / `ringoffset`）；
//! - `theme-metrics.md` §5：`space.*`、`size.*`、`radius.*`、`border.1..3`、`opacity.*`；
//! - `motion.md` §2：`motion.duration.*` 与 `motion.easing.*`；
//! - `overlays.md` §3.1：`layer.*`；
//! - `layout-responsive.md` §8.2：`layout.breakpoint.*`；
//! - `typography.md` §2.1、§3：`font.*` 字体角色与 `type.*` 排版角色（`type.bodyStrong` 落成 `type.bodystrong`）；
//! - `elevation.md` §2：`elevation.flat`、`elevation.raised`、`elevation.overlay`、`elevation.modal`。
//!
//! `border.hairline` 是渲染适配层按 1 物理像素解释的保留语义，不写进 KV；清单把它列为禁止键。

use std::collections::BTreeSet;
use std::fmt;

use gelv_token::is_valid_key;

use crate::profile::ThemeProfile;
use crate::raw::RawTheme;

/// 角色所属的 token 族；同时决定该族语义 key 的首段。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RoleFamily {
    /// 颜色语义角色（`color.*`）。
    Color,
    /// 间距刻度（`space.*`）。
    Space,
    /// 控件、图标、命中区尺寸（`size.*`）。
    Size,
    /// 圆角刻度（`radius.*`）。
    Radius,
    /// 线宽（`border.*`）。
    Border,
    /// 命名透明度（`opacity.*`）。
    Opacity,
    /// 动效时长与缓动（`motion.*`）。
    Motion,
    /// 浮层层级（`layer.*`）。
    Layer,
    /// 响应式断点（`layout.*`）。
    Layout,
    /// 字体角色（`font.*`）。
    Font,
    /// 排版角色（`type.*`）。
    Type,
    /// 抬升角色（`elevation.*`）。
    Elevation,
}

impl RoleFamily {
    /// 全部十二个族，按清单顺序。
    pub const ALL: [Self; 12] = [
        Self::Color,
        Self::Space,
        Self::Size,
        Self::Radius,
        Self::Border,
        Self::Opacity,
        Self::Motion,
        Self::Layer,
        Self::Layout,
        Self::Font,
        Self::Type,
        Self::Elevation,
    ];

    /// 族名；同时是导出清单里的 `family` 字段与该族 token key 的首段。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Color => "color",
            Self::Space => "space",
            Self::Size => "size",
            Self::Radius => "radius",
            Self::Border => "border",
            Self::Opacity => "opacity",
            Self::Motion => "motion",
            Self::Layer => "layer",
            Self::Layout => "layout",
            Self::Font => "font",
            Self::Type => "type",
            Self::Elevation => "elevation",
        }
    }

    /// 该族 token key 的首段，也是语义命名空间的判定依据。
    #[must_use]
    pub const fn root(self) -> &'static str {
        self.name()
    }

    /// 按 key 首段查找语义族；调色板等非语义命名空间返回 `None`。
    #[must_use]
    pub fn from_root(root: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|family| family.root() == root)
    }
}

/// 角色的值种类，决定类型化 demand 与清单导出表示。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RoleKind {
    /// sRGB 颜色（`gelv_token::Color`）。
    Color,
    /// `dp` 长度（`gelv_token::Length`）。
    Length,
    /// 数字（`gelv_token::Number`）。
    Number,
    /// 毫秒时长（`gelv_token::Duration`）。
    Duration,
    /// cubic-bezier 曲线（`gelv_token::Easing`）。
    Easing,
    /// 单一字体族名（`gelv_token::FontFamily`）。
    FontFamily,
    /// 有序字体回退链（`gelv_token::FontStack`，复合值）。
    FontStack,
    /// 排版角色 `TextStyle`（复合值）。
    TextStyle,
    /// 抬升角色（`gelv_token::Elevation`：阴影层列表 + surface/border 配对，复合值）。
    Elevation,
}

impl RoleKind {
    /// 诊断与导出里的类型名。
    #[must_use]
    pub const fn type_name(self) -> &'static str {
        match self {
            Self::Color => "Color",
            Self::Length => "Length",
            Self::Number => "Number",
            Self::Duration => "Duration",
            Self::Easing => "Easing",
            Self::FontFamily => "FontFamily",
            Self::FontStack => "FontStack",
            Self::TextStyle => "TextStyle",
            Self::Elevation => "Elevation",
        }
    }

    /// `gelv-token` 当前是否已有该种类的转换器。
    ///
    /// M1.5 起 `FontStack`、`TextStyle`、`Elevation` 也进入了 `gelv-token`，标准清单里的 106 个角色
    /// 全部可以类型化预热并导出；这个判定保留给以后新增、尚未有转换器的种类。
    #[must_use]
    pub const fn has_converter(self) -> bool {
        matches!(
            self,
            Self::Color
                | Self::Length
                | Self::Number
                | Self::Duration
                | Self::Easing
                | Self::FontFamily
                | Self::FontStack
                | Self::TextStyle
                | Self::Elevation
        )
    }
}

/// 角色必须由哪一层主题声明。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum RoleScope {
    /// 每个 profile 源都必须各自声明（配色角色）；不允许依赖 base 或别的 profile。
    Profile,
    /// base 或任一 profile 声明即可；profile 可以覆盖。
    Shared,
}

/// 一个必需语义角色的描述：key、族、值种类与声明作用域。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Role {
    // 规范 token key，全小写段，编译期常量。
    key: &'static str,
    // 所属 token 族。
    family: RoleFamily,
    // 值种类，决定 demand 类型与导出方式。
    kind: RoleKind,
    // 声明作用域（每 profile 必填或共享）。
    scope: RoleScope,
}

impl Role {
    /// 构造一个角色描述。
    ///
    /// key 必须符合 token key 语法、首段与 `family` 一致且不与已有角色重复；这些约束由
    /// [`RoleInventory::try_with_extra`] 在加入清单时校验。
    #[must_use]
    pub const fn new(
        key: &'static str,
        family: RoleFamily,
        kind: RoleKind,
        scope: RoleScope,
    ) -> Self {
        Self {
            key,
            family,
            kind,
            scope,
        }
    }

    /// 规范 token key。
    #[must_use]
    pub const fn key(self) -> &'static str {
        self.key
    }

    /// 所属 token 族。
    #[must_use]
    pub const fn family(self) -> RoleFamily {
        self.family
    }

    /// 值种类。
    #[must_use]
    pub const fn kind(self) -> RoleKind {
        self.kind
    }

    /// 声明作用域。
    #[must_use]
    pub const fn scope(self) -> RoleScope {
        self.scope
    }
}

/// 配色角色的简写构造：颜色族、颜色种类、必须每个 profile 声明。
const fn color(key: &'static str) -> Role {
    Role::new(key, RoleFamily::Color, RoleKind::Color, RoleScope::Profile)
}

/// 共享长度角色的简写构造。
const fn length(key: &'static str, family: RoleFamily) -> Role {
    Role::new(key, family, RoleKind::Length, RoleScope::Shared)
}

/// 共享数字角色的简写构造。
const fn number(key: &'static str, family: RoleFamily) -> Role {
    Role::new(key, family, RoleKind::Number, RoleScope::Shared)
}

/// 共享时长角色的简写构造。
const fn duration(key: &'static str) -> Role {
    Role::new(
        key,
        RoleFamily::Motion,
        RoleKind::Duration,
        RoleScope::Shared,
    )
}

/// 共享缓动角色的简写构造。
const fn easing(key: &'static str) -> Role {
    Role::new(key, RoleFamily::Motion, RoleKind::Easing, RoleScope::Shared)
}

/// 尚未有转换器的复合角色简写构造。
const fn composite(key: &'static str, family: RoleFamily, kind: RoleKind) -> Role {
    Role::new(key, family, kind, RoleScope::Shared)
}

/// 标准清单的完整角色表；改角色名、加角色都只改这一处，测试会校核各族内容。
const STANDARD_ROLES: &[Role] = &[
    // ---- 颜色：背景与表面（8）----
    color("color.bg.canvas"),
    color("color.bg.surface"),
    color("color.bg.subtle"),
    color("color.bg.raised"),
    color("color.bg.overlay"),
    color("color.bg.modal"),
    color("color.bg.scrim"),
    color("color.bg.disabled"),
    // ---- 颜色：文字（7）----
    color("color.text.primary"),
    color("color.text.secondary"),
    color("color.text.muted"),
    color("color.text.disabled"),
    color("color.text.inverse"),
    color("color.text.onaccent"),
    color("color.text.danger"),
    // ---- 颜色：边框（3）----
    color("color.border.subtle"),
    color("color.border.default"),
    color("color.border.strong"),
    // ---- 颜色：焦点（2）----
    color("color.focus.ring"),
    color("color.focus.ringoffset"),
    // ---- 颜色：强调（4）----
    color("color.accent.default"),
    color("color.accent.hover"),
    color("color.accent.pressed"),
    color("color.accent.onaccent"),
    // ---- 颜色：危险（4）----
    color("color.danger.default"),
    color("color.danger.hover"),
    color("color.danger.pressed"),
    color("color.danger.on"),
    // ---- 颜色：警告、成功、信息（各 2）----
    color("color.warning.default"),
    color("color.warning.on"),
    color("color.success.default"),
    color("color.success.on"),
    color("color.info.default"),
    color("color.info.on"),
    // ---- 颜色：文本选区（2）----
    color("color.selection.background"),
    color("color.selection.text"),
    // ---- 颜色：状态层覆盖色（4）----
    color("color.state.hover"),
    color("color.state.pressed"),
    color("color.state.selected"),
    color("color.state.disabled"),
    // ---- 颜色：阴影（2）----
    color("color.shadow.contact"),
    color("color.shadow.ambient"),
    // ---- 间距刻度（11）----
    length("space.0", RoleFamily::Space),
    length("space.1", RoleFamily::Space),
    length("space.2", RoleFamily::Space),
    length("space.3", RoleFamily::Space),
    length("space.4", RoleFamily::Space),
    length("space.5", RoleFamily::Space),
    length("space.6", RoleFamily::Space),
    length("space.7", RoleFamily::Space),
    length("space.8", RoleFamily::Space),
    length("space.9", RoleFamily::Space),
    length("space.10", RoleFamily::Space),
    // ---- 控件、图标与命中区尺寸（7）----
    length("size.control.sm", RoleFamily::Size),
    length("size.control.md", RoleFamily::Size),
    length("size.control.lg", RoleFamily::Size),
    length("size.icon.sm", RoleFamily::Size),
    length("size.icon.md", RoleFamily::Size),
    length("size.icon.lg", RoleFamily::Size),
    length("size.hit.min", RoleFamily::Size),
    // ---- 圆角刻度（7）----
    length("radius.1", RoleFamily::Radius),
    length("radius.2", RoleFamily::Radius),
    length("radius.3", RoleFamily::Radius),
    length("radius.4", RoleFamily::Radius),
    length("radius.5", RoleFamily::Radius),
    length("radius.6", RoleFamily::Radius),
    length("radius.full", RoleFamily::Radius),
    // ---- 线宽（3）；border.hairline 不进 KV ----
    length("border.1", RoleFamily::Border),
    length("border.2", RoleFamily::Border),
    length("border.3", RoleFamily::Border),
    // ---- 命名透明度（7）----
    number("opacity.0", RoleFamily::Opacity),
    number("opacity.1", RoleFamily::Opacity),
    number("opacity.2", RoleFamily::Opacity),
    number("opacity.3", RoleFamily::Opacity),
    number("opacity.4", RoleFamily::Opacity),
    number("opacity.5", RoleFamily::Opacity),
    number("opacity.6", RoleFamily::Opacity),
    // ---- 动效时长（5）----
    duration("motion.duration.instant"),
    duration("motion.duration.fast"),
    duration("motion.duration.normal"),
    duration("motion.duration.slow"),
    duration("motion.duration.deliberate"),
    // ---- 动效缓动（4）----
    easing("motion.easing.standard"),
    easing("motion.easing.enter"),
    easing("motion.easing.exit"),
    easing("motion.easing.linear"),
    // ---- 浮层层级（4）----
    number("layer.base", RoleFamily::Layer),
    number("layer.popover", RoleFamily::Layer),
    number("layer.modal", RoleFamily::Layer),
    number("layer.toast", RoleFamily::Layer),
    // ---- 响应式断点（2）----
    length("layout.breakpoint.compact", RoleFamily::Layout),
    length("layout.breakpoint.expanded", RoleFamily::Layout),
    // ---- 字体角色（3）：FontStack 有序字体族回退链 ----
    composite("font.ui", RoleFamily::Font, RoleKind::FontStack),
    composite("font.mono", RoleFamily::Font, RoleKind::FontStack),
    composite("font.emoji", RoleFamily::Font, RoleKind::FontStack),
    // ---- 排版角色（7）：TextStyle 复合值 ----
    composite("type.heading", RoleFamily::Type, RoleKind::TextStyle),
    composite("type.title", RoleFamily::Type, RoleKind::TextStyle),
    composite("type.body", RoleFamily::Type, RoleKind::TextStyle),
    composite("type.bodystrong", RoleFamily::Type, RoleKind::TextStyle),
    composite("type.label", RoleFamily::Type, RoleKind::TextStyle),
    composite("type.caption", RoleFamily::Type, RoleKind::TextStyle),
    composite("type.code", RoleFamily::Type, RoleKind::TextStyle),
    // ---- 抬升角色（4）：Elevation 复合值，阴影层 + surface/border 配对 ----
    composite("elevation.flat", RoleFamily::Elevation, RoleKind::Elevation),
    composite(
        "elevation.raised",
        RoleFamily::Elevation,
        RoleKind::Elevation,
    ),
    composite(
        "elevation.overlay",
        RoleFamily::Elevation,
        RoleKind::Elevation,
    ),
    composite(
        "elevation.modal",
        RoleFamily::Elevation,
        RoleKind::Elevation,
    ),
];

/// 不得出现在 KV 里的保留键及其原因。
const FORBIDDEN_KEYS: &[(&str, &str)] = &[(
    "border.hairline",
    "border.hairline 是渲染适配层按 1 物理像素解释的保留语义，不写进 KV",
)];

/// 向清单追加角色时发现的错误。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoleInventoryError {
    /// 角色 key 不符合 token key 语法（只允许小写字母、数字与句点）。
    InvalidKey {
        /// 出错的角色 key。
        key: &'static str,
    },
    /// 角色 key 的首段与所属族不一致。
    FamilyMismatch {
        /// 出错的角色 key。
        key: &'static str,
        /// 期望的族。
        family: RoleFamily,
    },
    /// 角色 key 已在清单里。
    DuplicateKey {
        /// 重复的角色 key。
        key: &'static str,
    },
}

impl fmt::Display for RoleInventoryError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidKey { key } => {
                write!(formatter, "role key `{key}` is not a valid token key")
            }
            Self::FamilyMismatch { key, family } => write!(
                formatter,
                "role key `{key}` does not start with family root `{}`",
                family.root()
            ),
            Self::DuplicateKey { key } => {
                write!(formatter, "role `{key}` is already in the inventory")
            }
        }
    }
}

impl std::error::Error for RoleInventoryError {}

/// 必需语义角色清单。
///
/// [`RoleInventory::standard`] 返回设计文档规定的完整清单；`try_with_extra` 可以在文档登记后
/// 追加角色（例如后续新增的语义角色）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RoleInventory {
    // 按 family 分组、保持声明顺序的角色列表。
    roles: Vec<Role>,
}

impl RoleInventory {
    /// 设计文档要求的完整清单。
    #[must_use]
    pub fn standard() -> Self {
        Self {
            roles: STANDARD_ROLES.to_vec(),
        }
    }

    /// 全部角色的切片，顺序与清单一致。
    #[must_use]
    pub fn roles(&self) -> &[Role] {
        &self.roles
    }

    /// 按清单顺序遍历角色。
    pub fn iter(&self) -> impl Iterator<Item = &Role> {
        self.roles.iter()
    }

    /// 角色总数。
    #[must_use]
    pub fn len(&self) -> usize {
        self.roles.len()
    }

    /// 清单是否为空。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.roles.is_empty()
    }

    /// 按 key 查找角色。
    #[must_use]
    pub fn get(&self, key: &str) -> Option<&Role> {
        self.roles.iter().find(|role| role.key == key)
    }

    /// 按族过滤角色。
    pub fn in_family(&self, family: RoleFamily) -> impl Iterator<Item = &Role> {
        self.roles.iter().filter(move |role| role.family == family)
    }

    /// 追加一个清单外的角色，返回扩展后的清单。
    ///
    /// 新角色必须先在对应设计文档里登记；这里只做代码层的一致性校验。
    ///
    /// # Errors
    ///
    /// key 不符合 token key 语法、首段与 `family` 不一致，或与已有角色重复时返回
    /// [`RoleInventoryError`]。
    pub fn try_with_extra(mut self, role: Role) -> Result<Self, RoleInventoryError> {
        if !is_valid_key(role.key) {
            return Err(RoleInventoryError::InvalidKey { key: role.key });
        }
        let root_matches = role
            .key
            .split('.')
            .next()
            .is_some_and(|root| root == role.family.root());
        if !root_matches {
            return Err(RoleInventoryError::FamilyMismatch {
                key: role.key,
                family: role.family,
            });
        }
        if self.get(role.key).is_some() {
            return Err(RoleInventoryError::DuplicateKey { key: role.key });
        }
        self.roles.push(role);
        Ok(self)
    }
}

/// 角色检查发现的问题。
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum RoleIssue {
    /// 合并 base 与 profile 后，必需角色仍然没有值。
    Missing {
        /// 正在准备的 profile。
        profile: ThemeProfile,
        /// 缺失的角色 key。
        key: &'static str,
        /// 该角色的声明作用域。
        scope: RoleScope,
    },
    /// profile 作用域的角色没有在该 profile 自己的源里声明（即使 base 给了值也不行）。
    NotDeclaredInProfile {
        /// 正在准备的 profile。
        profile: ThemeProfile,
        /// 没有在 profile 源里声明的角色 key。
        key: &'static str,
    },
    /// 某份源在语义族命名空间里声明了清单没有的 key；多半是角色改名残留或未登记角色。
    UnknownRole {
        /// 声明该 key 的源标识。
        source: String,
        /// 该源对应的 profile；base 源为 `None`。
        profile: Option<ThemeProfile>,
        /// 未登记的 key。
        key: String,
        /// key 首段对应的语义族。
        family: RoleFamily,
    },
    /// KV 里出现了被保留、不得写入的键。
    ForbiddenKey {
        /// 声明该 key 的源标识。
        source: String,
        /// 该源对应的 profile；base 源为 `None`。
        profile: Option<ThemeProfile>,
        /// 被禁止的 key。
        key: String,
        /// 为什么不能写进 KV。
        reason: &'static str,
    },
}

impl RoleIssue {
    /// 诊断排序用的稳定键：先按角色 key，再按问题种类与来源。
    fn sort_key(&self) -> (String, u8, String) {
        match self {
            Self::Missing { key, .. } => ((*key).to_owned(), 0, String::new()),
            Self::NotDeclaredInProfile { key, .. } => ((*key).to_owned(), 1, String::new()),
            Self::UnknownRole {
                source,
                profile,
                key,
                ..
            } => (key.clone(), 2, format!("{profile:?}/{source}")),
            Self::ForbiddenKey {
                source,
                profile,
                key,
                ..
            } => (key.clone(), 3, format!("{profile:?}/{source}")),
        }
    }
}

impl fmt::Display for RoleIssue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Missing {
                profile,
                key,
                scope,
            } => match scope {
                RoleScope::Profile => write!(
                    formatter,
                    "[{profile}] 必需配色角色 `{key}` 在 base 与 profile 合并后仍缺失"
                ),
                RoleScope::Shared => {
                    write!(
                        formatter,
                        "[{profile}] 必需共享角色 `{key}` 在 base 与 profile 合并后缺失"
                    )
                }
            },
            Self::NotDeclaredInProfile { profile, key } => write!(
                formatter,
                "[{profile}] 配色角色 `{key}` 没有在 profile 源里声明（每个 profile 必须各自完整声明全部颜色角色）"
            ),
            Self::UnknownRole {
                source,
                profile,
                key,
                family,
            } => write!(
                formatter,
                "[{}] 角色 `{key}` 不在 `{}` 族清单里（未登记角色，或角色改名后的残留）；调色板等原料请放在非语义命名空间（如 `palette.*`）",
                display_source(*profile, source),
                family.name()
            ),
            Self::ForbiddenKey {
                source,
                profile,
                key,
                reason,
            } => write!(
                formatter,
                "[{}] 键 `{key}` 不得写进 KV：{reason}",
                display_source(*profile, source)
            ),
        }
    }
}

/// 诊断里展示来源：profile 源显示成 `profile:<名称>`，共享源（base 或额外共享源）显示成 `shared:<源标识>`。
fn display_source(profile: Option<ThemeProfile>, source: &str) -> String {
    match profile {
        Some(profile) => format!("profile:{profile}"),
        None => format!("shared:{source}"),
    }
}

/// 角色清单检查的结构化报告。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct RoleReport {
    // 全部问题，已按 key 排序。
    issues: Vec<RoleIssue>,
}

impl RoleReport {
    /// 用一组问题构造报告。
    #[must_use]
    pub fn new(mut issues: Vec<RoleIssue>) -> Self {
        issues.sort_by_key(RoleIssue::sort_key);
        Self { issues }
    }

    /// 全部问题。
    #[must_use]
    pub fn issues(&self) -> &[RoleIssue] {
        &self.issues
    }

    /// 没有任何问题。
    #[must_use]
    pub fn is_ok(&self) -> bool {
        self.issues.is_empty()
    }

    /// 问题数量。
    #[must_use]
    pub fn len(&self) -> usize {
        self.issues.len()
    }

    /// 是否没有问题。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.issues.is_empty()
    }
}

impl fmt::Display for RoleReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "角色检查失败（{} 项）", self.issues.len())?;
        for issue in &self.issues {
            write!(formatter, "\n  - {issue}")?;
        }
        Ok(())
    }
}

impl std::error::Error for RoleReport {}

/// 收集某一份源里的未登记角色与保留键问题。
fn collect_source_issues(
    source: &str,
    source_profile: Option<ThemeProfile>,
    declared: &BTreeSet<String>,
    inventory: &RoleInventory,
    issues: &mut Vec<RoleIssue>,
) {
    for key in declared {
        if let Some((_, reason)) = FORBIDDEN_KEYS
            .iter()
            .find(|(forbidden, _)| forbidden == key)
        {
            issues.push(RoleIssue::ForbiddenKey {
                source: source.to_owned(),
                profile: source_profile,
                key: key.clone(),
                reason,
            });
            continue;
        }
        if inventory.get(key).is_some() {
            continue;
        }
        let root = key.split('.').next().unwrap_or_default();
        if let Some(family) = RoleFamily::from_root(root) {
            issues.push(RoleIssue::UnknownRole {
                source: source.to_owned(),
                profile: source_profile,
                key: key.clone(),
                family,
            });
        }
    }
}

/// 检查一个 profile 的角色清单：存在性、profile 一一对应、未登记角色与保留键。
pub(crate) fn check_roles(
    raw: &RawTheme,
    inventory: &RoleInventory,
    profile: ThemeProfile,
) -> RoleReport {
    let mut issues = Vec::new();
    // 先检查未登记角色与保留键：角色改名后的旧名字、或误把调色板放进语义命名空间，都在这里暴露。
    // 共享源（base 与额外共享源）的 profile 记为 None，profile 源记为当前 profile。
    for (source, declared) in &raw.shared_declared {
        collect_source_issues(source, None, declared, inventory, &mut issues);
    }
    collect_source_issues(
        &raw.profile_id,
        Some(profile),
        &raw.profile_declared,
        inventory,
        &mut issues,
    );
    // 再按清单逐个角色检查：合并后必须存在；配色角色还必须在 profile 源里各自声明。
    for role in inventory.iter() {
        let present = raw.entries.contains_key(role.key);
        let declared_in_profile = raw.profile_declared.contains(role.key);
        match role.scope {
            RoleScope::Profile if present && !declared_in_profile => {
                issues.push(RoleIssue::NotDeclaredInProfile {
                    profile,
                    key: role.key,
                });
            }
            _ if !present => {
                issues.push(RoleIssue::Missing {
                    profile,
                    key: role.key,
                    scope: role.scope,
                });
            }
            _ => {}
        }
    }
    RoleReport::new(issues)
}
