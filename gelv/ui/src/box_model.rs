//! Box：格律唯一的一等几何单位与第一个公开绘制原语。
//!
//! 公开 API 只接受类型化 token 句柄（`Token<Color>` / `Token<Length>`）与闭集尺寸规则
//! [`SizeRule`]，不接受裸颜色、裸 padding、裸圆角或任何数字；传错在编译期失败。
//!
//! 本切片覆盖：背景语义颜色 token、边框颜色/线宽 token、圆角 token、内边距 token、
//! 固定尺寸与显式偏移（内容区原点 + 偏移），以及只沿 padding box 矩形边界的裁剪。
//! 圆角只作用于盒子自己的背景与边框；子内容不随父级圆角裁剪，需要圆角的内层内容由内容
//! 自担内圆角或由上层遮罩呈现（见 [box-model.md](../../../docs/design/liyunian-gelv/box-model.md) §2、§5）。
//!
//! 尚未包含（由后续子系统 owner 扩展，公开 API 以新增方法/枚举变体的方式追加）：
//! Hug / Fill 尺寸规则、min/max 约束、margin、完整测量/排布协议、兄弟排布、阴影与文字。

use gelv_token::{Color, Length, Token};

use crate::contract::LayoutContext;
use crate::geometry::Rect;

/// 宽度/高度规则。
///
/// 当前只实现固定长度；Hug 与 Fill 由 Box 核心/布局子系统补入（枚举标记 `non_exhaustive`，
/// 追加变体不算破坏性变更）。
#[derive(Clone, Copy, Debug, PartialEq)]
#[non_exhaustive]
pub enum SizeRule {
    /// 固定逻辑长度，来自长度 token（如 `SPACE_10`、`CONTROL_LG`）。
    Fixed(Token<Length>),
}

impl SizeRule {
    /// 用长度 token 构造固定尺寸规则。
    #[must_use]
    pub const fn fixed(length: Token<Length>) -> Self {
        Self::Fixed(length)
    }
}

/// 格律的 Box 原语（构造器；不是 `std::boxed::Box`）。
///
/// 构造说“它是什么”，链式方法说“它怎样”；所有视觉参数都来自 token 句柄：
///
/// ```
/// use gelv_ui::{Box, SizeRule, tokens};
///
/// let card = Box::new()
///     .width(SizeRule::fixed(tokens::SPACE_10))
///     .height(SizeRule::fixed(tokens::SPACE_10))
///     .padding(tokens::SPACE_4)
///     .background(tokens::BG_SURFACE)
///     .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
///     .radius(tokens::RADIUS_5)
///     .clip(true)
///     .child(Box::new().background(tokens::ACCENT_DEFAULT));
/// let _ = card;
/// ```
///
/// 几何约定：border box 从 `(x, y)` 起算；padding box 是 border box 四边内缩边框宽度；
/// content box 再四边内缩 padding。子项以父项 **内容区原点** 加上自身 `offset`（dp）定位；
/// 根盒子未指定宽高时铺满视口（有效 dp 尺寸），其余盒子未指定宽高时为 0。
#[derive(Clone, Debug, Default)]
pub struct Box {
    width: Option<SizeRule>,
    height: Option<SizeRule>,
    padding: Option<Token<Length>>,
    background: Option<Token<Color>>,
    border_color: Option<Token<Color>>,
    border_width: Option<Token<Length>>,
    radius: Option<Token<Length>>,
    clip: bool,
    offset: Option<(Token<Length>, Token<Length>)>,
    children: Vec<Box>,
}

impl Box {
    /// 创建一个空白盒子（无背景、无边框、无内距、不裁剪、子项为空）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 设置宽度规则。
    #[must_use]
    pub fn width(mut self, rule: SizeRule) -> Self {
        self.width = Some(rule);
        self
    }

    /// 设置高度规则。
    #[must_use]
    pub fn height(mut self, rule: SizeRule) -> Self {
        self.height = Some(rule);
        self
    }

