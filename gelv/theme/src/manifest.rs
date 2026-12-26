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
//!     { "key": "space.3", "family": "space", "value": { "type": "length", "dp": 8.0 } }
//!   ],
//!   "pending": [
//!     { "key": "type.body", "kind": "TextStyle" }
//!   ]
//! }
//! ```
//!
//! - `tokens` 按 key 字典序排列；颜色统一为小写 `#rrggbbaa`（alpha 永远写出），长度单位 `dp`、
//!   时长单位 `ms`，缓动为 `cubic_bezier: [x1, y1, x2, y2]`。
//! - `pending` 列出已通过原始存在性与引用残留检查、但 `gelv-token` 尚无转换器的复合角色；
//!   `complete` 为 `true` 当且仅当 `pending` 为空。M1.5 复合类型接入后 `pending` 会变空。

use gelv_token::{Color, Duration, Easing, FontFamily, Length, Number, ThemeSnapshot, Token};
use serde_json::{Map, Value, json};

use crate::contrast::Srgb;
use crate::profile::ThemeProfile;
use crate::role::{Role, RoleFamily, RoleInventory, RoleKind};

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

/// 清单里一个尚无可导出转换值的复合角色。
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PendingRole {
    // 角色 key。
    key: &'static str,
    // 等待接入的复合值种类。
    kind: RoleKind,
}

impl PendingRole {
    /// 角色 key。
    #[must_use]
    pub const fn key(&self) -> &'static str {
        self.key
    }

    /// 等待接入的复合值种类。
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
///     { "key": "motion.duration.fast", "family": "motion", "value": { "type": "duration", "ms": 90.0 } },
///     { "key": "space.3", "family": "space", "value": { "type": "length", "dp": 8.0 } }
///   ],
///   "pending": [
///     { "key": "type.body", "kind": "TextStyle" }
///   ]
/// }
/// ```
///
/// - 颜色统一为小写 `#rrggbbaa`（alpha 永远写出）；长度是 `dp` 数值、时长是 `ms` 数值、缓动是
///   `cubic_bezier: [x1, y1, x2, y2]`、数字是 `value`、字体族是 `name`。
/// - `pending` 列出尚无转换器、只通过原始层检查的复合角色；`complete` 为 `true` 当且仅当 `pending` 为空。
/// - 清单只含必需语义角色，调色板等原料不导出；值全部来自已预热的快照。
#[derive(Debug, Clone, PartialEq)]
pub struct TokenManifest {
    // 清单所属的 profile。
    profile: ThemeProfile,
    // 已类型化的角色条目，按 key 排序。
    tokens: Vec<TokenEntry>,
    // 尚无转换器的复合角色，按 key 排序。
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
            match manifest_value(role, snapshot) {
                Some(value) => tokens.push(TokenEntry {
                    key: role.key(),
                    family: role.family(),
                    value,
                }),
                None => pending.push(PendingRole {
                    key: role.key(),
                    kind: role.kind(),
                }),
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

    /// 尚无转换器、只通过原始层检查的复合角色，按 key 排序。
    #[must_use]
    pub fn pending(&self) -> &[PendingRole] {
        &self.pending
    }

    /// 清单是否覆盖了全部必需语义角色（没有待接入的复合角色）。
    #[must_use]
    pub fn is_complete(&self) -> bool {
        self.pending.is_empty()
    }

    /// 按 key 查找已类型化的角色条目。
    #[must_use]
    pub fn token(&self, key: &str) -> Option<&TokenEntry> {
        self.tokens.iter().find(|entry| entry.key == key)
    }

    /// 导出为 JSON 值；结构见模块文档。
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

/// 从已预热快照取出一个角色的导出值；复合种类返回 `None`（列入 `pending`）。
fn manifest_value(role: &Role, snapshot: &ThemeSnapshot) -> Option<ManifestValue> {
    let key = role.key();
    match role.kind() {
        RoleKind::Color => {
            let color = snapshot.get(Token::<Color>::new(key));
            Some(ManifestValue::Color {
                hex: Srgb::from_color(color).to_hex(),
            })
        }
        RoleKind::Length => Some(ManifestValue::Length {
            dp: snapshot.get(Token::<Length>::new(key)).dp(),
        }),
        RoleKind::Number => Some(ManifestValue::Number {
            value: snapshot.get(Token::<Number>::new(key)).get(),
        }),
        RoleKind::Duration => Some(ManifestValue::Duration {
            ms: snapshot.get(Token::<Duration>::new(key)).ms(),
        }),
        RoleKind::Easing => {
            let easing = snapshot.get(Token::<Easing>::new(key));
            Some(ManifestValue::Easing {
                cubic_bezier: [easing.x1(), easing.y1(), easing.x2(), easing.y2()],
            })
        }
        RoleKind::FontFamily => Some(ManifestValue::FontFamily {
            name: snapshot
                .get(Token::<FontFamily>::new(key))
                .name()
                .to_owned(),
        }),
        // 复合类型等 M1.5 接入：当前没有 TokenValue 实现，值从快照取不到，列入 pending。
        RoleKind::FontStack | RoleKind::TextStyle | RoleKind::Elevation => None,
    }
}
