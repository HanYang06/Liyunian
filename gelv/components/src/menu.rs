//! `Menu<K, M>` / `MenuItem<K>` / `MenuEntry<K>`：动作弹出菜单（映射 `gelv_ui::Popup` 原语）。
//!
//! 单层菜单：触发器（页面提供带自身 `on_press` 的按钮，页面负责切换 `open`）+ 菜单面板；
//! 面板在 `FocusScope`（Role::Menu，`roving(RovingFocus::new(Vertical, OnConfirm).typeahead(true))`）内；
//! 每项 `Pressable`（Role::MenuItem，名称=标签，禁用跳过焦点/激活；Enter/Space 经 OnConfirm 激活一次
//! `on_select(key.clone())`）；`Separator` 为装饰分隔、不聚焦。禁用项、空标签、空字符串 key、重复 key、
//! 无菜单项均为静态校验错误（可读诊断见常量）。触发器 expanded/controls 语义与内容交互节点挂载待运行时
//! 内容 hook（m4-overlays-content）；typeahead 依赖 FocusModel roving。

use std::any::Any;
use std::rc::Rc;

use gelv_ui::icons::IconGlyph;
use gelv_ui::overlays::DismissReason;
use gelv_ui::semantics::{Collection, Role};
use gelv_ui::{
    CrossAxis, Element, FocusScope, Frame, IconSize, InteractionState, OverlayPlacement,
    Popup as UiPopup, Pressable, RovingActivation, RovingAxis, RovingFocus, SizeRule, Text,
    TextTone, tokens,
};

use crate::IconName;
use crate::palette::CONTROL_RADIUS;

/// 没有菜单项的静态诊断。
pub(crate) const MENU_MISSING_ITEMS: &str = "Menu 缺少菜单项";
/// 菜单项标签为空的静态诊断（可见文本也是可访问名称）。
pub(crate) const MENU_ITEM_MISSING_LABEL: &str = "MenuItem 缺少标签（可访问名称来源）";
/// 空字符串 key 的静态诊断（仅对 `&'static str`/`String` key 可判定；其它类型由数据侧保证）。
pub(crate) const MENU_EMPTY_KEY: &str = "Menu 菜单项 key 不能为空";

/// 菜单项：稳定 key、可见标签（也是该项可访问名称）、可选图标/快捷键提示与禁用。
pub struct MenuItem<K> {
    key: K,
    label: String,
    icon: Option<IconName>,
    shortcut: Option<String>,
    disabled: bool,
}

impl<K> MenuItem<K> {
    /// 用稳定 key 与可见标签创建菜单项；空/仅空白标签由 Menu 静态校验拒绝。
    #[must_use]
    pub fn new(key: K, label: impl Into<String>) -> Self {
        Self {
            key,
            label: label.into(),
            icon: None,
            shortcut: None,
            disabled: false,
        }
    }

    /// 可选前置图标（装饰隐藏，尺寸固定 Sm，tone 随禁用状态）。
    #[must_use]
    pub fn icon(mut self, icon: IconName) -> Self {
        self.icon = Some(icon);
        self
    }

    /// 可选快捷键提示文本（只显示，不代替键处理/不注册快捷键）。
    #[must_use]
    pub fn shortcut(mut self, shortcut: impl Into<String>) -> Self {
        self.shortcut = Some(shortcut.into());
        self
    }

    /// 禁用该项（不可聚焦、不激活、不产生 on_select；隐藏 hover/pressed）。
    #[must_use]
    pub fn disabled(mut self, disabled: bool) -> Self {
        self.disabled = disabled;
        self
    }
}

/// 菜单条目：动作项或装饰分隔线（闭枚举，`#[non_exhaustive]`）。
#[non_exhaustive]
pub enum MenuEntry<K> {
    /// 可激活菜单项。
    Item(MenuItem<K>),
    /// 装饰分隔线（不聚焦、不可激活）。
    Separator,
}

impl<K> MenuEntry<K> {
    /// 由菜单项构造条目。
    #[must_use]
    pub fn item(item: MenuItem<K>) -> Self {
        Self::Item(item)
    }

    /// 装饰分隔线条目。
    #[must_use]
    pub const fn separator() -> Self {
        Self::Separator
    }
}

impl<K> From<MenuItem<K>> for MenuEntry<K> {
    fn from(item: MenuItem<K>) -> Self {
        Self::Item(item)
    }
}

