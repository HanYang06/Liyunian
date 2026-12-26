//! Token 值清单导出：供陈列室与擂台使用的稳定、机器可读格式。
//!
//! 清单只导出必需语义角色的值（原始调色板、混合结果等原料不导出），值全部来自已预热的
//! `ThemeSnapshot`，不从原始条目绕过转换。
//!
//! JSON 结构（`schema_version: 1`，字段名与顺序稳定）：
//!
//! ```json
//! {
//!   "schema": "gelv.theme.manifest",
//!   "schema_version": 1,
//!   "profile": "light",
//!   "color_mode": "light",
//!   "contrast": "normal",
//!   "complete": true,
//!   "tokens": [
//!     { "key": "color.bg.canvas", "family": "color", "value": { "type": "color", "hex": "#f2f0ebff" } },
//!     { "key": "elevation.raised", "family": "elevation", "value": {
//!         "type": "elevation",
//!         "shadow": [{ "offset_x": 0.0, "offset_y": 1.0, "blur": 2.0, "spread": 0.0, "color": "#00000026" }],
//!         "surface": "#ffffffff",
//!         "border": "#6c6962ff" } },
//!     { "key": "font.ui", "family": "font", "value": { "type": "font-stack", "families": ["Inter", "sans-serif"] } },
//!     { "key": "type.body", "family": "type", "value": {
//!         "type": "text-style",
//!         "font_family": ["Inter", "sans-serif"],
//!         "font_size": 14.0, "font_weight": 400, "line_height": 22.0, "tracking": 0.0 } }
//!   ],
//!   "pending": []
//! }
//! ```
//!
//! - `tokens` 按 key 字典序排列；颜色统一为小写 `#rrggbbaa`（alpha 永远写出），长度单位 `dp`、
//!   时长单位 `ms`，缓动为 `cubic_bezier: [x1, y1, x2, y2]`。
//! - `value.type` 共九种：`color`、`length`、`number`、`duration`、`easing`、`font-family`、`font-stack`、
//!   `text-style`、`elevation`。M1.5 的复合类型进入 `gelv-token` 后新增后三类，`schema_version` 仍为 1，
//!   因为顶层字段、`tokens` 顺序与 catalog 结构都不变（只新增 `value.type` 变体）。
//! - `pending` 列出没有转换器的角色种类；M1.5 之后标准清单全部角色都有转换器，因此恒为空数组，
//!   字段保留以维持格式稳定；`complete` 为 `true` 当且仅当 `pending` 为空。

use gelv_token::{
    Color, Duration, Easing, Elevation, FontFamily, FontStack, Length, Number, TextStyle,
    ThemeSnapshot, Token,
};
use serde_json::{Map, Value, json};

use crate::contrast::Srgb;
use crate::profile::ThemeProfile;
use crate::role::{Role, RoleFamily, RoleInventory, RoleKind};

/// 清单里的单个阴影层（`ShadowLayer` 的导出形态）。
#[derive(Debug, Clone, PartialEq)]
pub struct ManifestShadowLayer {
    /// 水平偏移，dp，可正可负。
    pub offset_x: f64,
    /// 垂直偏移，dp，可正可负。
    pub offset_y: f64,
    /// 高斯模糊的标准差 sigma，dp。
    pub blur: f64,
    /// 模糊前的扩散（正）或收缩（负），dp。
    pub spread: f64,
    /// 阴影颜色，规范化小写 `#rrggbbaa`。
    pub color: String,
}

impl ManifestShadowLayer {
    /// 导出为 JSON 值：`{ offset_x, offset_y, blur, spread, color }`。
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "offset_x": self.offset_x,
            "offset_y": self.offset_y,
            "blur": self.blur,
            "spread": self.spread,
            "color": self.color,
        })
    }
}

