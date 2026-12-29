//! `on_scroll` 节流状态机与虚拟列表实现集合变化计算。

use std::time::Duration;

use crate::geometry::Point;
use crate::scroll::{RealizedItems, ScrollState};

/// 一次 `on_scroll` 通知（纯值）：触发时的偏移与是否没有进行中的程序化动画。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollNotification {
    /// 触发时的偏移：始终等于发出时 `state.offset()`（节流只跳过中间值，最后一条必为最终偏移）。
    pub(crate) offset: Point,
    /// 发出时是否没有进行中的程序化动画（偏移已停在目标 = 最终值）；`false` 表示动画还会继续。
    pub(crate) final_offset: bool,
}

/// `on_scroll` 节流纯状态机（crate 内；不发送消息、不执行回调、不持有帧调度）：
///
/// - **触发条件**：偏移实际变化（用户滚动/程序化滚动/程序化动画步进）。运行时在这些输入或动画步进
///   之后调用 [`note_change`](Self::note_change)：偏移与上次已通知值不同则记 pending；回到已通知值
///   则撤销 pending。纯布局导致的偏移收敛（内容缩短/视口变化夹取）不调用 `note_change`，不触发；
///   若已有 pending，布局后调用 [`sync`](Self::sync) 把 pending 刷新为布局后的最终偏移（`flush` 也会先
///   做同样刷新）。
/// - **帧节流**：运行时每帧末调用一次 [`flush`](Self::flush)，一帧至多一条通知；`window = Some(时长)`
///   时叠加时间节流（距上次发出不足窗口则返回 `None` 并保留 pending，运行时按
///   [`next_deadline`](Self::next_deadline) 排下一帧/计时器，或仍每帧调用直到到期）。
/// - **最终值**：每次发出的 `offset` 都等于发出时 `state.offset()`，因此最后一次触发后
///   `state.offset()` 等于最终偏移；`final_offset = !state.is_animating()` 表示发出时是否已无
///   进行中的程序化动画。
/// - **消息入队**：`flush` 返回 `Some` 且 `ScrollNode::on_scroll()` 为 `Some(message)` 时，运行时克隆
///   消息并入队（同一帧至多一条）；本模型不接触消息类型 `M`。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ScrollNotifier {
    // 上次已通知（或基线对齐）的偏移。
    emitted: Point,
    // 待通知的最新偏移；None 表示自上次通知以来没有实际变化。
    pending: Option<Point>,
    // 上次发出通知的注入时间（时间节流窗口用）。
    last_emit_at: Option<Duration>,
}

impl ScrollNotifier {
    /// 以当前偏移为基线创建（挂载/首次布局后调用；不触发通知）。
    #[must_use]
    pub(crate) fn new(initial_offset: Point) -> Self {
        Self {
            emitted: initial_offset,
            pending: None,
            last_emit_at: None,
        }
    }

    /// 记录一次滚动输入/程序化滚动/动画步进后的偏移变化：与上次已通知偏移不同则 pending；回到
    /// 已通知值则撤销 pending（本次不触发）。
    pub(crate) fn note_change(&mut self, state: &ScrollState) {
        let offset = state.offset();
        self.pending = (offset != self.emitted).then_some(offset);
    }

    /// 布局/视口变化后同步基线：已有 pending 则把待通知偏移刷新为当前偏移（布局夹取后的最终值）；
    /// 没有 pending 则把基线对齐到当前偏移（纯布局收敛不产生通知）。节流时间记录保留。
    pub(crate) fn sync(&mut self, state: &ScrollState) {
        let offset = state.offset();
        if self.pending.is_some() {
            self.pending = (offset != self.emitted).then_some(offset);
        } else {
            self.emitted = offset;
        }
    }

    /// 帧末决定是否发 `on_scroll`：先把 pending 刷新到当前偏移；无 pending 返回 `None`；设了时间窗口
    /// 且距上次发出不足窗口返回 `None`（保留 pending，等待 [`next_deadline`](Self::next_deadline)）；
    /// 否则清 pending、记录已通知偏移与注入时刻，返回 [`ScrollNotification`]（offset == 当前
    /// `state.offset()`；`final_offset = !state.is_animating()`）。
    #[must_use]
    pub(crate) fn flush(
        &mut self,
        state: &ScrollState,
        now: Duration,
        window: Option<Duration>,
    ) -> Option<ScrollNotification> {
        self.sync(state);
        let offset = self.pending?;
        if let Some(window) = window
            && let Some(last) = self.last_emit_at
            && now.saturating_sub(last) < window
        {
            return None;
        }
        self.pending = None;
        self.emitted = offset;
        self.last_emit_at = Some(now);
        Some(ScrollNotification {
            offset,
            final_offset: !state.is_animating(),
        })
    }

