//! 变体语义色与控件度量的内部选择（crate 私有）：只选语义 token，不改色/不混色。
//!
//! 规则（color-surfaces §5）：颜色变化通过语义 token 选择、不在组件里做亮度变换；中性表面
//! （secondary/quiet）的 hover/pressed 使用共享状态层 token `color.state.hover/pressed`，
//! 强调/危险表面使用各自语义组的 hover/pressed 角色；disabled 用 `color.bg.disabled`/
//! `color.text.disabled`（或中性表面不铺底），不做整体 opacity。焦点环由运行时焦点层绘制，
//! 不进内容闭包的颜色选择。

use gelv_token::{Color, Length, Token};
use gelv_ui::icons::IconGlyph;
use gelv_ui::tokens;
use gelv_ui::{CrossAxis, Element, Frame, IconSize, MainAxis, SizeRule, TextTone};

/// 控件变体（Button 与 IconButton 共用；IconButton 的 `new`/`quiet` 等价 Quiet）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ControlVariant {
    Primary,
    Secondary,
    Quiet,
    Danger,
}

/// 控件内容/图标使用的一套语义色。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ControlPalette {
    pub(crate) background: Option<Token<Color>>,
    pub(crate) border: Option<(Token<Color>, Token<Length>)>,
    pub(crate) text: TextTone,
}

/// 控件度量（全部 token；测试以真实主题快照解析 dp 核对）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ControlMetrics {
    pub(crate) height: Token<Length>,
    pub(crate) padding_x: Token<Length>,
    pub(crate) gap: Token<Length>,
    pub(crate) radius: Token<Length>,
    pub(crate) hit_min: Token<Length>,
    pub(crate) icon: IconSize,
}

/// 控件圆角（6dp）与聚焦环圆角同源。
pub(crate) const CONTROL_RADIUS: Token<Length> = tokens::RADIUS_3;
/// 控件文字/图标水平内边距（12dp）。
pub(crate) const CONTROL_PADDING_X: Token<Length> = tokens::SPACE_4;
/// 图标与标签间距（4dp）。
pub(crate) const CONTROL_GAP: Token<Length> = tokens::SPACE_2;
/// Badge 水平内边距（8dp）。
pub(crate) const BADGE_PADDING_X: Token<Length> = tokens::SPACE_3;
/// Badge 垂直内边距（2dp）。
pub(crate) const BADGE_PADDING_Y: Token<Length> = tokens::SPACE_1;
/// Badge 状态点与文本间距（2dp）。
pub(crate) const BADGE_GAP: Token<Length> = tokens::SPACE_1;
/// Badge 状态点直径（4dp，装饰性，语义隐藏）。
pub(crate) const BADGE_DOT: Token<Length> = tokens::SPACE_2;
/// 加载忙态静态圆点直径（8dp，装饰性，语义隐藏）。
pub(crate) const BUSY_DOT: Token<Length> = tokens::SPACE_3;

/// 给定控件尺寸档的度量映射（高度 `size.control.*`、图标槽 `size.icon.*`、间隔/圆角/命中下限）。
#[must_use]
pub(crate) fn control_metrics(size: crate::ControlSize) -> ControlMetrics {
    ControlMetrics {
        height: size.token(),
        padding_x: CONTROL_PADDING_X,
        gap: CONTROL_GAP,
        radius: CONTROL_RADIUS,
        hit_min: tokens::HIT_MIN,
        icon: size.icon_size(),
    }
}

/// 按变体、disabled/loading 与 hover/pressed 选择语义色：pressed 优先于 hover；disabled 常驻；
/// loading 阻止激活且保持默认色（忙态由静态圆点表达），不绘制 hover/pressed。
#[must_use]
#[allow(clippy::fn_params_excessive_bools)] // 直接对应 InteractionState 的四个状态位与组件属性。
pub(crate) fn control_palette(
    variant: ControlVariant,
    disabled: bool,
    loading: bool,
    hovered: bool,
    pressed: bool,
) -> ControlPalette {
    if disabled {
        return match variant {
            ControlVariant::Primary | ControlVariant::Danger => ControlPalette {
                background: Some(tokens::BG_DISABLED),
                border: None,
                text: TextTone::Disabled,
            },
            ControlVariant::Secondary => ControlPalette {
                background: Some(tokens::BG_DISABLED),
                border: Some((tokens::BORDER_SUBTLE, tokens::BORDER_1)),
                text: TextTone::Disabled,
            },
            ControlVariant::Quiet => ControlPalette {
                background: None,
                border: None,
                text: TextTone::Disabled,
            },
        };
    }
    let active = !loading && (hovered || pressed);
    match variant {
        ControlVariant::Primary => {
            let background = if !active {
                tokens::ACCENT_DEFAULT
            } else if pressed {
                tokens::ACCENT_PRESSED
            } else {
                tokens::ACCENT_HOVER
            };
            ControlPalette {
                background: Some(background),
                border: None,
                text: TextTone::OnAccent,
            }
        }
        ControlVariant::Danger => {
            let background = if !active {
                tokens::DANGER_DEFAULT
            } else if pressed {
                tokens::DANGER_PRESSED
            } else {
                tokens::DANGER_HOVER
            };
            ControlPalette {
                background: Some(background),
                border: None,
                text: TextTone::OnAccent,
            }
        }
        ControlVariant::Secondary => {
            let background = if !active {
                tokens::BG_SURFACE
            } else if pressed {
                tokens::STATE_PRESSED
            } else {
                tokens::STATE_HOVER
            };
            ControlPalette {
                background: Some(background),
                border: Some((tokens::BORDER_DEFAULT, tokens::BORDER_1)),
                text: TextTone::Primary,
            }
        }
        ControlVariant::Quiet => {
            let background = if !active {
                None
            } else if pressed {
                Some(tokens::STATE_PRESSED)
            } else {
                Some(tokens::STATE_HOVER)
            };
            ControlPalette {
                background,
                border: None,
                text: TextTone::Primary,
            }
        }
    }
}

/// 静态忙态指示（批 4 `Spinner` 之前的静态表达）：图标槽大小的居中圆点，装饰性隐藏，不旋转图标。
#[must_use]
pub(crate) fn busy_indicator<M: Clone + 'static>(icon: IconSize, tone: TextTone) -> Element<M> {
    let dot = gelv_ui::Box::new()
        .width(SizeRule::fixed(BUSY_DOT))
        .height(SizeRule::fixed(BUSY_DOT))
        .radius(tokens::RADIUS_FULL)
        .background(tone.color_token());
    Frame::row()
        .width(SizeRule::fixed(icon.token()))
        .height(SizeRule::fixed(icon.token()))
        .justify(MainAxis::Center)
        .align(CrossAxis::Center)
        .child(dot)
        .into()
}

/// 装饰性按钮图标（尺寸由控件尺寸档决定，tone 随按钮状态，语义隐藏）。
#[must_use]
pub(crate) fn decorative_icon(icon: gelv_ui::Icon, size: IconSize, tone: TextTone) -> IconGlyph {
    IconGlyph::new(icon).size(size).tone(tone).decorative(true)
}