/// 清单里一个已类型化角色的值。
#[derive(Debug, Clone, PartialEq)]
#[non_exhaustive]
pub enum ManifestValue {
    /// 颜色：规范化小写 `#rrggbbaa`。
    Color {
        /// 8 位十六进制颜色。
        hex: String,
    },
    /// 长度：`dp` 数值。
    Length {
        /// 以 `dp` 为单位的数值。
        dp: f64,
    },
    /// 数字。
    Number {
        /// 数值。
        value: f64,
    },
    /// 时长：毫秒数值。
    Duration {
        /// 以 `ms` 为单位的数值。
        ms: f64,
    },
    /// 缓动：cubic-bezier 四个控制参数。
    Easing {
        /// `[x1, y1, x2, y2]`。
        cubic_bezier: [f64; 4],
    },
    /// 单个字体族名。
    FontFamily {
        /// 字体族名。
        name: String,
    },
    /// 有序字体回退链（`FontStack`）。
    FontStack {
        /// 从首选到回退的字体族名列表；顺序就是回退顺序。
        families: Vec<String>,
    },
    /// 排版角色（`TextStyle`）。
    TextStyle {
        /// 解析后的字体回退链（`font_family` 引用的 `FontStack`）。
        font_family: Vec<String>,
        /// 字号，dp，非负。
        font_size: f64,
        /// 字重数值，`1..=1000`。
        font_weight: u16,
        /// 行高，dp，非负。
        line_height: f64,
        /// 字距，dp，可正可负。
        tracking: f64,
    },
    /// 抬升等级配方（`Elevation`）。
    Elevation {
        /// 阴影层列表，按绘制顺序排列（接触层在前、环境层在后）。
        shadow: Vec<ManifestShadowLayer>,
        /// 配对的背景颜色解析后的颜色，规范化小写 `#rrggbbaa`。
        surface: String,
        /// 配对的边界颜色解析后的颜色；`None` 表示该等级没有边界。
        border: Option<String>,
    },
}

impl ManifestValue {
    /// `value.type` 字段的稳定名称。
    #[must_use]
    pub const fn type_name(&self) -> &'static str {
        match self {
            Self::Color { .. } => "color",
            Self::Length { .. } => "length",
            Self::Number { .. } => "number",
            Self::Duration { .. } => "duration",
            Self::Easing { .. } => "easing",
            Self::FontFamily { .. } => "font-family",
            Self::FontStack { .. } => "font-stack",
            Self::TextStyle { .. } => "text-style",
            Self::Elevation { .. } => "elevation",
        }
    }

    /// 导出为 JSON 值。
    #[must_use]
    pub fn to_json(&self) -> Value {
        match self {
            Self::Color { hex } => json!({ "type": "color", "hex": hex }),
            Self::Length { dp } => json!({ "type": "length", "dp": dp }),
            Self::Number { value } => json!({ "type": "number", "value": value }),
            Self::Duration { ms } => json!({ "type": "duration", "ms": ms }),
            Self::Easing { cubic_bezier } => {
                json!({ "type": "easing", "cubic_bezier": cubic_bezier })
            }
            Self::FontFamily { name } => json!({ "type": "font-family", "name": name }),
            Self::FontStack { families } => {
                json!({ "type": "font-stack", "families": families })
            }
            Self::TextStyle {
                font_family,
                font_size,
                font_weight,
                line_height,
                tracking,
            } => json!({
                "type": "text-style",
                "font_family": font_family,
                "font_size": font_size,
                "font_weight": font_weight,
                "line_height": line_height,
                "tracking": tracking,
            }),
            Self::Elevation {
                shadow,
                surface,
                border,
            } => json!({
                "type": "elevation",
                "shadow": shadow
                    .iter()
                    .map(ManifestShadowLayer::to_json)
                    .collect::<Vec<_>>(),
                "surface": surface,
                "border": border,
            }),
        }
    }
}

/// 清单里一个已类型化角色的条目。
#[derive(Debug, Clone, PartialEq)]
pub struct TokenEntry {
    // 角色 key。
    key: &'static str,
    // 所属 token 族。
    family: RoleFamily,
    // 来自已预热快照的转换值。
    value: ManifestValue,
}

impl TokenEntry {
    /// 角色 key。
    #[must_use]
    pub const fn key(&self) -> &'static str {
        self.key
    }

    /// 所属 token 族。
    #[must_use]
    pub const fn family(&self) -> RoleFamily {
        self.family
    }

    /// 转换后的值。
    #[must_use]
    pub const fn value(&self) -> &ManifestValue {
        &self.value
    }

    /// 导出为 JSON 值：`{ "key", "family", "value" }`。
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({
            "key": self.key,
            "family": self.family.name(),
            "value": self.value.to_json(),
        })
    }
}

/// 清单里一个没有转换器的角色种类（M1.5 之后标准清单不会再产生）。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingRole {
    // 角色 key。
    key: &'static str,
    // 等待转换器的值种类。
    kind: RoleKind,
}

