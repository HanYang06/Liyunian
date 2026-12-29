//! 虚拟列表内部状态 `VirtualInner` 与其实现：key 同步、锚定、实现集合、待修正请求与高度/视口更新。

use std::ops::Range;

use std::rc::Rc;

use crate::geometry::{Point, Size};
use crate::theme::Theme;

use super::state::sanitize_size;
use super::virtual_index::{
    HeightIndex, LazyVirtual, PendingRequest, register_lazy_keys, unregister_lazy_keys,
};
use super::virtual_types::{RealizedItems, VirtualAnchor};
use super::{
    FixedItemKind, STICK_TO_BOTTOM_TOLERANCE, ScrollAlign, ScrollError, ScrollRequestStatus,
    ScrollState, VirtualItemHeight,
};

/// 虚拟列表的内部纯值：所有字段由 [`VirtualListState`] 的互斥锁保护；`scroll` 是与
/// [`VirtualListState::scroll_state`] 返回同一份的共享滚动句柄。
pub(super) struct VirtualInner<K> {
    // 同一份共享滚动句柄（克隆自父层句柄的内部实例，不另建）。
    pub(super) scroll: ScrollState,
    // 惰性 key 源：`Some` 时 `keys` 为空、逻辑项由 `lazy.count` 与 `lazy.key_source` 描述（运行时不物化全量 key）。
    pub(super) lazy: Option<LazyVirtual<K>>,
    // 按顺序的逻辑稳定 key（eager 模式；`set_keys`/`set_keys_unchecked` 填充）。
    pub(super) keys: Vec<K>,
    // 与 keys 对齐的实测高度（None = 未测；Fixed 模式全为 None）。
    pub(super) measured: Vec<Option<f64>>,
    // 当前使用高度（已测或估计）的前缀和树。
    pub(super) heights: HeightIndex,
    // 高度配置（契约类型，读取用）。
    pub(super) height: VirtualItemHeight,
    // 已解析的配置高度（dp）：Fixed 模式的统一高度或 Estimated 模式的未测估计。
    pub(super) height_dp: f64,
    // 是否 Fixed 模式（不测量、不修正）。
    pub(super) fixed_height: bool,
    // 视口外额外实现的项数（默认 4，与组件契约一致）。
    pub(super) overscan: usize,
    // 缓存的视口尺寸（与 ScrollState 的视口同步）。
    pub(super) viewport: Size,
    // 上次虚拟状态观察到的共享偏移（检测用户/页面对共享 ScrollState 的外部写入）。
    pub(super) last_observed_offset: Point,
    // 是否观察到外部程序化动画正在运行（结束后按最终位置重取锚点）。
    pub(super) was_externally_animating: bool,
    // 滚动锚点：第一个可见项（key + 视口内 top 偏移）；空列表/视口为 0/待修正期间为 None。
    pub(super) anchor: Option<VirtualAnchor<K>>,
    // 锚点项的逻辑索引（与 anchor 同步维护；惰性模式按锚点调整时直接用，不做全表 key 扫描）。
    pub(super) anchor_index: Option<usize>,
    // 是否启用锚定（默认 true；false 时内容/高度变化只夹取偏移，不按锚点补偿，也不贴底）。
    pub(super) anchoring_enabled: bool,
    // 活动项（roving 焦点落点）：按稳定 key 记录，同时是被实现集合的固定项。
    pub(super) active: Option<K>,
    // 父层受控的选中 key：按原样保留（数据中没有该 key 时语义 selected_index 为 None）。
    pub(super) selected: Option<K>,
    // 展开的项 key（按 key 保留；数据中不存在的 key 在同步时移除）。
    pub(super) expanded: Vec<K>,
    // 显式固定项（焦点 / IME 组字 / 浮层锚点）；数据中不存在的 key 在同步时移除。
    pub(super) pinned: Vec<(K, FixedItemKind)>,
    // 待修正的按 key 请求（目标项尚未实测）。
    pub(super) pending: Option<PendingRequest<K>>,
    // 最近一次滚动请求的状态。
    pub(super) request_status: ScrollRequestStatus,
}

