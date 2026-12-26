//! 自定义绘制探针：验证 iced 0.14 的渲染原语是否足以表达格律的阴影与浮层契约。
//!
//! 这些类型只用于预检取证，M3 擂台可以直接复用，但不进入产品代码。

use iced::advanced::layout::{self, Layout};
use iced::advanced::overlay;
use iced::advanced::renderer::{self, Quad};
use iced::advanced::widget::{self, Widget};
use iced::{Border, mouse};
use iced::{Color, Length, Rectangle, Shadow, Size, Vector};

/// 同一个圆角矩形上的多层外阴影探针。
///
/// iced 0.14 的 `container::Style` 只有一个 `Shadow`，且 `Shadow` 没有 `spread` 字段；
/// 这里直接调用渲染器的 `fill_quad` 连续绘制多层阴影，再画不透明表面，
/// 用来确认“多层阴影可由多次 quad 叠加实现”这一结论。
pub struct LayeredShadow {
    /// 逻辑尺寸。
    pub size: Size,
    /// 圆角半径。
    pub radius: f32,
    /// 最终表面颜色。
    pub surface: Color,
    /// 边框颜色。
    pub border_color: Color,
    /// 边框宽度。
    pub border_width: f32,
    /// 阴影层，按从下到上的顺序绘制。
    pub layers: Vec<Shadow>,
}

impl LayeredShadow {
    /// 预检里统一从逻辑尺寸构造。
    pub fn new(width: f32, height: f32, radius: f32, surface: Color) -> Self {
        Self {
            size: Size::new(width, height),
            radius,
            surface,
            border_color: Color::TRANSPARENT,
            border_width: 0.0,
            layers: Vec::new(),
        }
    }

    /// 追加一层阴影。
    pub fn shadow(mut self, shadow: Shadow) -> Self {
        self.layers.push(shadow);
        self
    }

    /// 设置细边线。
    pub fn border(mut self, color: Color, width: f32) -> Self {
        self.border_color = color;
        self.border_width = width;
        self
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for LayeredShadow
where
    Renderer: renderer::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size::new(
            Length::Fixed(self.size.width),
            Length::Fixed(self.size.height),
        )
    }

    fn layout(
        &mut self,
        _tree: &mut widget::Tree,
        _renderer: &Renderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(self.size)
    }

    fn draw(
        &self,
        _tree: &widget::Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let radius: iced::border::Radius = self.radius.into();

        // 每一层阴影都用透明背景画一个 quad：着色器只输出阴影，不画表面。
        for shadow in &self.layers {
            renderer.fill_quad(
                Quad {
                    bounds,
                    border: Border::default().rounded(radius),
                    shadow: *shadow,
                    snap: false,
                },
                Color::TRANSPARENT,
            );
        }

        // 最后画不透明表面；表面自己的阴影为空，避免重复叠加。
        renderer.fill_quad(
            Quad {
                bounds,
                border: Border {
                    color: self.border_color,
                    width: self.border_width,
                    radius: self.radius.into(),
                },
                shadow: Shadow::default(),
                snap: false,
            },
            self.surface,
        );
    }
}

impl<'a, Message, Theme, Renderer> From<LayeredShadow>
    for iced::Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: renderer::Renderer + 'a,
{
    fn from(widget: LayeredShadow) -> Self {
        iced::Element::new(widget)
    }
}

/// 浮层探针：宿主自身只占很小一块，但通过 `Widget::overlay` 在窗口坐标画一个浮层。
///
/// 用于验证 iced 的 overlay 机制是否脱离父容器的裁剪、以及是否画在基础内容之上。
pub struct OverlayHost {
    /// 宿主在布局中占的尺寸。
    pub size: Size,
    /// 浮层在窗口坐标系中的矩形。
    pub overlay_bounds: Rectangle,
    /// 浮层主体颜色。
    pub color: Color,
    /// 浮层内嵌色块的颜色。
    pub accent: Color,
    /// 浮层的绘制索引；iced 按索引从小到大绘制浮层。
    pub index: f32,
}

impl OverlayHost {
    /// 构造一个固定位置、固定尺寸的浮层探针。
    pub fn new(overlay_bounds: Rectangle, color: Color, accent: Color, index: f32) -> Self {
        Self {
            size: Size::new(8.0, 8.0),
            overlay_bounds,
            color,
            accent,
            index,
        }
    }
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for OverlayHost
where
    Renderer: renderer::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size::new(
            Length::Fixed(self.size.width),
            Length::Fixed(self.size.height),
        )
    }

    fn layout(
        &mut self,
        _tree: &mut widget::Tree,
        _renderer: &Renderer,
        _limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(self.size)
    }

    fn draw(
        &self,
        _tree: &widget::Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        // 宿主自身只画一小块锚点色块。
        renderer.fill_quad(
            Quad {
                bounds: layout.bounds(),
                border: Border::default().rounded(2.0),
                shadow: Shadow::default(),
                snap: false,
            },
            Color::from_rgb8(0x22, 0x22, 0x22),
        );
    }

    fn overlay<'a>(
        &'a mut self,
        _tree: &'a mut widget::Tree,
        _layout: Layout<'a>,
        _renderer: &Renderer,
        _viewport: &Rectangle,
        _translation: Vector,
    ) -> Option<overlay::Element<'a, Message, Theme, Renderer>> {
        Some(overlay::Element::new(Box::new(DemoOverlay {
            bounds: self.overlay_bounds,
            color: self.color,
            accent: self.accent,
            index: self.index,
        })))
    }
}

impl<'a, Message, Theme, Renderer> From<OverlayHost> for iced::Element<'a, Message, Theme, Renderer>
where
    Message: 'a,
    Theme: 'a,
    Renderer: renderer::Renderer + 'a,
{
    fn from(widget: OverlayHost) -> Self {
        iced::Element::new(widget)
    }
}

/// `OverlayHost` 实际提交给 iced 的浮层对象。
struct DemoOverlay {
    bounds: Rectangle,
    color: Color,
    accent: Color,
    index: f32,
}

impl<Message, Theme, Renderer> overlay::Overlay<Message, Theme, Renderer> for DemoOverlay
where
    Renderer: renderer::Renderer,
{
    fn layout(&mut self, _renderer: &Renderer, _bounds: Size) -> layout::Node {
        layout::Node::new(self.bounds.size()).move_to(self.bounds.position())
    }

    fn draw(
        &self,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
    ) {
        let bounds = layout.bounds();

        renderer.fill_quad(
            Quad {
                bounds,
                border: Border::default().rounded(10.0),
                shadow: Shadow {
                    color: Color::from_rgba8(0, 0, 0, 0.4),
                    offset: Vector::new(0.0, 4.0),
                    blur_radius: 12.0,
                },
                snap: false,
            },
            self.color,
        );

        renderer.fill_quad(
            Quad {
                bounds: Rectangle {
                    x: bounds.x + 12.0,
                    y: bounds.y + 12.0,
                    width: (bounds.width - 24.0).max(0.0),
                    height: (bounds.height - 24.0).max(0.0),
                },
                border: Border::default().rounded(4.0),
                shadow: Shadow::default(),
                snap: false,
            },
            self.accent,
        );
    }

    fn index(&self) -> f32 {
        self.index
    }
}
