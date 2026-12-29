//! `Tabs<K, M>` / `TabItem<K, M>`：在同一上下文切换并列内容视图的组织组件。
//!
//! 规则（kernel-components.md「Tabs」、component-api-contract §5.3）：
//! - 当前选中 key 由父层持有（`Tabs::new(selected, tabs)`）；同一时刻一个选中项；`on_change(key)` 只在
//!   激活另一个启用标签时发一次；选中状态由父层更新后重建视图；
//! - 标签条是 `FocusScope`（role `TabList`、可选名称）+ 横向 `FollowFocus` roving：Tab 进入选中标签、
//!   左右方向键在启用的标签间移动并自动激活、Home/End 到首尾、首尾环绕；禁用标签跳过、不可聚焦；
//! - 每个标签是 `Pressable`（role `Tab`，名称=label，selected=key==selected，disabled）；标签只放短
//!   文本与可选小图标（不接受任意 Element）；选中指示线用 `color.accent.default`，文字/图标随状态选
//!   tone，hover/pressed 直接用共享状态层 token（标签无基础表面，运行时不重复叠层）；
//! - **只挂载选中标签的面板**：未选 `TabItem::panel` 在 `Into<Element<M>>` 构建时被丢弃，不进元素树、
//!   不占布局、不绑定句柄、不命中；面板包一层 `FocusScope`（role `TabPanel`、`semantic_id = panel-N`），
//!   选中标签 `controls(panel-N)`（tab → panel 单向；`labelled_by` 只能指向静态文本，反向关联缺口）；
//!   相对语义 id 在 Tabs 根的 `semantic_scope` 内唯一；
//! - 静态校验（`Element::validate()` 返回契约错误表原文前缀的可读诊断）：空 tabs、`TabItem` 空 label、
//!   重复 key、selected key 不在标签集合、选中标签缺少面板。

use std::rc::Rc;

use gelv_token::{Length, Token};
use gelv_ui::box_model::FillWeight;
use gelv_ui::icons::IconGlyph;
use gelv_ui::semantics::{Collection, Role, SemanticId};
use gelv_ui::{
    AccessibleName, Box, CrossAxis, Element, FocusScope, Frame, HStack, InteractionState, MainAxis,
    Pressable, RovingActivation, RovingAxis, RovingFocus, SizeRule, Text, TextOverflow, TextTone,
    TextWrap, VStack, tokens,
};

use crate::{ControlSize, IconName};

/// `TabItem` 空标签的静态诊断（可访问名称来源）。
pub(crate) const TAB_ITEM_EMPTY_LABEL: &str = "TabItem 标签不能为空（可访问名称来源）";
/// 空 tabs 的静态诊断。
pub(crate) const TABS_EMPTY: &str = "Tabs 至少需要一个标签";
/// 重复 key 的静态诊断（`K: Clone + Eq` 无 `Debug`/`Display`，消息不含 key 值，见过程记录）。
pub(crate) const TABS_DUPLICATE_KEY: &str = "Tabs 标签 key 重复";
/// selected key 不在标签集合的静态诊断（同上不含 key 值）。
pub(crate) const TABS_SELECTED_MISSING: &str = "Tabs 选中 key 不在标签集合";
/// 选中标签缺面板的静态诊断（只挂载选中标签面板，因此选中的那个必须有面板）。
pub(crate) const TABS_SELECTED_MISSING_PANEL: &str = "Tabs 选中标签缺少面板";

/// 标签水平内边距（8dp）。
const TAB_PADDING_X: Token<Length> = tokens::SPACE_3;
/// 标签图标与文字间距（4dp）。
const TAB_GAP: Token<Length> = tokens::SPACE_2;
/// 选中指示线高度（2dp，`border.2`）。
const TAB_INDICATOR: Token<Length> = tokens::BORDER_2;
/// 选中指示线宽度（32dp；在标签底部水平居中，内容宽标签下不依赖 Text 宽度）。
const TAB_INDICATOR_WIDTH: Token<Length> = tokens::SPACE_7;
/// 标签圆角（6dp；hover/pressed 状态层与焦点环圆角同源）。
const TAB_RADIUS: Token<Length> = tokens::RADIUS_3;
/// 相邻标签间距（2dp）。
const TAB_BAR_GAP: Token<Length> = tokens::SPACE_1;
/// 标签条与面板的间距（8dp）。
const TABS_GAP: Token<Length> = tokens::SPACE_3;

