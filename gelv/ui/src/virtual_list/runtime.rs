//! 虚拟列表运行时内核 `VirtualKernel`（惰性实现/回收、活动项、布局快照与集合语义）与占位盒子项布局 `VirtualListLayout`。

use std::collections::BTreeMap;
use std::rc::Rc;

use crate::box_model::FillWeight;
use crate::element::Element;
use crate::error::UiError;
use crate::geometry::Size;
use crate::scroll::{ScrollRequestStatus, ScrollState, VirtualItemHeight};
use crate::semantics::Collection;
use crate::theme::Theme;
use crate::tokens;

use super::{
    SizeRule, VIRTUAL_LIST_DEFAULT_OVERSCAN, VIRTUAL_LIST_MISSING_ITEM, VIRTUAL_LIST_MISSING_STATE,
    VirtualListNode, VirtualListRuntime, VirtualListState,
};

// 不是互斥状态机；拆成枚举反而增加无意义包装，故整体放行该 lint。
#[allow(clippy::struct_excessive_bools)]
pub(super) struct VirtualKernel<K: Clone + Eq + 'static, M: Clone + 'static> {
    // 列表身份路径（`FocusScope` 内容槽的访问键）。
    origin: String,
    // 已同步的节点数据。
    count: usize,
    key_at: Rc<dyn Fn(usize) -> K>,
    item: Option<Rc<dyn Fn(usize) -> Element<M>>>,
    state: VirtualListState<K>,
    item_height: VirtualItemHeight,
    selected_key: Option<K>,
    overscan: usize,
    width: SizeRule,
    height: SizeRule,
    // 惰性可见标签来源（typeahead 匹配与跳过禁用项）。
    labels: Option<Rc<dyn Fn(usize) -> Option<String>>>,
    // 初始活动项是否在首帧滚入视野。
    reveal_initial_active: bool,
    // 初始活动项需要在首次布局后按实测视口最小滚入视野（`reveal_initial_active`；Hug 高度下窗口估计不等于实测）。
    pending_initial_reveal: bool,
    // 是否已由布局回填过实测视口（`finish_layout`）；首帧求值用传入视口估计，之后用实测视口。
    viewport_measured: bool,
    // 逻辑索引 → (key, 稳定 id)：同一索引同一 key 复用 id（滚动回收再回来身份路径不变）；越界清理。
    ids: BTreeMap<usize, (K, usize)>,
    // 下一个待分配 id（单调递增，不复用）。
    next_id: usize,
    // 本帧实现集合：(逻辑索引, 稳定 id) 按实现升序（= 占位盒 laid 子项下标）。
    current: Vec<(usize, usize)>,
    // 本帧实现集合里活动项/选中项的稳定 id（缓存，roving 落点与 `.selected` 用）。
    active_id: Option<usize>,
    selected_id: Option<usize>,
    // 键盘移动活动项后待下一帧把焦点落到新活动行的请求。
    pending_focus: bool,
    // 占位盒在 lowered Box 树里的子项索引路径（lowering 时设置；根级列表是空路径 `[]`，必须与「未设置」区分）。
    box_path: Option<Vec<usize>>,
}

impl<K: Clone + Eq + 'static, M: Clone + 'static> VirtualKernel<K, M> {
    // 尚未配置的内核：所有节点数据由第一次 `update` 填入。
    pub(super) fn new() -> Self {
        Self {
            origin: String::new(),
            count: 0,
            key_at: Rc::new(|_| unreachable!("内核未配置")),
            item: None,
            state: VirtualListState::new(),
            item_height: VirtualItemHeight::estimated(tokens::SPACE_10),
            selected_key: None,
            overscan: VIRTUAL_LIST_DEFAULT_OVERSCAN,
            width: SizeRule::fill(FillWeight::ONE),
            height: SizeRule::fill(FillWeight::ONE),
            labels: None,
            reveal_initial_active: false,
            pending_initial_reveal: false,
            viewport_measured: false,
            ids: BTreeMap::new(),
            next_id: 0,
            current: Vec::new(),
            active_id: None,
            selected_id: None,
            pending_focus: false,
            box_path: None,
        }
    }

