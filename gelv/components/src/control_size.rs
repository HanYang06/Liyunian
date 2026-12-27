//! 控件尺寸档：三档，高度取 `size.control.sm/md/lg`，图标槽对应 `size.icon.sm/md/lg`。

use gelv_token::{Length, Token};
use gelv_ui::IconSize;
use gelv_ui::tokens;

/// 控件尺寸档（`Button`/`IconButton`/字段/列表行等共用）。
///
/// 只映射主题 token，不接收像素值：高度/命中边长用 [`ControlSize::token`]，图标槽用
/// [`ControlSize::icon_size`]（由控件尺寸唯一决定，调用方不能单独指定图标尺寸）。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ControlSize {
    /// 小档：`size.control.sm`（初值 28dp），图标槽 `size.icon.sm`（16dp）。
    Sm,
    /// 中档：`size.control.md`（初值 32dp），图标槽 `size.icon.md`（20dp）。
    Md,
    /// 大档：`size.control.lg`（初值 40dp），图标槽 `size.icon.lg`（24dp）。
    Lg,
}

impl ControlSize {
    /// 全部尺寸档，按小到大顺序。
    pub const ALL: [Self; 3] = [Self::Sm, Self::Md, Self::Lg];

    /// 控件高度/命中盒的边长 token（`size.control.sm/md/lg`）。
    #[must_use]
    pub const fn token(self) -> Token<Length> {
        match self {
            Self::Sm => tokens::CONTROL_SM,
            Self::Md => tokens::CONTROL_MD,
            Self::Lg => tokens::CONTROL_LG,
        }
    }

    /// 由控件尺寸档决定图标槽尺寸（Sm/Md/Lg → `size.icon.sm/md/lg`）。
    #[must_use]
    pub const fn icon_size(self) -> IconSize {
        match self {
            Self::Sm => IconSize::Sm,
            Self::Md => IconSize::Md,
            Self::Lg => IconSize::Lg,
        }
    }
}