/// 单选动作菜单（`K: Clone + Eq + 'static`，`M: Clone + 'static`）。
///
/// 触发器由页面提供（通常为带自身 on_press 的按钮，页面按 on_open_change/on_dismiss 切换 open 并在
/// 下一次渲染传回 `.open(bool)`；Menu 不代发打开消息、不改触发器）。面板内容放在 `Popup` 原语中，
/// `focus_content(true)`（激活、roving、typeahead 由面板内容节点负责）。空键/重复 key/空标签/缺项在
/// `validate()` 按深度优先返回可读诊断；重复诊断用「第 i 项与第 j 项」序号（K 无 Debug 约束）。
pub struct Menu<K, M: Clone + 'static> {
    trigger: Element<M>,
    open: bool,
    items: Vec<MenuEntry<K>>,
    placement: Option<OverlayPlacement>,
    on_select: Option<Rc<dyn Fn(K) -> M>>,
    on_open_change: Option<Rc<dyn Fn(bool) -> M>>,
    on_dismiss: Option<Rc<dyn Fn(DismissReason) -> M>>,
}

impl<K: Clone + Eq + 'static, M: Clone + 'static> Menu<K, M> {
    /// 用触发器创建菜单：默认关闭、无条目（后续 `.items`）、默认位置 Bottom/Start。
    #[must_use]
    pub fn new(trigger: impl Into<Element<M>>) -> Self {
        Self {
            trigger: trigger.into(),
            open: false,
            items: Vec::new(),
            placement: None,
            on_select: None,
            on_open_change: None,
            on_dismiss: None,
        }
    }

    /// 父层持有的打开状态（默认 false）。
    #[must_use]
    pub fn open(mut self, open: bool) -> Self {
        self.open = open;
        self
    }

    /// 菜单条目（`MenuEntry::item`/`MenuEntry::separator` 或 `MenuItem::into()`）；至少一个 Item。
    #[must_use]
    pub fn items(mut self, items: impl IntoIterator<Item = MenuEntry<K>>) -> Self {
        self.items = items.into_iter().collect();
        self
    }

    /// 首选位置（自动避让/翻转/平移由浮层定位模型负责）。
    #[must_use]
    pub fn placement(mut self, placement: OverlayPlacement) -> Self {
        self.placement = Some(placement);
        self
    }

    /// 激活启用项一次时发出 `on_select(key.clone())`；禁用项不触发。
    #[must_use]
    pub fn on_select(mut self, map: impl Fn(K) -> M + 'static) -> Self {
        self.on_select = Some(Rc::new(map));
        self
    }

    /// 打开/关闭请求映射（打开由页面触发器负责；关闭未设 on_dismiss 时发 on_open_change(false)）。
    #[must_use]
    pub fn on_open_change(mut self, map: impl Fn(bool) -> M + 'static) -> Self {
        self.on_open_change = Some(Rc::new(map));
        self
    }

    /// 带原因关闭请求映射（设了它时关闭只发 on_dismiss(reason)）。
    #[must_use]
    pub fn on_dismiss(mut self, map: impl Fn(DismissReason) -> M + 'static) -> Self {
        self.on_dismiss = Some(Rc::new(map));
        self
    }
}

/// 内容闭包捕获的菜单项规格（不含 key/消息）。
#[derive(Clone, Debug, PartialEq, Eq)]
struct MenuItemSpec {
    icon: Option<IconName>,
    shortcut: Option<String>,
    disabled: bool,
}

/// 菜单项内容：可选装饰图标 + 标签 + 可选快捷键提示；hover/pressed 用共享状态层 token（非按钮表面）。
fn menu_item_content<M: Clone + 'static>(
    label: &str,
    spec: MenuItemSpec,
    state: &InteractionState,
) -> Element<M> {
    let disabled = spec.disabled || state.disabled();
    let tone = if disabled {
        TextTone::Disabled
    } else {
        TextTone::Primary
    };
    let mut row = Frame::<M>::row()
        .min_height(tokens::CONTROL_MD)
        .gap(tokens::SPACE_3)
        .align(CrossAxis::Center)
        .padding_x(tokens::SPACE_2)
        .radius(tokens::RADIUS_2);
    if !disabled {
        if state.pressed() {
            row = row.background(tokens::STATE_PRESSED);
        } else if state.hovered() {
            row = row.background(tokens::STATE_HOVER);
        }
    }
    if let Some(icon) = spec.icon {
        row = row.child(
            IconGlyph::new(icon)
                .size(IconSize::Sm)
                .tone(if disabled {
                    TextTone::Disabled
                } else {
                    TextTone::Secondary
                })
                .decorative(true),
        );
    }
    row = row.child(Text::body(label.to_owned()).tone(tone));
    if let Some(shortcut) = spec.shortcut {
        row = row.child(Text::caption(shortcut).tone(TextTone::Muted));
    }
    row.into()
}

