//! `ListRow<M>`：列表/集合中的一行，排版条目内容并表达选中、激活。
//!
//! 规则（kernel-components.md「ListRow」、component-api-contract §5.3）：
//! - `title` 是必需纯文本（也是可访问名称来源；空/仅空白是静态校验错误），`description`（`type.caption`
//!   语义）与 `meta` 是单行省略纯文本；`leading`/`trailing` 是任意 `Element` 槽位（头像/图标/选择控件、
//!   行内动作如 `IconButton`）；
//! - 布局：行内 `Frame::row`（leading?、文本列 `VStack`(title + description?) 以 `Fill(1)` 承担剩余空间
//!   → 等价于 Spacer 把 meta/trailing 推到行尾、meta?、trailing?），padding/gap/圆角/最小高度全来自
//!   token；可选 `fixed_height(Token<Length>)` 固定行高；
//! - 有 `on_press` 时整行是 `Pressable`（role `ListItem`、名称=title、selected、disabled、
//!   `focus_radius`；Enter 立即激活、Space 释放激活、指针单击激活 → `on_press(M)`；disabled 不发）；
//!   基础表面 `color.bg.surface`，hover/pressed/selected/disabled 由运行时状态层按权重叠画；文本列/
//!   meta 槽位属于行内容，leading/trailing 槽位随 `Element: Clone`（共享不可变节点）在状态闭包重求值
//!   时保持；
//! - 没有 `on_press` 时不显示可按压反馈：非交互静态行（`Frame`），`selected` 直接以 `color.state.selected`
//!   作为行背景表达、`disabled` 只影响文字 tone；不建立 `ListItem` 语义（已知边界，见组件 README）。

use gelv_token::{Length, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::semantics::Role;
use gelv_ui::{
    CrossAxis, Element, Frame, InteractionState, Pressable, SizeRule, Text, TextOverflow, TextTone,
    TextWrap, VStack, tokens,
};

/// 空标题的静态诊断（可访问名称来源）。
pub(crate) const LIST_ROW_EMPTY_TITLE: &str = "ListRow 标题不能为空（可访问名称来源）";

/// 行水平内边距（12dp）。
const ROW_PADDING_X: Token<Length> = tokens::SPACE_4;
/// 行垂直内边距（8dp）。
const ROW_PADDING_Y: Token<Length> = tokens::SPACE_3;
/// 行内容间距（8dp）。
const ROW_GAP: Token<Length> = tokens::SPACE_3;
/// 行默认最小高度（48dp；随内容高度时不低于它）。
const ROW_MIN_HEIGHT: Token<Length> = tokens::SPACE_8;
/// 标题与摘要之间的间距（2dp）。
const ROW_TEXT_GAP: Token<Length> = tokens::SPACE_1;
/// 行圆角（4dp；选中/状态层/焦点环圆角同源）。
const ROW_RADIUS: Token<Length> = tokens::RADIUS_2;

/// 列表/集合中的一行（`M: Clone + 'static`）。
///
/// `new(title)` 必填纯文本标题；`leading`/`trailing(impl Into<Element<M>>)` 命名槽位；`description`/
/// `meta` 是纯文本单行省略字段；`selected(bool)` 默认 false（父层传入）；`disabled(bool)`；
/// `fixed_height(Token<Length>)` 默认随内容高度；`on_press(M)` 在 Enter/Space（焦点在该行时）或指针
/// 单击时发出（disabled 不发）。没有 `on_press` 的行不显示可按压反馈。
pub struct ListRow<M: Clone + 'static> {
    title: String,
    leading: Option<Element<M>>,
    description: Option<String>,
    meta: Option<String>,
    trailing: Option<Element<M>>,
    selected: bool,
    disabled: bool,
    fixed_height: Option<Token<Length>>,
    on_press: Option<M>,
}

impl<M: Clone + 'static> ListRow<M> {
    /// 以必需的标题构造一行：标题是纯文本，也是行的可访问名称来源（空/仅空白是静态校验错误）。
    #[must_use]
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            leading: None,
            description: None,
            meta: None,
            trailing: None,
            selected: false,
            disabled: false,
            fixed_height: None,
            on_press: None,
        }
    }

    /// leading 槽位：头像、图标或选择控件（任意 `Element<M>`；随行布局排在标题之前）。
    #[must_use]
    pub fn leading(mut self, content: impl Into<Element<M>>) -> Self {
        self.leading = Some(content.into());
        self
    }

    /// 摘要：纯文本，`type.caption` 语义，单行省略（默认 Secondary tone，禁用为 Disabled）。
    #[must_use]
    pub fn description(mut self, text: impl Into<String>) -> Self {
        self.description = Some(text.into());
        self
    }

    /// 元信息：纯文本（如时间），`type.caption` 语义，单行省略（排在 trailing 之前、行尾对齐）。
    #[must_use]
    pub fn meta(mut self, text: impl Into<String>) -> Self {
        self.meta = Some(text.into());
        self
    }

    /// trailing 槽位：行内动作（如 `IconButton`；其自身是 Pressable，命中时优先于行激活）。
    #[must_use]
    pub fn trailing(mut self, content: impl Into<Element<M>>) -> Self {
        self.trailing = Some(content.into());
        self
    }

    /// 选中状态（默认 false；由父层传入；可交互行由运行时状态层叠画 `color.state.selected`，
    /// 非交互行直接以该 token 作行背景）。
    #[must_use]
    pub fn selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }

    /// 禁用（默认 false；可交互行不激活/不发消息/不参与焦点，文字 tone 转 Disabled）。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 固定行高 token（默认随内容高度；不接像素，高度取语义长度 token）。
    #[must_use]
    pub fn fixed_height(mut self, height: Token<Length>) -> Self {
        self.fixed_height = Some(height);
        self
    }

    /// 激活时发出的消息值（Enter/Space 当焦点在行上或指针单击时恰好一次；disabled 不发）。
    #[must_use]
    pub fn on_press(mut self, message: M) -> Self {
        self.on_press = Some(message);
        self
    }
}