/// 标签项：稳定 key、可见文本标签（也是可访问名称）、可选装饰小图标、禁用与关联面板。
pub struct TabItem<K, M: Clone + 'static> {
    key: K,
    label: String,
    icon: Option<IconName>,
    disabled: bool,
    panel: Option<Element<M>>,
}

impl<K: Clone + Eq + 'static, M: Clone + 'static> TabItem<K, M> {
    /// 用稳定 key 与可见文本标签构造标签项（label 同时是可访问名称；空/仅空白是静态校验错误）。
    #[must_use]
    pub fn new(key: K, label: impl Into<String>) -> Self {
        Self {
            key,
            label: label.into(),
            icon: None,
            disabled: false,
            panel: None,
        }
    }

    /// 可选小图标（装饰性隐藏；尺寸由 Tabs 的 ControlSize 映射 `size.icon.*`，tone 随标签状态）。
    #[must_use]
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// 禁用（默认 false；不参与 roving 焦点移动、不可点击、不会触发 on_change）。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }

    /// 与该标签关联的面板内容（只有选中标签的面板进入元素树；未选面板不挂载）。
    #[must_use]
    pub fn panel(mut self, panel: impl Into<Element<M>>) -> Self {
        self.panel = Some(panel.into());
        self
    }
}

/// 标签页组件：`selected` 由父层持有；同一时刻一个选中项，`on_change(K)` 在激活另一个启用标签时一次。
///
/// 标签条为 `FocusScope`（role `TabList`）+ 横向 `FollowFocus` roving（左右方向键移动并自动激活、
/// Home/End 到首尾）；标签是 `Pressable`（role `Tab`）。只挂载选中标签的面板（role `TabPanel`、`semantic_id = panel-N`；
/// 选中标签 `controls(panel-N)` 单向关联，反向 `labelled_by` 缺口）。`size(ControlSize)` 默认 Md（标签高度 `size.control.*`、
/// 图标 `size.icon.*`）；`width`/`height` 默认 `Fill(1)`；`label` 是 tablist 可访问名称（可选）。
pub struct Tabs<K, M: Clone + 'static> {
    selected: K,
    items: Vec<TabItem<K, M>>,
    label: Option<AccessibleName>,
    size: ControlSize,
    width: Option<SizeRule>,
    height: Option<SizeRule>,
    on_change: Option<Rc<dyn Fn(K) -> M>>,
}

impl<K: Clone + Eq + 'static, M: Clone + 'static> Tabs<K, M> {
    /// 以父层持有的选中 key 与标签项集合构造：selected 必须在 tabs 集合内（静态校验）。
    #[must_use]
    pub fn new(selected: K, tabs: impl IntoIterator<Item = TabItem<K, M>>) -> Self {
        Self {
            selected,
            items: tabs.into_iter().collect(),
            label: None,
            size: ControlSize::Md,
            width: None,
            height: None,
            on_change: None,
        }
    }

    /// tablist 可访问名称（可选；非空由 `AccessibleName` 构造期保证）。
    #[must_use]
    pub fn label(mut self, name: impl Into<AccessibleName>) -> Self {
        self.label = Some(name.into());
        self
    }

    /// 尺寸档（默认 Md）：标签高度取 `size.control.*`、图标槽取 `size.icon.*`。
    #[must_use]
    pub fn size(mut self, size: ControlSize) -> Self {
        self.size = size;
        self
    }

    /// 宽度规则（默认 `Fill(1)`）。
    #[must_use]
    pub fn width(mut self, rule: SizeRule) -> Self {
        self.width = Some(rule);
        self
    }

    /// 高度规则（默认 `Fill(1)`）。
    #[must_use]
    pub fn height(mut self, rule: SizeRule) -> Self {
        self.height = Some(rule);
        self
    }

    /// 激活另一个启用标签时发出的消息映射（`Fn(K) -> M` 可多次调用；点击或 roving 自动激活时一次）。
    #[must_use]
    pub fn on_change(mut self, map: impl Fn(K) -> M + 'static) -> Self {
        self.on_change = Some(Rc::new(map));
        self
    }
}