    // 按节点数据更新内核并配置状态；`viewport` 为 `Some` 时按估计视口求值实现集合并返回实现项（调用方缓存）。
    pub(super) fn update(
        &mut self,
        node: &VirtualListNode<K, M>,
        origin: &str,
        theme: &Theme,
        viewport: Option<Size>,
    ) -> Result<Vec<(usize, usize, Element<M>)>, UiError> {
        let Some(state) = node.state.as_ref() else {
            return Err(UiError::new(VIRTUAL_LIST_MISSING_STATE));
        };
        origin.clone_into(&mut self.origin);
        self.count = node.count;
        self.key_at = Rc::clone(&node.key_at);
        self.item = node.item.as_ref().map(Rc::clone);
        self.state = state.clone();
        self.item_height = node.item_height;
        self.selected_key.clone_from(&node.selected_key);
        self.overscan = node.overscan;
        self.width = node.width;
        self.height = node.height;
        self.labels = node.labels.as_ref().map(Rc::clone);
        self.reveal_initial_active = node.reveal_initial_active;
        // 惰性 key 源：不物化 key 列表；相同 count 只替换 key 来源/高度配置。
        self.state
            .configure_lazy(self.count, Rc::clone(&self.key_at), self.item_height, theme);
        self.state.set_overscan(self.overscan);
        // 父层选中 key（只用于 roving 初始落点与集合语义）：lazy 模式下 key 未变时是 no-op，变化时解析一次索引。
        self.state.set_selected_key(self.selected_key.clone());
        // 活动项属于组件上下文短暂状态：还没有活动项时以选中项作为 roving 初始落点（选中 key 有效时）。
        if self.state.active_index().is_none()
            && let Some(selected) = self.state.selected_index()
        {
            self.state.set_active_index(Some(selected));
            if self.reveal_initial_active {
                // 首次布局后再按实测视口滚入（`height(Hug)` 下窗口高度不是列表实际高度）。
                self.pending_initial_reveal = true;
            }
        }
        // 逻辑数据缩减后清掉越界索引的稳定 id 映射（保留仍存在索引的映射以稳定身份路径）。
        self.ids.retain(|index, _| *index < self.count);
        let Some(viewport) = viewport else {
            return Ok(Vec::new());
        };
        // 视口：先用规则估计（Fixed → token 长度；Fill/Hug → 传入视口轴；为零则沿用模型当前视口）让实现集合
        // 在 lowering 前就接近真实；布局后用占位盒实测视口在 `finish_layout` 回填并再次收敛。
        let estimate = estimate_viewport(
            node.width,
            node.height,
            theme,
            viewport,
            self.state.viewport(),
            self.viewport_measured,
        );
        if self.state.viewport() != estimate {
            self.state.set_viewport(estimate);
        }
        self.realize()
    }

    // 求值实现集合：可见 ± overscan + 固定项（活动项）；只对这些索引调用一次 key_at 与 item 闭包，重复 key 报错。
    fn realize(&mut self) -> Result<Vec<(usize, usize, Element<M>)>, UiError> {
        let Some(item) = self.item.clone() else {
            return Err(UiError::new(VIRTUAL_LIST_MISSING_ITEM));
        };
        let realized = self.state.realized();
        let mut indices: Vec<usize> = realized.range().collect();
        indices.extend(realized.fixed().iter().copied());
        indices.sort_unstable();
        indices.dedup();
        if indices.is_empty() {
            self.current.clear();
            self.active_id = None;
            self.selected_id = None;
            return Ok(Vec::new());
        }
        let mut items: Vec<(usize, usize, Element<M>)> = Vec::with_capacity(indices.len());
        let mut keys: Vec<(usize, K)> = Vec::with_capacity(indices.len());
        for index in indices {
            let key = (self.key_at)(index);
            if let Some((previous, _)) = keys.iter().find(|(_, known)| *known == key) {
                // K 只有 Clone + Eq（没有 Debug），错误文本省略 key 值；记录在决定里。
                return Err(UiError::new(format!(
                    "VirtualList key 重复：index {previous} 与 index {index}"
                )));
            }
            keys.push((index, key.clone()));
            let id = match self.ids.get(&index) {
                Some((known, id)) if *known == key => *id,
                _ => {
                    let id = self.next_id;
                    self.next_id += 1;
                    self.ids.insert(index, (key, id));
                    id
                }
            };
            let element = item(index);
            items.push((index, id, element));
        }
        self.current = items.iter().map(|(index, id, _)| (*index, *id)).collect();
        self.active_id = self
            .state
            .active_index()
            .and_then(|active| self.id_for_index(active));
        self.selected_id = self
            .state
            .selected_index()
            .and_then(|selected| self.id_for_index(selected));
        Ok(items)
    }