    /// 是否还有待通知的偏移变化（运行时据此请求下一帧/计时器）。
    #[must_use]
    #[allow(dead_code)] // 节流状态查询：当前由单元测试覆盖，运行时经 flush/next_deadline 使用。
    pub(crate) fn has_pending(&self) -> bool {
        self.pending.is_some()
    }

    /// 当前待通知的偏移（测试/诊断；`None` 表示没有待通知变化）。
    #[must_use]
    #[allow(dead_code)] // 测试/诊断访问器：读取待通知偏移。
    pub(crate) fn pending_offset(&self) -> Option<Point> {
        self.pending
    }

    /// 上次已通知（或基线对齐）的偏移。
    #[must_use]
    #[allow(dead_code)] // 测试/诊断访问器：读取节流基线偏移。
    pub(crate) fn emitted_offset(&self) -> Point {
        self.emitted
    }

    /// 最早需要再调用 [`flush`](Self::flush) 的注入时间：没有待通知返回 `None`；有 pending 且设了
    /// 时间窗口、距上次发出不足窗口时返回窗口结束时刻（`last_emit_at + window`）；否则返回 `now`
    /// （下一帧即可发）。运行时取所有滚动条淡出 deadline 与本值的较早者参与帧调度，空闲时不请求帧。
    #[must_use]
    pub(crate) fn next_deadline(
        &self,
        now: Duration,
        window: Option<Duration>,
    ) -> Option<Duration> {
        self.pending?;
        if let Some(window) = window
            && let Some(last) = self.last_emit_at
            && let Some(due) = last.checked_add(window)
            && now < due
        {
            return Some(due);
        }
        Some(now)
    }
}

/// 虚拟列表一帧的实现集合变化（crate 内运行协议）：`realized` 本帧应实现的索引；`newly_realized`
/// 上一帧未实现、本帧需要调用 `item` 构建闭包（并只对这些索引调用 `key_at`）的索引；`recycled`
/// 上一帧实现、本帧不再实现、需要释放项元素/回调/短暂状态的索引（回收钩子清单）。`realized − newly`
/// 即保留项（复用已有元素，不重建）。
#[derive(Clone, Debug, PartialEq, Eq)]
#[allow(dead_code)] // 实现集合变化协议：当前由单元测试覆盖，等待虚拟列表运行时接线消费。
pub(crate) struct VirtualRealizationDelta {
    /// 本帧被实现的索引（升序去重；= `RealizedItems::indices()`：可见 ± overscan + 固定项）。
    pub(crate) realized: Vec<usize>,
    /// 上一帧未实现、本帧需要新建（调用 `item` 闭包）的索引。
    pub(crate) newly_realized: Vec<usize>,
    /// 上一帧实现、本帧不再实现（被回收，释放元素/回调）的索引（升序去重）。
    pub(crate) recycled: Vec<usize>,
}

/// 计算实现集合变化：`previous` 是运行时保存的上一帧实现索引（首次传空切片），`current` 是
/// `list.realized()`（可见 ± overscan + 固定项）。运行时只对 `newly_realized` 调用 `item` 构建闭包
/// （`key_at` 只对被实现索引调用；未实现项只保留逻辑元数据，不创建昂贵资源）；`recycled` 是释放
/// 钩子清单；其余保留。`previous` 不需要排序，本函数输出总是升序去重。
#[must_use]
#[allow(dead_code)] // 实现集合变化计算：当前由单元测试覆盖，等待虚拟列表运行时接线消费。
pub(crate) fn realization_delta(
    previous: &[usize],
    current: &RealizedItems,
) -> VirtualRealizationDelta {
    let realized = current.indices();
    let newly_realized: Vec<usize> = realized
        .iter()
        .copied()
        .filter(|index| !previous.contains(index))
        .collect();
    let mut recycled: Vec<usize> = previous
        .iter()
        .copied()
        .filter(|index| !realized.contains(index))
        .collect();
    recycled.sort_unstable();
    recycled.dedup();
    VirtualRealizationDelta {
        realized,
        newly_realized,
        recycled,
    }
}