/// 标签语义 id（相对 Tabs 根的 `semantic_scope`；用声明下标保证同集合内唯一、Tabs 实例间由作用域隔离）。
fn tab_semantic_id(index: usize) -> SemanticId {
    SemanticId::new(format!("tab-{index}")).expect("生成的标签语义 id 合法")
}

/// 面板语义 id（同上）。
fn panel_semantic_id(index: usize) -> SemanticId {
    SemanticId::new(format!("panel-{index}")).expect("生成的面板语义 id 合法")
}

/// 标签内容闭包：列（标签行 + 底部选中指示线）；高度 = `size.control.*`；图标装饰隐藏、尺寸随
/// ControlSize；文字短标签单行省略；tone 随选中/禁用/状态；标签无基础表面（状态层 token 由闭包
/// 直接按 InteractionState 选择，运行时不重复叠层）；选中指示线用 `color.accent.default`。
#[allow(clippy::too_many_arguments)]
fn tab_content<M: Clone + 'static>(
    label: &str,
    icon: Option<IconName>,
    selected: bool,
    disabled: bool,
    size: ControlSize,
    state: &InteractionState,
) -> Element<M> {
    let disabled = disabled || state.disabled();
    let tone = if disabled {
        TextTone::Disabled
    } else if selected {
        TextTone::Primary
    } else {
        TextTone::Secondary
    };
    let background = if disabled {
        None
    } else if state.pressed() {
        Some(tokens::STATE_PRESSED)
    } else if state.hovered() {
        Some(tokens::STATE_HOVER)
    } else {
        None
    };
    // 内容宽标签（列宽 Hug = 标签行自然宽或指示线宽 32dp 的较大者）：标签行高度 Fill(1) 吃掉
    // 固定高度中除指示线 2dp 外的空间；列 .align(Center) 让标签行与短指示线水平居中。
    let mut label_row = Frame::<M>::row()
        .height(SizeRule::fill(FillWeight::ONE))
        .padding_x(TAB_PADDING_X)
        .gap(TAB_GAP)
        .justify(MainAxis::Center)
        .align(CrossAxis::Center);
    if let Some(icon) = icon {
        label_row = label_row.child(
            IconGlyph::new(icon)
                .size(size.icon_size())
                .tone(tone)
                .decorative(true),
        );
    }
    label_row = label_row.child(
        Text::label(label)
            .tone(tone)
            .wrap(TextWrap::NoWrap)
            .max_lines(1)
            .overflow(TextOverflow::Ellipsis),
    );
    let mut indicator = Box::new()
        .width(SizeRule::fixed(TAB_INDICATOR_WIDTH))
        .height(SizeRule::fixed(TAB_INDICATOR));
    if selected {
        indicator = indicator.background(tokens::ACCENT_DEFAULT);
    }
    let mut frame = Frame::<M>::column()
        .height(SizeRule::fixed(size.token()))
        .align(CrossAxis::Center)
        .radius(TAB_RADIUS)
        .child(label_row)
        .child(indicator);
    if let Some(background) = background {
        frame = frame.background(background);
    }
    frame.into()
}

