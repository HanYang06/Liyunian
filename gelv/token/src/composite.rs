//! 复合 token 值：排版角色、阴影层与抬升。
//!
//! 三个复合类型分别对应类型标签 `text-style`、`shadow-layer` 与
//! `elevation`。字段名在 CSS、JSON 与 TOML 中相同；字段内的引用由
//! [`ParseContext`] 解析，语义角色字段只接受引用。

use std::collections::BTreeMap;

use crate::context::ParseContext;
use crate::error::TokenValueError;
use crate::raw::RawValue;
use crate::value::{Color, FontStack, FontWeight, Length, SignedLength, TokenValue};

/// 排版角色（类型标签 `text-style`）。
#[derive(Debug, Clone, PartialEq)]
pub struct TextStyle {
    /// 对 `font.*` 字体角色 token 的引用，解析为有序回退链。
    pub font_family: FontStack,
    /// 字号，dp，非负。
    pub font_size: Length,
    /// 字重，1..=1000 的整数。
    pub font_weight: FontWeight,
    /// 行高，dp，非负。
    pub line_height: Length,
    /// 字距，dp，可为负。
    pub tracking: SignedLength,
}

impl TokenValue for TextStyle {
    const TYPE_NAME: &'static str = "TextStyle";

    fn from_raw(raw: &RawValue, ctx: &ParseContext<'_>) -> Result<Self, TokenValueError> {
        let fields = typed_fields(raw, "text-style", ctx)?;
        reject_unknown_fields(
            fields,
            &[
                "font_family",
                "font_size",
                "font_weight",
                "line_height",
                "tracking",
            ],
            ctx,
        )?;
        Ok(Self {
            font_family: ctx
                .field("font_family")
                .parse_role::<FontStack>(require_field(fields, "font_family", ctx)?)?,
            font_size: ctx.field("font_size").parse::<Length>(require_field(
                fields,
                "font_size",
                ctx,
            )?)?,
            font_weight: ctx.field("font_weight").parse::<FontWeight>(require_field(
                fields,
                "font_weight",
                ctx,
            )?)?,
            line_height: ctx.field("line_height").parse::<Length>(require_field(
                fields,
                "line_height",
                ctx,
            )?)?,
            tracking: ctx
                .field("tracking")
                .parse::<SignedLength>(require_field(fields, "tracking", ctx)?)?,
        })
    }
}

/// 单个外阴影层（类型标签 `shadow-layer`）。
#[derive(Debug, Clone, PartialEq)]
pub struct ShadowLayer {
    /// 水平偏移，dp，可正可负。
    pub offset_x: SignedLength,
    /// 垂直偏移，dp，可正可负。
    pub offset_y: SignedLength,
    /// 高斯模糊的标准差 sigma，dp，非负。
    pub blur: Length,
    /// 投影形状向外扩张（正）或向内收缩（负）的长度，dp。
    pub spread: SignedLength,
    /// 对颜色 token 的引用，解析为带 alpha 的 sRGB 颜色。
    pub color: Color,
}

impl TokenValue for ShadowLayer {
    const TYPE_NAME: &'static str = "ShadowLayer";

    fn from_raw(raw: &RawValue, ctx: &ParseContext<'_>) -> Result<Self, TokenValueError> {
        let fields = typed_fields(raw, "shadow-layer", ctx)?;
        reject_unknown_fields(
            fields,
            &["offset_x", "offset_y", "blur", "spread", "color"],
            ctx,
        )?;
        Ok(Self {
            offset_x: ctx
                .field("offset_x")
                .parse::<SignedLength>(require_field(fields, "offset_x", ctx)?)?,
            offset_y: ctx
                .field("offset_y")
                .parse::<SignedLength>(require_field(fields, "offset_y", ctx)?)?,
            blur: ctx
                .field("blur")
                .parse::<Length>(require_field(fields, "blur", ctx)?)?,
            spread: ctx
                .field("spread")
                .parse::<SignedLength>(require_field(fields, "spread", ctx)?)?,
            color: ctx
                .field("color")
                .parse_role::<Color>(require_field(fields, "color", ctx)?)?,
        })
    }
}

/// 抬升等级配方（类型标签 `elevation`）。
///
/// `surface` 与 `border` 是 surface/border 配对类型：原始值必须是颜色
/// token 的引用；转换后保存解析出的颜色。等级与语义角色的配对由主题检查验收。
#[derive(Debug, Clone, PartialEq)]
pub struct Elevation {
    /// 阴影层列表；可为空列表（flat 没有阴影层）。
    pub shadow: Vec<ShadowLayer>,
    /// 配对的背景颜色角色，解析后的颜色。
    pub surface: Color,
    /// 可选的边界颜色角色，解析后的颜色；`None` 表示没有边界。
    pub border: Option<Color>,
}

impl TokenValue for Elevation {
    const TYPE_NAME: &'static str = "Elevation";

    fn from_raw(raw: &RawValue, ctx: &ParseContext<'_>) -> Result<Self, TokenValueError> {
        let fields = typed_fields(raw, "elevation", ctx)?;
        reject_unknown_fields(fields, &["shadow", "surface", "border"], ctx)?;
        let shadow_raw = require_field(fields, "shadow", ctx)?;
        let surface_raw = require_field(fields, "surface", ctx)?;
        let shadow = ctx.field("shadow").parse_list::<ShadowLayer>(shadow_raw)?;
        let surface = ctx.field("surface").parse_role::<Color>(surface_raw)?;
        let border = match fields.get("border") {
            Some(border_raw) => Some(ctx.field("border").parse_role::<Color>(border_raw)?),
            None => None,
        };
        Ok(Self {
            shadow,
            surface,
            border,
        })
    }
}

/// 取出类型标签匹配的字段表；形状或标签不符时在当前路径报类型错误。
fn typed_fields<'r>(
    raw: &'r RawValue,
    tag: &str,
    ctx: &ParseContext<'_>,
) -> Result<&'r BTreeMap<String, RawValue>, TokenValueError> {
    match raw {
        RawValue::Typed { type_name, fields } if type_name == tag => Ok(fields),
        RawValue::Typed { type_name, .. } => Err(ctx.error(format!(
            "expected a `{tag}` value, got typed value `{type_name}`"
        ))),
        other => Err(ctx.error(format!("expected a `{tag}` value, got {}", other.summary()))),
    }
}

/// 取必需字段；缺失时在字段路径上报错。
fn require_field<'r>(
    fields: &'r BTreeMap<String, RawValue>,
    name: &str,
    ctx: &ParseContext<'_>,
) -> Result<&'r RawValue, TokenValueError> {
    fields.get(name).ok_or_else(|| {
        ctx.field(name)
            .error(format!("missing required field `{name}`"))
    })
}

/// 遇到未列出的字段时在该字段路径上报错。
fn reject_unknown_fields(
    fields: &BTreeMap<String, RawValue>,
    allowed: &[&str],
    ctx: &ParseContext<'_>,
) -> Result<(), TokenValueError> {
    for name in fields.keys() {
        if !allowed.contains(&name.as_str()) {
            return Err(ctx.field(name).error(format!("unknown field `{name}`")));
        }
    }
    Ok(())
}
