//! Toast 区域条目、堆叠布局、命中矩形与 ToastHit 类型。

use std::collections::{BTreeMap, BTreeSet};

use crate::focus::FocusModel;
use crate::geometry::{Point, Rect, Size};
use crate::overlays::{
    DismissReason, OpenTrigger, OverlayAlign, OverlayInsets, OverlayKey, OverlayOptions,
    OverlaySide, OverlayState, PositionResult, ToastId, ToastInfo, ToastStatus,
};

#[allow(clippy::wildcard_imports)]
use super::*;
impl<M: Clone + 'static> OverlayWiring<M> {
    /// 确保 Toast 区域条目与当前视口同步（每帧调用；有 ToastHost 时登记 `toast` 区域条目，否则移除）。
    pub(crate) fn ensure_toast_region(&mut self, viewport: Size, focus: &mut FocusModel) {
        let key = OverlayKey::new(TOAST_REGION_KEY);
        if self.toast.is_none() {
            if self.host.state(&key) != OverlayState::Closed {
                let _ = self
                    .host
                    .request_dismiss(&key, DismissReason::Programmatic, focus);
                self.host.finish_close(&key);
            }
            return;
        }
        let safe = safe_rect(viewport, self.insets);
        let position = PositionResult {
            rect: safe,
            side: OverlaySide::Bottom,
            align: OverlayAlign::End,
            flipped: false,
            shifted: false,
            max_size: safe.size,
            visible_area: safe.size.width * safe.size.height,
        };
        if self.host.state(&key) == OverlayState::Closed {
            if self
                .host
                .open(
                    key.clone(),
                    OverlayOptions::toast().interactive(false),
                    None,
                    position,
                    OpenTrigger::Programmatic,
                )
                .is_ok()
            {
                self.host.show(&key, focus);
            }
        } else {
            let _ = self.host.reposition(&key, None, position);
        }
    }

    /// 把当前可见 Toast 的矩形镜像到浮层宿主（每帧在量好 Toast 尺寸/布局后调用）：可交互 Toast 条目接收指针，
    /// 模态打开时一律非交互（交互式 Toast 由 ToastHostModel 暂缓）；离开可见的条目立即移除并归还焦点作用域。
    pub(crate) fn sync_toast_items(&mut self, rects: &[(ToastId, Rect)], focus: &mut FocusModel) {
        let modal_open = self.host.background_inert();
        // 记录可见 Toast 矩形；保留模型里仍存活的 Closing 项旧矩形（退场绘制沿用），移除已结束项。
        let live_ids: BTreeSet<ToastId> = match &self.toast {
            Some(binding) => binding
                .model
                .visible_ids()
                .into_iter()
                .chain(binding.model.closing_ids())
                .collect(),
            None => BTreeSet::new(),
        };
        self.toast_rects.retain(|id, _| live_ids.contains(id));
        for (id, rect) in rects {
            self.toast_rects.insert(*id, *rect);
        }
        let visible_ids: BTreeSet<ToastId> = match &self.toast {
            Some(binding) => binding.model.visible_ids().into_iter().collect(),
            None => BTreeSet::new(),
        };
        let stale: Vec<ToastId> = self
            .toast_hovered
            .iter()
            .filter(|id| !visible_ids.contains(*id))
            .copied()
            .collect();
        for id in stale {
            self.toast_hovered.remove(&id);
            if let Some(binding) = self.toast.as_mut() {
                binding.model.set_hovered(id, false);
            }
        }
        let mut items: Vec<(ToastId, Rect, bool)> = Vec::new();
        if let Some(binding) = &self.toast {
            for (id, rect) in rects {
                if let Some(info) = binding.model.toast(*id)
                    && info.status == ToastStatus::Visible
                {
                    items.push((*id, *rect, info.interactive));
                }
            }
        }
        let existing: Vec<(OverlayKey, ToastId)> = self
            .host
            .effective_order()
            .into_iter()
            .filter_map(|key| parse_toast_item_key(&key).map(|id| (key, id)))
            .collect();
        for (key, id) in existing {
            if !items.iter().any(|(candidate, _, _)| *candidate == id) {
                let _ = self
                    .host
                    .request_dismiss(&key, DismissReason::Programmatic, focus);
                self.host.finish_close(&key);
            }
        }
        let region = OverlayKey::new(TOAST_REGION_KEY);
        for (id, rect, interactive) in items {
            let key = toast_item_key(id);
            let position = PositionResult {
                rect,
                side: OverlaySide::Bottom,
                align: OverlayAlign::End,
                flipped: false,
                shifted: false,
                max_size: rect.size,
                visible_area: rect.size.width * rect.size.height,
            };
            let input = interactive && !modal_open;
            if self.host.state(&key) == OverlayState::Closed {
                let options = OverlayOptions::toast()
                    .parent(region.clone())
                    .interactive(input);
                if self
                    .host
                    .open(
                        key.clone(),
                        options,
                        None,
                        position,
                        OpenTrigger::Programmatic,
                    )
                    .is_ok()
                {
                    self.host.show(&key, focus);
                }
            } else {
                let _ = self.host.reposition(&key, None, position);
                let _ = self.host.set_interactive(&key, input);
            }
        }
    }

    /// 当前窗口可见 Toast 的堆叠矩形（纯函数；见 [`layout_toast_stack`]）。
    #[must_use]
    pub(crate) fn layout_toasts(
        &self,
        sizes: &BTreeMap<ToastId, Size>,
        viewport: Size,
    ) -> Vec<(ToastId, Rect)> {
        let Some(binding) = &self.toast else {
            return Vec::new();
        };
        layout_toast_stack(&binding.model.visible_ids(), sizes, viewport, self.insets)
    }

    /// 设置某条 Toast 的键盘焦点状态（焦点在它的动作/关闭按钮上时暂停计时；非 Visible/不存在为无操作）。
    pub(crate) fn set_toast_focused(&mut self, id: ToastId, focused: bool) {
        if let Some(binding) = self.toast.as_mut() {
            let _ = binding.model.set_focused(id, focused);
        }
    }

    /// 某 Toast 的只读快照（转发宿主模型；不存在为 None）。
    #[must_use]
    pub(crate) fn toast_info(&self, id: ToastId) -> Option<ToastInfo> {
        self.toast
            .as_ref()
            .and_then(|binding| binding.model.toast(id))
    }

    /// 某 Popup/Modal 声明的父层 `open` 当前值（声明未出现/非 Popup/Modal 为 false）。
    /// 运行时据此决定浮层内容内的交互目标是否激活（未打开的浮层内容不进入焦点顺序/命中/状态层）。
    #[must_use]
    pub(crate) fn declaration_open(&self, key: &OverlayKey) -> bool {
        self.slots.get(key).is_some_and(|slot| slot.declared_open)
    }

    /// 视口安全区尺寸（Popup/Modal 内容测量与安全区布局的最大宽高）。
    #[must_use]
    pub(crate) fn safe_size(&self, viewport: Size) -> Size {
        safe_rect(viewport, self.insets).size
    }

    /// 某 Toast 最近一次布局的矩形（窗口坐标 dp；不存在为 None）。
    #[must_use]
    pub(crate) fn toast_rect(&self, id: ToastId) -> Option<Rect> {
        self.toast_rects.get(&id).copied()
    }

    /// 指针点落在哪条可见 Toast 的哪一部分（关闭/动作按钮命中优先于表面）。
    #[must_use]
    pub(crate) fn toast_hit(&self, point: Point) -> Option<ToastHit> {
        let mut surface: Option<ToastId> = None;
        for (id, rect) in &self.toast_rects {
            let Some(info) = self.toast_info(*id) else {
                continue;
            };
            if info.status != ToastStatus::Visible || !rect.contains(point) {
                continue;
            }
            if toast_close_rect(*rect, &info).is_some_and(|close| close.contains(point)) {
                return Some(ToastHit::Close(*id));
            }
            if toast_action_rect(*rect, &info).is_some_and(|action| action.contains(point)) {
                return Some(ToastHit::Action(*id));
            }
            surface = Some(*id);
        }
        surface.map(ToastHit::Surface)
    }
}