impl PendingRole {
    /// 角色 key。
    #[must_use]
    pub const fn key(&self) -> &'static str {
        self.key
    }

    /// 等待转换器的值种类。
    #[must_use]
    pub const fn kind(&self) -> RoleKind {
        self.kind
    }

    /// 导出为 JSON 值：`{ "key", "kind" }`。
    #[must_use]
    pub fn to_json(&self) -> Value {
        json!({ "key": self.key, "kind": self.kind.type_name() })
    }
}

/// 一个 profile 的 token 值清单。
///
/// [`to_json`](Self::to_json) 的结构（`schema_version: 1`，字段顺序固定，`tokens` 按 key 字典序）：
///
/// ```json
/// {
///   "schema": "gelv.theme.manifest",
///   "schema_version": 1,
///   "profile": "light",
///   "color_mode": "light",
///   "contrast": "normal",
///   "complete": true,
///   "tokens": [
///     { "key": "color.bg.canvas", "family": "color", "value": { "type": "color", "hex": "#f2f0ebff" } },
///     { "key": "elevation.raised", "family": "elevation", "value": {
///         "type": "elevation",
///         "shadow": [{ "offset_x": 0.0, "offset_y": 1.0, "blur": 2.0, "spread": 0.0, "color": "#00000026" }],
///         "surface": "#ffffffff", "border": "#6c6962ff" } },
///     { "key": "font.ui", "family": "font", "value": { "type": "font-stack", "families": ["Inter", "sans-serif"] } },
///     { "key": "type.body", "family": "type", "value": {
///         "type": "text-style",
///         "font_family": ["Inter", "sans-serif"],
///         "font_size": 14.0, "font_weight": 400, "line_height": 22.0, "tracking": 0.0 } }
///   ],
///   "pending": []
/// }
/// ```
///
/// - 颜色统一为小写 `#rrggbbaa`（alpha 永远写出）；长度是 `dp` 数值、时长是 `ms` 数值、缓动是
///   `cubic_bezier: [x1, y1, x2, y2]`、数字是 `value`、字体族是 `name`。
/// - `font-stack` 的 `families` 是有序回退链；`text-style` 的 `font_family` 是解析后的族名列表；
///   `elevation` 的 `surface`/`border` 是解析后的颜色（`border` 可为 `null`），`shadow[].color` 同样是颜色。
/// - `pending` 列出没有转换器的角色种类，标准清单恒为空数组（字段保留以维持格式稳定）；
///   `complete` 为 `true` 当且仅当 `pending` 为空。
/// - 清单只含必需语义角色，调色板等原料不导出；值全部来自已预热的快照。
#[derive(Debug, Clone, PartialEq)]
pub struct TokenManifest {
    // 清单所属的 profile。
    profile: ThemeProfile,
    // 已类型化的角色条目，按 key 排序。
    tokens: Vec<TokenEntry>,
    // 没有转换器的角色，按 key 排序；标准清单为空。
    pending: Vec<PendingRole>,
}

impl TokenManifest {
    /// 从已预热快照与角色清单构造清单。
    pub(crate) fn build(
        profile: ThemeProfile,
        inventory: &RoleInventory,
        snapshot: &ThemeSnapshot,
    ) -> Self {
        let mut tokens = Vec::new();
        let mut pending = Vec::new();
        for role in inventory.iter() {
            if role.kind().has_converter() {
                tokens.push(TokenEntry {
                    key: role.key(),
                    family: role.family(),
                    value: manifest_value(role, snapshot),
                });
            } else {
                pending.push(PendingRole {
                    key: role.key(),
                    kind: role.kind(),
                });
            }
        }
        // 输出顺序与清单声明顺序无关，统一按 key 字典序，保证跨 profile / 跨版本稳定。
        tokens.sort_by_key(|entry| entry.key);
        pending.sort_by_key(|role| role.key);
        Self {
            profile,
            tokens,
            pending,
        }
    }

    /// 清单所属的 profile。
    #[must_use]
    pub const fn profile(&self) -> ThemeProfile {
        self.profile
    }

    /// 已类型化的角色条目，按 key 排序。
    #[must_use]
    pub fn tokens(&self) -> &[TokenEntry] {
        &self.tokens
    }

    /// 没有转换器、未导出的角色；M1.5 之后标准清单为空。
    #[must_use]
    pub fn pending(&self) -> &[PendingRole] {
        &self.pending
    }