    // 本帧实现集合里某逻辑索引的稳定 id。
    fn id_for_index(&self, index: usize) -> Option<usize> {
        self.current
            .iter()
            .find(|(current, _)| *current == index)
            .map(|(_, id)| *id)
    }

    // 本帧实现集合里某稳定 id 的逻辑索引。
    fn index_for_id(&self, id: usize) -> Option<usize> {
        self.current
            .iter()
            .find(|(_, current)| *current == id)
            .map(|(index, _)| *index)
    }
}

impl<K: Clone + Eq + 'static, M: Clone + 'static> VirtualListRuntime<M> for VirtualKernel<K, M> {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn scope_origin(&self) -> String {
        if self.origin == "/c" {
            return "/".to_owned();
        }
        match self.origin.strip_suffix("/c") {
            Some(scope) if !scope.is_empty() => scope.to_owned(),
            _ => self.origin.clone(),
        }
    }

    fn item_count(&self) -> usize {
        self.count
    }

    fn active_index(&self) -> Option<usize> {
        self.state.active_index()
    }

    fn active_id(&self) -> Option<usize> {
        self.active_id
    }

    fn has_labels(&self) -> bool {
        self.labels.is_some()
    }

    fn label_at(&self, index: usize) -> Option<String> {
        self.labels.as_ref().and_then(|labels| labels(index))
    }

    fn typeahead_match(&self, buffer: &str, current_index: Option<usize>) -> Option<usize> {
        let labels = self.labels.as_ref()?;
        let mut indices = Vec::new();
        let mut texts: Vec<String> = Vec::new();
        for index in 0..self.count {
            if let Some(text) = labels(index) {
                indices.push(index);
                texts.push(text);
            }
        }
        let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
        let current_position = current_index
            .and_then(|active| indices.iter().position(|candidate| *candidate == active));
        crate::focus::typeahead_match_labels(&refs, current_position, buffer)
            .map(|position| indices[position])
    }

    fn is_active_or_selected_id(&self, id: usize) -> bool {
        self.active_id == Some(id) || self.selected_id == Some(id)
    }

    fn set_active_from_id(&mut self, id: usize) -> bool {
        let Some(index) = self.index_for_id(id) else {
            return false;
        };
        self.set_active_index(index)
    }

    fn set_active_index(&mut self, index: usize) -> bool {
        if self.count == 0 || index >= self.count {
            return false;
        }
        if self.state.active_index() == Some(index) {
            return false;
        }
        self.state.set_active_index(Some(index));
        self.active_id = self.id_for_index(index);
        true
    }

    fn reveal_active(&mut self) {
        let _ = self.state.reveal_active();
    }

    fn request_focus(&mut self) {
        self.pending_focus = true;
    }

    fn take_pending_focus(&mut self) -> Option<usize> {
        if !self.pending_focus {
            return None;
        }
        self.pending_focus = false;
        self.active_id
    }

    fn visible_rows(&self) -> usize {
        let visible = self.state.visible_range();
        visible.end.saturating_sub(visible.start).max(1)
    }

    fn layout_snapshot(&self) -> (Vec<f64>, f64, f64) {
        let tops = self
            .current
            .iter()
            .map(|(index, _)| self.state.item_top(*index).unwrap_or(0.0))
            .collect();
        (tops, self.state.offset().y, self.state.total_height())
    }

