//! M5 `Image` 组件（component-api §5.1）：页面级图像展示组件，一对一转发 `gelv_ui::image::ImageView<M>`。
//!
//! `Image` 不自己实现布局/解码/绘制：`new(source, alt)` / `decorative(source)` 决定信息性或装饰性，
//! `fit`/`radius`/`width`/`height`/`on_load`/`on_error` 原样转发到低层 `ImageView`；默认 `Cover`、
//! `tokens::RADIUS_3`、宽高 `Hug`（固有逻辑尺寸，像素永不参与加载后布局）。不可聚焦、不接收指针；
//! alt 经 `AccessibleName` 校验（空/仅空白的字面量在构造处 panic，动态文本先用 `AccessibleName::new`
//! 拿可读 `UiError`），信息性图像在全部状态保留名称，装饰性在全部状态对辅助技术隐藏（语义树由运行时
//! 语义记录与 UIA 桥消费）。error 占位由适配层按设计画 `error` 图标与（空间允许时）“无法加载图片”
//! 短文案，不改变盒子尺寸或相邻布局。

use gelv_token::{Length, Token};
use gelv_ui::image::{ImageFit, ImageSource, ImageView};
use gelv_ui::{AccessibleName, Element, SizeRule, tokens};

/// 图像展示组件（头像、插图、附件预览等）；信息性图像必须给非空 alt，或显式用 `decorative(source)`。
///
/// 构造：`Image::new(source, alt)`（信息性，alt 经 `AccessibleName` 校验非空）或
/// `Image::decorative(source)`（装饰性，语义隐藏）。可调项：`fit(ImageFit)`（默认 `Cover`）、
/// `radius(Token<Length>)`（默认 `tokens::RADIUS_3`）、`width(SizeRule)`/`height(SizeRule)`（默认 `Hug`）、
/// `on_load(M)`/`on_error(M)`（每个来源请求至多一次）。实现 `Into<Element<M>>`，可作根或
/// `HStack`/`VStack`/`Grid`/`Adaptive`/`SplitPane`/`ScrollArea` 内的图像叶；不可聚焦、无点击。
#[derive(Clone)]
pub struct Image<M: Clone + 'static> {
    view: ImageView<M>,
}

impl<M: Clone + 'static> Image<M> {
    /// 信息性图像：`source` 为不透明来源句柄，`alt` 为非空替代文本（`impl Into<AccessibleName>`；
    /// 空/仅空白的字面量在 `From<&str>` 处 panic，动态文本先用 `AccessibleName::new` 拿可读错误）。
    #[must_use]
    pub fn new(source: ImageSource, alt: impl Into<AccessibleName>) -> Self {
        Self {
            view: ImageView::new(source, alt).radius(tokens::RADIUS_3),
        }
    }

    /// 装饰性图像（对辅助技术隐藏）；不接收 alt。
    #[must_use]
    pub fn decorative(source: ImageSource) -> Self {
        Self {
            view: ImageView::decorative(source).radius(tokens::RADIUS_3),
        }
    }

    /// 适合模式（默认 `Cover`）：`Contain` 完整放入居中，`Original` 在 `Contain` 基础上不放大。
    #[must_use]
    pub fn fit(mut self, fit: ImageFit) -> Self {
        self.view = self.view.fit(fit);
        self
    }

    /// 圆角 token（默认 `tokens::RADIUS_3`）；圆角同时裁剪图像内容与占位表面。
    #[must_use]
    pub fn radius(mut self, radius: Token<Length>) -> Self {
        self.view = self.view.radius(radius);
        self
    }

    /// 宽度规则（`SizeRule` 闭集：默认 `Hug` 用固有逻辑尺寸；`Fixed(token)` 为长度 token dp；
    /// `Fill(weight)` 在父布局有界约束内填充）。
    #[must_use]
    pub fn width(mut self, rule: SizeRule) -> Self {
        self.view = self.view.width(rule);
        self
    }

    /// 高度规则（`SizeRule` 闭集：默认 `Hug`；单侧 `Fixed`/`Fill` 时另一侧 `Hug` 按固有纵横比补齐）。
    #[must_use]
    pub fn height(mut self, rule: SizeRule) -> Self {
        self.view = self.view.height(rule);
        self
    }

    /// loaded 回调消息：每个来源请求至多一次（缓存命中直接 Loaded 也交付一次；重建不重复）。
    #[must_use]
    pub fn on_load(mut self, message: M) -> Self {
        self.view = self.view.on_load(message);
        self
    }

    /// error 回调消息：每个来源请求至多一次（失败后同来源重建不重复；新来源标识才重新请求）。
    #[must_use]
    pub fn on_error(mut self, message: M) -> Self {
        self.view = self.view.on_error(message);
        self
    }
}

// 契约（component-api-contract §3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for Image<M> {
    /// 转发为低层 `ImageView` 图像元素：根位置走独立图像根，布局容器内由运行时降为图像叶。
    fn into(self) -> Element<M> {
        self.view.into()
    }
}
