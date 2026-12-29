//! 虚拟列表公开句柄 `VirtualListState`：逻辑数据、高度配置、定位、活动/选中/展开/固定项、锚定开关与语义。

use std::fmt;
use std::ops::Range;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::geometry::{Point, Size};
use crate::theme::Theme;

use super::virtual_index::HeightIndex;
use super::virtual_inner::{VirtualInner, index_of_key};
use super::virtual_types::VirtualListSemantics;
use super::{
    FixedItemKind, RealizedItems, ScrollAlign, ScrollError, ScrollRequestStatus, ScrollState,
    VirtualAnchor, VirtualItemHeight,
};

/// 虚拟列表的公开句柄（父层持有；`Clone` 克隆共享同一份内部状态与同一份 [`ScrollState`]）。
///
/// 接线方式：逻辑数据（稳定 key 序列）用 [`set_keys`](Self::set_keys) 同步、高度配置用
/// [`set_item_height`](Self::set_item_height)（token 经主题解析）、视口用
/// [`set_viewport`](Self::set_viewport)；布局后按 [`realized`](Self::realized) 只构建被实现项，
/// 真实测量回填用 [`report_item_height`](Self::report_item_height)；宽度/字体/样式/缩放变化后调用
/// [`invalidate_measured_heights`](Self::invalidate_measured_heights)。用户滚动、滚动条与
/// [`scroll_state`](Self::scroll_state) 返回的共享 [`ScrollState`] 是同一份偏移；按 key/index 定位
/// （[`scroll_to_key`](Self::scroll_to_key) / [`scroll_to_index`](Self::scroll_to_index)）直接作用于它。
///
/// 默认高度配置是 `Estimated(tokens::SPACE_10)`（与组件契约一致），但 token 数值需要主题快照解析：
/// 在首次 [`set_item_height`](Self::set_item_height) 之前按 0 dp 处理（接线层在首次布局前配置一次）。
/// 默认 overscan 为 4；默认纵向滚动、视口/内容为空。
pub struct VirtualListState<K> {
    // 共享的内部虚拟列表状态；克隆句柄共享同一份。
    inner: Arc<Mutex<VirtualInner<K>>>,
}

impl<K> Clone for VirtualListState<K> {
    fn clone(&self) -> Self {
        Self {
            inner: Arc::clone(&self.inner),
        }
    }
}

impl<K: fmt::Debug> fmt::Debug for VirtualListState<K> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let inner = self.lock();
        formatter
            .debug_struct("VirtualListState")
            .field(
                "items",
                &inner
                    .lazy
                    .as_ref()
                    .map_or(inner.keys.len(), |lazy| lazy.count),
            )
            .field("overscan", &inner.overscan)
            .field("offset", &inner.scroll.offset())
            .finish()
    }
}