    fn finish_layout(&mut self, viewport: Size, heights: &[(usize, f64)]) -> bool {
        self.viewport_measured = true;
        let old_total = self.state.total_height();
        let old_offset = self.state.offset();
        let old_viewport = self.state.viewport();
        let old_pending =
            self.state.scroll_request_status() == ScrollRequestStatus::PendingCorrection;
        if old_viewport != viewport {
            self.state.set_viewport(viewport);
        }
        for (id, height) in heights {
            let Some(index) = self.index_for_id(*id) else {
                continue;
            };
            let _ = self.state.report_item_height_at(index, *height);
        }
        if self.pending_initial_reveal {
            self.pending_initial_reveal = false;
            let _ = self.state.reveal_active();
        }
        let new_total = self.state.total_height();
        let new_offset = self.state.offset();
        let new_pending =
            self.state.scroll_request_status() == ScrollRequestStatus::PendingCorrection;
        let total_changed = (new_total - old_total).abs() > 0.01;
        let offset_changed = (new_offset.x - old_offset.x).abs() > 0.01
            || (new_offset.y - old_offset.y).abs() > 0.01;
        let viewport_changed = viewport != old_viewport;
        // 待修正请求在这一轮完成（PendingCorrection → 其它）时再跑一轮，让新落点下的实现集合与布局稳定；
        // 仍待修正（目标项这一轮还没实测到）不强制再跑，避免无变化时的空转循环。
        let pending_finished = old_pending && !new_pending;
        total_changed || offset_changed || viewport_changed || pending_finished
    }

    fn collection_extras(&self) -> Vec<(String, Collection)> {
        let semantics = self.state.semantics();
        let total = semantics.total;
        let mut extras = Vec::with_capacity(self.current.len() + 1);
        extras.push((self.scope_origin(), Collection::container(total)));
        for (index, id) in &self.current {
            if *index < total {
                extras.push((
                    format!("{}/@{}", self.origin, id),
                    Collection::item(total, *index),
                ));
            }
        }
        extras
    }

    fn scroll_state(&self) -> ScrollState {
        self.state.scroll_state()
    }

    fn set_box_path(&mut self, box_path: &[usize]) {
        self.box_path = Some(box_path.to_vec());
    }

    fn box_path(&self) -> Option<Vec<usize>> {
        self.box_path.clone()
    }

    fn current_ids(&self) -> Vec<usize> {
        self.current.iter().map(|(_, id)| *id).collect()
    }

    fn id_for_index(&self, index: usize) -> Option<usize> {
        self.current
            .iter()
            .find(|(current, _)| *current == index)
            .map(|(_, id)| *id)
    }
}

/// 按视口规则估计视口尺寸（dp）：`Fixed(token)` 用主题长度；`Fill`/`Hug` 用传入视口对应轴；非正时沿用模型
/// 当前视口（布局后用占位盒实测尺寸回填并收敛）。
///
/// `Fill` 在已有实测视口（`measured_viewport`）后按实测值估计：列表槽位由父布局决定，不等于整窗视口；
/// 若每次求值都用整窗视口覆盖实测槽位，布局回填会每轮判定视口变化并请求重排，收敛在
/// `MAX_MOUNT_PASSES` 上限内结束时最后一轮 lowering 的实现集合（语义/几何）会与回填后的真实实现集合不一致。
fn estimate_viewport(
    width: SizeRule,
    height: SizeRule,
    theme: &Theme,
    viewport: Size,
    current: Size,
    measured_viewport: bool,
) -> Size {
    let axis = |rule: SizeRule, available: f64, fallback: f64| -> f64 {
        let value = match rule {
            SizeRule::Fixed(token) => theme.snapshot().get(token).dp(),
            // Fill：父布局已实测过槽位就用实测视口（首帧尚未布局时用传入视口作估计）；避免与回填互相覆盖。
            SizeRule::Fill(_) => {
                if measured_viewport {
                    fallback
                } else {
                    available
                }
            }
            // Hug：实测视口回填后按当前视口估计（避免每帧在窗口高度与实测高度之间来回抖动）；首帧沿用窗口高度。
            SizeRule::Hug => {
                if fallback.is_finite() && fallback > 0.0 {
                    fallback
                } else {
                    available
                }
            }
        };
        let value = if value.is_finite() && value > 0.0 {
            value
        } else {
            fallback
        };
        if value.is_finite() && value > 0.0 {
            value
        } else {
            0.0
        }
    };
    Size::new(
        axis(width, viewport.width, current.width),
        axis(height, viewport.height, current.height),
    )
}

