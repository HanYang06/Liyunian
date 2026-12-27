//! `Surface`：统一背景、边界、圆角与抬升的容器（封装 `gelv_ui::Frame` 的纵向容器 + elevation 配对）。

use gelv_token::{Elevation, Length, Token};
use gelv_ui::{Element, Frame, SizeRule, tokens};

/// 抬升等级（对应 `elevation.flat/raised/overlay/modal`；配对表面/边界由 `Box::elevation` 解析）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum SurfaceLevel {
    Flat,
    Raised,
    Overlay,
    Modal,
}

/// 统一背景、边界、圆角与抬升的容器（无事件、不可点击；内容槽可缺省为空表面）。
///
/// 变体只选择语义抬升等级（`flat`/`raised`/`overlay`/`modal`），不单独拼背景色与阴影：
/// 配对表面、可选边界与外阴影由 `gelv_ui` 的 `Box::elevation` 从主题解析。默认无 padding、
/// 不裁剪、Hug 尺寸；`padding` 四边等宽，`clip` 为矩形裁剪（padding box；圆角内内容自担内圆角）。
/// 无独立语义角色（带语义标题成为 Group 由上层组合）。
pub struct Surface<M: Clone + 'static> {
    level: SurfaceLevel,
    padding: Option<Token<Length>>,
    clip: bool,
    width: Option<SizeRule>,
    height: Option<SizeRule>,
    children: Vec<Element<M>>,
}

impl<M: Clone + 'static> Surface<M> {
    fn with_level(level: SurfaceLevel) -> Self {
        Self {
            level,
            padding: None,
            clip: false,
            width: None,
            height: None,
            children: Vec::new(),
        }
    }

    /// flat 表面（`elevation.flat`，无抬升外观）。
    #[must_use]
    pub fn flat() -> Self {
        Self::with_level(SurfaceLevel::Flat)
    }

    /// raised 表面（`elevation.raised`）。
    #[must_use]
    pub fn raised() -> Self {
        Self::with_level(SurfaceLevel::Raised)
    }

    /// overlay 表面（`elevation.overlay`）。
    #[must_use]
    pub fn overlay() -> Self {
        Self::with_level(SurfaceLevel::Overlay)
    }

    /// modal 表面（`elevation.modal`）。
    #[must_use]
    pub fn modal() -> Self {
        Self::with_level(SurfaceLevel::Modal)
    }

    /// 四边等宽内边距 token（默认 0）。
    #[must_use]
    pub fn padding(mut self, space: Token<Length>) -> Self {
        self.padding = Some(space);
        self
    }

    /// 是否矩形裁剪子内容到 padding box（默认 false；圆角内内容自担内圆角）。
    #[must_use]
    pub fn clip(mut self, clip: bool) -> Self {
        self.clip = clip;
        self
    }

    /// 宽度规则（默认 Hug）。
    #[must_use]
    pub fn width(mut self, rule: SizeRule) -> Self {
        self.width = Some(rule);
        self
    }

    /// 高度规则（默认 Hug）。
    #[must_use]
    pub fn height(mut self, rule: SizeRule) -> Self {
        self.height = Some(rule);
        self
    }

    /// 追加内容子元素（内容槽可缺省：不调用即空表面）。
    #[must_use]
    pub fn child(mut self, child: impl Into<Element<M>>) -> Self {
        self.children.push(child.into());
        self
    }
}

/// 抬升等级 → `elevation.*` token（crate 内测试读取）。
#[must_use]
pub(crate) fn surface_elevation_token(level: SurfaceLevel) -> Token<Elevation> {
    match level {
        SurfaceLevel::Flat => tokens::ELEVATION_FLAT,
        SurfaceLevel::Raised => tokens::ELEVATION_RAISED,
        SurfaceLevel::Overlay => tokens::ELEVATION_OVERLAY,
        SurfaceLevel::Modal => tokens::ELEVATION_MODAL,
    }
}

// 契约（component-api-contract §3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for Surface<M> {
    /// 展开为纵向 `Frame`：应用配对 elevation、可选 padding/clip/宽高与内容子元素。
    fn into(self) -> Element<M> {
        let mut frame = Frame::<M>::column().elevation(surface_elevation_token(self.level));
        if let Some(padding) = self.padding {
            frame = frame.padding(padding);
        }
        if self.clip {
            frame = frame.clip(true);
        }
        if let Some(rule) = self.width {
            frame = frame.width(rule);
        }
        if let Some(rule) = self.height {
            frame = frame.height(rule);
        }
        for child in self.children {
            frame = frame.child(child);
        }
        frame.into()
    }
}