    /// 设置四边等宽的内边距（来自间距 token）。
    #[must_use]
    pub fn padding(mut self, space: Token<Length>) -> Self {
        self.padding = Some(space);
        self
    }

    /// 设置背景色（来自语义颜色 token，如 `tokens::BG_SURFACE`）。
    #[must_use]
    pub fn background(mut self, color: Token<Color>) -> Self {
        self.background = Some(color);
        self
    }

    /// 设置边框：颜色与线宽都必须是 token 句柄（线宽如 `tokens::BORDER_1`）。
    ///
    /// 一次给出颜色与线宽，避免“只有颜色没线宽”或反之的半状态。
    #[must_use]
    pub fn border(mut self, color: Token<Color>, width: Token<Length>) -> Self {
        self.border_color = Some(color);
        self.border_width = Some(width);
        self
    }

    /// 设置圆角半径 token；绘制前夹到 `min(宽, 高) / 2`，`RADIUS_FULL` 因此是完全圆。
    #[must_use]
    pub fn radius(mut self, radius: Token<Length>) -> Self {
        self.radius = Some(radius);
        self
    }

    /// 是否把子项裁剪到本盒的 padding box 矩形边界。
    ///
    /// 裁剪是矩形的：不切圆角，也不改变布局尺寸或命中范围（见 box-model §5）。
    #[must_use]
    pub fn clip(mut self, clip: bool) -> Self {
        self.clip = clip;
        self
    }

    /// 相对父项内容区原点的偏移（两个长度 token）。
    ///
    /// 本切片用它做显式定位；后续布局原语接管流内排布后，它保留给需要出流定位的场合。
    #[must_use]
    pub fn offset(mut self, x: Token<Length>, y: Token<Length>) -> Self {
        self.offset = Some((x, y));
        self
    }

    /// 追加一个子盒（绘制顺序：先父项背景/边框，再按加入顺序绘制子项）。
    #[must_use]
    pub fn child(mut self, child: Box) -> Self {
        self.children.push(child);
        self
    }

    /// 追加一组子盒。
    #[must_use]
    pub fn children(mut self, children: impl IntoIterator<Item = Box>) -> Self {
        self.children.extend(children);
        self
    }
}

/// 排布后的盒子几何（dp）。
#[derive(Clone, Debug, Default)]
pub(crate) struct BoxGeometry {
    /// 对外报告的主矩形（含边框与内距）。
    pub(crate) border_box: Rect,
    /// 边框以内的矩形；裁剪沿它的边界生效。
    pub(crate) padding_box: Rect,
    /// 子项排布的原点所在矩形。
    pub(crate) content_box: Rect,
    /// 本盒开启裁剪时的裁剪矩形（等于 padding box）；未开启为 `None`。
    pub(crate) clip_rect: Option<Rect>,
    /// 本盒子树受到的有效裁剪（祖先裁剪与本盒 clip 的交集，dp）；`None` 表示不裁剪。
    pub(crate) effective_clip: Option<Rect>,
}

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
}

/// 排布后的 Box 子树：几何、绘制参数与子项。
#[derive(Clone, Debug, Default)]
pub(crate) struct LaidOutBox {
    /// 本盒的几何。
    pub(crate) geometry: BoxGeometry,
    /// 本盒的绘制参数。
    pub(crate) paint: BoxPaint,
    /// 子项（按加入顺序）。
    pub(crate) children: Vec<LaidOutBox>,
}

/// 对场景求几何（dp）。
///
/// 根盒子从 `(0, 0)` 起；未指定宽高时铺满视口有效 dp；子项从父项 content box 原点加自身偏移起算。
pub(crate) fn layout(root: &Box, ctx: &LayoutContext<'_>) -> LaidOutBox {
    let viewport = ctx.viewport_dp();
    let root_width = match root.width {
        Some(SizeRule::Fixed(token)) => ctx.length_dp(token),
        None => viewport.width,
    };
    let root_height = match root.height {
        Some(SizeRule::Fixed(token)) => ctx.length_dp(token),
        None => viewport.height,
    };
    place(root, 0.0, 0.0, root_width, root_height, None, ctx)
}

