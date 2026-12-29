//! 外边距与长度来源：token/计算长度解析、四边 Margin 与解析后的 Edges。

use super::{LayoutContext, Length, Token, finite_len, sanitize_length};

/// 长度来源：公开入口只接受 token；布局层计算出的长度走 crate 内构造。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum LengthValue {
    /// 缺省值 0。
    #[default]
    Zero,
    /// 来自主题的长度 token。
    Token(Token<Length>),
    /// 布局层计算出的非负长度（dp）。
    Computed(f64),
}

impl LengthValue {
    /// 在布局上下文里解析成非负 dp（布局原语复用同一解析规则）。
    pub(crate) fn resolved(self, ctx: &LayoutContext<'_>) -> f64 {
        match self {
            Self::Zero => 0.0,
            Self::Token(token) => finite_len(ctx.length_dp(token)),
            Self::Computed(dp) => sanitize_length(dp),
        }
    }
}

/// 四边外边距：每边来自间距 token（缺省 0，v0 不允许负值）。
///
/// margin 参与父布局的空间计算，但不在盒内绘制背景，也不被命中测试当作盒内区域；
/// 同层 margin 不合并（见 box-model.md §2.3）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Margin {
    pub(super) top: LengthValue,
    pub(super) right: LengthValue,
    pub(super) bottom: LengthValue,
    pub(super) left: LengthValue,
}

impl Margin {
    /// 四边等宽外边距。
    #[must_use]
    pub const fn all(space: Token<Length>) -> Self {
        Self {
            top: LengthValue::Token(space),
            right: LengthValue::Token(space),
            bottom: LengthValue::Token(space),
            left: LengthValue::Token(space),
        }
    }

    /// 水平（左、右）与垂直（上、下）外边距。
    #[must_use]
    pub const fn xy(horizontal: Token<Length>, vertical: Token<Length>) -> Self {
        Self {
            top: LengthValue::Token(vertical),
            right: LengthValue::Token(horizontal),
            bottom: LengthValue::Token(vertical),
            left: LengthValue::Token(horizontal),
        }
    }

    /// 上、右、下、左四边外边距。
    #[must_use]
    pub const fn new(
        top: Token<Length>,
        right: Token<Length>,
        bottom: Token<Length>,
        left: Token<Length>,
    ) -> Self {
        Self {
            top: LengthValue::Token(top),
            right: LengthValue::Token(right),
            bottom: LengthValue::Token(bottom),
            left: LengthValue::Token(left),
        }
    }

    /// 解析成四边 dp（非负；布局原语复用同一解析规则）。
    pub(crate) fn resolve(self, ctx: &LayoutContext<'_>) -> Edges {
        Edges {
            top: self.top.resolved(ctx),
            right: self.right.resolved(ctx),
            bottom: self.bottom.resolved(ctx),
            left: self.left.resolved(ctx),
        }
    }
}

/// 解析后的四边长度（dp，非负）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Edges {
    /// 上边。
    pub(crate) top: f64,
    /// 右边。
    pub(crate) right: f64,
    /// 下边。
    pub(crate) bottom: f64,
    /// 左边。
    pub(crate) left: f64,
}
