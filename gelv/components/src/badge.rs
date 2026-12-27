//! `Badge`：简短计数/状态/标签（neutral/accent/success/warning/danger，可选装饰性状态点）。

use gelv_token::{Color, Token};
use gelv_ui::{Box, CrossAxis, Element, Frame, MainAxis, SizeRule, Text, TextTone, tokens};

use crate::palette::{BADGE_DOT, BADGE_GAP, BADGE_PADDING_X, BADGE_PADDING_Y};

/// Badge 变体。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BadgeVariant {
    Neutral,
    Accent,
    Success,
    Warning,
    Danger,
}

/// 简短计数/状态/标签（无事件、不可聚焦；计数/状态点含义由文本表达，颜色不是唯一线索）。
///
/// 文本用 `Text::caption`（type.caption），表面/文本/状态点只取语义 token；`dot(true)` 加一个
/// 与文本同色的 4dp 圆点，纯装饰（不建语义节点）；文本子节点本身进入语义树（可读）。
/// 空或仅空白的文本是静态校验错误（Badge 的含义必须由文本表达，点/颜色不单独承载语义）。
pub struct Badge {
    variant: BadgeVariant,
    text: String,
    dot: bool,
}

impl Badge {
    fn with_variant(variant: BadgeVariant, text: impl Into<String>) -> Self {
        Self {
            variant,
            text: text.into(),
            dot: false,
        }
    }

    /// neutral 变体（`color.bg.subtle` 表面 + 次要文字）。
    #[must_use]
    pub fn neutral(text: impl Into<String>) -> Self {
        Self::with_variant(BadgeVariant::Neutral, text)
    }

    /// accent 变体（`color.accent.default` 表面 + onaccent 文字）。
    #[must_use]
    pub fn accent(text: impl Into<String>) -> Self {
        Self::with_variant(BadgeVariant::Accent, text)
    }

    /// success 变体（`color.success.default` 表面 + onaccent 文字）。
    #[must_use]
    pub fn success(text: impl Into<String>) -> Self {
        Self::with_variant(BadgeVariant::Success, text)
    }

    /// warning 变体（`color.warning.default` 表面 + onaccent 文字）。
    #[must_use]
    pub fn warning(text: impl Into<String>) -> Self {
        Self::with_variant(BadgeVariant::Warning, text)
    }

    /// danger 变体（`color.danger.default` 表面 + onaccent 文字）。
    #[must_use]
    pub fn danger(text: impl Into<String>) -> Self {
        Self::with_variant(BadgeVariant::Danger, text)
    }

    /// 可选状态点（默认 false）；点本身装饰隐藏，含义由文本承担。
    #[must_use]
    pub fn dot(mut self, dot: bool) -> Self {
        self.dot = dot;
        self
    }
}

/// 变体 →（表面背景 token、文字/点 tone）（crate 内测试读取）。
#[must_use]
pub(crate) fn badge_palette(variant: BadgeVariant) -> (Token<Color>, TextTone) {
    match variant {
        BadgeVariant::Neutral => (tokens::BG_SUBTLE, TextTone::Secondary),
        BadgeVariant::Accent => (tokens::ACCENT_DEFAULT, TextTone::OnAccent),
        BadgeVariant::Success => (tokens::SUCCESS_DEFAULT, TextTone::OnAccent),
        BadgeVariant::Warning => (tokens::WARNING_DEFAULT, TextTone::OnAccent),
        BadgeVariant::Danger => (tokens::DANGER_DEFAULT, TextTone::OnAccent),
    }
}

// 契约（component-api-contract §3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for Badge {
    /// 展开为全圆角行容器（可选装饰点 + `Text::caption`）。空文本返回静态诊断元素。
    fn into(self) -> Element<M> {
        if self.text.trim().is_empty() {
            return Element::diagnostic("Badge 文本不能为空（含义由文本表达）");
        }
        let (background, tone) = badge_palette(self.variant);
        let mut frame = Frame::<M>::row()
            .gap(BADGE_GAP)
            .justify(MainAxis::Start)
            .align(CrossAxis::Center)
            .padding_x(BADGE_PADDING_X)
            .padding_y(BADGE_PADDING_Y)
            .radius(tokens::RADIUS_FULL)
            .background(background);
        if self.dot {
            let dot = Box::new()
                .width(SizeRule::fixed(BADGE_DOT))
                .height(SizeRule::fixed(BADGE_DOT))
                .radius(tokens::RADIUS_FULL)
                .background(tone.color_token());
            frame = frame.child(dot);
        }
        let text = Text::caption(self.text).tone(tone);
        frame = frame.child(text);
        frame.into()
    }
}