/// 递归计算一个盒子的几何并排布子项（dp）。
fn place(
    node: &Box,
    x: f64,
    y: f64,
    width: f64,
    height: f64,
    ancestor_clip: Option<Rect>,
    ctx: &LayoutContext<'_>,
) -> LaidOutBox {
    let width = width.max(0.0);
    let height = height.max(0.0);
    let border_width = node.border_width.map_or(0.0, |token| ctx.length_dp(token));
    let padding = node.padding.map_or(0.0, |token| ctx.length_dp(token));
    let border_box = Rect::new(x, y, width, height);
    let padding_box = border_box.inset(border_width);
    let content_box = padding_box.inset(padding);
    let clip_rect = node.clip.then_some(padding_box);
    let effective_clip = match (ancestor_clip, clip_rect) {
        (Some(ancestor), Some(own)) => Some(
            ancestor
                .intersect(&own)
                .unwrap_or_else(|| Rect::new(ancestor.origin.x, ancestor.origin.y, 0.0, 0.0)),
        ),
        (Some(ancestor), None) => Some(ancestor),
        (None, Some(own)) => Some(own),
        (None, None) => None,
    };
    let raw_radius = node.radius.map_or(0.0, |token| ctx.length_dp(token));
    let radius = raw_radius.clamp(0.0, width.min(height) / 2.0);
    let paint = BoxPaint {
        background: node.background,
        border_color: node.border_color,
        border_width,
        padding,
        radius,
    };
    let origin = content_box.origin;
    let children = node
        .children
        .iter()
        .map(|child| {
            let (ox, oy) = child.offset.map_or((0.0, 0.0), |(tx, ty)| {
                (ctx.length_dp(tx), ctx.length_dp(ty))
            });
            let child_width = child
                .width
                .map_or(0.0, |SizeRule::Fixed(token)| ctx.length_dp(token));
            let child_height = child
                .height
                .map_or(0.0, |SizeRule::Fixed(token)| ctx.length_dp(token));
            place(
                child,
                origin.x + ox,
                origin.y + oy,
                child_width,
                child_height,
                effective_clip,
                ctx,
            )
        })
        .collect();
    LaidOutBox {
        geometry: BoxGeometry {
            border_box,
            padding_box,
            content_box,
            clip_rect,
            effective_clip,
        },
        paint,
        children,
    }
}