/// 仅字符串 key 能判定“空”；其它 key 类型由数据侧保证（不要求 K: Debug/Display）。
fn key_is_empty<K: 'static>(key: &K) -> bool {
    let any = key as &dyn Any;
    if let Some(text) = any.downcast_ref::<&'static str>() {
        text.trim().is_empty()
    } else if let Some(text) = any.downcast_ref::<String>() {
        text.trim().is_empty()
    } else {
        false
    }
}

// 契约（component-api-contract `3.2）：组件在本地 crate、Element 在 gelv_ui，孤儿规则下只实现 Into。
#[allow(clippy::from_over_into, clippy::too_many_lines)]
impl<K: Clone + Eq + 'static, M: Clone + 'static> Into<Element<M>> for Menu<K, M> {
    /// 展开为 `Popup`（触发器 + 菜单面板）；缺项/空标签/空 key/重复 key 返回只带诊断的元素。
    fn into(self) -> Element<M> {
        let mut keys: Vec<&K> = Vec::new();
        for entry in &self.items {
            if let MenuEntry::Item(item) = entry {
                if item.label.trim().is_empty() {
                    return Element::diagnostic(MENU_ITEM_MISSING_LABEL);
                }
                if key_is_empty(&item.key) {
                    return Element::diagnostic(MENU_EMPTY_KEY);
                }
                keys.push(&item.key);
            }
        }
        if keys.is_empty() {
            return Element::diagnostic(MENU_MISSING_ITEMS);
        }
        for (i, left) in keys.iter().enumerate() {
            for (j, right) in keys.iter().enumerate().skip(i + 1) {
                if *left == *right {
                    return Element::diagnostic(format!(
                        "Menu 菜单项 key 重复：第 {} 项与第 {} 项",
                        i + 1,
                        j + 1
                    ));
                }
            }
        }
        let on_select = self.on_select;
        let total_items = self
            .items
            .iter()
            .filter(|entry| matches!(entry, MenuEntry::Item(_)))
            .count();
        let mut item_index = 0_usize;
        let mut children: Vec<Element<M>> = Vec::new();
        for entry in self.items {
            match entry {
                MenuEntry::Separator => {
                    children.push(
                        Frame::<M>::row()
                            .height(SizeRule::fixed(tokens::BORDER_1))
                            .width(SizeRule::fixed(tokens::SPACE_8))
                            .background(tokens::BORDER_SUBTLE)
                            .into(),
                    );
                }
                MenuEntry::Item(item) => {
                    let spec = MenuItemSpec {
                        icon: item.icon,
                        shortcut: item.shortcut.filter(|shortcut| !shortcut.trim().is_empty()),
                        disabled: item.disabled,
                    };
                    let content_label = item.label.clone();
                    let mut pressable = Pressable::<M>::new(move |state| {
                        menu_item_content(&content_label, spec.clone(), &state)
                    })
                    .role(Role::MenuItem)
                    .name(item.label)
                    .disabled(item.disabled)
                    .focusable(!item.disabled)
                    // 菜单项集合位置（分隔线不计入总数）；与菜单容器的 Collection::container(total) 对齐。
                    .collection(Collection::item(total_items, item_index))
                    .focus_radius(CONTROL_RADIUS);
                    item_index += 1;
                    if !item.disabled
                        && let Some(map) = &on_select
                    {
                        let map = Rc::clone(map);
                        let key = item.key;
                        pressable = pressable.on_press_with(move || map(key.clone()));
                    }
                    children.push(pressable.into());
                }
            }
        }
        let mut panel = Frame::<M>::column().gap(tokens::SPACE_1);
        for child in children {
            panel = panel.child(child);
        }
        let roving = RovingFocus::new(RovingAxis::Vertical, RovingActivation::OnConfirm)
            .wrap(true)
            .home_end(true)
            .typeahead(true);
        let content: Element<M> = FocusScope::new(panel)
            .role(Role::Menu)
            .roving(roving)
            .trap(false)
            .collection(Collection::container(total_items))
            .semantic_id("menu")
            .into();
        let mut popup = UiPopup::new(self.trigger)
            .open(self.open)
            .content(content)
            .dismiss_on_outside_press(true)
            .focus_content(true);
        if let Some(placement) = self.placement {
            popup = popup.placement(placement);
        }
        if let Some(map) = self.on_open_change {
            popup = popup.on_open_change(move |open| map(open));
        }
        if let Some(map) = self.on_dismiss {
            popup = popup.on_dismiss(move |reason| map(reason));
        }
        popup.into()
    }
}
