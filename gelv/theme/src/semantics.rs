//! 主题语义规则检查：复合角色引用的语义角色配对与层数要求。
//!
//! 本模块在 `TokenStore::prepare` 成功之后运行，只验收文档规定、类型层无法表达的主题语义：
//!
//! - `elevation.flat / raised / overlay / modal` 的 `surface` 必须按等级分别引用 `color.bg.canvas`、
//!   `color.bg.raised`、`color.bg.overlay`、`color.bg.modal`；
//! - `border` 若存在必须引用 `color.border.*` 角色（`border` 保持可选：允许 flat 带边框，也不强制
//!   non-flat 必须带边框）；
//! - `shadow[].color` 必须是已登记的 `color.*` 角色引用（`color.shadow.*` 优先，也允许现有颜色语义角色）；
//! - `flat` 的阴影层数必须为 0，`raised / overlay / modal` 至少 2 层（接触层 + 环境层）；
//! - `type.*` 的 `font_family` 必须引用 `font.*` 字体角色（运行时已保证它解析为 `FontStack`）。
//!
//! 这里的引用目标检查只读取合并后的原始条目、沿顶层引用追到复合原始值以查看字段里引用的角色 key；
//! 引用的合法性、成环与类型错误仍由 `TokenStore` 判定，本模块不会重复报告它们。

use std::collections::BTreeMap;
use std::fmt;

use gelv_token::{Elevation, RawValue, ThemeSnapshot, Token};

use crate::raw::RawTheme;
use crate::role::{RoleFamily, RoleInventory, RoleKind};

/// 四个抬升等级的语义规则：`(角色 key, 必须配对的 surface 角色, 最少阴影层数)`。
const ELEVATION_RULES: [(&str, &str, usize); 4] = [
    ("elevation.flat", "color.bg.canvas", 0),
    ("elevation.raised", "color.bg.raised", 2),
    ("elevation.overlay", "color.bg.overlay", 2),
    ("elevation.modal", "color.bg.modal", 2),
];

/// 语义规则的分类。
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum SemanticRule {
    /// `elevation.*.surface` 必须按等级引用配对表面角色。
    ElevationSurfacePairing,
    /// `elevation.*.border` 若存在必须引用 `color.border.*` 角色。
    ElevationBorderRole,
    /// `elevation.*.shadow[].color` 必须是已登记的 `color.*` 角色引用。
    ShadowColorRole,
    /// `elevation.flat` 不得有阴影层。
    FlatShadowLayers,
    /// `raised / overlay / modal` 至少需要两层阴影。
    MinimumShadowLayers,
    /// `type.*.font_family` 必须引用 `font.*` 字体角色。
    FontFamilyRole,
}

impl SemanticRule {
    /// 报告与机器消费使用的稳定小写名称。
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::ElevationSurfacePairing => "elevation-surface-pairing",
            Self::ElevationBorderRole => "elevation-border-role",
            Self::ShadowColorRole => "shadow-color-role",
            Self::FlatShadowLayers => "flat-shadow-layers",
            Self::MinimumShadowLayers => "minimum-shadow-layers",
            Self::FontFamilyRole => "font-family-role",
        }
    }
}

impl fmt::Display for SemanticRule {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.name())
    }
}

/// 一条语义规则问题：角色 key、出错字段路径、规则分类与说明。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SemanticIssue {
    /// 出错的角色 key，例如 `elevation.raised`、`type.body`。
    pub key: &'static str,
    /// 复合值里的字段路径，例如 `surface`、`shadow[0].color`、`font_family`。
    pub path: String,
    /// 违反的规则分类。
    pub rule: SemanticRule,
    /// 可读的说明，包含期望值与实际引用的角色 key。
    pub detail: String,
}

impl fmt::Display for SemanticIssue {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            formatter,
            "[{0}] `{1}` 的 `{2}`：{3}",
            self.rule, self.key, self.path, self.detail
        )
    }
}