/// 指针落在 Toast 的哪一部分（适配层/运行时按此分发动作激活、关闭与表面悬停）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ToastHit {
    /// Toast 表面（非按钮；不关闭，仅悬停暂停计时）。
    Surface(ToastId),
    /// 动作按钮（激活动作一次并按 ActionTriggered 结束）。
    Action(ToastId),
    /// 关闭按钮（Dismissed）。
    Close(ToastId),
}

/// Toast 区域条目的保留键（供查询/绘制跳过或命中）。
#[must_use]
pub(crate) fn toast_region_key() -> OverlayKey {
    OverlayKey::new(TOAST_REGION_KEY)
}

/// Toast 项在浮层宿主里的键（以 `toast-item:<数值>` 表示）。
#[must_use]
pub(crate) fn toast_item_key(id: ToastId) -> OverlayKey {
    OverlayKey::new(format!("toast-item:{}", id.value()))
}

/// 从 Toast 项键解析身份（非 Toast 项键返回 None）。
#[must_use]
pub(crate) fn parse_toast_item_key(key: &OverlayKey) -> Option<ToastId> {
    key.as_str()
        .strip_prefix("toast-item:")
        .and_then(|value| value.parse::<u64>().ok())
        .map(ToastId::new)
}

/// 视口安全区（四边缩进、非负；与 overlays 定位模型同一规则）。
fn safe_rect(viewport: Size, insets: OverlayInsets) -> Rect {
    let width = if viewport.width.is_finite() {
        viewport.width.max(0.0)
    } else {
        0.0
    };
    let height = if viewport.height.is_finite() {
        viewport.height.max(0.0)
    } else {
        0.0
    };
    let left = insets.left.min(width).max(0.0);
    let right = insets.right.min(width - left).max(0.0);
    let top = insets.top.min(height).max(0.0);
    let bottom = insets.bottom.min(height - top).max(0.0);
    Rect::new(left, top, width - left - right, height - top - bottom)
}