/// 运行时 lowering 用的占位盒子项布局（[`crate::box_model::ChildLayout`]）：按 lowering 时的前缀顶部与偏移快照
/// 把每个实现项（占位盒的子项，按实现升序）平移到窗口坐标并裁到占位盒有效可见区域。
///
/// `measure` 报空（占位盒尺寸只由自己的宽/高规则决定）；`arrange` 对每个子项按滚动内容约束（纵向无界、
/// 宽度 = 视口）排布，再按 `content_box.origin + (0, top − offset_y)` 平移并裁剪。快照是纯值（`Send + Sync`），
/// 不把 `!Send` 的 `VirtualListState` 带进布局树；布局后由运行时回填实测高度并可能再跑一轮收敛。
pub(crate) struct VirtualListLayout {
    // 每个实现项（laid 子项下标）在内容坐标里的纵向顶部（dp）。
    tops: Vec<f64>,
    // lowering 时的纵向滚动偏移快照（dp）。
    offset_y: f64,
    // lowering 时的内容总高度快照（dp；`height(Hug)` 测量按它取内容高度并夹到可用高度）。
    total_height: f64,
}

impl VirtualListLayout {
    /// 由实现项顶部快照与纵向偏移构造（lowering 时由内核 `layout_snapshot` 提供）。
    #[must_use]
    pub(crate) fn new(tops: Vec<f64>, offset_y: f64, total_height: f64) -> Self {
        Self {
            tops,
            offset_y,
            total_height,
        }
    }
}

impl crate::box_model::ChildLayout for VirtualListLayout {
    fn measure(
        &self,
        _children: &[crate::box_model::Box],
        content: crate::box_model::Constraints,
        _ctx: &crate::contract::LayoutContext<'_>,
    ) -> crate::box_model::ChildMeasure {
        // 高度规则为 Hug 时用内容总高度（可见 ± overscan 的估计/固定高度之和，由模型维护）作为内容尺寸，
        // 夹到可用/最大高度，使弹层列表能按内容高度收缩而不总是占满安全区；宽度不在这里参与 Hug 固有宽度。
        let total = if self.total_height.is_finite() {
            self.total_height.max(0.0)
        } else {
            0.0
        };
        let max = content.max_height.min(content.available_height);
        let height = if max.is_finite() {
            total.min(max.max(0.0))
        } else {
            total
        };
        crate::box_model::ChildMeasure {
            size: Size::new(0.0, height.max(0.0)),
            ..crate::box_model::ChildMeasure::default()
        }
    }

    fn arrange(
        &self,
        children: &[crate::box_model::Box],
        content_box: crate::geometry::Rect,
        inherited_clip: Option<crate::geometry::Rect>,
        ctx: &crate::contract::LayoutContext<'_>,
    ) -> Vec<crate::box_model::LaidOutBox> {
        let viewport = Size::new(
            content_box.size.width.max(0.0),
            content_box.size.height.max(0.0),
        );
        let mut laid_children = Vec::with_capacity(children.len());
        for (position, child) in children.iter().enumerate() {
            // 与 ScrollArea 内容同一路径：纵向无界、宽度 = 视口，内容从 (0,0) 起自然尺寸。
            let mut laid = crate::scroll_wiring::layout_box_content(
                child,
                ctx.theme(),
                crate::scroll::ScrollAxis::Vertical,
                viewport,
            );
            let top = self.tops.get(position).copied().unwrap_or(0.0);
            let delta = crate::geometry::Point::new(
                content_box.origin.x,
                content_box.origin.y + top - self.offset_y,
            );
            crate::runtime_scroll::translate_and_clip_laid(&mut laid, delta, inherited_clip);
            laid_children.push(laid);
        }
        laid_children
    }
}