/// 行视觉与几何的只读规格（构建内容用；与消息无关）。
struct RowSpec {
    title: String,
    description: Option<String>,
    meta: Option<String>,
    selected: bool,
    disabled: bool,
    fixed_height: Option<Token<Length>>,
}

/// 行内容闭包/静态行共用：把各槽位与纯文本字段排成一行。
///
/// `interactive` 为真时（有 `on_press`）：基础表面 `BG_SURFACE`（hover/pressed/selected/disabled 由
/// 运行时状态层叠画）；否则静态行：`selected` 直接铺 `STATE_SELECTED`、无任何 hover/pressed 反馈。
#[allow(clippy::too_many_arguments)]
fn row_content<M: Clone + 'static>(
    spec: &RowSpec,
    leading: Option<Element<M>>,
    trailing: Option<Element<M>>,
    interactive: bool,
    state: &InteractionState,
) -> Element<M> {
    let disabled = spec.disabled || state.disabled();
    let title_tone = if disabled {
        TextTone::Disabled
    } else {
        TextTone::Primary
    };
    let secondary_tone = if disabled {
        TextTone::Disabled
    } else {
        TextTone::Secondary
    };
    let mut row = Frame::<M>::row()
        .width(SizeRule::fill(FillWeight::ONE))
        .min_height(ROW_MIN_HEIGHT)
        .padding_x(ROW_PADDING_X)
        .padding_y(ROW_PADDING_Y)
        .gap(ROW_GAP)
        .align(CrossAxis::Center)
        .radius(ROW_RADIUS);
    if let Some(height) = spec.fixed_height {
        row = row.height(SizeRule::fixed(height));
    }
    if interactive {
        row = row.background(tokens::BG_SURFACE);
    } else if spec.selected {
        row = row.background(tokens::STATE_SELECTED);
    }
    if let Some(leading) = leading {
        row = row.child(leading);
    }
    // 文本列以 Fill(1) 吃掉剩余水平空间：等价于在它之后放 Spacer 把 meta/trailing 推到行尾，
    // 同时让 title/description 在有限宽度里单行省略。
    let mut text_col = VStack::<M>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .gap(ROW_TEXT_GAP);
    text_col = text_col.child(
        Text::body(spec.title.clone())
            .tone(title_tone)
            .wrap(TextWrap::NoWrap)
            .max_lines(1)
            .overflow(TextOverflow::Ellipsis),
    );
    if let Some(description) = &spec.description {
        text_col = text_col.child(
            Text::caption(description.clone())
                .tone(secondary_tone)
                .wrap(TextWrap::NoWrap)
                .max_lines(1)
                .overflow(TextOverflow::Ellipsis),
        );
    }
    row = row.child(text_col);
    if let Some(meta) = &spec.meta {
        row = row.child(
            Text::caption(meta.clone())
                .tone(secondary_tone)
                .wrap(TextWrap::NoWrap)
                .max_lines(1)
                .overflow(TextOverflow::Ellipsis),
        );
    }
    if let Some(trailing) = trailing {
        row = row.child(trailing);
    }
    row.into()
}

// 契约（component-api-contract §3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<M: Clone + 'static> Into<Element<M>> for ListRow<M> {
    /// 空标题返回只带诊断的元素（`validate` 返回可读错误）；有 `on_press` 展开为 `Pressable`
    /// （role `ListItem`、名称=标题、selected/disabled、on_press）+ 行内容闭包；否则为静态 `Frame` 行。
    fn into(self) -> Element<M> {
        if self.title.trim().is_empty() {
            return Element::diagnostic(LIST_ROW_EMPTY_TITLE);
        }
        let spec = RowSpec {
            title: self.title.clone(),
            description: self.description,
            meta: self.meta,
            selected: self.selected,
            disabled: self.disabled,
            fixed_height: self.fixed_height,
        };
        if let Some(message) = self.on_press {
            let name = self.title;
            let selected = self.selected;
            let disabled = self.disabled;
            let leading = self.leading;
            let trailing = self.trailing;
            // 状态闭包每次求值都从捕获的槽位克隆（Element::clone 共享同一不可变节点）重建行内容：
            // hover/pressed 等状态变化时槽位不丢失，也不会被移动消耗。
            let pressable = Pressable::<M>::new(move |state| {
                row_content(&spec, leading.clone(), trailing.clone(), true, &state)
            })
            .role(Role::ListItem)
            .name(name)
            .selected(selected)
            .disabled(disabled)
            .focus_radius(ROW_RADIUS)
            .on_press(message);
            return pressable.into();
        }
        row_content(
            &spec,
            self.leading,
            self.trailing,
            false,
            &InteractionState::default(),
        )
    }
}

#[cfg(test)]
mod tests {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    #[test]
    fn row_metrics_are_semantic_length_tokens() {
        assert_eq!(ROW_PADDING_X.key(), "space.4");
        assert_eq!(ROW_PADDING_Y.key(), "space.3");
        assert_eq!(ROW_GAP.key(), "space.3");
        assert_eq!(ROW_MIN_HEIGHT.key(), "space.8");
        assert_eq!(ROW_TEXT_GAP.key(), "space.1");
        assert_eq!(ROW_RADIUS.key(), "radius.2");
        assert_eq!(tokens::BG_SURFACE.key(), "color.bg.surface");
        assert_eq!(tokens::STATE_SELECTED.key(), "color.state.selected");
        assert!(LIST_ROW_EMPTY_TITLE.contains("ListRow 标题不能为空"));
    }
}
