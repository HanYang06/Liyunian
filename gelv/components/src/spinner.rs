//! `Spinner`：不定进度指示器（纯静态视觉 + 语义名称/role Progress）。
//!
//! 视觉：圆环轨道（`border 2dp`、语气色）+ 中心点（4dp、语气色），边长取自 `ControlSize` 的图标槽
//!（Sm 16 / Md 20 / Lg 24dp，见 `control_size.rs`）。减少动态效果下静态可辨（静态视觉本身即可辨认）。
//! 动画（循环旋转帧调度）当前未接线：本任务不改运行时，不建全局计时器；待动效运行时/主题帧调度接点后补。
//! 语义：`FocusScope`（role Progress，名称必填 `AccessibleName`，空/仅空白名称按 `AccessibleName` 规则
//! panic）；名称承载 spinner 的可读名称，`range=RangeValue::indeterminate(0..1)` 表达不确定进度（无确定值）。

use gelv_token::{Color, Token};

use gelv_ui::semantics::{RangeValue, Role};
use gelv_ui::{
    AccessibleName, Box, CrossAxis, Element, FocusScope, Frame, MainAxis, SizeRule, tokens,
};

use crate::ControlSize;

/// 状态/反馈语气（状态色族；非界面样式变体）：Neutral 用次要文本色，其余用对应语气默认色。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum StatusTone {
    /// 中性（次要文本色 `text.secondary`）。
    Neutral,
    /// 品牌强调（默认；`accent.default`）。
    #[default]
    Accent,
    /// 成功（`success.default`）。
    Success,
    /// 警告（`warning.default`）。
    Warning,
    /// 危险（`danger.default`）。
    Danger,
}

/// 语义语气 → 状态色 token 的集中映射（Spinner 与 Progress 共用）。
pub(crate) const fn tone_color(tone: StatusTone) -> Token<Color> {
    match tone {
        StatusTone::Neutral => tokens::TEXT_SECONDARY,
        StatusTone::Accent => tokens::ACCENT_DEFAULT,
        StatusTone::Success => tokens::SUCCESS_DEFAULT,
        StatusTone::Warning => tokens::WARNING_DEFAULT,
        StatusTone::Danger => tokens::DANGER_DEFAULT,
    }
}

/// Spinner 组件：必填可访问名称 + 尺寸档 + 语气。
#[derive(Clone)]
pub struct Spinner {
    name: AccessibleName,
    size: ControlSize,
    tone: StatusTone,
}

impl Spinner {
    /// 用可访问名称创建 Spinner（`AccessibleName` 对空/仅空白名称 panic）。
    ///
    /// 名称必填：加载指示器需要可读名称（如「加载中」）；页面应提供本地化短文本。
    #[must_use]
    pub fn new(name: impl Into<AccessibleName>) -> Self {
        Self {
            name: name.into(),
            size: ControlSize::Md,
            tone: StatusTone::Accent,
        }
    }

    /// 设置尺寸档（Sm 16 / Md 20 / Lg 24dp；默认 Md）。
    #[must_use]
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// 设置语义语气色（默认 Accent）。
    #[must_use]
    pub fn tone(mut self, tone: StatusTone) -> Self {
        self.tone = tone;
        self
    }
}

// 组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for Spinner {
    /// 展开为 `FocusScope`（role Progress，名称=可访问名称，不陷阱）包裹的圆环+中心点。
    fn into(self) -> Element<M> {
        let diameter = self.size.icon_size().token();
        let color = tone_color(self.tone);
        let ring = Frame::<M>::row()
            .width(SizeRule::fixed(diameter))
            .height(SizeRule::fixed(diameter))
            .justify(MainAxis::Center)
            .align(CrossAxis::Center)
            .radius(tokens::RADIUS_FULL)
            .border(color, tokens::BORDER_2)
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_2))
                    .height(SizeRule::fixed(tokens::SPACE_2))
                    .radius(tokens::RADIUS_FULL)
                    .background(color),
            );
        FocusScope::new(ring)
            .role(Role::Progress)
            .name(self.name.as_str().to_owned())
            // 不定进度：范围 0..1、无当前值（value=None 表达不确定态）。
            .range(RangeValue::indeterminate(0.0, 1.0))
            .trap(false)
            .into()
    }
}
