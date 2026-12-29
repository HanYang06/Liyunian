//! 浮层声明收集：把元素树里的 Popup/Modal/Tooltip/ToastHost 节点快照成声明与内容键/锚点查询。

#[allow(clippy::wildcard_imports)]
use super::*;
use std::collections::VecDeque;
use std::rc::Rc;

use crate::element::Element;
use crate::focus::{FocusId, ScopeId};
use crate::overlays::{
    DismissReason, ModalNode, OverlayKey, OverlayPlacement, PopupNode, ToastEndReason,
    ToastHostNode, ToastHostState, ToastId, ToastTone, TooltipNode,
};
use crate::semantics::Live;

/// 浮层声明的种类快照（从节点克隆字段与回调引用；不持有内容元素——内容每帧从当前树取）。
#[derive(Clone)]
pub(crate) enum OverlayKind<M: Clone + 'static> {
    /// 非模态浮层（Popup）。
    Popup {
        /// 父层持有的打开状态。
        open: bool,
        /// 首选位置。
        placement: OverlayPlacement,
        /// 点击外部是否关闭。
        dismiss_on_outside_press: bool,
        /// 是否把初始焦点移入内容。
        focus_content: bool,
        /// 打开请求映射（打开消息由 M5/页面调用节点 `open_message` 产生，接线不代发）。
        on_open_change: Option<Rc<dyn Fn(bool) -> M>>,
        /// 关闭请求映射（优先于 `on_open_change(false)`）。
        on_dismiss: Option<Rc<dyn Fn(DismissReason) -> M>>,
    },
    /// 模态（Modal）。
    Modal {
        /// 父层持有的打开状态。
        open: bool,
        /// Esc 是否关闭。
        dismiss_on_escape: bool,
        /// 点击遮罩是否关闭。
        dismiss_on_outside_press: bool,
        /// 打开请求映射。
        on_open_change: Option<Rc<dyn Fn(bool) -> M>>,
        /// 关闭请求映射。
        on_dismiss: Option<Rc<dyn Fn(DismissReason) -> M>>,
    },
    /// Tooltip（可见性由状态机驱动；文本作为触发者描述）。
    Tooltip {
        /// 提示文本。
        text: String,
    },
    /// Toast 宿主（每窗口一个；投递句柄与移除回调）。
    ToastHost {
        /// 投递句柄（共享窗口队列）。
        state: ToastHostState<M>,
        /// 移除回调映射。
        on_remove: Option<Rc<dyn Fn(ToastId, ToastEndReason) -> M>>,
    },
}

/// 一条来自元素树的浮层声明（键 + 节点快照）。
#[derive(Clone)]
pub(crate) struct OverlayDeclaration<M: Clone + 'static> {
    /// 稳定键（元素树路径）。
    pub(crate) key: OverlayKey,
    /// 节点快照。
    pub(crate) kind: OverlayKind<M>,
}

/// 触发者/初始焦点提示（由运行时按交互目标的身份映射给出；缺省时焦点模型走自己的首成员/回退规则）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct OverlayFocusHint {
    /// 关闭后归还焦点的打开者（触发者 FocusId）。
    pub(crate) opener: Option<FocusId>,
    /// 打开时声明的初始焦点（模态内容的首个可交互项等）。
    pub(crate) initial: Option<FocusId>,
}

/// Toast 公告（首次进入可见堆叠时的 live 播报数据；供语义树/live region 接线消费）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ToastAnnouncement {
    /// 条目身份。
    pub(crate) id: ToastId,
    /// 语气。
    pub(crate) tone: ToastTone,
    /// 播报等级（info/success/warning → Polite；danger → Assertive）。
    pub(crate) live: Live,
    /// 消息文本（live region 唯一插入的文本）。
    pub(crate) message: String,
}

/// 一次指针按下经浮层接线路由的结果：`consumed` 为真时运行时消费本次 press、不再走基础树/内容交互。
#[derive(Clone, Debug)]
pub(crate) struct PointerRoute<M> {
    /// 是否被外部点击/锚点切换等浮层意图消费。
    pub(crate) consumed: bool,
    /// 要发送的消息（唯一关闭回调；可能没有回调）。
    pub(crate) messages: Vec<M>,
}

/// 收集当前元素树里的浮层/Toast 声明（按树路径 DFS；包括浮层内容子树里的嵌套浮层）。
#[must_use]
pub(crate) fn collect_overlay_declarations<M: Clone + 'static>(
    root: &Element<M>,
) -> Vec<OverlayDeclaration<M>> {
    let mut out = Vec::new();
    collect_walk(root, "root", &mut out);
    out
}