    /// 清单是否覆盖了全部必需语义角色（`pending` 为空）。
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.pending.is_empty()
    }

    /// 按 key 查找已类型化的角色条目。
    #[must_use]
    pub fn token(&self, key: &str) -> Option<&TokenEntry> {
        self.tokens.iter().find(|entry| entry.key == key)
    }

    /// 导出为 JSON 值；结构见类型文档。
    #[must_use]
    pub fn to_json(&self) -> Value {
        let tokens: Vec<Value> = self.tokens.iter().map(TokenEntry::to_json).collect();
        let pending: Vec<Value> = self.pending.iter().map(PendingRole::to_json).collect();
        let mut root = Map::new();
        root.insert("schema".to_owned(), json!("gelv.theme.manifest"));
        root.insert("schema_version".to_owned(), json!(1));
        root.insert("profile".to_owned(), json!(self.profile.name()));
        root.insert(
            "color_mode".to_owned(),
            json!(self.profile.color_mode().name()),
        );
        root.insert("contrast".to_owned(), json!(self.profile.contrast().name()));
        root.insert("complete".to_owned(), json!(self.is_complete()));
        root.insert("tokens".to_owned(), Value::Array(tokens));
        root.insert("pending".to_owned(), Value::Array(pending));
        Value::Object(root)
    }

    /// 导出为两空格缩进的 JSON 文本，供陈列室、擂台与人工检查保存。
    #[must_use]
    pub fn to_json_pretty(&self) -> String {
        let value = self.to_json();
        serde_json::to_string_pretty(&value).unwrap_or_else(|_| value.to_string())
    }

    /// 导出为单行紧凑 JSON 文本。
    #[must_use]
    pub fn to_json_compact(&self) -> String {
        self.to_json().to_string()
    }
}

/// 从已预热快照取出一个角色的导出值。
fn manifest_value(role: &Role, snapshot: &ThemeSnapshot) -> ManifestValue {
    let key = role.key();
    match role.kind() {
        RoleKind::Color => ManifestValue::Color {
            hex: Srgb::from_color(snapshot.get(Token::<Color>::new(key))).to_hex(),
        },
        RoleKind::Length => ManifestValue::Length {
            dp: snapshot.get(Token::<Length>::new(key)).dp(),
        },
        RoleKind::Number => ManifestValue::Number {
            value: snapshot.get(Token::<Number>::new(key)).get(),
        },
        RoleKind::Duration => ManifestValue::Duration {
            ms: snapshot.get(Token::<Duration>::new(key)).ms(),
        },
        RoleKind::Easing => {
            let easing = snapshot.get(Token::<Easing>::new(key));
            ManifestValue::Easing {
                cubic_bezier: [easing.x1(), easing.y1(), easing.x2(), easing.y2()],
            }
        }
        RoleKind::FontFamily => ManifestValue::FontFamily {
            name: snapshot
                .get(Token::<FontFamily>::new(key))
                .name()
                .to_owned(),
        },
        RoleKind::FontStack => ManifestValue::FontStack {
            families: family_names(&snapshot.get(Token::<FontStack>::new(key))),
        },
        RoleKind::TextStyle => {
            let style = snapshot.get(Token::<TextStyle>::new(key));
            ManifestValue::TextStyle {
                font_family: family_names(&style.font_family),
                font_size: style.font_size.dp(),
                font_weight: style.font_weight.value(),
                line_height: style.line_height.dp(),
                tracking: style.tracking.dp(),
            }
        }
        RoleKind::Elevation => {
            let elevation = snapshot.get(Token::<Elevation>::new(key));
            ManifestValue::Elevation {
                shadow: elevation
                    .shadow
                    .iter()
                    .map(|layer| ManifestShadowLayer {
                        offset_x: layer.offset_x.dp(),
                        offset_y: layer.offset_y.dp(),
                        blur: layer.blur.dp(),
                        spread: layer.spread.dp(),
                        color: Srgb::from_color(layer.color).to_hex(),
                    })
                    .collect(),
                surface: Srgb::from_color(elevation.surface).to_hex(),
                border: elevation
                    .border
                    .map(|border| Srgb::from_color(border).to_hex()),
            }
        }
    }
}

/// 把字体回退链导出为有序字体族名列表。
fn family_names(stack: &FontStack) -> Vec<String> {
    stack
        .families()
        .iter()
        .map(|family| family.name().to_owned())
        .collect()
}