/// 模态内容在安全区内居中（宽高先限制到安全区；用于没有触发者锚点的 Modal）。
#[must_use]
pub(crate) fn center_in_safe_area(
    size: Size,
    viewport: Size,
    insets: OverlayInsets,
) -> PositionResult {
    let safe = safe_rect(viewport, insets);
    let width = if size.width.is_finite() {
        size.width.max(0.0)
    } else {
        0.0
    }
    .min(safe.size.width);
    let height = if size.height.is_finite() {
        size.height.max(0.0)
    } else {
        0.0
    }
    .min(safe.size.height);
    let x = safe.origin.x + (safe.size.width - width) / 2.0;
    let y = safe.origin.y + (safe.size.height - height) / 2.0;
    PositionResult {
        rect: Rect::new(x, y, width, height),
        side: OverlaySide::Bottom,
        align: OverlayAlign::Center,
        flipped: false,
        shifted: false,
        max_size: safe.size,
        visible_area: width * height,
    }
}

/// 计算可见 Toast 的堆叠矩形（纯函数）：底部末端（bottom-end）锚角；最新的一条最靠近锚角，较早的依次向上；
/// 视觉自上而下为最早→最新；宽 Hug 受 `TOAST_MAX_WIDTH_DP` 与安全区宽度约束；高受安全区约束；相邻间距
/// `TOAST_STACK_GAP_DP`；可用高度装不下时从最新一条起只放能放下的（减少可见条数，不出视口）。
#[must_use]
pub(crate) fn layout_toast_stack(
    visible: &[ToastId],
    sizes: &BTreeMap<ToastId, Size>,
    viewport: Size,
    insets: OverlayInsets,
) -> Vec<(ToastId, Rect)> {
    let safe = safe_rect(viewport, insets);
    if safe.size.width <= 0.0 || safe.size.height <= 0.0 {
        return Vec::new();
    }
    let mut placed = Vec::new();
    let mut cursor_bottom = safe.bottom();
    for id in visible.iter().rev() {
        let Some(size) = sizes.get(id) else {
            continue;
        };
        let width = if size.width.is_finite() {
            size.width.max(0.0)
        } else {
            0.0
        }
        .min(TOAST_MAX_WIDTH_DP)
        .min(safe.size.width);
        let height = if size.height.is_finite() {
            size.height.max(0.0)
        } else {
            0.0
        }
        .min(safe.size.height);
        let top = cursor_bottom - height;
        if top < safe.origin.y && !placed.is_empty() {
            break;
        }
        let top = top.max(safe.origin.y);
        let x = safe.right() - width;
        placed.push((*id, Rect::new(x, top, width, height)));
        cursor_bottom = top - TOAST_STACK_GAP_DP;
        if cursor_bottom <= safe.origin.y {
            break;
        }
    }
    placed.reverse();
    placed
}
/// Toast 表面内边距（dp；space.4 = 12dp；与适配层绘制同一口径）。
pub(crate) const TOAST_PADDING_DP: f64 = 12.0;
/// Toast 动作按钮高度（dp）。
pub(crate) const TOAST_ACTION_HEIGHT_DP: f64 = 28.0;
/// Toast 动作按钮宽度（dp）。
pub(crate) const TOAST_ACTION_WIDTH_DP: f64 = 64.0;
/// Toast 关闭按钮边长（dp）。
pub(crate) const TOAST_CLOSE_SIZE_DP: f64 = 24.0;

/// Toast 动作按钮的命中矩形（窗口坐标；无动作返回 None）。与适配层绘制使用同一布局口径：
/// 底部左侧、内边距内、宽 64dp 高 28dp。
#[must_use]
pub(crate) fn toast_action_rect(rect: Rect, info: &ToastInfo) -> Option<Rect> {
    info.action_label.as_ref()?;
    Some(Rect::new(
        rect.origin.x + TOAST_PADDING_DP,
        rect.bottom() - TOAST_PADDING_DP - TOAST_ACTION_HEIGHT_DP,
        TOAST_ACTION_WIDTH_DP,
        TOAST_ACTION_HEIGHT_DP,
    ))
}

/// Toast 关闭按钮的命中矩形（右上角、内边距内、24dp 方形；不可关闭返回 None）。
#[must_use]
pub(crate) fn toast_close_rect(rect: Rect, info: &ToastInfo) -> Option<Rect> {
    if !info.dismissible {
        return None;
    }
    Some(Rect::new(
        rect.right() - TOAST_PADDING_DP - TOAST_CLOSE_SIZE_DP,
        rect.origin.y + TOAST_PADDING_DP,
        TOAST_CLOSE_SIZE_DP,
        TOAST_CLOSE_SIZE_DP,
    ))
}