/// 递归收集声明（路径 = 父路径 + "/" + 子序号；根为 `"root"`）。
fn collect_walk<M: Clone + 'static>(
    element: &Element<M>,
    path: &str,
    out: &mut Vec<OverlayDeclaration<M>>,
) {
    let any = element.node().as_any();
    let key = OverlayKey::new(path);
    if let Some(node) = any.downcast_ref::<PopupNode<M>>() {
        out.push(OverlayDeclaration {
            key,
            kind: OverlayKind::Popup {
                open: node.open,
                placement: node.placement,
                dismiss_on_outside_press: node.dismiss_on_outside_press,
                focus_content: node.focus_content,
                on_open_change: node.on_open_change.clone(),
                on_dismiss: node.on_dismiss.clone(),
            },
        });
    } else if let Some(node) = any.downcast_ref::<ModalNode<M>>() {
        out.push(OverlayDeclaration {
            key,
            kind: OverlayKind::Modal {
                open: node.open,
                dismiss_on_escape: node.dismiss_on_escape,
                dismiss_on_outside_press: node.dismiss_on_outside_press,
                on_open_change: node.on_open_change.clone(),
                on_dismiss: node.on_dismiss.clone(),
            },
        });
    } else if let Some(node) = any.downcast_ref::<TooltipNode<M>>() {
        out.push(OverlayDeclaration {
            key,
            kind: OverlayKind::Tooltip {
                text: node.text.clone(),
            },
        });
    } else if let Some(node) = any.downcast_ref::<ToastHostNode<M>>() {
        out.push(OverlayDeclaration {
            key,
            kind: OverlayKind::ToastHost {
                state: node.state.clone(),
                on_remove: node.on_remove.clone(),
            },
        });
    }
    for (index, child) in element.node().children().iter().enumerate() {
        collect_walk(child, &format!("{path}/{index}"), out);
    }
}

/// 全部浮层内容声明键（Popup 有 content / Modal；含嵌套在其它浮层内容里的；按声明收集顺序）。
/// 运行时按此顺序求值/布局每个内容树（evaluate_live 与 layout_overlay_contents 同序）。
#[must_use]
pub(crate) fn overlay_content_keys<M: Clone + 'static>(root: &Element<M>) -> Vec<OverlayKey> {
    collect_overlay_declarations(root)
        .into_iter()
        .filter_map(|declaration| overlay_content(root, &declaration.key).map(|_| declaration.key))
        .collect()
}

/// 浮层内容树里的嵌套浮层声明键（换算成整棵元素树的声明键）：`parent_key` 是该声明键，`content_index` 是
/// 内容元素在浮层节点 `children()` 里的下标（Popup = 1、Modal = 0）；回调按 `base_overlay_keys` 的访问顺序
/// 给出相对内容根的键（`root`、`root/0`…），换算为 `parent_key/content_index/...` 与 `collect_overlay_declarations`
/// 的元素树路径一致，供内容 lowering 的 anchor 观测/trigger_focus 记录按同一键入表。
#[must_use]
pub(crate) fn nested_overlay_keys<M: Clone + 'static>(
    parent_key: &OverlayKey,
    content_index: usize,
    content: &Element<M>,
) -> VecDeque<OverlayKey> {
    let mut out = VecDeque::new();
    for relative in base_overlay_keys(content) {
        let text = relative.as_str();
        let rest = text.strip_prefix("root").unwrap_or(text);
        out.push_back(OverlayKey::new(format!(
            "{}/{}{}",
            parent_key.as_str(),
            content_index,
            rest
        )));
    }
    out
}

/// 浮层声明键对应的默认焦点作用域 id（与 OverlayFocusPolicy::scope_for 同一口径：overlay:<key>）。
///
/// 浮层内容 lowering 用它作为内容内交互目标的作用域，打开时 OverlayHost::show 再以同一 id 建立/打开作用域。
#[must_use]
pub(crate) fn overlay_scope_id(key: &OverlayKey) -> ScopeId {
    ScopeId::new(format!("overlay:{}", key.as_str()))
}

/// 按声明键在元素树里找浮层内容元素（Popup 的 content、Modal 的 content；Tooltip/ToastHost 无元素内容 → None）。
#[must_use]
pub(crate) fn overlay_content<'a, M: Clone + 'static>(
    root: &'a Element<M>,
    key: &OverlayKey,
) -> Option<&'a Element<M>> {
    let path = key.as_str().strip_prefix("root")?;
    let mut current = root;
    for segment in path.split('/') {
        if segment.is_empty() {
            continue;
        }
        let index: usize = segment.parse().ok()?;
        current = current.node().children().get(index)?;
    }
    let any = current.node().as_any();
    if let Some(node) = any.downcast_ref::<PopupNode<M>>() {
        node.content()
    } else if let Some(node) = any.downcast_ref::<ModalNode<M>>() {
        Some(node.content())
    } else {
        None
    }
}
