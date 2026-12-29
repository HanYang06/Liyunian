//! 盒子绘制参数（BoxPaint）与 elevation 下的有效边框线宽解析。

use super::{Activity, Box, Color, LayoutContext, Token, elevation, finite_len};

/// 盒子绘制参数（dp 与 token 句柄）：绘制阶段统一由几何结果与它生成背景、边框、圆角与裁剪。
#[derive(Clone, Debug, Default)]
pub(crate) struct BoxPaint {
    /// 背景色 token。
    pub(crate) background: Option<Token<Color>>,
    /// 边框色 token。
    pub(crate) border_color: Option<Token<Color>>,
    /// 边框线宽（dp）。
    pub(crate) border_width: f64,
    /// 内边距（dp）。
    pub(crate) padding: f64,
    /// 夹取后的圆角（dp）。
    pub(crate) radius: f64,
    /// 解析后的语义抬升（配对表面、可选边界与阴影层）；`None` 表示未设置 elevation。
    pub(crate) elevation: Option<elevation::ResolvedElevation>,
    /// 运行时驱动的活动指示动画声明；`None` 表示静态盒子。
    pub(crate) activity: Option<Activity>,
}

/// elevation 下的有效边框线宽（dp）。
///
/// 设置 elevation 时，背景与边框颜色只来自等级配对；边框线宽用 Box 的 border token 规则：
/// 等级带边框时取 `.border` 配置的线宽 token，未配置时取 `border.1`（1dp）；等级没有边框（flat）
/// 时线宽为 0，避免把不配对的 `.border` 带进几何。未设置 elevation 时按原来的 `.border` 线宽。
pub(super) fn effective_border_width(
    node: &Box,
    resolved_elevation: Option<&elevation::ResolvedElevation>,
    ctx: &LayoutContext<'_>,
) -> f64 {
    match resolved_elevation {
        Some(resolved) => {
            if resolved.border.is_some() {
                finite_len(node.border_width.map_or_else(
                    || ctx.length_dp(crate::tokens::BORDER_1),
                    |token| ctx.length_dp(token),
                ))
            } else {
                0.0
            }
        }
        None => finite_len(node.border_width.map_or(0.0, |token| ctx.length_dp(token))),
    }
}