impl<K> VirtualListState<K> {
    /// 锁住内部状态；互斥锁中毒时取回内部值（临界区不会留下半改状态）。
    pub(super) fn lock(&self) -> MutexGuard<'_, VirtualInner<K>> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

impl<K: Clone + Eq + 'static> Default for VirtualListState<K> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: Clone + Eq + 'static> VirtualListState<K> {
    /// 创建一份空的虚拟列表状态：没有项、视口为零、默认 `Estimated(tokens::SPACE_10)`（未解析为 0 dp）、
    /// overscan 4、默认纵向、锚定启用、没有活动/选中/展开/固定项。
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(VirtualInner {
                scroll: ScrollState::new(),
                lazy: None,
                keys: Vec::new(),
                measured: Vec::new(),
                heights: HeightIndex::default(),
                height: VirtualItemHeight::estimated(crate::tokens::SPACE_10),
                height_dp: 0.0,
                fixed_height: false,
                overscan: 4,
                viewport: Size::new(0.0, 0.0),
                last_observed_offset: Point::new(0.0, 0.0),
                was_externally_animating: false,
                anchor: None,
                anchor_index: None,
                anchoring_enabled: true,
                active: None,
                selected: None,
                expanded: Vec::new(),
                pinned: Vec::new(),
                pending: None,
                request_status: ScrollRequestStatus::Idle,
            })),
        }
    }

    /// 同一份内部 [`ScrollState`]（克隆共享同一状态，不另建滚动实例）：用户滚动、滚动条、
    /// 页面程序化滚动与列表定位操作的是同一份偏移。
    #[must_use]
    pub fn scroll_state(&self) -> ScrollState {
        self.lock().scroll.clone()
    }

    /// 当前纵向偏移（dp，来自同一份内部 `ScrollState`）。
    #[must_use]
    pub fn offset(&self) -> Point {
        self.lock().scroll.offset()
    }

    /// 按稳定 key 滚动到可见（对齐方式等价于 [`ScrollAlign::Nearest`]：最小必要滚动，已完全可见不动）。
    ///
    /// 目标 key 不在当前数据中（未知或已删除）时请求取消为
    /// [`ScrollRequestStatus::CancelledMissingKey`]，不误滚到别的项；目标项尚未实测时先按估计落点，
    /// 实测后修正一次（[`ScrollRequestStatus::PendingCorrection`]）。
    pub fn scroll_to_key(&self, key: K) {
        let mut inner = self.lock();
        inner.observe_external();
        if let Some(index) = index_of_key(&inner.keys, &key) {
            inner.start_scroll_to_index(index, ScrollAlign::Nearest);
        } else {
            inner.pending = None;
            inner.request_status = ScrollRequestStatus::CancelledMissingKey;
        }
    }

    /// 按逻辑索引滚动到可见：`Start`/`Center`/`End`/`Nearest`（见 [`ScrollAlign`]）。
    ///
    /// 越界时请求取消为 [`ScrollRequestStatus::CancelledOutOfRange`]；目标项尚未实测时先按估计
    /// 落点，实测后修正一次；`Fixed` 高度与已实测的目标直接完成。
    pub fn scroll_to_index(&self, index: usize, align: ScrollAlign) {
        let mut inner = self.lock();
        inner.observe_external();
        inner.start_scroll_to_index(index, align);
    }

    /// 同步逻辑项的稳定 key 序列（按顺序）：校验重复 key（[`ScrollError::DuplicateKey`]，失败时
    /// 状态不变），按 key 保留实测高度与选中/活动/展开/固定状态，按锚定/贴底规则调整偏移。
    ///
    /// key 保持相同顺序时是 O(n) 相等快速路径（不做额外工作）；单段插入/删除/替换按公共前缀/后缀
    /// O(n) 保留实测高度；任意重排按 key 匹配（K 只有 `Eq`，最坏 O(n·m) 的线性查找）。大列表若已由
    /// 调用方/运行时保证 key 唯一，可用 [`set_keys_unchecked`](Self::set_keys_unchecked) 跳过 O(n²)
    /// 最坏情况的重复检查。
    pub fn set_keys(&self, keys: impl IntoIterator<Item = K>) -> Result<(), ScrollError> {
        let new_keys: Vec<K> = keys.into_iter().collect();
        let mut inner = self.lock();
        inner.set_keys_inner(new_keys, true)
    }

    /// 与 [`set_keys`](Self::set_keys) 相同，但跳过重复 key 检查（调用方保证 key 唯一）。
    ///
    /// 这是大列表的性能路径：`K` 只有 `Eq`，完整重复检查最坏是 O(n²)；重复 key 的运行时诊断
    /// 由组件/runtime 在 `key_at` 或本模型的 `scroll_to_key`/`index_of` 等按 key 操作时负责。
    pub fn set_keys_unchecked(&self, keys: impl IntoIterator<Item = K>) -> Result<(), ScrollError> {
        let new_keys: Vec<K> = keys.into_iter().collect();
        let mut inner = self.lock();
        inner.set_keys_inner(new_keys, false)
    }

    /// 当前逻辑项数。
    #[must_use]
    pub fn item_count(&self) -> usize {
        self.lock().item_count()
    }

    /// 第 `index` 个逻辑项的稳定 key（克隆）；越界返回 `None`。
    #[must_use]
    pub fn key_at(&self, index: usize) -> Option<K> {
        self.lock().key_of(index)
    }

    /// 稳定 key 的 0 起逻辑索引（线性扫描，`K` 只有 `Eq`）；不在当前数据中返回 `None`。
    #[must_use]
    pub fn index_of(&self, key: &K) -> Option<usize> {
        let inner = self.lock();
        inner.index_of(key)
    }

    /// 配置项高度：`Fixed(token)` 所有项同一固定高度（不测量、不修正）；`Estimated(token)` 未测项
    /// 用估计高度、实测回填修正。token 经 `theme.snapshot()` 解析为 dp（本模型不读字体/主题文件）。
    ///
    /// 配置变化保留按 key 的实测高度（`Fixed` 模式下忽略并清空实测；切回 `Estimated` 后全部按估计）；
    /// 按锚点保持阅读位置、保留活动/选中/展开/固定状态。
    pub fn set_item_height(&self, height: VirtualItemHeight, theme: &Theme) {
        let (VirtualItemHeight::Fixed(token) | VirtualItemHeight::Estimated(token)) = height;
        let dp = theme.snapshot().get(token).dp();
        let mut inner = self.lock();
        inner.set_height(height, dp);
    }

    /// 当前高度配置（契约类型，含 token 句柄）。
    #[must_use]
    pub fn item_height(&self) -> VirtualItemHeight {
        self.lock().height
    }

    /// 设置 overscan（视口外额外实现的项数；默认 4）。
    pub fn set_overscan(&self, overscan: usize) {
        self.lock().overscan = overscan;
    }

    /// 当前 overscan。
    #[must_use]
    pub fn overscan(&self) -> usize {
        self.lock().overscan
    }

    /// 更新视口尺寸（dp）：刷新滚动边界并夹取偏移；待修正请求按新视口重新落点，否则按新位置重取锚点。
    pub fn set_viewport(&self, viewport: Size) {
        self.lock().set_viewport_inner(viewport);
    }

    /// 当前视口尺寸（dp）。
    #[must_use]
    pub fn viewport(&self) -> Size {
        self.lock().viewport
    }

    /// 当前总滚动高度（已测 + 未测估计之和，dp；O(1) 读取）。
    #[must_use]
    pub fn total_height(&self) -> f64 {
        self.lock().total_height()
    }

    /// 第 `index` 项的逻辑顶部位置（前面所有项高度之和，dp）；越界返回 `None`。
    #[must_use]
    pub fn item_top(&self, index: usize) -> Option<f64> {
        let inner = self.lock();
        if index < inner.item_count() {
            Some(inner.heights.prefix(index))
        } else {
            None
        }
    }

    /// 第 `index` 项当前使用的高度（已测优先，否则估计；dp）；越界返回 `None`。
    #[must_use]
    pub fn item_height_at(&self, index: usize) -> Option<f64> {
        let inner = self.lock();
        if index < inner.item_count() {
            Some(inner.height_at(index))
        } else {
            None
        }
    }

    /// 回填某稳定 key 的实测高度（dp；非有限或负值按 0）：修正总高度、待修正请求（目标项实测后
    /// 修正一次）与锚定/贴底；返回未知 key 为 [`ScrollError::UnknownKey`]。`Fixed` 模式下忽略回填。
    pub fn report_item_height(&self, key: &K, height: f64) -> Result<(), ScrollError> {
        let mut inner = self.lock();
        inner.observe_external();
        // 惰性模式没有 keys 列表：按需解析索引（一次 key_at 扫描，仅在回填按 key 的实测高度时）。
        let Some(index) = inner.index_of(key) else {
            return Err(ScrollError::UnknownKey);
        };
        inner.report_height_at(index, height)
    }

    /// 回填某逻辑索引的实测高度（按索引的便捷入口；接线层按实现顺序持有索引时用）。
    pub fn report_item_height_at(&self, index: usize, height: f64) -> Result<(), ScrollError> {
        let mut inner = self.lock();
        inner.observe_external();
        inner.report_height_at(index, height)
    }

    /// 让所有已测高度失效（宽度/字体/样式/缩放变化后调用）：回到估计高度、保留逻辑 key 与按 key 的
    /// 选中/活动/展开/固定状态，并按锚点保持阅读位置（不实际读取字体或重新测量；重测由接线层在
    /// 新布局下回填实测高度）。`Fixed` 模式或没有实测高度时不做改变。
    pub fn invalidate_measured_heights(&self) {
        self.lock().invalidate_heights();
    }

    /// 当前被实现的逻辑项集合：可见项 ± overscan 的连续区间 + 区间外的固定项（活动项与显式 pin）。
    /// 其余项被回收（接线层释放其元素/回调）；本方法 O(log n + 可见 + overscan + 固定项)。
    #[must_use]
    pub fn realized(&self) -> RealizedItems {
        let mut inner = self.lock();
        inner.observe_external();
        inner.realized_items()
    }

    /// 当前视口内可见的逻辑项区间（不含 overscan 与固定项）。
    #[must_use]
    pub fn visible_range(&self) -> Range<usize> {
        let mut inner = self.lock();
        inner.observe_external();
        inner.visible_range_raw()
    }

    /// 设置活动项（roving 焦点落点；按稳定 key 记录）：活动项始终作为固定项被实现；key 不在当前
    /// 数据中时清除活动项。移动活动项后由接线层调用 [`reveal_active`](Self::reveal_active) 做最小
    /// 必要滚入视野。
    pub fn set_active_key(&self, key: Option<K>) {
        let mut inner = self.lock();
        inner.observe_external();
        let index = key.as_ref().and_then(|candidate| inner.index_of(candidate));
        if let Some(lazy) = &mut inner.lazy {
            lazy.active_index = index;
        }
        inner.active = if index.is_some() { key } else { None };
    }

    /// 当前活动项的稳定 key。
    #[must_use]
    pub fn active_key(&self) -> Option<K> {
        self.lock().active.clone()
    }

    /// 把当前活动项以最小必要滚动（`Nearest`）滚入视野并发出按 key 的滚动请求；返回活动项是否存在。
    #[must_use]
    pub fn reveal_active(&self) -> bool {
        let mut inner = self.lock();
        inner.observe_external();
        let Some(index) = inner.active_index_inner() else {
            return false;
        };
        if index >= inner.item_count() {
            return false;
        }
        inner.start_scroll_to_index(index, ScrollAlign::Nearest);
        true
    }

    /// 设置父层受控的选中 key（用于集合语义与 roving 落点）：按原样保留，跨滚动/回收/重排不变；
    /// 数据中没有该 key 时语义 `selected_index` 为 `None`，不报错。
    pub fn set_selected_key(&self, key: Option<K>) {
        let mut inner = self.lock();
        if inner.lazy.is_some() && inner.selected == key {
            return;
        }
        inner.selected = key;
        if inner.lazy.is_some() {
            let index = inner
                .selected
                .as_ref()
                .and_then(|candidate| inner.index_of(candidate));
            if let Some(lazy) = &mut inner.lazy {
                lazy.selected_index = index;
            }
        }
    }

    /// 当前选中的稳定 key（父层设置的值）。
    #[must_use]
    pub fn selected_key(&self) -> Option<K> {
        self.lock().selected.clone()
    }

    /// 设置展开的项 key 集合（按 key 保留；不在当前数据中的 key 被忽略/移除）。
    pub fn set_expanded_keys(&self, keys: impl IntoIterator<Item = K>) {
        let mut inner = self.lock();
        inner.observe_external();
        let mut expanded: Vec<K> = Vec::new();
        for key in keys {
            if inner.index_of(&key).is_some() && !expanded.contains(&key) {
                expanded.push(key);
            }
        }
        inner.expanded = expanded;
    }

    /// 当前展开的项 key 列表（保留设置顺序）。
    #[must_use]
    pub fn expanded_keys(&self) -> Vec<K> {
        self.lock().expanded.clone()
    }

    /// 某 key 是否展开。
    #[must_use]
    pub fn is_expanded(&self, key: &K) -> bool {
        self.lock()
            .expanded
            .iter()
            .any(|candidate| candidate == key)
    }

    /// 显式固定某 key（焦点/IME 组字/浮层锚点）：固定项不在可见 ± overscan 区间时仍被实现、
    /// 不被回收。key 不在当前数据中时返回 `false`（不记入）；否则返回 `true`。
    #[must_use]
    pub fn pin_key(&self, key: K, kind: FixedItemKind) -> bool {
        let mut inner = self.lock();
        inner.observe_external();
        if inner.index_of(&key).is_none() {
            return false;
        }
        if !inner
            .pinned
            .iter()
            .any(|(pinned, pinned_kind)| pinned == &key && *pinned_kind == kind)
        {
            inner.pinned.push((key, kind));
        }
        true
    }

    /// 取消某 key 的某类固定（见 [`FixedItemKind`]）；返回是否确实移除了该固定项。
    #[must_use]
    pub fn unpin_key(&self, key: &K, kind: FixedItemKind) -> bool {
        let mut inner = self.lock();
        let before = inner.pinned.len();
        inner
            .pinned
            .retain(|(pinned, pinned_kind)| !(pinned == key && *pinned_kind == kind));
        inner.pinned.len() != before
    }

    /// 某 key 是否被显式 pin（不含活动项；活动项由 [`active_key`](Self::active_key) 维护）。
    #[must_use]
    pub fn is_pinned(&self, key: &K) -> bool {
        self.lock().pinned.iter().any(|(pinned, _)| pinned == key)
    }

    /// 当前滚动锚点（第一个可见项的稳定 key 与它顶部相对视口顶边的偏移）；空列表/视口为 0/待修正
    /// 期间返回 `None`。
    #[must_use]
    pub fn anchor(&self) -> Option<VirtualAnchor<K>> {
        let mut inner = self.lock();
        inner.observe_external();
        inner.anchor.clone()
    }

    /// 设置是否启用滚动锚定（默认启用）：false 时内容/高度变化只夹取偏移，不按锚点补偿也不贴底
    /// （用于“用户正在主动滚动”的接线时机）；锚点仍按当前位置重取。
    pub fn set_anchoring_enabled(&self, enabled: bool) {
        self.lock().anchoring_enabled = enabled;
    }

    /// 当前是否启用滚动锚定。
    #[must_use]
    pub fn anchoring_enabled(&self) -> bool {
        self.lock().anchoring_enabled
    }

    /// 最近一次按 key/index 滚动请求的状态（见 [`ScrollRequestStatus`]）。
    #[must_use]
    pub fn scroll_request_status(&self) -> ScrollRequestStatus {
        let mut inner = self.lock();
        inner.observe_external();
        inner.request_status
    }

    /// 取消尚未完成的待修正请求（状态变为 [`ScrollRequestStatus::Cancelled`]）；返回是否取消了请求。
    #[must_use]
    pub fn cancel_scroll_request(&self) -> bool {
        let mut inner = self.lock();
        inner.observe_external();
        if inner.pending.take().is_some() {
            inner.request_status = ScrollRequestStatus::Cancelled;
            true
        } else {
            false
        }
    }

    /// 运行时惰性接线：配置逻辑项数、按需 key 来源与高度配置（不物化全量 key，只在实际需要时调用 `key_at`）。
    ///
    /// 相同 count 下重复调用只替换 key 来源并（如变化）更新高度配置；count 变化重建估计高度表、
    /// 按 key 重新解析活动/选中索引（各一次按需解析）。语义/锚定/实现集合/按 key 定位都基于惰性源，
    /// 行为与 eager 模式一致；`set_keys` 会切回 eager 模式。
    pub(crate) fn configure_lazy(
        &self,
        count: usize,
        key_at: Rc<dyn Fn(usize) -> K>,
        height: VirtualItemHeight,
        theme: &Theme,
    ) {
        self.lock()
            .configure_lazy_inner(count, key_at, height, theme);
    }

    /// 运行时惰性接线：按逻辑索引设置活动项（roving 焦点落点；固定实现项）。越界索引清除活动项。
    /// 不解析 key → 索引；活动 key 取 `key_at(index)` 一次（该项在实现集合内）。
    pub(crate) fn set_active_index(&self, index: Option<usize>) {
        let mut inner = self.lock();
        inner.observe_external();
        let count = inner.item_count();
        let index = index.filter(|index| *index < count);
        let key = index.and_then(|index| inner.key_of(index));
        if let Some(lazy) = &mut inner.lazy {
            lazy.active_index = index;
        }
        inner.active = key;
    }

    /// 运行时惰性接线：当前活动项逻辑索引（eager 由 key 查索引；lazy 读缓存索引）。
    #[must_use]
    pub(crate) fn active_index(&self) -> Option<usize> {
        self.lock().active_index_inner()
    }

    /// 运行时惰性接线：当前选中项逻辑索引（父层 selected_key 解析后的缓存）。
    #[must_use]
    pub(crate) fn selected_index(&self) -> Option<usize> {
        self.lock().selected_index_inner()
    }

    /// 给语义层的集合快照：逻辑总项数、活动项/选中项索引与当前实现集合（未实现项仍计入总数）。
    ///
    /// 用 [`VirtualListSemantics::container`] / [`item`](VirtualListSemantics::item) /
    /// [`active`](VirtualListSemantics::active) / [`selected`](VirtualListSemantics::selected) 取得
    /// `semantics` 模块的 [`Collection`]（总数与 0 起索引）。
    #[must_use]
    pub fn semantics(&self) -> VirtualListSemantics {
        let mut inner = self.lock();
        inner.observe_external();
        let total = inner.item_count();
        let active_index = inner.active_index_inner();
        let selected_index = inner.selected_index_inner();
        let realized = inner.realized_items();
        VirtualListSemantics {
            total,
            active_index,
            selected_index,
            realized,
        }
    }
}