/// 语义规则检查的结构化报告。
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SemanticsReport {
    // 实际评估过的规则次数（含通过项）。
    checked: usize,
    // 发现的问题，按 (key, 字段路径, 规则) 排序。
    issues: Vec<SemanticIssue>,
}

impl SemanticsReport {
    /// 评估过的规则次数（含通过项）。
    #[must_use]
    pub fn checked(&self) -> usize {
        self.checked
    }

    /// 全部问题。
    #[must_use]
    pub fn issues(&self) -> &[SemanticIssue] {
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

impl fmt::Display for SemanticsReport {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.issues.is_empty() {
            return write!(formatter, "语义检查通过（评估 {} 项规则）", self.checked);
        }
        write!(
            formatter,
            "语义检查失败（评估 {} 项规则，{} 项问题）",
            self.checked,
            self.issues.len()
        )?;
        for issue in &self.issues {
            write!(formatter, "\n  - {issue}")?;
        }
        Ok(())
    }
}

impl std::error::Error for SemanticsReport {}

/// 检查一个已预热 profile 的语义规则。
///
/// 只评估当前清单里存在的标准语义角色，因此自定义清单不会因为缺少矩阵外角色而 panic。
pub(crate) fn check_semantics(
    raw: &RawTheme,
    inventory: &RoleInventory,
    snapshot: &ThemeSnapshot,
) -> SemanticsReport {
    let mut checked = 0;
    let mut issues = Vec::new();
    check_elevations(raw, inventory, snapshot, &mut checked, &mut issues);
    check_font_families(raw, inventory, &mut checked, &mut issues);
    issues.sort_by(|left, right| {
        (left.key, left.path.as_str(), left.rule).cmp(&(right.key, right.path.as_str(), right.rule))
    });
    SemanticsReport { checked, issues }
}

/// 检查四个抬升等级：surface 配对、border 角色、阴影颜色角色与阴影层数。
fn check_elevations(
    raw: &RawTheme,
    inventory: &RoleInventory,
    snapshot: &ThemeSnapshot,
    checked: &mut usize,
    issues: &mut Vec<SemanticIssue>,
) {
    for (key, expected_surface, minimum_layers) in ELEVATION_RULES {
        let Some(role) = inventory.get(key) else {
            continue;
        };
        if role.kind() != RoleKind::Elevation {
            continue;
        }
        let Some(entry) = raw.entries.get(key) else {
            continue;
        };
        // 阴影层数以已预热的类型化值为准。
        let elevation = snapshot.get(Token::<Elevation>::new(key));
        let layer_count = elevation.shadow.len();
        *checked += 1;
        if minimum_layers == 0 {
            if layer_count != 0 {
                issues.push(issue(
                    key,
                    "shadow",
                    SemanticRule::FlatShadowLayers,
                    format!("flat 不得有阴影层，实际有 {layer_count} 层"),
                ));
            }
        } else if layer_count < minimum_layers {
            issues.push(issue(
                key,
                "shadow",
                SemanticRule::MinimumShadowLayers,
                format!(
                    "该等级至少需要 {minimum_layers} 层阴影（接触层 + 环境层），实际有 {layer_count} 层"
                ),
            ));
        }
        // 查看复合原始值里的字段引用目标；TokenStore 已成功预热，顶层引用链必定终止，
        // 这里只沿引用找到复合值本身，不重新判定引用合法性。
        let Some(resolved) = resolve_raw(raw, &entry.value) else {
            continue;
        };
        let Some(fields) = typed_fields(resolved) else {
            continue;
        };
        // surface 必须按等级配对。
        if let Some(RawValue::Ref(target)) = fields.get("surface") {
            *checked += 1;
            if target != expected_surface {
                issues.push(issue(
                    key,
                    "surface",
                    SemanticRule::ElevationSurfacePairing,
                    format!(
                        "surface 必须与等级配对：应引用 `{expected_surface}`，实际引用了 `{target}`"
                    ),
                ));
            }
        }
        // border 可选；存在时必须是 color.border.* 角色。
        if let Some(RawValue::Ref(target)) = fields.get("border") {
            *checked += 1;
            let is_border_role = inventory.get(target).is_some_and(|role| {
                role.kind() == RoleKind::Color && target.starts_with("color.border.")
            });
            if !is_border_role {
                issues.push(issue(
                    key,
                    "border",
                    SemanticRule::ElevationBorderRole,
                    format!("border 若存在必须引用 `color.border.*` 角色，实际引用了 `{target}`"),
                ));
            }
        }
        // 每个阴影层的颜色都必须引用已登记的 color.* 角色。
        let Some(RawValue::List(items)) = fields
            .get("shadow")
            .and_then(|value| resolve_raw(raw, value))
        else {
            continue;
        };
        for (index, item) in items.iter().enumerate() {
            let Some(layer) = resolve_raw(raw, item).and_then(typed_fields) else {
                continue;
            };
            let Some(RawValue::Ref(target)) = layer.get("color") else {
                continue;
            };
            *checked += 1;
            let is_color_role = inventory
                .get(target)
                .is_some_and(|role| role.kind() == RoleKind::Color);
            if !is_color_role {
                issues.push(issue(
                    key,
                    format!("shadow[{index}].color"),
                    SemanticRule::ShadowColorRole,
                    format!(
                        "shadow[{index}].color 必须是已登记的 `color.*` 角色引用，实际引用了 `{target}`"
                    ),
                ));
            }
        }
    }
}

/// 检查所有排版角色的 `font_family` 都引用 `font.*` 字体角色。
fn check_font_families(
    raw: &RawTheme,
    inventory: &RoleInventory,
    checked: &mut usize,
    issues: &mut Vec<SemanticIssue>,
) {
    for role in inventory.in_family(RoleFamily::Type) {
        let key = role.key();
        let Some(entry) = raw.entries.get(key) else {
            continue;
        };
        let Some(resolved) = resolve_raw(raw, &entry.value) else {
            continue;
        };
        let Some(fields) = typed_fields(resolved) else {
            continue;
        };
        let Some(RawValue::Ref(target)) = fields.get("font_family") else {
            continue;
        };
        *checked += 1;
        let is_font_role = inventory
            .get(target)
            .is_some_and(|role| role.family() == RoleFamily::Font);
        if !is_font_role {
            issues.push(issue(
                key,
                "font_family",
                SemanticRule::FontFamilyRole,
                format!("font_family 必须引用 `font.*` 字体角色，实际引用了 `{target}`"),
            ));
        }
    }
}

/// 构造一条语义问题。
fn issue(
    key: &'static str,
    path: impl Into<String>,
    rule: SemanticRule,
    detail: String,
) -> SemanticIssue {
    SemanticIssue {
        key,
        path: path.into(),
        rule,
        detail,
    }
}

/// 沿顶层与列表项引用追到最终的非引用原始值。
///
/// 只在 `TokenStore` 预热成功后调用；找不到目标或超过上界时返回 `None` 并跳过该检查，
/// 不会在这里重复报告缺失或成环。
fn resolve_raw<'a>(raw: &'a RawTheme, value: &'a RawValue) -> Option<&'a RawValue> {
    let mut current = value;
    for _ in 0..=raw.entries.len() {
        match current {
            RawValue::Ref(target) => current = &raw.entries.get(target)?.value,
            other => return Some(other),
        }
    }
    None
}

/// 取出带类型复合值的字段表；不是复合值时返回 `None`。
fn typed_fields(value: &RawValue) -> Option<&BTreeMap<String, RawValue>> {
    match value {
        RawValue::Typed { fields, .. } => Some(fields),
        _ => None,
    }
}
