//! 虚拟列表的公开值类型：滚动锚点、实现集合与语义输出。

use std::ops::Range;

use crate::semantics::Collection;

/// 虚拟列表的滚动锚点：当前第一个可见项的稳定 key 与它顶部相对视口顶边的偏移（dp，可为负）。
///
/// 可见区域上方发生插入、删除、高度变化或测量失效时，虚拟列表把偏移调整到
/// `item_top(anchor_index) − anchor.viewport_offset`，保持锚点项的屏幕位置不变。
#[derive(Clone, Debug, PartialEq)]
pub struct VirtualAnchor<K> {
    /// 锚点项的稳定 key。
    pub key: K,
    /// 锚点项顶部相对视口顶边的偏移（dp；负值表示项顶部在视口上方、部分可见）。
    pub viewport_offset: f64,
}

/// 被实现（realize）的逻辑项集合：可见项 ± overscan 的连续区间，加上区间外的固定项索引。
///
/// 固定项是活动项与显式 pin 的焦点/IME 组字/浮层锚点项，即使滚出视口也保持实现（不被回收）；
/// `fixed` 升序、去重且不在 `range` 内。其余逻辑项被回收：接线层释放它们的元素/回调/短暂状态，
/// 本模型只保留逻辑 key、实测高度与按 key 的选中/活动/展开/固定状态。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct RealizedItems {
    // 可见 + overscan 的连续区间；空区间为 0..0。
    pub(super) range: Range<usize>,
    // 区间外的固定项索引（升序、去重）。
    pub(super) fixed: Vec<usize>,
}

impl RealizedItems {
    /// 连续实现区间（可见项 ± overscan）；没有可见项或列表为空时为空区间。
    #[must_use]
    pub fn range(&self) -> Range<usize> {
        self.range.clone()
    }

    /// 区间外的固定项索引（升序、去重）。
    #[must_use]
    pub fn fixed(&self) -> &[usize] {
        &self.fixed
    }

    /// 某逻辑索引是否被实现。
    #[must_use]
    pub fn contains(&self, index: usize) -> bool {
        self.range.contains(&index) || self.fixed.binary_search(&index).is_ok()
    }

    /// 被实现项的数量（区间长度 + 固定项数）。
    #[must_use]
    pub fn count(&self) -> usize {
        self.range.len() + self.fixed.len()
    }

    /// 是否没有任何被实现项。
    #[must_use]
    pub fn is_empty(&self) -> bool {
        self.range.is_empty() && self.fixed.is_empty()
    }

    /// 按“先连续区间升序、再固定项升序”遍历被实现索引（无分配；消费顺序无关紧要时用它）。
    pub fn iter(&self) -> impl Iterator<Item = usize> + '_ {
        self.range.clone().chain(self.fixed.iter().copied())
    }

    /// 被实现索引的升序去重列表（方便直接交给接线层按序构建项）。
    #[must_use]
    pub fn indices(&self) -> Vec<usize> {
        let mut indices: Vec<usize> = self.iter().collect();
        indices.sort_unstable();
        indices
    }
}

/// 虚拟列表给语义层的集合快照：逻辑总项数、活动项/选中项的 0 起索引与当前实现集合。
///
/// 未实现的项不计入 `realized`，但始终计入 `total`（语义层不因虚拟化丢失计数）；
/// 选中与活动按稳定 key 记录，跨滚动、回收与重排保留。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VirtualListSemantics {
    /// 逻辑总项数。
    pub total: usize,
    /// 活动项（roving 焦点落点）的 0 起索引；没有活动项时 `None`。
    pub active_index: Option<usize>,
    /// 选中项（父层受控 `selected_key`）的 0 起索引；未选中或 key 不在当前数据中时 `None`。
    pub selected_index: Option<usize>,
    /// 当前被实现的逻辑项集合。
    pub realized: RealizedItems,
}

impl VirtualListSemantics {
    /// 列表容器语义的集合信息（总数、无索引）：交给 `semantics::Collection::container` 的消费方。
    #[must_use]
    pub fn container(&self) -> Collection {
        Collection::container(self.total)
    }

    /// 第 `index` 个逻辑项的集合信息（总数 + 0 起索引）；越界返回 `None`。
    #[must_use]
    pub fn item(&self, index: usize) -> Option<Collection> {
        (index < self.total).then_some(Collection::item(self.total, index))
    }

    /// 活动项的集合信息；没有活动项时 `None`。
    #[must_use]
    pub fn active(&self) -> Option<Collection> {
        self.active_index
            .map(|index| Collection::item(self.total, index))
    }

    /// 选中项的集合信息；未选中时 `None`。
    #[must_use]
    pub fn selected(&self) -> Option<Collection> {
        self.selected_index
            .map(|index| Collection::item(self.total, index))
    }
}