/// 根盒子的有效视口矩形（dp）；供测试与命中几何对照。
#[cfg(test)]
fn root_rect(layout: &LaidOutBox) -> Rect {
    layout.geometry.border_box
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::Arc;

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

    use super::*;
    use crate::contract::RenderContext;
    use crate::geometry::Size;
    use crate::metrics::UiScale;
    use crate::theme::Theme;
    use crate::tokens;

    fn light_theme() -> Theme {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
        Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
    }

    #[test]
    fn root_fills_effective_dp_viewport() {
        let theme = light_theme();
        let render = RenderContext::new(
            &theme,
            UiScale::new(1.0).expect("valid scale"),
            1.25,
            Size::new(1280.0, 800.0),
        );
        assert!((render.app_scale() - 0.8).abs() < 1e-6);
        assert!((render.viewport_dp().width - 1600.0).abs() < 1e-6);
        assert!((render.viewport_dp().height - 1000.0).abs() < 1e-6);
        let layout = render.layout(&Box::new().background(tokens::BG_CANVAS));
        let rect = root_rect(&layout);
        assert_eq!(rect, Rect::new(0.0, 0.0, 1600.0, 1000.0));
        assert!(layout.geometry.clip_rect.is_none());
        assert!(layout.geometry.effective_clip.is_none());
    }

    #[test]
    fn nested_geometry_obeys_border_padding_and_content_origin() {
        let theme = light_theme();
        let render = RenderContext::new(
            &theme,
            UiScale::new(1.0).expect("valid scale"),
            1.25,
            Size::new(1280.0, 800.0),
        );
        let glass = Box::new()
            .offset(tokens::SPACE_6, tokens::SPACE_6)
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_10))
            .padding(tokens::SPACE_4)
            .border(tokens::BORDER_DEFAULT, tokens::BORDER_2)
            .radius(tokens::RADIUS_6)
            .child(
                Box::new()
                    .offset(tokens::SPACE_3, tokens::SPACE_3)
                    .width(SizeRule::fixed(tokens::SPACE_7))
                    .height(SizeRule::fixed(tokens::SPACE_7))
                    .radius(tokens::RADIUS_FULL),
            );
        let layout = render.layout(&Box::new().child(glass));
        let card = &layout.children[0];
        assert_eq!(card.geometry.border_box, Rect::new(24.0, 24.0, 96.0, 96.0));
        assert_eq!(card.geometry.padding_box, Rect::new(26.0, 26.0, 92.0, 92.0));
        assert_eq!(card.geometry.content_box, Rect::new(38.0, 38.0, 68.0, 68.0));
        // 96dp 见方、16dp 圆角：未触发夹取。
        assert!((card.paint.radius - 16.0).abs() < 1e-9);
        let chip = &card.children[0];
        assert_eq!(chip.geometry.border_box, Rect::new(46.0, 46.0, 32.0, 32.0));
        // RADIUS_FULL 夹到 min(32, 32) / 2。
        assert!((chip.paint.radius - 16.0).abs() < 1e-9);
        // 不变量：border box = content + padding + border（四边等宽）。
        for node in [card, chip] {
            let g = &node.geometry;
            assert!(
                (g.border_box.size.width
                    - g.content_box.size.width
                    - 2.0 * (node.paint.border_width + node.paint.padding))
                    .abs()
                    < 1e-9
            );
            assert!(
                (g.border_box.size.height
                    - g.content_box.size.height
                    - 2.0 * (node.paint.border_width + node.paint.padding))
                    .abs()
                    < 1e-9
            );
        }
    }

    #[test]
    fn clip_is_rectangular_padding_box_and_effect_clip_intersects() {
        let theme = light_theme();
        let render = RenderContext::new(
            &theme,
            UiScale::new(1.0).expect("valid scale"),
            1.25,
            Size::new(1280.0, 800.0),
        );
        let clipped = Box::new()
            .padding(tokens::SPACE_3)
            .border(tokens::BORDER_SUBTLE, tokens::BORDER_1)
            .radius(tokens::RADIUS_6)
            .clip(true)
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_10))
                    .height(SizeRule::fixed(tokens::SPACE_7)),
            );
        let layout = render.layout(&Box::new().child(clipped));
        let outer = &layout.children[0];
        assert_eq!(outer.geometry.clip_rect, Some(outer.geometry.padding_box));
        let inner = &outer.children[0];
        assert_eq!(inner.geometry.clip_rect, None);
        assert_eq!(
            inner.geometry.effective_clip,
            Some(outer.geometry.padding_box)
        );
        // 内层盒子若自己也裁剪，有效裁剪是两个矩形（各自 padding box）的交集。
        let nested_clip = Box::new()
            .width(SizeRule::fixed(tokens::SPACE_9))
            .height(SizeRule::fixed(tokens::SPACE_9))
            .clip(true)
            .child(Box::new().width(SizeRule::fixed(tokens::SPACE_7)));
        let layout = render.layout(
            &Box::new().child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_10))
                    .height(SizeRule::fixed(tokens::SPACE_10))
                    .clip(true)
                    .child(nested_clip),
            ),
        );
        let mid = &layout.children[0];
        let leaf = &mid.children[0];
        let inner = &leaf.children[0];
        let expected = mid
            .geometry
            .clip_rect
            .expect("mid clips")
            .intersect(&leaf.geometry.clip_rect.expect("leaf clips"))
            .expect("intersection exists");
        assert_eq!(expected, Rect::new(0.0, 0.0, 64.0, 64.0));
        assert_eq!(inner.geometry.effective_clip, Some(expected));
    }
}