/// 在 key 列表里线性查找（`K` 只有 `Eq`；不在每帧热路径上调用）。
pub(super) fn index_of_key<K: Eq>(keys: &[K], key: &K) -> Option<usize> {
    keys.iter().position(|candidate| candidate == key)
}

impl<K: Clone + Eq + 'static> VirtualInner<K> {
    // 逻辑项总数（eager = keys.len；lazy = lazy.count）。
    pub(super) fn item_count(&self) -> usize {
        self.lazy
            .as_ref()
            .map_or(self.keys.len(), |lazy| lazy.count)
    }

    // 第 index 项的稳定 key（eager 读 keys；lazy 按需调用一次 `key_at`）。
    pub(super) fn key_of(&self, index: usize) -> Option<K> {
        match &self.lazy {
            Some(lazy) => (index < lazy.count).then(|| lazy.key_at(index)),
            None => self.keys.get(index).cloned(),
        }
    }

    // 稳定 key → 逻辑索引（eager 线性扫 keys；lazy 逐项调用 `key_at` 的按需解析，只在按 key 操作时发生）。
    pub(super) fn index_of(&self, key: &K) -> Option<usize> {
        match &self.lazy {
            Some(lazy) => (0..lazy.count).find(|index| lazy.key_at(*index) == *key),
            None => index_of_key(&self.keys, key),
        }
    }

    // 活动项的逻辑索引（lazy 读缓存索引；eager 由 key 查索引）。
    pub(super) fn active_index_inner(&self) -> Option<usize> {
        match &self.lazy {
            Some(lazy) => lazy.active_index,
            None => self
                .active
                .as_ref()
                .and_then(|key| index_of_key(&self.keys, key)),
        }
    }

    // 选中项的逻辑索引（lazy 读缓存索引；eager 由 key 查索引）。
    pub(super) fn selected_index_inner(&self) -> Option<usize> {
        match &self.lazy {
            Some(lazy) => lazy.selected_index,
            None => self
                .selected
                .as_ref()
                .and_then(|key| index_of_key(&self.keys, key)),
        }
    }

    // 某索引当前使用的高度（已测优先，否则配置高度）。
    pub(super) fn height_at(&self, index: usize) -> f64 {
        self.measured
            .get(index)
            .and_then(|slot| *slot)
            .unwrap_or(self.height_dp)
    }

    // 当前总高度（Fenwick 根和，O(1)）。
    pub(super) fn total_height(&self) -> f64 {
        self.heights.total()
    }

    // 把滚动边界刷新到当前视口/总高度（内容高度变化后调用；会夹取偏移）。
    pub(super) fn refresh_scroll_metrics(&mut self) {
        self.scroll.set_metrics(
            self.viewport,
            Size::new(self.viewport.width, self.total_height()),
        );
    }

    // 记录当前共享偏移为“已观察”，避免把自身写入当成外部滚动。
    pub(super) fn sync_last_observed(&mut self) {
        self.last_observed_offset = self.scroll.offset();
    }

    // 当前是否在底部容差内（且内容本来就可滚动）。
    pub(super) fn at_bottom(&self) -> bool {
        let max = self.scroll.max_offset();
        max.y > 0.0 && max.y - self.scroll.offset().y <= STICK_TO_BOTTOM_TOLERANCE
    }

    // 当前是否允许锚定/贴底补偿：启用、没有拖动滚动条、没有外部程序化动画。
    pub(super) fn anchoring_allowed(&self) -> bool {
        self.anchoring_enabled
            && !self.scroll.is_dragging_scrollbar()
            && !self.scroll.is_animating()
    }

    // 可见逻辑区间（不含 overscan 与固定项）：与视口相交的逻辑项 [first, last)。
    pub(super) fn visible_range_raw(&self) -> Range<usize> {
        let count = self.item_count();
        if count == 0 || self.viewport.height <= 0.0 {
            return 0..0;
        }
        let top = self.scroll.offset().y;
        let bottom = top + self.viewport.height;
        let first = self.heights.count_le(top);
        let last = self.heights.count_start_lt(bottom);
        if last > first && first < count {
            first..last.min(count)
        } else {
            0..0
        }
    }

    // 按当前偏移重取锚点（同时缓存锚点索引）：第一个可见项 + 它顶部相对视口顶边的偏移；无可见项时清空。
    // 只用一次 `key_of`（O(1) 数值定位 + 一次按需 key），不做 key → 索引全表扫描。
    pub(super) fn refresh_anchor(&mut self) {
        let visible = self.visible_range_raw();
        if visible.is_empty() {
            self.anchor = None;

            self.anchor_index = None;
            self.anchor_index = None;
            return;
        }
        let index = visible.start;
        self.anchor = self.key_of(index).map(|key| VirtualAnchor {
            key,
            viewport_offset: self.heights.prefix(index) - self.scroll.offset().y,
        });
        self.anchor_index = self.anchor.as_ref().map(|_| index);
    }

    // 被实现集合：可见 ± overscan 的区间 + 区间外的活动项/显式固定项（升序去重）。
    pub(super) fn realized_items(&self) -> RealizedItems {
        let count = self.item_count();
        let visible = self.visible_range_raw();
        let range = if visible.is_empty() || count == 0 {
            0..0
        } else {
            let start = visible.start.saturating_sub(self.overscan);
            let end = (visible.end + self.overscan).min(count);
            start..end
        };
        let mut fixed: Vec<usize> = Vec::new();
        if let Some(index) = self.active_index_inner()
            && index < count
            && !range.contains(&index)
        {
            fixed.push(index);
        }
        for (key, _) in &self.pinned {
            if let Some(index) = self.index_of(key)
                && !range.contains(&index)
                && !fixed.contains(&index)
            {
                fixed.push(index);
            }
        }
        fixed.sort_unstable();
        fixed.dedup();
        RealizedItems { range, fixed }
    }

    // 观察共享 ScrollState 的外部变化（用户滚动、页面程序化滚动/动画）：
    // 外部程序化动画进行中压过锚定与待修正请求；外部偏移变化时取消待修正请求并按新位置重取锚点。
    pub(super) fn observe_external(&mut self) {
        let observed = self.scroll.offset();
        if self.scroll.is_animating() {
            if self.pending.take().is_some()
                && self.request_status == ScrollRequestStatus::PendingCorrection
            {
                self.request_status = ScrollRequestStatus::Cancelled;
            }
            self.anchor = None;

            self.anchor_index = None;
            self.last_observed_offset = observed;
            self.was_externally_animating = true;
            return;
        }
        if self.was_externally_animating {
            self.was_externally_animating = false;
            self.refresh_anchor();
        }
        if observed != self.last_observed_offset {
            if self.pending.take().is_some()
                && self.request_status == ScrollRequestStatus::PendingCorrection
            {
                self.request_status = ScrollRequestStatus::Cancelled;
            }
            self.last_observed_offset = observed;
            self.refresh_anchor();
        }
    }

    // 内容/高度变化后的统一调整：先刷新边界；待修正请求压过锚定；否则贴底优先、再按锚点保持
    // 阅读位置；锚点被删时改选旧位置最近的存活项。`stick_ok` 为 false 时不贴底（样式/失效类变化）。
    #[allow(clippy::too_many_lines)]
    pub(super) fn adjust_after_change(
        &mut self,
        stick_ok: bool,
        at_bottom_before: bool,
        old_anchor: Option<&VirtualAnchor<K>>,
        old_anchor_index: Option<usize>,
    ) {
        self.refresh_scroll_metrics();
        if self.pending.is_some() {
            self.sync_last_observed();
            return;
        }
        if !self.anchoring_allowed() {
            self.refresh_anchor();
            self.sync_last_observed();
            return;
        }
        let count = self.item_count();
        let max = self.scroll.max_offset();
        if count == 0 || self.viewport.height <= 0.0 {
            self.refresh_anchor();
            self.sync_last_observed();
            return;
        }
        if stick_ok && at_bottom_before && max.y > 0.0 {
            let x = self.scroll.offset().x;
            self.scroll.scroll_to(Point::new(x, max.y));
            self.refresh_anchor();
            self.sync_last_observed();
            return;
        }
        let Some(old_anchor) = old_anchor else {
            self.refresh_anchor();
            self.sync_last_observed();
            return;
        };
        // 按 key 重新定位锚点（eager 模式扫描新键序列）：上方插入/删除后锚点项保持在同一项（新索引变化），
        // 它的屏幕位置不变；锚点项被删除时退回旧索引处最近的存活项。惰性模式不按 key 扫描，沿用缓存/变化前
        // 的索引（key 源惰性，不保证 O(1) 反查）。
        let relocated = if self.lazy.is_none() {
            index_of_key(&self.keys, &old_anchor.key)
        } else {
            self.anchor_index.or(old_anchor_index)
        };
        let target_index = Some(
            relocated
                .or(old_anchor_index)
                .map_or(0, |index| index.min(count - 1)),
        );
        let Some(index) = target_index else {
            self.refresh_anchor();
            self.sync_last_observed();
            return;
        };
        let top = self.heights.prefix(index);
        let desired = (top - old_anchor.viewport_offset).clamp(0.0, max.y);
        let x = self.scroll.offset().x;
        self.scroll.scroll_to(Point::new(x, desired));
        let actual = self.scroll.offset().y;
        let Some(key) = self.key_of(index) else {
            self.refresh_anchor();
            self.sync_last_observed();
            return;
        };
        self.anchor = Some(VirtualAnchor {
            key,
            viewport_offset: top - actual,
        });
        self.anchor_index = Some(index);
        self.sync_last_observed();
    }

    // 按对齐方式计算目标项应处的纵向偏移（基于当前高度：已测或估计）。
    pub(super) fn target_y_for(&self, index: usize, align: ScrollAlign, origin_y: f64) -> f64 {
        let top = self.heights.prefix(index);
        let height = self.height_at(index);
        let viewport = self.viewport.height;
        match align {
            ScrollAlign::Start => top,
            ScrollAlign::Center => top + height / 2.0 - viewport / 2.0,
            ScrollAlign::End => top + height - viewport,
            ScrollAlign::Nearest => {
                if top >= origin_y && top + height <= origin_y + viewport {
                    origin_y
                } else if top < origin_y {
                    top
                } else {
                    top + height - viewport
                }
            }
        }
    }

    // 发起按 index 的定位：先按当前高度落点；目标未实测（Estimated 模式）时记待修正，待其
    // 实测后修正一次；已实测或 Fixed 模式直接完成。越界取消。
    pub(super) fn start_scroll_to_index(&mut self, index: usize, align: ScrollAlign) {
        let count = self.item_count();
        if index >= count {
            self.pending = None;
            self.request_status = ScrollRequestStatus::CancelledOutOfRange;
            return;
        }
        self.refresh_scroll_metrics();
        let origin_y = self.scroll.offset().y;
        let key = self.key_of(index).expect("索引在界内");
        let target_y = self.target_y_for(index, align, origin_y);
        let max = self.scroll.max_offset();
        let target_y = target_y.clamp(0.0, max.y);
        let x = self.scroll.offset().x;
        self.scroll.scroll_to(Point::new(x, target_y));
        self.sync_last_observed();
        if !self.fixed_height && self.measured[index].is_none() {
            self.pending = Some(PendingRequest {
                key,
                index,
                align,
                origin_y,
            });
            self.request_status = ScrollRequestStatus::PendingCorrection;
            self.anchor = None;

            self.anchor_index = None;
        } else {
            self.pending = None;
            self.request_status = ScrollRequestStatus::Completed;
            self.refresh_anchor();
        }
    }

    // 按真实高度修正待修正的按 key 请求（修正一次）：目标 key 已不存在则取消；目标仍未实测
    // （例如高度被再次失效）则保持待修正，等下一次实测。
    pub(super) fn correct_pending(&mut self) {
        let Some(pending) = self.pending.take() else {
            return;
        };
        let index = match &self.lazy {
            Some(lazy) => (pending.index < lazy.count).then_some(pending.index),
            None => index_of_key(&self.keys, &pending.key),
        };
        let Some(index) = index else {
            self.request_status = ScrollRequestStatus::CancelledMissingKey;
            self.refresh_anchor();
            self.sync_last_observed();
            return;
        };
        self.refresh_scroll_metrics();
        let target_y = self.target_y_for(index, pending.align, pending.origin_y);
        let max = self.scroll.max_offset();
        let x = self.scroll.offset().x;
        self.scroll
            .scroll_to(Point::new(x, target_y.clamp(0.0, max.y)));
        self.sync_last_observed();
        if !self.fixed_height && self.measured[index].is_none() {
            self.pending = Some(pending);
            self.request_status = ScrollRequestStatus::PendingCorrection;
            self.anchor = None;

            self.anchor_index = None;
        } else {
            self.request_status = ScrollRequestStatus::Completed;
            self.refresh_anchor();
        }
    }

    // 运行时惰性模式：配置逻辑项数、按需 key 来源与高度配置；不物化全量 key、不逐项调用 key_at。
    // 相同 count 下只替换 key 来源/必要时更新高度；计数变化重建估计高度表（O(n) 数值数组，不调用 key_at），
    // 按 key 重新解析活动/选中索引（一次按需解析）。
    #[allow(clippy::too_many_lines)]
    pub(super) fn configure_lazy_inner(
        &mut self,
        count: usize,
        key_at: Rc<dyn Fn(usize) -> K>,
        height: VirtualItemHeight,
        theme: &Theme,
    ) {
        let (VirtualItemHeight::Fixed(token) | VirtualItemHeight::Estimated(token)) = height;
        let dp = theme.snapshot().get(token).dp();
        let dp = if dp.is_finite() { dp.max(0.0) } else { 0.0 };
        self.observe_external();
        let key_source = register_lazy_keys(key_at);
        if self.lazy.as_ref().is_some_and(|lazy| lazy.count == count) {
            if let Some(lazy) = &mut self.lazy {
                let old = std::mem::replace(&mut lazy.key_source, key_source);
                unregister_lazy_keys(old);
            }
            if self.height != height {
                self.set_height(height, dp);
            }
            return;
        }
        let old_active = self.active.clone();
        let old_selected = self.selected.clone();
        // 旧惰性源随旧的 `LazyVirtual` drop 注销，再装入新源。
        self.lazy = None;
        self.lazy = Some(LazyVirtual {
            count,
            key_source,
            active_index: None,
            selected_index: None,
            _marker: std::marker::PhantomData,
        });
        self.keys.clear();
        self.measured = vec![None; count];
        self.height = height;
        self.height_dp = dp;
        self.fixed_height = matches!(height, VirtualItemHeight::Fixed(_));
        let heights: Vec<f64> = vec![dp; count];
        self.heights = HeightIndex::build(&heights);
        let active_index = old_active.as_ref().and_then(|key| self.index_of(key));
        let selected_index = old_selected.as_ref().and_then(|key| self.index_of(key));
        if let Some(lazy) = &mut self.lazy {
            lazy.active_index = active_index;
            lazy.selected_index = selected_index;
        }
        self.active = if active_index.is_some() {
            old_active
        } else {
            None
        };
        self.selected = old_selected;
        self.refresh_scroll_metrics();
        if self.pending.is_some() {
            self.correct_pending();
        } else {
            self.refresh_anchor();
            self.sync_last_observed();
        }
    }

    // 同步逻辑 key 列表：校验重复、按 key 保留实测高度与按 key 的选中/活动/展开/固定状态、
    // 按锚定/贴底规则调整偏移。
    #[allow(clippy::too_many_lines)]
    pub(super) fn set_keys_inner(
        &mut self,
        new_keys: Vec<K>,
        validate_duplicates: bool,
    ) -> Result<(), ScrollError> {
        self.observe_external();
        // 显式 set_keys 切回 eager 模式：清掉惰性 key 源（惰性索引缓存的活动/选中项在 eager 下按 key 重新解析）。
        if let Some(lazy) = self.lazy.take() {
            self.active = lazy
                .active_index
                .and_then(|index| (index < new_keys.len()).then(|| new_keys[index].clone()));
            self.selected = lazy
                .selected_index
                .and_then(|index| (index < new_keys.len()).then(|| new_keys[index].clone()));
        }
        if new_keys.len() == self.keys.len()
            && new_keys.iter().zip(&self.keys).all(|(new, old)| new == old)
        {
            return Ok(());
        }
        if validate_duplicates {
            for (second, key) in new_keys.iter().enumerate() {
                if let Some(first) = new_keys[..second].iter().position(|old| old == key) {
                    return Err(ScrollError::DuplicateKey { first, second });
                }
            }
        }
        let at_bottom_before = self.at_bottom();
        let old_anchor = self.anchor.clone();
        let old_anchor_index = old_anchor
            .as_ref()
            .and_then(|anchor| index_of_key(&self.keys, &anchor.key));
        let old_count = self.keys.len();
        let new_count = new_keys.len();
        let old_keys = std::mem::replace(&mut self.keys, new_keys);
        let mut new_measured: Vec<Option<f64>> = vec![None; new_count];
        // 公共前缀/后缀：保持顺序或单段插入/删除/替换时 O(n) 保留实测高度。
        let mut prefix = 0usize;
        while prefix < old_count && prefix < new_count && old_keys[prefix] == self.keys[prefix] {
            prefix += 1;
        }
        let mut suffix = 0usize;
        while suffix < old_count - prefix
            && suffix < new_count - prefix
            && old_keys[old_count - 1 - suffix] == self.keys[new_count - 1 - suffix]
        {
            suffix += 1;
        }
        if prefix + suffix >= old_count.min(new_count) {
            new_measured[..prefix].copy_from_slice(&self.measured[..prefix]);
            let old_suffix_start = old_count - suffix;
            let new_suffix_start = new_count - suffix;
            new_measured[new_suffix_start..new_suffix_start + suffix]
                .copy_from_slice(&self.measured[old_suffix_start..old_suffix_start + suffix]);
        } else {
            // 任意重排：按 key 匹配旧实测高度（K 只有 Eq；这是数据变化操作，不在每帧热路径）。
            for (index, key) in self.keys.iter().enumerate() {
                if let Some(old_index) = old_keys.iter().position(|old| old == key) {
                    new_measured[index] = self.measured[old_index];
                }
            }
        }
        self.measured = new_measured;
        // 按 key 保留临时状态；已删除的 key 被清除。
        if let Some(active) = self.active.take() {
            self.active = index_of_key(&self.keys, &active).map(|_| active);
        }
        self.expanded
            .retain(|key| index_of_key(&self.keys, key).is_some());
        self.pinned
            .retain(|(key, _)| index_of_key(&self.keys, key).is_some());
        // 待修正请求：目标 key 被删除时明确取消；仍存在则继续指向同一项。
        if let Some(pending) = &mut self.pending {
            if let Some(index) = index_of_key(&self.keys, &pending.key) {
                pending.index = index;
            } else {
                self.pending = None;
                self.request_status = ScrollRequestStatus::CancelledMissingKey;
            }
        }
        let heights: Vec<f64> = (0..new_count).map(|index| self.height_at(index)).collect();
        self.heights = HeightIndex::build(&heights);
        self.adjust_after_change(
            true,
            at_bottom_before,
            old_anchor.as_ref(),
            old_anchor_index,
        );
        Ok(())
    }

    // 回填某索引的实测高度并触发待修正请求的修正或锚定/贴底调整；Fixed 模式忽略回填。
    pub(super) fn report_height_at(
        &mut self,
        index: usize,
        height: f64,
    ) -> Result<(), ScrollError> {
        let count = self.item_count();
        if index >= count {
            return Err(ScrollError::IndexOutOfRange { index, count });
        }
        if self.fixed_height {
            return Ok(());
        }
        let height = if height.is_finite() {
            height.max(0.0)
        } else {
            0.0
        };
        if self.measured[index] == Some(height) {
            return Ok(());
        }
        let at_bottom_before = self.at_bottom();
        let old_anchor = self.anchor.clone();
        let old_anchor_index = self.anchor_index;
        let old_height = self.height_at(index);
        self.measured[index] = Some(height);
        self.heights.add(index, height - old_height);
        let pending_matches = match &self.pending {
            Some(pending) => match &self.lazy {
                Some(_) => pending.index == index,
                None => self.key_of(index).as_ref() == Some(&pending.key),
            },
            None => false,
        };
        if self.pending.is_some() {
            if pending_matches {
                self.correct_pending();
            } else {
                // 待修正请求压过锚定：只刷新边界并保持当前位置；目标实测后再修正。
                self.refresh_scroll_metrics();
                self.sync_last_observed();
            }
        } else {
            self.adjust_after_change(
                true,
                at_bottom_before,
                old_anchor.as_ref(),
                old_anchor_index,
            );
        }
        Ok(())
    }

    // 配置高度（token 已由调用方解析为 dp）：Fixed 清空实测；Estimated 保留既有实测。
    // 失效/配置变化按锚点保持阅读位置（不贴底）。
    #[allow(clippy::too_many_lines)]
    pub(super) fn set_height(&mut self, height: VirtualItemHeight, dp: f64) {
        self.observe_external();
        let fixed = matches!(height, VirtualItemHeight::Fixed(_));
        let dp = if dp.is_finite() { dp.max(0.0) } else { 0.0 };
        let old_anchor = self.anchor.clone();
        let old_anchor_index = self.anchor_index;
        self.height = height;
        self.height_dp = dp;
        self.fixed_height = fixed;
        if fixed {
            self.measured.fill(None);
        }
        let heights: Vec<f64> = (0..self.item_count())
            .map(|index| self.height_at(index))
            .collect();
        self.heights = HeightIndex::build(&heights);
        if self.pending.is_some() {
            self.correct_pending();
        } else {
            self.adjust_after_change(false, false, old_anchor.as_ref(), old_anchor_index);
        }
    }

    // 让所有已测高度失效（宽度/字体/样式/缩放变化）：回到估计高度，按锚点保持阅读位置与焦点。
    pub(super) fn invalidate_heights(&mut self) {
        self.observe_external();
        if self.fixed_height || self.measured.iter().all(Option::is_none) {
            self.refresh_anchor();
            return;
        }
        let old_anchor = self.anchor.clone();
        let old_anchor_index = self.anchor_index;
        self.measured.fill(None);
        let heights: Vec<f64> = vec![self.height_dp; self.item_count()];
        self.heights = HeightIndex::build(&heights);
        if self.pending.is_some() {
            self.correct_pending();
        } else {
            self.adjust_after_change(false, false, old_anchor.as_ref(), old_anchor_index);
        }
    }

    // 更新视口尺寸：刷新边界、夹取偏移；待修正请求按新视口重新落点；否则按新位置重取锚点。
    pub(super) fn set_viewport_inner(&mut self, viewport: Size) {
        self.observe_external();
        self.viewport = sanitize_size(viewport);
        self.refresh_scroll_metrics();
        if self.pending.is_some() {
            self.correct_pending();
        } else {
            self.refresh_anchor();
            self.sync_last_observed();
        }
    }
}
