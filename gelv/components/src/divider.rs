//! `Divider`：分隔线（水平/垂直、可选两端内缩、默认暴露 Separator 语义/装饰可隐藏）。

use gelv_token::{Length, Token};
use gelv_ui::box_model::{FillWeight, Margin};
use gelv_ui::semantics::Role;
use gelv_ui::{Box, Element, FocusScope, SizeRule, tokens};

/// 分隔线（不可聚焦、不承载文字；线宽取 `border.1`、颜色取 `color.border.default`）。
///
/// 水平线沿宽度 Fill、高 1dp；垂直线沿高度 Fill、宽 1dp。`inset` 是两端内缩（水平线的左右、
/// 垂直线的上下）。默认 `decorative=false` 时外包一层只声明 `Role::Separator` 的 `FocusScope`
/// 语义载体（不参与焦点顺序、无动作），装饰性分隔直接输出线盒、不建语义节点。
pub struct Divider {
    vertical: bool,
    inset: Option<Token<Length>>,
    decorative: bool,
}

impl Divider {
    /// 水平分隔线（默认）。
    #[must_use]
    pub fn horizontal() -> Self {
        Self {
            vertical: false,
            inset: None,
            decorative: false,
        }
    }

    /// 垂直分隔线。
    #[must_use]
    pub fn vertical() -> Self {
        Self {
            vertical: true,
            inset: None,
            decorative: false,
        }
    }

    /// 两端内缩 token（水平线的左右/垂直线的上下；默认无）。
    #[must_use]
    pub fn inset(mut self, inset: Token<Length>) -> Self {
        self.inset = Some(inset);
        self
    }

    /// 是否纯装饰（默认 false：暴露 Separator 语义；true：语义隐藏）。
    #[must_use]
    pub fn decorative(mut self, decorative: bool) -> Self {
        self.decorative = decorative;
        self
    }
}

// 契约（component-api-contract §3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for Divider {
    /// 展开为线盒（`Box` 背景 + `border.1` 尺寸 + 可选 inset margin）；非装饰时带 Separator 语义载体。
    fn into(self) -> Element<M> {
        let mut line = if self.vertical {
            Box::new()
                .width(SizeRule::fixed(tokens::BORDER_1))
                .height(SizeRule::fill(FillWeight::ONE))
                .background(tokens::BORDER_DEFAULT)
        } else {
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::BORDER_1))
                .background(tokens::BORDER_DEFAULT)
        };
        if let Some(inset) = self.inset {
            line = line.margin(if self.vertical {
                Margin::xy(tokens::SPACE_0, inset)
            } else {
                Margin::xy(inset, tokens::SPACE_0)
            });
        }
        let element: Element<M> = line.into();
        if self.decorative {
            element
        } else {
            FocusScope::new(element).role(Role::Separator).into()
        }
    }
}