// 契约（component-api-contract §3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into)]
impl<K: Clone + Eq + 'static, M: Clone + 'static> Into<Element<M>> for Tabs<K, M> {
    /// 展开为根 `VStack`（`semantic_scope` → 标签条 + 选中面板）：先做静态校验，作者错误返回只带诊断
    /// 的元素；未选标签的 panel 在此丢弃（不进入元素树）。
    fn into(mut self) -> Element<M> {
        // 静态校验：空 tabs → 空 label → 重复 key → selected 不在集合 → 选中标签缺面板。
        if self.items.is_empty() {
            return Element::diagnostic(TABS_EMPTY);
        }
        if self.items.iter().any(|tab| tab.label.trim().is_empty()) {
            return Element::diagnostic(TAB_ITEM_EMPTY_LABEL);
        }
        let duplicate = self
            .items
            .iter()
            .enumerate()
            .any(|(index, tab)| self.items[..index].iter().any(|other| other.key == tab.key));
        if duplicate {
            return Element::diagnostic(TABS_DUPLICATE_KEY);
        }
        let Some(selected_index) = self.items.iter().position(|tab| tab.key == self.selected)
        else {
            return Element::diagnostic(TABS_SELECTED_MISSING);
        };
        let Some(selected_panel) = self
            .items
            .get_mut(selected_index)
            .and_then(|tab| tab.panel.take())
        else {
            return Element::diagnostic(TABS_SELECTED_MISSING_PANEL);
        };
        let size = self.size;
        let total = self.items.len();
        let mut tab_elements: Vec<Element<M>> = Vec::with_capacity(total);
        for (index, tab) in self.items.iter().enumerate() {
            let is_selected = index == selected_index;
            let name = tab.label.clone();
            let icon = tab.icon;
            let disabled = tab.disabled;
            let on_change = self.on_change.clone();
            let key = tab.key.clone();
            let content_label = tab.label.clone();
            let mut pressable = Pressable::<M>::new(move |state| {
                tab_content(&content_label, icon, is_selected, disabled, size, &state)
            })
            .role(Role::Tab)
            .name(name)
            .selected(is_selected)
            .disabled(disabled)
            .collection(Collection::item(total, index))
            .focus_radius(TAB_RADIUS)
            .semantic_id(tab_semantic_id(index));
            if is_selected {
                pressable = pressable.controls(panel_semantic_id(index));
            }
            // 激活另一个启用标签才产生 on_change；选中标签与禁用标签不挂激活消息（FollowFocus 移动
            // 或指针点击到此都不发消息）。
            if !disabled
                && !is_selected
                && let Some(on_change) = on_change
            {
                let key = key.clone();
                pressable = pressable.on_press_with(move || on_change(key.clone()));
            }
            tab_elements.push(pressable.into());
        }
        let tab_bar = HStack::<M>::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .gap(TAB_BAR_GAP)
            .align(CrossAxis::Center)
            .children(tab_elements);
        let mut tab_list = FocusScope::new(tab_bar)
            .roving(
                RovingFocus::new(RovingAxis::Horizontal, RovingActivation::FollowFocus)
                    .home_end(true),
            )
            .role(Role::TabList)
            .collection(Collection::container(total));
        if let Some(label) = &self.label {
            tab_list = tab_list.name(label.as_str().to_owned());
        }
        // 语义关联：选中标签以 `controls(panel-N)` 指向面板（tab → panel 单向）。反向 `panel.labelled_by(tab)`
        // 在 runtime-uia 的语义模型下非法：`labelled_by`/`described_by`/`error_message` 只能指向静态文本
        // （`Text`/`Heading`），标签是 `tab` 节点会报「语义关系目标类型不符」；反向关联记录为缺口。
        let panel = FocusScope::new(selected_panel)
            .role(Role::TabPanel)
            .semantic_id(panel_semantic_id(selected_index));
        let width = self
            .width
            .unwrap_or_else(|| SizeRule::fill(FillWeight::ONE));
        let height = self
            .height
            .unwrap_or_else(|| SizeRule::fill(FillWeight::ONE));
        let root: Element<M> = VStack::<M>::new()
            .width(width)
            .height(height)
            .gap(TABS_GAP)
            .child(tab_list)
            .child(panel)
            .into();
        // 根开语义作用域：标签/面板的相对 id（tab-N / panel-N）在 Tabs 实例内唯一，多个 Tabs 并存不冲突。
        root.semantic_scope()
    }
}

#[cfg(test)]
mod tests {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    #[test]
    fn tab_metrics_and_indicator_are_semantic_tokens() {
        assert_eq!(TAB_PADDING_X.key(), "space.3");
        assert_eq!(TAB_GAP.key(), "space.2");
        assert_eq!(TAB_INDICATOR.key(), "border.2");
        assert_eq!(TAB_INDICATOR_WIDTH.key(), "space.7");
        assert_eq!(TAB_RADIUS.key(), "radius.3");
        assert_eq!(TAB_BAR_GAP.key(), "space.1");
        assert_eq!(TABS_GAP.key(), "space.3");
        assert_eq!(tokens::ACCENT_DEFAULT.key(), "color.accent.default");
        assert_eq!(tokens::STATE_HOVER.key(), "color.state.hover");
        assert_eq!(tokens::STATE_PRESSED.key(), "color.state.pressed");
        assert_eq!(tab_semantic_id(0).as_str(), "tab-0");
        assert_eq!(panel_semantic_id(2).as_str(), "panel-2");
        assert!(TAB_ITEM_EMPTY_LABEL.contains("TabItem 标签不能为空"));
        assert!(TABS_SELECTED_MISSING.contains("Tabs 选中 key 不在标签集合"));
    }
}
