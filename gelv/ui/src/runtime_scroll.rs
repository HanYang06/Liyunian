//! 滚动子系统的运行时协议（crate 私有，不依赖 GPUI）：挂载树每帧的滚动区域快照、滚轮/键盘/滚动条
//! 指针路由、焦点滚入、`on_scroll` 节流与帧截止时间。
//!
//! 供 `runtime.rs` 与 `adapter/view.rs` 在挂载 `ScrollArea` 节点后调用：本模块只做纯逻辑（不绘制、
//! 不调度 GPUI 帧、不执行回调、不入队消息）。每个 `ScrollArea` 的共享 `ScrollState` 由父层持有；
//! 运行时按 `ScrollState::handle_id` 把 `on_scroll` 节流状态与观察到的偏移跨重建绑定到该句柄。
//!
//! # 一帧的调用顺序（运行时）
//!
//! 1. 重建后布局前：`ScrollRuntime::note_programmatic(&states, now)` 观察 `update`/父层对偏移的
//!    直接修改（偏移变化 → 记滚动条活动与 `on_scroll` 变化）；`advance_animations(areas, now)` 推进
//!    程序化动画（偏移变化同样记活动与变化）。
//! 2. 布局：`ScrollArea` 降成带 [`ScrollViewportLayout`] 的占位 Box，其 `arrange` 在 Box 布局里按滚动
//!    内容约束排布内容偏移/裁剪（视口/内容写回共享 `ScrollState`）；布局完成后运行时按挂载路径取占位盒
//!    矩形与有效可见区域，用 `scroll_wiring::geometry_for_state` 得到本帧 `ScrollGeometry`，填成
//!    [`ScrollAreaFrame`]（预序：外层在前、内层在后）；布局夹取后 `sync_areas(&areas)` 刷新 pending/基线
//!    （纯布局收敛不产生 `on_scroll`）。
//! 3. 输入：滚轮 [`ScrollRuntime::wheel_at`]、键盘 [`ScrollRuntime::key_scroll_in_chain`]、滚动条
//!    按下 [`ScrollRuntime::press_at`] → 拖动 [`ScrollRuntime::drag_pointer`] / 释放
//!    [`ScrollRuntime::release_pointer`]、焦点滚入 [`ScrollRuntime::reveal_rect`]；偏移实际变化的
//!    句柄自动记 `on_scroll` 变化。
//! 4. 帧末：`flush_frame(&areas, now, window)` 返回 `(区域下标, ScrollNotification)`；运行时对下标
//!    对应节点的 `on_scroll()` 克隆消息入队（[`scroll_message`]）。
//! 5. 帧调度：`next_deadline(&areas, now, &tokens, reduced_motion, window)` 取滚动条淡出、程序化
//!    动画结束与 `on_scroll` 时间窗口到期时刻的较早者，并入运行时下一帧截止时间；空闲为 `None`。

use std::collections::BTreeMap;
use std::sync::Arc;
use std::time::Duration;

use crate::box_model::{Box as LayoutBox, ChildLayout, ChildMeasure, Constraints, LaidOutBox};
use crate::contract::LayoutContext;
use crate::focus;
use crate::geometry::{Point, Rect, Size};
use crate::motion::{ReducedMotion, TransitionTokens};
use crate::overlays::OverlayKey;
use crate::scroll::{
    ScrollAxis, ScrollBarGeometry, ScrollBarOrientation, ScrollBarPart, ScrollBarPresence,
    ScrollBarPressOutcome, ScrollBarVisibility, ScrollNode, ScrollState,
};
use crate::scroll_wiring::{
    ScrollGeometry, ScrollNotification, ScrollNotifier, apply_key_scroll, apply_wheel,
    drag_scrollbar, layout_box_content, release_scrollbar,
};
/// 一个已挂载滚动区域在一帧内的只读快照：共享句柄、本帧最终几何（视口/裁剪、内容、偏移、滚动条
/// 轨道/thumb）与滚动条显示策略。`areas` 按挂载树预序排列（外层在前、内层在后）。
#[derive(Clone, Debug)]
pub(crate) struct ScrollAreaFrame {
    /// 父层持有的共享滚动句柄（与 `ScrollArea::new` 传入的是同一份）。
    pub(crate) state: ScrollState,
    /// 本帧几何（`scroll_wiring::scroll_geometry` 从共享 `ScrollState` 与父布局给的视口矩形算出）。
    pub(crate) geometry: ScrollGeometry,
    /// 滚动条显示策略（`ScrollNode::scrollbar()`；只影响绘制/命中，不改变滚动能力）。
    pub(crate) visibility: ScrollBarVisibility,
    /// 有效可见区域（窗口坐标，dp）：视口与祖先滚动区域可见区域的交集（没有被祖先裁掉时等于
    /// `geometry.viewport`）。指针链/命中只用它判断“指针是否真的落在这个滚动区域上”。
    pub(crate) visible_rect: Rect,
    /// 该区域占位盒在 lowered Box 树里的子项索引路径（由运行时从 `ScrollMount::box_path` 填入）；
    /// 焦点滚入按「目标盒路径是否位于本区域内容（`box_path + [0]`）之下」找祖先滚动链，不依赖目标当前是否可见。
    pub(crate) box_path: Vec<usize>,
    /// 元素身份键（来自 `ScrollMount::key`；语义树用它在滚动区域节点上填滚动范围与焦点映射）。
    pub(crate) key: String,
    /// 是否是浮层内容 laid 树里的滚动帧（内容局部坐标经宿主矩形平移为窗口坐标；基础树为 false）。
    /// 焦点滚入只按基础树滚动帧找祖先链；内容滚动帧不参与基础文本输入的滚入。
    pub(crate) overlay: bool,
}

impl ScrollAreaFrame {
    /// 由状态、几何与显示策略构造帧快照。
    #[must_use]
    pub(crate) fn new(
        state: ScrollState,
        geometry: ScrollGeometry,
        visibility: ScrollBarVisibility,
    ) -> Self {
        let visible_rect = geometry.viewport;
        Self {
            state,
            geometry,
            visibility,
            visible_rect,
            box_path: Vec::new(),
            key: String::new(),
            overlay: false,
        }
    }

    /// 记录该区域的有效可见区域（视口与祖先滚动区域可见区域的交集，窗口坐标）。
    #[must_use]
    pub(crate) fn with_visible_rect(mut self, visible_rect: Rect) -> Self {
        self.visible_rect = visible_rect;
        self
    }

    /// 记录该区域的 lowered 占位盒路径（焦点滚入的祖先链按它匹配）。
    #[must_use]
    pub(crate) fn with_box_path(mut self, box_path: Vec<usize>) -> Self {
        self.box_path = box_path;
        self
    }

    /// 记录该区域的元素身份键（语义滚动范围/焦点映射用）。
    #[must_use]
    pub(crate) fn with_key(mut self, key: &str) -> Self {
        key.clone_into(&mut self.key);
        self
    }

    /// 标记该滚动帧属于浮层内容 laid 树（窗口坐标已平移；基础树为 false）。
    #[must_use]
    pub(crate) fn with_overlay(mut self, overlay: bool) -> Self {
        self.overlay = overlay;
        self
    }

    /// 该区域的滚动条当前显隐/透明度（`Auto` 按注入时钟、主题 token 与减少动态效果计算）。
    #[must_use]
    pub(crate) fn presence(
        &self,
        now: Duration,
        tokens: &TransitionTokens,
        reduced_motion: ReducedMotion,
    ) -> ScrollBarPresence {
        self.state.scrollbar_presence(now, tokens, reduced_motion)
    }

    /// 该区域的滚动条命中（先 thumb 后轨道；`Hidden` 不命中、`Auto` 仅 `presence_visible` 时命中；
    /// 不可滚动轴没有几何，自然不命中）。
    #[must_use]
    pub(crate) fn scrollbar_hit(
        &self,
        point: Point,
        presence_visible: bool,
    ) -> Option<(ScrollBarOrientation, ScrollBarPart)> {
        self.geometry
            .scrollbar_hit(self.visibility, presence_visible, point)
    }
}

/// 指针下的滚动链（最内层在前、依次到外层）：所有 `viewport` 包含 `point` 的区域按预序倒序。
///
/// 预序（外层在前）下，倒序即最深/最内层最先消费；没有任何区域包含指针时为空（滚轮不滚动任何容器）。
#[must_use]
pub(crate) fn scroll_chain_for_point(areas: &[ScrollAreaFrame], point: Point) -> Vec<usize> {
    let mut chain: Vec<usize> = areas
        .iter()
        .enumerate()
        .filter(|(_, area)| area.visible_rect.contains(point))
        .map(|(index, _)| index)
        .collect();
    chain.reverse();
    chain
}

/// 某个区域的滚动链（该区域自身在前，然后是最近的祖先、更外层）：预序中排在它前面且 `viewport`
/// 包含该区域视口原点的区域视为祖先（嵌套滚动区域的视口位于祖先视口内；并排兄弟互不包含）。
/// 下标越界时返回空链。
#[must_use]
pub(crate) fn scroll_chain_for_area(areas: &[ScrollAreaFrame], index: usize) -> Vec<usize> {
    let Some(area) = areas.get(index) else {
        return Vec::new();
    };
    let origin = area.geometry.viewport.origin;
    let mut chain = vec![index];
    chain.extend(
        (0..index)
            .rev()
            .filter(|&outer| areas[outer].geometry.viewport.contains(origin)),
    );
    chain
}

/// 滚动子系统的持久运行时状态（每个 `RuntimeCore` 一份）：按共享 `ScrollState` 句柄身份保存
/// `on_scroll` 节流状态机与上次观察到的偏移，跨重建保持（父层句柄不变则节流基线/待通知偏移不丢）。
#[derive(Debug, Default)]
pub(crate) struct ScrollRuntime {
    // 句柄 → `on_scroll` 节流状态机（emit 基线、pending、上次发出时刻）。
    notifiers: BTreeMap<usize, ScrollNotifier>,
    // 句柄 → 上次观察到的偏移（程序化/外部写入检测用；第一次挂载以当时偏移为基线）。
    observed: BTreeMap<usize, Point>,
    // 句柄 → 指针是否靠近该区域滚动条（进入/离开时调用 set_scrollbar_pointer_near 驱动显隐）。
    pointer_near: BTreeMap<usize, bool>,
}

impl ScrollRuntime {
    /// 新建空的运行时滚动状态（尚未挂载任何滚动区域）。
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// 节点挂载/重建后确保该句柄有 `on_scroll` 节流记录：首次以当前偏移为基线（不触发通知）。
    /// 每个输入/动画动作在改变偏移**之前**调用它，使首次遇到的句柄以变化前的偏移为基线。
    fn ensure(&mut self, state: &ScrollState) -> &mut ScrollNotifier {
        let id = state.handle_id();
        let offset = state.offset();
        self.notifiers
            .entry(id)
            .or_insert_with(|| ScrollNotifier::new(offset))
    }

    /// 记录该句柄偏移发生变化（用户滚动/程序化滚动/动画步进之后调用）：与上次已通知值相同则撤销
    /// pending；同时更新观察到的偏移。滚动条活动（`note_scrollbar_activity`）由输入路径或
    /// [`note_programmatic`](Self::note_programmatic) 记录。
    pub(crate) fn note_change(&mut self, state: &ScrollState) {
        self.ensure(state).note_change(state);
        self.observed.insert(state.handle_id(), state.offset());
    }

    /// 布局前观察 `update`/父层对共享句柄的直接修改（程序化 `scroll_to*` 等）：偏移相对上次观察
    /// 变化时记滚动条活动（`now`）并记 `on_scroll` 变化；返回是否有偏移变化。纯布局夹取由布局后
    /// 的 [`sync_areas`](Self::sync_areas) 处理，不经过这里，因此不触发 `on_scroll`。
    pub(crate) fn note_programmatic(&mut self, states: &[ScrollState], now: Duration) -> bool {
        let mut changed_any = false;
        for state in states {
            let id = state.handle_id();
            let offset = state.offset();
            let previous = self.observed.insert(id, offset);
            self.ensure(state);
            if previous.is_some_and(|previous| previous != offset) {
                state.note_scrollbar_activity(now);
                self.note_change(state);
                changed_any = true;
            }
        }
        changed_any
    }

    /// 布局夹取后的同步：已有 pending 刷新为布局后的最终偏移，没有 pending 时把基线对齐到当前
    /// 偏移（纯布局收敛不产生通知）；同时清掉已不在挂载树上的句柄记录。
    pub(crate) fn sync_areas(&mut self, areas: &[ScrollAreaFrame]) {
        self.prune(areas);
        for area in areas {
            self.ensure(&area.state);
            self.observed
                .insert(area.state.handle_id(), area.state.offset());
            self.ensure(&area.state).sync(&area.state);
        }
    }

    /// 移除已不在挂载树上的句柄记录（重建/滚动区域卸载后调用）。
    pub(crate) fn prune(&mut self, areas: &[ScrollAreaFrame]) {
        let live: std::collections::BTreeSet<usize> =
            areas.iter().map(|area| area.state.handle_id()).collect();
        self.notifiers.retain(|id, _| live.contains(id));
        self.observed.retain(|id, _| live.contains(id));
        self.pointer_near.retain(|id, _| live.contains(id));
    }

    /// 推进所有区域的程序化滚动动画（`advance(now)`）：偏移变化的句柄记滚动条活动与 `on_scroll`
    /// 变化；返回是否有偏移变化（有则请求下一帧）。动画期间每帧调用，下一帧截止时间见
    /// [`next_deadline`](Self::next_deadline)。
    pub(crate) fn advance_animations(&mut self, states: &[ScrollState], now: Duration) -> bool {
        let mut changed_any = false;
        for state in states {
            self.ensure(state);
            if state.advance(now) {
                state.note_scrollbar_activity(now);
                self.note_change(state);
                changed_any = true;
            }
        }
        changed_any
    }

    /// 滚轮/触控板输入（运行时在指针位置调用）：按指针下的滚动链（[`scroll_chain_for_point`]）
    /// 逐层消费（最内层先、边界传外层、轴独立、不反弹；锁定/不参与链的容器跳过）；偏移实际变化的
    /// 容器记滚动条活动（由 `apply_wheel` 代记）与 `on_scroll` 变化。返回未消费的剩余量（dp）。
    pub(crate) fn wheel_at(
        &mut self,
        areas: &[ScrollAreaFrame],
        point: Point,
        logical_pixels: Point,
        app_scale: f32,
        now: Duration,
    ) -> Point {
        let chain = scroll_chain_for_point(areas, point);
        let states: Vec<ScrollState> = chain
            .iter()
            .map(|&index| areas[index].state.clone())
            .collect();
        let before: Vec<Point> = states.iter().map(ScrollState::offset).collect();
        // 首次遇到的句柄以滚动前的偏移为节流基线（否则首个滚轮会被当成“已在最终值”而不发通知）。
        for state in &states {
            self.ensure(state);
        }
        let leftover = apply_wheel(&states, logical_pixels, app_scale, now);
        for (state, before) in states.iter().zip(before) {
            if state.offset() != before {
                self.note_change(state);
            }
        }
        leftover
    }

    /// 键盘滚动（运行时在焦点目标处调用）：`chain` 是目标所在滚动区域的链（最内层在前，见
    /// [`scroll_chain_for_area`]）；`command` 是焦点子系统交出、未被焦点控件/文本输入消费的
    /// `focus::ScrollCommand`。只让第一个能改变偏移的容器消费（`scroll_by_key` 规则：到边界/轴不
    /// 活动/锁定/不参与链的容器跳过；Page 用各容器自身视口高度；`line_step` 取
    /// `scroll_wiring::scroll_line_step_dp(theme)`）。偏移变化的容器记滚动条活动（`apply_key_scroll`
    /// 代记）与 `on_scroll` 变化。返回消费的 `areas` 下标（从链上第一个可消费者）。
    pub(crate) fn key_scroll_in_chain(
        &mut self,
        areas: &[ScrollAreaFrame],
        chain: &[usize],
        command: focus::ScrollCommand,
        line_step: f64,
        now: Duration,
    ) -> Option<usize> {
        let mut indices = Vec::with_capacity(chain.len());
        let mut states = Vec::with_capacity(chain.len());
        for &index in chain {
            if let Some(area) = areas.get(index) {
                indices.push(index);
                states.push(area.state.clone());
            }
        }
        for state in &states {
            self.ensure(state);
        }
        let consumed = apply_key_scroll(&states, command, line_step, now)?;
        let area_index = *indices.get(consumed)?;
        self.note_change(&areas[area_index].state);
        Some(area_index)
    }

    /// 指针按下路由结果：`area` 是命中的滚动区域（`None` = 未命中任何滚动条，指针留给内容）；
    /// `outcome` 是滚动条模型结果（`Outside` = 未命中滚动条）。
    pub(crate) fn press_at(
        &mut self,
        areas: &[ScrollAreaFrame],
        point: Point,
        now: Duration,
        tokens: &TransitionTokens,
        reduced_motion: ReducedMotion,
    ) -> ScrollPointerPress {
        for index in scroll_chain_for_point(areas, point) {
            let area = &areas[index];
            let presence = area.presence(now, tokens, reduced_motion);
            if area.scrollbar_hit(point, presence.visible).is_none() {
                continue;
            }
            let before = area.state.offset();
            self.ensure(&area.state);
            let outcome = area.geometry.press_scrollbar(
                &area.state,
                area.visibility,
                presence.visible,
                point,
                now,
            );
            if area.state.offset() != before {
                self.note_change(&area.state);
            }
            return ScrollPointerPress {
                area: Some(index),
                outcome,
            };
        }
        ScrollPointerPress {
            area: None,
            outcome: ScrollBarPressOutcome::Outside,
        }
    }

    /// 拖动滚动条（指针已捕获在 `area`）：离开轨道/窗口仍按指针位置映射并夹到两端；拖动中恒显示
    /// 并记活动。返回偏移是否改变；改变时记 `on_scroll` 变化。
    pub(crate) fn drag_pointer(
        &mut self,
        areas: &[ScrollAreaFrame],
        area: usize,
        point: Point,
        now: Duration,
    ) -> bool {
        let Some(frame) = areas.get(area) else {
            return false;
        };
        self.ensure(&frame.state);
        let changed = drag_scrollbar(&frame.state, point, now);
        if changed {
            self.note_change(&frame.state);
        }
        changed
    }

    /// 释放滚动条拖动（松开指针捕获）；松开后记一次滚动条活动（空闲后按 `ScrollbarFade` 淡出）。
    /// 返回之前是否在拖动（未在拖动时不记活动）。
    #[must_use]
    pub(crate) fn release_pointer(areas: &[ScrollAreaFrame], area: usize, now: Duration) -> bool {
        areas
            .get(area)
            .is_some_and(|frame| release_scrollbar(&frame.state, now))
    }

    /// 指针悬停：把指针所在的**滚动条**（最内层优先，按几何轨道/thumb 判定；即使 `Auto` 滚动条尚未
    /// 显示也算靠近）置为“靠近”（恒显示并重置空闲计时），其余区域取消靠近；返回是否有区域状态
    /// 变化（需要重绘）。指针在内容上时所有区域都离开滚动条（`Auto` 滚动条进入空闲淡出计时）。
    pub(crate) fn hover_pointer(
        &mut self,
        areas: &[ScrollAreaFrame],
        point: Point,
        now: Duration,
    ) -> bool {
        let mut newly_near: Option<usize> = None;
        for index in scroll_chain_for_point(areas, point) {
            if areas[index]
                .geometry
                .scrollbar_hit(ScrollBarVisibility::Always, true, point)
                .is_some()
            {
                newly_near = Some(index);
                break;
            }
        }
        let mut changed = false;
        for (index, area) in areas.iter().enumerate() {
            let id = area.state.handle_id();
            let near = newly_near == Some(index);
            let previous = self.pointer_near.get(&id).copied().unwrap_or(false);
            if near != previous {
                area.state.set_scrollbar_pointer_near(near, now);
                self.pointer_near.insert(id, near);
                changed = true;
            }
        }
        changed
    }

    /// 指针离开窗口/窗口失焦：清除所有区域的“指针靠近滚动条”状态并返回是否有变化。
    pub(crate) fn clear_hover(&mut self, areas: &[ScrollAreaFrame], now: Duration) -> bool {
        let mut changed = false;
        for area in areas {
            let id = area.state.handle_id();
            if self.pointer_near.get(&id).copied().unwrap_or(false) {
                area.state.set_scrollbar_pointer_near(false, now);
                self.pointer_near.insert(id, false);
                changed = true;
            }
        }
        changed
    }

    /// 焦点滚入（运行时在焦点变化/焦点目标几何变化时调用）：`rect` 是目标矩形（窗口坐标，dp）；
    /// `chain` 是目标所在滚动区域的链（最内层在前，见 [`scroll_chain_for_area`]）。对链上每个区域：
    /// 把矩形换算到内容坐标（`点 − 视口原点 + 当前偏移`）后调用 `scroll_rect_into_view`（最小必要
    /// 滚入、不居中、已完全可见不滚）；内层滚动后目标在屏幕上的位置随偏移反向移动，换算给外层前
    /// 先调整矩形，因此外层只滚让目标可见所需的最小量。返回是否有区域改变了偏移（改变的容器记
    #[allow(dead_code)]
    // 焦点滚入协议：等 Pressable/FocusScope 接入运行时焦点变化路径后调用（见 docs 遗留）。
    /// 滚动条活动与 `on_scroll` 变化；焦点滚入是程序化滚动，`on_scroll` 触发）。
    pub(crate) fn reveal_rect(
        &mut self,
        areas: &[ScrollAreaFrame],
        chain: &[usize],
        rect: Rect,
        now: Duration,
    ) -> bool {
        let mut target = rect;
        let mut changed_any = false;
        for &index in chain {
            let Some(frame) = areas.get(index) else {
                continue;
            };
            let viewport = frame.geometry.viewport;
            let before = frame.state.offset();
            let content_rect = Rect::new(
                target.origin.x - viewport.origin.x + before.x,
                target.origin.y - viewport.origin.y + before.y,
                target.size.width,
                target.size.height,
            );
            self.ensure(&frame.state);
            if frame.state.scroll_rect_into_view(content_rect) {
                let after = frame.state.offset();
                target.origin = Point::new(
                    target.origin.x - (after.x - before.x),
                    target.origin.y - (after.y - before.y),
                );
                frame.state.note_scrollbar_activity(now);
                self.note_change(&frame.state);
                changed_any = true;
            }
        }
        changed_any
    }

    /// 帧末决定是否发 `on_scroll`：对每个区域先 `flush`（先同步到当前偏移；时间窗口 `window` 内
    /// 距上次发出不足时返回 `None` 并保留 pending，待 [`next_deadline`](Self::next_deadline) 到期）。
    /// 返回 `(区域下标, ScrollNotification)`；`offset` 始终等于发出时 `state.offset()`，因此最后
    /// 一次触发后 `state.offset()` 等于最终偏移；`final_offset` 为真表示发出时没有进行中的动画。
    #[must_use]
    pub(crate) fn flush_frame(
        &mut self,
        areas: &[ScrollAreaFrame],
        now: Duration,
        window: Option<Duration>,
    ) -> Vec<(usize, ScrollNotification)> {
        let mut out = Vec::new();
        for (index, area) in areas.iter().enumerate() {
            let notifier = self.ensure(&area.state);
            if let Some(notification) = notifier.flush(&area.state, now, window) {
                out.push((index, notification));
            }
        }
        out
    }

    /// 下一帧截止时间：所有区域滚动条淡出 deadline、程序化动画结束时刻与 `on_scroll` 时间窗口
    /// 到期时刻的较早者；没有任何待办（无动画、无淡出、无 pending）时为 `None`，空闲不请求帧。
    #[must_use]
    pub(crate) fn next_deadline(
        &self,
        areas: &[ScrollAreaFrame],
        now: Duration,
        tokens: &TransitionTokens,
        reduced_motion: ReducedMotion,
        window: Option<Duration>,
    ) -> Option<Duration> {
        let mut best: Option<Duration> = None;
        let mut consider = |deadline: Option<Duration>| {
            if let Some(deadline) = deadline {
                best = Some(best.map_or(deadline, |current| current.min(deadline)));
            }
        };
        for area in areas {
            consider(
                area.state
                    .scrollbar_next_deadline(now, tokens, reduced_motion),
            );
            consider(area.state.animation_end());
            if let Some(notifier) = self.notifiers.get(&area.state.handle_id()) {
                consider(notifier.next_deadline(now, window));
            }
        }
        best
    }
}

/// 指针按下路由结果（见 [`ScrollRuntime::press_at`]）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollPointerPress {
    /// 命中的滚动区域下标（`areas` 下标）；`None` 表示未命中任何滚动条（`outcome == Outside`）。
    pub(crate) area: Option<usize>,
    /// 滚动条模型结果：`ThumbDragStarted`（用 `area` 捕获后续拖动）、`TrackPage`（已按页滚动）、
    /// `Ignored`（锁定：消费指针、不滚动）、`Outside`（未命中滚动条，指针留给内容）。
    pub(crate) outcome: ScrollBarPressOutcome,
}

// ===== 滚动挂载与布局（新运行时架构）：占位盒的自定义子项布局 + 挂载元数据 + 滚动条绘制数据 =====

/// 滚动视口占位盒的子项布局（[`ChildLayout`]，由 `ScrollArea` lowering 挂在占位 Box 上）。
///
/// - `measure` 报空：占位盒尺寸只由它自己的宽高规则决定（与 `measure_scroll_area` 的视口盒同一套规则），
///   内容不参与外层 Box 的自动尺寸；
/// - `arrange` 是滚动布局的唯一入口：内容（占位盒的唯一子项 `children[0]`）按 `scroll_wiring::content_constraints`
///   测量/排布（滚动轴无界、非滚动轴为视口），把轴/显隐策略/视口/内容经 `set_axis` +
///   `set_scrollbar_visibility` + `set_metrics` 写回共享句柄（偏移由模型夹取），再把内容 laid 子树平移到
///   `视口原点 − 偏移`、裁到占位盒的有效可见区域（祖先裁剪 ∩ 视口）后作为占位盒的子项返回。
///
/// 因此滚动内容里的交互目标、文本项与命中路径与主布局留在同一棵 laid 树上：路径（含占位盒下的内容
/// 子项）与坐标/裁剪自然对齐，视口外（被裁掉）的内容不绘制、不命中。
pub(crate) struct ScrollViewportLayout {
    state: ScrollState,
    axis: ScrollAxis,
    scrollbar: ScrollBarVisibility,
}

impl ScrollViewportLayout {
    /// 由共享句柄、滚动轴与滚动条显示策略构造（占位盒 lowering 时调用）。
    #[must_use]
    pub(crate) fn new(
        state: ScrollState,
        axis: ScrollAxis,
        scrollbar: ScrollBarVisibility,
    ) -> Self {
        Self {
            state,
            axis,
            scrollbar,
        }
    }
}

impl ChildLayout for ScrollViewportLayout {
    fn measure(
        &self,
        _children: &[LayoutBox],
        _content: Constraints,
        _ctx: &LayoutContext<'_>,
    ) -> ChildMeasure {
        ChildMeasure::default()
    }

    fn arrange(
        &self,
        children: &[LayoutBox],
        content_box: Rect,
        inherited_clip: Option<Rect>,
        ctx: &LayoutContext<'_>,
    ) -> Vec<LaidOutBox> {
        let viewport = Size::new(
            finite_nonneg(content_box.size.width),
            finite_nonneg(content_box.size.height),
        );
        self.state.set_axis(self.axis);
        self.state.set_scrollbar_visibility(self.scrollbar);
        let Some(content) = children.first() else {
            // 缺失内容（静态校验先拦截）：视口/内容写回后不产生子项。
            self.state.set_metrics(
                viewport,
                Size::new(
                    if self.axis.scrolls_horizontal() {
                        0.0
                    } else {
                        viewport.width
                    },
                    if self.axis.scrolls_vertical() {
                        0.0
                    } else {
                        viewport.height
                    },
                ),
            );
            return Vec::new();
        };
        // 内容在内容坐标里布局（从 (0,0) 起，滚动轴自然尺寸）：Box 与嵌套 ScrollArea 同一路径递归。
        let mut laid = layout_box_content(content, ctx.theme(), self.axis, viewport);
        let natural = Size::new(
            finite_nonneg(laid.geometry.border_box.size.width),
            finite_nonneg(laid.geometry.border_box.size.height),
        );
        // 内容尺寸：滚动轴取自然尺寸、非滚动轴取视口尺寸（与 `scroll_wiring::measure_scroll_area` 一致）。
        let content_size = Size::new(
            if self.axis.scrolls_horizontal() {
                natural.width
            } else {
                viewport.width
            },
            if self.axis.scrolls_vertical() {
                natural.height
            } else {
                viewport.height
            },
        );
        self.state.set_metrics(viewport, content_size);
        let offset = self.state.offset();
        let delta = Point::new(
            finite_coord(content_box.origin.x - offset.x),
            finite_coord(content_box.origin.y - offset.y),
        );
        translate_and_clip_laid(&mut laid, delta, inherited_clip);
        vec![laid]
    }
}

/// 把内容 laid 子树从内容坐标平移到窗口坐标（加 `delta` = 视口原点 − 偏移），并裁到 `clip`（占位盒的
/// 有效可见区域 = 祖先裁剪 ∩ 视口）：所有几何矩形平移、`baseline` 同步平移；`effective_clip` 与 `clip`
/// 求交；`hit_rect` 再与新的有效裁剪求交（被视口/祖先裁掉的滚动内容不命中）。子项沿用同一 `clip`。
pub(crate) fn translate_and_clip_laid(node: &mut LaidOutBox, delta: Point, clip: Option<Rect>) {
    let shift = |rect: Rect| -> Rect {
        Rect::new(
            finite_coord(rect.origin.x + delta.x),
            finite_coord(rect.origin.y + delta.y),
            finite_nonneg(rect.size.width),
            finite_nonneg(rect.size.height),
        )
    };
    node.geometry.border_box = shift(node.geometry.border_box);
    node.geometry.padding_box = shift(node.geometry.padding_box);
    node.geometry.content_box = shift(node.geometry.content_box);
    node.geometry.clip_rect = node.geometry.clip_rect.map(shift);
    node.geometry.effective_clip = node.geometry.effective_clip.map(shift);
    node.geometry.hit_rect = shift(node.geometry.hit_rect);
    node.geometry.baseline = finite_coord(node.geometry.baseline + delta.y);
    let effective = match (node.geometry.effective_clip, clip) {
        (Some(own), Some(outer)) => {
            Some(
                own.intersect(&outer)
                    .unwrap_or(Rect::new(own.origin.x, own.origin.y, 0.0, 0.0)),
            )
        }
        (Some(own), None) => Some(own),
        (None, Some(outer)) => Some(outer),
        (None, None) => None,
    };
    node.geometry.effective_clip = effective;
    if let Some(effective) = effective {
        let own = node.geometry.hit_rect;
        node.geometry.hit_rect =
            effective
                .intersect(&own)
                .unwrap_or(Rect::new(own.origin.x, own.origin.y, 0.0, 0.0));
    }
    for child in &mut node.children {
        translate_and_clip_laid(child, delta, clip);
    }
}

/// 有限非负长度；非有限或负值按 0。
fn finite_nonneg(value: f64) -> f64 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// 坐标清洗：NaN 按 0。
fn finite_coord(value: f64) -> f64 {
    if value.is_nan() { 0.0 } else { value }
}

/// 视口/裁剪矩形清洗（运行时从占位盒几何取矩形时用）：非负有限尺寸、NaN 原点归 0。
#[must_use]
pub(crate) fn sanitize_viewport(rect: Rect) -> Rect {
    Rect::new(
        finite_coord(rect.origin.x),
        finite_coord(rect.origin.y),
        finite_nonneg(rect.size.width),
        finite_nonneg(rect.size.height),
    )
}

/// 一个已挂载滚动区域的 lowering 元数据（crate 私有运行时协议）：共享句柄、滚动条策略、`on_scroll`
/// 回调模板与 lowered 树里的占位盒子项路径（经 Adaptive 方案位翻译成 laid 路径取视口矩形）。挂载顺序 =
/// lowering 预序（外层在前、内层在后）。
pub(crate) struct ScrollMount<M: Clone + 'static> {
    /// 父层持有的共享滚动句柄。
    pub(crate) state: ScrollState,
    /// 滚动条显示策略（帧快照；写回共享句柄由占位盒 `arrange` 做）。
    pub(crate) scrollbar: ScrollBarVisibility,
    /// `on_scroll` 回调消息模板（帧末有通知时运行时克隆入队）。
    pub(crate) on_scroll: Option<M>,
    /// 占位盒在 lowered Box 树里的子项索引路径（交互目标与文本项路径以它为前提）。
    pub(crate) box_path: Vec<usize>,
    /// 元素身份键（与 lowering 同一规则；基础树为元素路径，浮层内容内带 overlay:<key>/ 前缀；几何读回用）。
    pub(crate) key: String,
    /// 所属 laid 树：None 为基础树；Some(key) 为该浮层声明的内容 laid 树（焦点滚入/作用域归属按树匹配）。
    pub(crate) tree: Option<OverlayKey>,
    /// 滚动区域焦点目标所属焦点作用域（lowering 时最近的非 roving 作用域；基础树保持 None）。
    pub(crate) scope: Option<focus::ScopeId>,
    /// 滚动区域焦点目标的最近可聚焦祖先（lowering 的 `Pressable` 栈；用于焦点回退）。
    pub(crate) parent_focus: Option<focus::FocusId>,
}

impl<M: Clone + 'static> ScrollMount<M> {
    /// 由共享句柄、滚动条策略、可选 `on_scroll` 模板与占位盒路径直接构造挂载点（`VirtualList` 等复用滚动接线的
    /// 占位盒用：虚拟列表没有自己的 `on_scroll` 回调，滚动条固定 `Auto`）。
    #[must_use]
    pub(crate) fn from_parts(
        state: ScrollState,
        scrollbar: ScrollBarVisibility,
        on_scroll: Option<M>,
        box_path: &[usize],
    ) -> Self {
        Self {
            state,
            scrollbar,
            on_scroll,
            box_path: box_path.to_vec(),
            key: String::new(),
            tree: None,
            scope: None,
            parent_focus: None,
        }
    }

    /// 从 `ScrollArea` 节点与当前 lowering 的占位盒路径登记一个挂载点。
    #[must_use]
    pub(crate) fn new(node: &ScrollNode<M>, box_path: &[usize]) -> Self {
        Self {
            state: node.state().clone(),
            scrollbar: node.scrollbar(),
            on_scroll: node.on_scroll().cloned(),
            box_path: box_path.to_vec(),
            key: String::new(),
            tree: None,
            scope: None,
            parent_focus: None,
        }
    }

    /// 记录挂载点的元素身份键（浮层内容 lowering 传入带 overlay 前缀的键；基础树保持空串）。
    #[must_use]
    pub(crate) fn with_key(mut self, key: &str) -> Self {
        key.clone_into(&mut self.key);
        self
    }

    /// 记录挂载点所属的 laid 树（浮层内容 lowering 传 Some(浮层键)；基础树保持 None）。
    #[must_use]
    pub(crate) fn with_tree(mut self, tree: Option<OverlayKey>) -> Self {
        self.tree = tree;
        self
    }

    /// 记录滚动区域焦点目标所属的焦点作用域（浮层内容 lowering 传最近的浮层/组作用域）。
    #[must_use]
    pub(crate) fn with_scope(mut self, scope: Option<focus::ScopeId>) -> Self {
        self.scope = scope;
        self
    }

    /// 记录滚动区域焦点目标的最近可聚焦祖先（焦点移除后的回退目标）。
    #[must_use]
    pub(crate) fn with_parent_focus(mut self, parent: Option<focus::FocusId>) -> Self {
        self.parent_focus = parent;
        self
    }
}

/// 构造 `ScrollArea` 的占位盒（crate 内运行时协议，运行时 lowering 与挂载检查 hook 共用）：宽高规则与
/// 视口盒一致、`clip(true)`，`layout` 指向 [`ScrollViewportLayout`]，子项 = 内容 lowering 结果（若存在）。
#[must_use]
pub(crate) fn scroll_placeholder<M: Clone + 'static>(
    node: &ScrollNode<M>,
    content: Option<LayoutBox>,
) -> LayoutBox {
    let mut placeholder = LayoutBox::new()
        .width(node.width())
        .height(node.height())
        .clip(true);
    placeholder.layout = Some(Arc::new(ScrollViewportLayout::new(
        node.state().clone(),
        node.axis(),
        node.scrollbar(),
    )));
    if let Some(content) = content {
        placeholder.children.push(content);
    }
    placeholder
}

/// 一帧内一个滚动区域的滚动条绘制数据（窗口坐标几何 + 有效可见区域 + 当前显隐/透明度；预序外层在前）。
/// 运行时在布局后由挂载元数据与占位盒几何算出，适配层据此绘制滚动条 overlay 层（内容本体随主 laid 树
/// 绘制，不再单独出内容层）。
#[derive(Clone)]
pub(crate) struct ScrollBarLayer {
    /// 所属滚动区域的身份键（基础树为元素身份路径，如 `/1`；浮层内容内带 `overlay:<key>` 前缀）。
    pub(crate) key: String,
    /// 有效可见区域（视口与祖先可见区域的交集；与 `frame.visible_rect` 相同）。
    pub(crate) clip_rect: Rect,
    /// 本帧滚动区域几何（视口/内容/偏移/滚动条轨道与 thumb，窗口坐标）。
    pub(crate) geometry: ScrollGeometry,
    /// 滚动条当前显隐/透明度（`Auto` 按注入时钟、主题 token 与减少动态效果计算）。
    pub(crate) presence: ScrollBarPresence,
}

impl ScrollBarLayer {
    /// 本帧用于绘制的滚动条几何（窗口坐标；纵向在前、横向在后；不可滚动轴没有）。
    #[must_use]
    pub(crate) fn bars(&self) -> Vec<ScrollBarGeometry> {
        [self.geometry.vertical_bar, self.geometry.horizontal_bar]
            .into_iter()
            .flatten()
            .collect()
    }
}
#[cfg(test)]
mod tests {
    //! 运行时滚动协议单元测试（纯 CPU，不打开窗口）：链路由（指针最内层优先/键盘单容器）、滚动条
    //! 按下/拖动/释放/锁定/显隐、焦点最小必要滚入（含嵌套时的外层调整）、`on_scroll` 节流与时间
    //! 窗口、动画推进与帧截止时间、跨重建句柄身份、`on_scroll` 消息模板。

    #![allow(clippy::float_cmp, clippy::too_many_lines)]

    use std::path::Path;
    use std::sync::Arc;

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

    use super::*;
    use crate::box_model::{Box as LayoutBox, FillWeight, SizeRule};
    use crate::element::Element;
    use crate::geometry::Size;
    use crate::motion::StandardTransition;
    use crate::scroll::{ScrollArea, ScrollAxis};
    use crate::scroll_wiring::{ScrollBarOverlaySpec, scroll_geometry, scroll_line_step_dp};
    use crate::theme::Theme;
    use crate::tokens;

    /// 真实仓库主题（与其它单元测试同一路径，不依赖 test-support 特性）。
    fn theme() -> Theme {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
        Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
    }

    /// 浮点近似断言。
    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "expected {expected}, got {actual}"
        );
    }

    /// 毫秒时间点。
    fn ms(value: u64) -> Duration {
        Duration::from_millis(value)
    }

    /// 设定轴与视口/内容的滚动状态（max 由模型计算、偏移夹取）。
    fn state_for(axis: ScrollAxis, viewport: Size, content: Size) -> ScrollState {
        let state = ScrollState::new();
        state.set_axis(axis);
        state.set_metrics(viewport, content);
        state
    }

    /// 构造一个区域帧快照：几何按 `viewport_rect` 经 `scroll_geometry` 算出（与运行时同一路径）。
    fn frame_for(
        theme: &Theme,
        state: &ScrollState,
        axis: ScrollAxis,
        visibility: ScrollBarVisibility,
        viewport_rect: Rect,
    ) -> ScrollAreaFrame {
        let element: Element<()> = ScrollArea::new(state.clone())
            .axis(axis)
            .scrollbar(visibility)
            .child(LayoutBox::new())
            .into();
        let node = element.as_scroll().expect("ScrollArea 产出 ScrollNode");
        // 与运行时同一路径：占位盒 `arrange` 把节点 builder 的显隐策略写回共享句柄。
        state.set_scrollbar_visibility(visibility);
        let geometry = scroll_geometry(
            node,
            viewport_rect,
            &ScrollBarOverlaySpec::from_theme(theme),
        );
        ScrollAreaFrame::new(state.clone(), geometry, visibility)
    }

    /// 纵向嵌套夹具：外层视口 300×300、内容 300×900（max 600）；内层视口 (20, 20, 200, 100)、
    /// 内容 200×400（max 300）。`areas` 预序 [外层, 内层]；两区域滚动条 Always 显示。
    fn nested_fixture(theme: &Theme) -> (ScrollState, ScrollState, Vec<ScrollAreaFrame>) {
        let outer = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 300.0),
            Size::new(300.0, 900.0),
        );
        let inner = state_for(
            ScrollAxis::Vertical,
            Size::new(200.0, 100.0),
            Size::new(200.0, 400.0),
        );
        let areas = vec![
            frame_for(
                theme,
                &outer,
                ScrollAxis::Vertical,
                ScrollBarVisibility::Always,
                Rect::new(0.0, 0.0, 300.0, 300.0),
            ),
            frame_for(
                theme,
                &inner,
                ScrollAxis::Vertical,
                ScrollBarVisibility::Always,
                Rect::new(20.0, 20.0, 200.0, 100.0),
            ),
        ];
        (outer, inner, areas)
    }

    #[test]
    fn wheel_routes_innermost_first_and_chains_outward() {
        let theme = theme();
        let tokens = TransitionTokens::from_theme(&theme);
        let (outer, inner, areas) = nested_fixture(&theme);
        // 指针在内层视口内：链 = [内层, 外层]；只在外层：链 = [外层]；之外：空链。
        assert_eq!(
            scroll_chain_for_point(&areas, Point::new(60.0, 60.0)),
            vec![1, 0]
        );
        assert_eq!(
            scroll_chain_for_point(&areas, Point::new(5.0, 5.0)),
            vec![0]
        );
        assert_eq!(
            scroll_chain_for_point(&areas, Point::new(600.0, 600.0)),
            Vec::<usize>::new()
        );
        assert_eq!(scroll_chain_for_area(&areas, 1), vec![1, 0]);
        assert_eq!(scroll_chain_for_area(&areas, 0), vec![0]);
        assert_eq!(scroll_chain_for_area(&areas, 9), Vec::<usize>::new());

        let mut runtime = ScrollRuntime::new();
        // 内层能全部消费：外层不动；内层偏移变化 → 帧末一条通知（offset 等于发出时偏移）。
        let leftover = runtime.wheel_at(
            &areas,
            Point::new(60.0, 60.0),
            Point::new(0.0, 80.0),
            1.0,
            ms(10),
        );
        assert_eq!(leftover, Point::new(0.0, 0.0));
        assert_eq!(inner.offset(), Point::new(0.0, 80.0));
        assert_eq!(outer.offset(), Point::new(0.0, 0.0));
        let flushed = runtime.flush_frame(&areas, ms(10), None);
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].0, 1);
        assert_eq!(flushed[0].1.offset, inner.offset());
        assert!(flushed[0].1.final_offset);
        assert!(
            runtime.flush_frame(&areas, ms(10), None).is_empty(),
            "同一帧再 flush 不重复发"
        );
        assert!(
            inner
                .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
                .visible,
            "滚轮滚动记滚动条活动"
        );

        // 内层到底（max 300）后再滚：剩余量传给外层；外层只消费自己范围内的部分。
        inner.scroll_to(Point::new(0.0, 300.0));
        let leftover = runtime.wheel_at(
            &areas,
            Point::new(60.0, 60.0),
            Point::new(0.0, 100.0),
            1.0,
            ms(20),
        );
        assert_eq!(inner.offset(), Point::new(0.0, 300.0));
        assert_eq!(outer.offset(), Point::new(0.0, 100.0));
        assert_eq!(leftover, Point::new(0.0, 0.0));
        // 指针只在外层：内层不动，外层滚动。
        let leftover = runtime.wheel_at(
            &areas,
            Point::new(5.0, 5.0),
            Point::new(0.0, 25.0),
            1.0,
            ms(30),
        );
        assert_eq!(inner.offset(), Point::new(0.0, 300.0));
        assert_eq!(outer.offset(), Point::new(0.0, 125.0));
        assert_eq!(leftover, Point::new(0.0, 0.0));
        // 指针在两者之外：不滚动任何容器，剩余量原样返回。
        let leftover = runtime.wheel_at(
            &areas,
            Point::new(600.0, 600.0),
            Point::new(0.0, 50.0),
            1.0,
            ms(40),
        );
        assert_eq!(leftover, Point::new(0.0, 50.0));
        assert_eq!(outer.offset(), Point::new(0.0, 125.0));
        // 1.25 倍应用缩放：100 逻辑像素 = 80dp。
        let leftover = runtime.wheel_at(
            &areas,
            Point::new(5.0, 5.0),
            Point::new(0.0, 100.0),
            1.25,
            ms(50),
        );
        assert_eq!(outer.offset(), Point::new(0.0, 205.0));
        assert_eq!(leftover, Point::new(0.0, 0.0));

        // 锁定的内层不消费：同一指针由外层消费；不参与链的容器同样跳过。
        inner.scroll_to(Point::new(0.0, 0.0));
        inner.set_scroll_locked(true);
        outer.scroll_to(Point::new(0.0, 0.0));
        let _ = runtime.wheel_at(
            &areas,
            Point::new(60.0, 60.0),
            Point::new(0.0, 60.0),
            1.0,
            ms(60),
        );
        assert_eq!(inner.offset(), Point::new(0.0, 0.0), "锁定容器不被滚轮滚动");
        assert_eq!(outer.offset(), Point::new(0.0, 60.0));
        inner.set_scroll_locked(false);
        inner.set_chain_enabled(false);
        let _ = runtime.wheel_at(
            &areas,
            Point::new(60.0, 60.0),
            Point::new(0.0, 20.0),
            1.0,
            ms(70),
        );
        assert_eq!(
            inner.offset(),
            Point::new(0.0, 0.0),
            "chain_enabled=false 的容器不参与滚动链"
        );
        assert_eq!(outer.offset(), Point::new(0.0, 80.0));

        // 轴独立：横向内层消费 x 分量、纵向外层消费 y 分量，剩余横向量不转给纵向外层。
        let h_inner = state_for(
            ScrollAxis::Horizontal,
            Size::new(200.0, 100.0),
            Size::new(260.0, 100.0),
        );
        let v_outer = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 300.0),
            Size::new(300.0, 900.0),
        );
        let mixed = vec![
            frame_for(
                &theme,
                &v_outer,
                ScrollAxis::Vertical,
                ScrollBarVisibility::Always,
                Rect::new(0.0, 0.0, 300.0, 300.0),
            ),
            frame_for(
                &theme,
                &h_inner,
                ScrollAxis::Horizontal,
                ScrollBarVisibility::Always,
                Rect::new(20.0, 20.0, 200.0, 100.0),
            ),
        ];
        let mut mixed_runtime = ScrollRuntime::new();
        let leftover = mixed_runtime.wheel_at(
            &mixed,
            Point::new(60.0, 60.0),
            Point::new(100.0, 40.0),
            1.0,
            ms(80),
        );
        assert_eq!(h_inner.offset(), Point::new(60.0, 0.0));
        assert_eq!(v_outer.offset(), Point::new(0.0, 40.0));
        assert_eq!(leftover, Point::new(40.0, 0.0), "外层纵向，不消费横向剩余");
    }

    #[test]
    fn keyboard_scroll_consumes_one_container_in_chain() {
        let theme = theme();
        let tokens = TransitionTokens::from_theme(&theme);
        let (outer, inner, areas) = nested_fixture(&theme);
        let mut runtime = ScrollRuntime::new();
        let chain = scroll_chain_for_area(&areas, 1);
        assert_eq!(chain, vec![1, 0]);
        let step = scroll_line_step_dp(&theme);
        assert!(step > 0.0);
        // 内层有空间：内层消费（只滚一个容器），并记滚动条活动。
        assert_eq!(
            runtime.key_scroll_in_chain(
                &areas,
                &chain,
                focus::ScrollCommand::LineDown,
                step,
                ms(10)
            ),
            Some(1)
        );
        assert_eq!(inner.offset(), Point::new(0.0, step));
        assert_eq!(outer.offset(), Point::new(0.0, 0.0));
        assert!(
            inner
                .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
                .visible
        );
        // 内层到底（max 300）后，同一命令由外层消费。
        inner.scroll_to(Point::new(0.0, 300.0));
        assert_eq!(
            runtime.key_scroll_in_chain(
                &areas,
                &chain,
                focus::ScrollCommand::LineDown,
                step,
                ms(20)
            ),
            Some(0)
        );
        assert_eq!(inner.offset(), Point::new(0.0, 300.0));
        assert_eq!(outer.offset(), Point::new(0.0, step));
        // PageDown 用各容器自己的视口高度：内层在底部边界，外层从 0 翻一页 = 300。
        outer.scroll_to(Point::new(0.0, 0.0));
        assert_eq!(
            runtime.key_scroll_in_chain(
                &areas,
                &chain,
                focus::ScrollCommand::PageDown,
                step,
                ms(30)
            ),
            Some(0)
        );
        assert_eq!(outer.offset(), Point::new(0.0, 300.0));
        // PageUp：内层有空间时先由内层消费（用内层视口高 100）。
        inner.scroll_to(Point::new(0.0, 150.0));
        assert_eq!(
            runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::PageUp, step, ms(40)),
            Some(1)
        );
        assert_eq!(
            inner.offset(),
            Point::new(0.0, 50.0),
            "PageUp 按内层视口高 100 翻页"
        );
        // Home/End 只作用于纵向首尾；内层在首/尾时由外层消费。
        assert_eq!(
            runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::End, step, ms(50)),
            Some(1)
        );
        assert_eq!(inner.offset().y, 300.0);
        assert_eq!(
            runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::End, step, ms(60)),
            Some(0)
        );
        assert_eq!(outer.offset().y, 600.0, "外层 End 到 max 600");
        assert_eq!(
            runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::End, step, ms(70)),
            None,
            "都到底后无人消费"
        );
        assert_eq!(
            runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::Home, step, ms(80)),
            Some(1)
        );
        assert_eq!(inner.offset().y, 0.0);
        assert_eq!(
            runtime.key_scroll_in_chain(&areas, &chain, focus::ScrollCommand::Home, step, ms(90)),
            Some(0)
        );
        assert_eq!(outer.offset().y, 0.0);
        // 轴不匹配：横向键在纵向链上无人消费。
        assert_eq!(
            runtime.key_scroll_in_chain(
                &areas,
                &chain,
                focus::ScrollCommand::LineLeft,
                step,
                ms(100)
            ),
            None
        );
        // 只有外层的链（焦点目标只属于外层内容）。
        let outer_chain = scroll_chain_for_point(&areas, Point::new(5.0, 5.0));
        assert_eq!(outer_chain, vec![0]);
        assert_eq!(
            runtime.key_scroll_in_chain(
                &areas,
                &outer_chain,
                focus::ScrollCommand::LineDown,
                step,
                ms(110)
            ),
            Some(0)
        );
        assert_eq!(outer.offset().y, step);
        // 锁定的内层被跳过：外层消费。
        inner.set_scroll_locked(true);
        assert_eq!(
            runtime.key_scroll_in_chain(
                &areas,
                &chain,
                focus::ScrollCommand::LineDown,
                step,
                ms(120)
            ),
            Some(0)
        );
        assert_eq!(outer.offset().y, 2.0 * step);
        // 键盘滚动导致的偏移变化在帧末发出（offset 等于最终值）。
        let flushed = runtime.flush_frame(&areas, ms(120), None);
        assert!(
            flushed
                .iter()
                .any(|(index, notification)| *index == 0 && notification.offset == outer.offset()),
            "外层键盘滚动应产生 on_scroll 通知"
        );
    }

    #[test]
    fn pointer_press_routes_thumb_track_lock_and_visibility() {
        let theme = theme();
        let tokens = TransitionTokens::from_theme(&theme);
        let mut runtime = ScrollRuntime::new();
        // 单区域：视口 (0,0,300,100)、内容 300×400（max 300）；Always 显示。
        let state = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        let areas = vec![frame_for(
            &theme,
            &state,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Always,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        let thumb_point = Point::new(294.0, 10.0); // 轨道 x 290..298、y 2..98；thumb y 2..26
        let track_point = Point::new(294.0, 80.0); // 轨道空白（thumb 下方）
        // 轨道外：不命中任何滚动条（指针属于内容）。
        let press = runtime.press_at(
            &areas,
            Point::new(100.0, 50.0),
            ms(0),
            &tokens,
            ReducedMotion::Full,
        );
        assert_eq!(press.area, None);
        assert_eq!(press.outcome, ScrollBarPressOutcome::Outside);
        assert!(!press.outcome.consumes_pointer());
        // 轨道按下：按一页（视口高 100）滚动、消费指针；偏移变化记 on_scroll。
        let press = runtime.press_at(&areas, track_point, ms(10), &tokens, ReducedMotion::Full);
        assert_eq!(press.area, Some(0));
        assert_eq!(
            press.outcome,
            ScrollBarPressOutcome::TrackPage { changed: true }
        );
        assert!(press.outcome.consumes_pointer());
        assert_eq!(state.offset(), Point::new(0.0, 100.0));
        assert!(
            state
                .scrollbar_presence(ms(10), &tokens, ReducedMotion::Full)
                .visible
        );
        let flushed = runtime.flush_frame(&areas, ms(10), None);
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].0, 0);
        assert_eq!(flushed[0].1.offset, Point::new(0.0, 100.0));
        // 回到顶部后按 thumb：开始拖动（本次不滚动），消费指针。
        state.scroll_to(Point::new(0.0, 0.0));
        let press = runtime.press_at(&areas, thumb_point, ms(20), &tokens, ReducedMotion::Full);
        assert_eq!(press.area, Some(0));
        assert_eq!(press.outcome, ScrollBarPressOutcome::ThumbDragStarted);
        assert!(press.outcome.consumes_pointer());
        assert!(state.is_dragging_scrollbar());
        assert_eq!(state.offset(), Point::new(0.0, 0.0));
        // 拖动：抓取点 8、余量 72；y=46 → 0.5 → 150dp；离开轨道/窗口仍继续追踪并夹到两端。
        assert!(runtime.drag_pointer(&areas, 0, Point::new(294.0, 46.0), ms(30)));
        approx(state.offset().y, 150.0);
        assert!(runtime.drag_pointer(&areas, 0, Point::new(-200.0, 82.0), ms(40)));
        approx(state.offset().y, 300.0);
        assert!(runtime.drag_pointer(&areas, 0, Point::new(900.0, -50.0), ms(50)));
        approx(state.offset().y, 0.0);
        // 拖动不改变视口/内容/最大范围（overlay 不占内容布局、不引起重排）。
        assert_eq!(state.viewport(), Size::new(300.0, 100.0));
        assert_eq!(state.content_size(), Size::new(300.0, 400.0));
        assert_eq!(state.max_offset(), Point::new(0.0, 300.0));
        // 越界区域下标：拖动/释放安全返回 false。
        assert!(!runtime.drag_pointer(&areas, 9, Point::new(294.0, 46.0), ms(55)));
        assert!(!ScrollRuntime::release_pointer(&areas, 9, ms(55)));
        // 松开：释放拖动并记活动；再松开不记；之后的移动不再改变偏移。
        assert!(ScrollRuntime::release_pointer(&areas, 0, ms(60)));
        assert!(!state.is_dragging_scrollbar());
        assert!(!runtime.drag_pointer(&areas, 0, Point::new(294.0, 46.0), ms(61)));
        assert!(!ScrollRuntime::release_pointer(&areas, 0, ms(62)));
        // 拖动与松开的最终偏移在帧末发出（offset 等于发出时偏移）。
        let flushed = runtime.flush_frame(&areas, ms(62), None);
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].1.offset, state.offset());
        // 锁定：按 thumb/轨道 → Ignored（消费指针、不滚动、不开始拖动、不记滚动条活动）。
        let locked = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        locked.set_scroll_locked(true);
        let locked_areas = vec![frame_for(
            &theme,
            &locked,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Always,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        for point in [thumb_point, track_point] {
            let press =
                runtime.press_at(&locked_areas, point, ms(70), &tokens, ReducedMotion::Full);
            assert_eq!(press.area, Some(0));
            assert_eq!(press.outcome, ScrollBarPressOutcome::Ignored);
            assert!(press.outcome.consumes_pointer());
        }
        assert!(!locked.is_dragging_scrollbar());
        assert_eq!(locked.offset(), Point::new(0.0, 0.0));
        // Hidden 不命中、不拦截内容点击；Auto 未显示（无活动）时也不命中，活动后命中。
        let hidden_state = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        let hidden_areas = vec![frame_for(
            &theme,
            &hidden_state,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Hidden,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        let press = runtime.press_at(
            &hidden_areas,
            thumb_point,
            ms(80),
            &tokens,
            ReducedMotion::Full,
        );
        assert_eq!(press.area, None);
        assert_eq!(press.outcome, ScrollBarPressOutcome::Outside);
        assert!(!press.outcome.consumes_pointer());
        let auto_state = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        let auto_areas = vec![frame_for(
            &theme,
            &auto_state,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Auto,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        let press = runtime.press_at(
            &auto_areas,
            thumb_point,
            ms(90),
            &tokens,
            ReducedMotion::Full,
        );
        assert_eq!(press.area, None, "Auto 不可见时不命中滚动条");
        assert_eq!(press.outcome, ScrollBarPressOutcome::Outside);
        auto_state.note_scrollbar_activity(ms(90));
        let press = runtime.press_at(
            &auto_areas,
            thumb_point,
            ms(90),
            &tokens,
            ReducedMotion::Full,
        );
        assert_eq!(press.area, Some(0));
        assert_eq!(press.outcome, ScrollBarPressOutcome::ThumbDragStarted);
        assert!(press.outcome.consumes_pointer());
    }

    #[test]
    fn focus_reveal_is_minimal_and_adjusts_outer_after_inner() {
        let theme = theme();
        let mut runtime = ScrollRuntime::new();
        // 外层视口 (0,0,300,300)、内容 300×900（max 600）；内层视口 (20,20,200,100)、内容 200×400（max 300）。
        let outer = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 300.0),
            Size::new(300.0, 900.0),
        );
        let inner = state_for(
            ScrollAxis::Vertical,
            Size::new(200.0, 100.0),
            Size::new(200.0, 400.0),
        );
        let areas = vec![
            frame_for(
                &theme,
                &outer,
                ScrollAxis::Vertical,
                ScrollBarVisibility::Always,
                Rect::new(0.0, 0.0, 300.0, 300.0),
            ),
            frame_for(
                &theme,
                &inner,
                ScrollAxis::Vertical,
                ScrollBarVisibility::Always,
                Rect::new(20.0, 20.0, 200.0, 100.0),
            ),
        ];
        let chain = scroll_chain_for_area(&areas, 1);
        // 已完全可见：不滚动、不产生通知。
        assert!(!runtime.reveal_rect(&areas, &chain, Rect::new(30.0, 30.0, 80.0, 20.0), ms(10)));
        assert_eq!(inner.offset(), Point::new(0.0, 0.0));
        assert_eq!(outer.offset(), Point::new(0.0, 0.0));
        assert_eq!(runtime.flush_frame(&areas, ms(10), None), Vec::new());
        // 目标在内层视口下方（窗口 y 260..280）：内层最小必要滚入（底边 260 → 视口底 100 → 偏移 160，
        // 不居中）；滚完后目标位于内层视口内（窗口 100..120），外层无需再滚。
        assert!(runtime.reveal_rect(&areas, &chain, Rect::new(30.0, 260.0, 80.0, 20.0), ms(20)));
        approx(inner.offset().y, 160.0);
        assert_eq!(
            outer.offset(),
            Point::new(0.0, 0.0),
            "目标已在内层视口内，外层不滚"
        );
        // 目标在内层视口上方（窗口 y 0..10）：向上最小滚入（顶部对齐视口顶边 → 偏移 140）。
        assert!(runtime.reveal_rect(&areas, &chain, Rect::new(30.0, 0.0, 80.0, 10.0), ms(30)));
        approx(inner.offset().y, 140.0);
        assert_eq!(outer.offset(), Point::new(0.0, 0.0));

        // 内层视口部分超出外层视口底边（内层窗口 20..320、外层视口 0..300）：
        // 目标窗口 y 500..520 → 内层滚 200（底边 500 → 视口底 300），目标窗口变为 300..320；
        // 外层按内层滚动后的窗口位置只需再滚 20（若用旧矩形会误滚 220）。
        let outer2 = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 300.0),
            Size::new(300.0, 900.0),
        );
        let inner2 = state_for(
            ScrollAxis::Vertical,
            Size::new(200.0, 300.0),
            Size::new(200.0, 1000.0),
        );
        let areas2 = vec![
            frame_for(
                &theme,
                &outer2,
                ScrollAxis::Vertical,
                ScrollBarVisibility::Always,
                Rect::new(0.0, 0.0, 300.0, 300.0),
            ),
            frame_for(
                &theme,
                &inner2,
                ScrollAxis::Vertical,
                ScrollBarVisibility::Always,
                Rect::new(20.0, 20.0, 200.0, 300.0),
            ),
        ];
        let chain2 = scroll_chain_for_area(&areas2, 1);
        assert!(runtime.reveal_rect(&areas2, &chain2, Rect::new(30.0, 500.0, 80.0, 20.0), ms(40)));
        approx(inner2.offset().y, 200.0);
        approx(outer2.offset().y, 20.0);
        // 焦点滚入是程序化滚动：两处偏移变化都发 on_scroll，offset 等于最终值、final_offset=true。
        let flushed = runtime.flush_frame(&areas2, ms(40), None);
        assert_eq!(flushed.len(), 2);
        for (index, notification) in &flushed {
            let state = if *index == 0 { &outer2 } else { &inner2 };
            assert_eq!(notification.offset, state.offset());
            assert!(notification.final_offset);
        }
        // 再次滚入同一目标：已可见，不重复滚动、不发通知。
        assert!(!runtime.reveal_rect(&areas2, &chain2, Rect::new(30.0, 280.0, 80.0, 20.0), ms(50)));
        assert_eq!(runtime.flush_frame(&areas2, ms(50), None), Vec::new());
    }

    #[test]
    fn notifier_window_deadlines_and_animation() {
        let theme = theme();
        let tokens = TransitionTokens::from_theme(&theme);
        let state = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        let areas = vec![frame_for(
            &theme,
            &state,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Auto,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        let mut runtime = ScrollRuntime::new();
        // 挂载/首帧布局建立基线（当前偏移 0）；之后 update 的程序化滚动才被观察为“变化”。
        runtime.sync_areas(&areas);
        // 空闲：无动画、无滚动条活动、无 pending → 无截止时间（不请求帧）。
        assert_eq!(
            runtime.next_deadline(&areas, ms(0), &tokens, ReducedMotion::Full, None),
            None
        );

        // 程序化修改（update 里 scroll_to）：布局前观察 → 记滚动条活动与 on_scroll 变化。
        state.scroll_to(Point::new(0.0, 50.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(1000)));
        assert!(
            state
                .scrollbar_presence(ms(1000), &tokens, ReducedMotion::Full)
                .visible,
            "程序化滚动被观察后滚动条显示"
        );
        let window = Some(ms(100));
        let flushed = runtime.flush_frame(&areas, ms(1000), window);
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].1.offset, Point::new(0.0, 50.0));
        state.scroll_to(Point::new(0.0, 80.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(1050)));
        assert!(
            !runtime.note_programmatic(std::slice::from_ref(&state), ms(1060)),
            "偏移未变不重复观察"
        );
        assert!(
            runtime.flush_frame(&areas, ms(1050), window).is_empty(),
            "时间窗口内不发，保留 pending"
        );
        // 下一帧截止时间：notifier 窗口到期 1100（滚动条空闲 2050 更晚）→ 取较早者 1100。
        assert_eq!(
            runtime.next_deadline(&areas, ms(1050), &tokens, ReducedMotion::Full, window),
            Some(ms(1100))
        );
        state.scroll_to(Point::new(0.0, 90.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(1080)));
        let flushed = runtime.flush_frame(&areas, ms(1100), window);
        assert_eq!(flushed.len(), 1);
        assert_eq!(
            flushed[0].1.offset,
            Point::new(0.0, 90.0),
            "到期发出最新偏移"
        );
        assert!(!runtime.note_programmatic(std::slice::from_ref(&state), ms(1101)));
        assert_eq!(runtime.flush_frame(&areas, ms(1101), window), Vec::new());
        // 滚动条淡出：最后活动在 1080 → 空闲结束 2080，之后按 ScrollbarFade（fast=90ms）淡出到 2170。
        assert_eq!(
            runtime.next_deadline(&areas, ms(1101), &tokens, ReducedMotion::Full, None),
            Some(ms(2080))
        );
        let fade_end =
            ms(2080) + tokens.duration(StandardTransition::ScrollbarFade.timing().duration());
        assert_eq!(fade_end, ms(2170));
        assert_eq!(
            runtime.next_deadline(&areas, ms(2080), &tokens, ReducedMotion::Full, None),
            Some(fade_end)
        );
        assert!(
            !state
                .scrollbar_presence(fade_end, &tokens, ReducedMotion::Full)
                .visible
        );
        assert_eq!(
            runtime.next_deadline(&areas, fade_end, &tokens, ReducedMotion::Full, None),
            Some(fade_end),
            "淡出结束当刻仍返回一次结束时刻（重绘隐藏态）"
        );
        assert_eq!(
            runtime.next_deadline(&areas, fade_end + ms(1), &tokens, ReducedMotion::Full, None),
            None,
            "淡出结束之后且无 pending → 空闲"
        );

        // 程序化动画（用 Hidden 滚动条避免淡出截止时间干扰）：推进、通知 final_offset、动画结束截止时间。
        let anim = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        let anim_areas = vec![frame_for(
            &theme,
            &anim,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Hidden,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        let mut anim_runtime = ScrollRuntime::new();
        assert_eq!(
            anim_runtime.next_deadline(&anim_areas, ms(2000), &tokens, ReducedMotion::Full, None),
            None
        );
        let started = anim.scroll_to_animated(
            Point::new(0.0, 200.0),
            &tokens,
            ReducedMotion::Full,
            ms(2000),
        );
        assert!(started, "Full 模式下应启动 ScrollTo 动画");
        let end = anim.animation_end().expect("动画有结束时刻");
        assert!(end > ms(2000));
        assert_eq!(
            anim_runtime.next_deadline(&anim_areas, ms(2000), &tokens, ReducedMotion::Full, None),
            Some(end),
            "动画期间截止时间为动画结束时刻"
        );
        assert!(anim_runtime.advance_animations(std::slice::from_ref(&anim), ms(2040)));
        let mid = anim.offset();
        assert!(mid.y > 0.0 && mid.y < 200.0);
        let flushed = anim_runtime.flush_frame(&anim_areas, ms(2040), None);
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].1.offset, mid);
        assert!(!flushed[0].1.final_offset, "动画中间帧 final_offset=false");
        assert_eq!(
            anim_runtime.next_deadline(&anim_areas, ms(2040), &tokens, ReducedMotion::Full, None),
            Some(end)
        );
        // 到达终点：advance 落到目标并结束动画 → 最终通知 final_offset=true、偏移为最终值。
        assert!(anim_runtime.advance_animations(std::slice::from_ref(&anim), end + ms(1)));
        assert_eq!(anim.offset(), Point::new(0.0, 200.0));
        assert!(!anim.is_animating());
        let flushed = anim_runtime.flush_frame(&anim_areas, end + ms(1), None);
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].1.offset, Point::new(0.0, 200.0));
        assert!(flushed[0].1.final_offset);
        assert_eq!(
            anim_runtime.next_deadline(
                &anim_areas,
                end + ms(1),
                &tokens,
                ReducedMotion::Full,
                None
            ),
            None,
            "动画结束且无滚动条淡出/无 pending → 空闲"
        );
        // 无动画时 advance 不改变偏移、不请求帧。
        assert!(!anim_runtime.advance_animations(std::slice::from_ref(&anim), end + ms(50)));
    }

    #[test]
    fn layout_clamp_does_not_trigger_on_scroll_and_flush_reports_clamped_offset() {
        let theme = theme();
        let state = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        let areas = vec![frame_for(
            &theme,
            &state,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Hidden,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        let mut runtime = ScrollRuntime::new();
        // 首帧布局建立基线（偏移 0）；程序化滚到 120 并发出（基线 = 120）。
        runtime.sync_areas(&areas);
        state.scroll_to(Point::new(0.0, 120.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(3000)));
        assert_eq!(runtime.flush_frame(&areas, ms(3000), None).len(), 1);
        // 布局把内容缩短（max 5）：偏移夹取到 5（未调用 note_programmatic）→ 纯布局收敛不触发。
        state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 105.0));
        assert_eq!(state.offset(), Point::new(0.0, 5.0));
        runtime.sync_areas(&areas);
        assert!(
            runtime.flush_frame(&areas, ms(3010), None).is_empty(),
            "纯布局夹取不触发 on_scroll"
        );
        // 内容恢复后程序化滚到 120 并发出；再改到 200（pending），布局夹取到 5：
        // flush 先同步到夹取后的最终偏移，发出的是 5（不是旧 pending 的 200）。
        state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 400.0));
        state.scroll_to(Point::new(0.0, 120.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(3020)));
        assert_eq!(runtime.flush_frame(&areas, ms(3020), None).len(), 1);
        state.scroll_to(Point::new(0.0, 200.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(3030)));
        state.set_metrics(Size::new(300.0, 100.0), Size::new(300.0, 105.0)); // 偏移夹到 5
        assert_eq!(state.offset(), Point::new(0.0, 5.0));
        runtime.sync_areas(&areas);
        let flushed = runtime.flush_frame(&areas, ms(3040), None);
        assert_eq!(flushed.len(), 1);
        assert_eq!(
            flushed[0].1.offset,
            Point::new(0.0, 5.0),
            "布局夹取后发出的是最终偏移"
        );
    }

    #[test]
    fn rebuild_keeps_notifier_by_handle_identity_and_prune_drops_unmounted() {
        let theme = theme();
        let state = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        let areas = vec![frame_for(
            &theme,
            &state,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Hidden,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        let mut runtime = ScrollRuntime::new();
        runtime.sync_areas(&areas);
        state.scroll_to(Point::new(0.0, 40.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&state), ms(10)));
        assert_eq!(runtime.flush_frame(&areas, ms(10), None).len(), 1);
        // 重建：同一句柄的新帧快照（父层持有同一 ScrollState）；节流基线不丢、不重复通知。
        let rebuilt = vec![frame_for(
            &theme,
            &state,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Hidden,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        runtime.sync_areas(&rebuilt);
        assert!(
            runtime.flush_frame(&rebuilt, ms(20), None).is_empty(),
            "重建后基线保留，不重复通知"
        );
        assert_eq!(
            state.offset(),
            Point::new(0.0, 40.0),
            "父层句柄跨重建保持偏移"
        );
        // 卸载后 prune 清掉记录；同一句柄重新挂载时以当前偏移为基线（不补发离线期间的修改）。
        runtime.sync_areas(&[]);
        state.scroll_to(Point::new(0.0, 80.0));
        runtime.sync_areas(&rebuilt);
        assert!(
            runtime.flush_frame(&rebuilt, ms(30), None).is_empty(),
            "重新挂载只对齐基线，不补发"
        );
        // 新句柄（不同 ScrollState 实例）不与旧句柄共享记录。
        let other = state_for(
            ScrollAxis::Vertical,
            Size::new(300.0, 100.0),
            Size::new(300.0, 400.0),
        );
        assert_ne!(other.handle_id(), state.handle_id());
        let other_areas = vec![frame_for(
            &theme,
            &other,
            ScrollAxis::Vertical,
            ScrollBarVisibility::Hidden,
            Rect::new(0.0, 0.0, 300.0, 100.0),
        )];
        runtime.sync_areas(&other_areas);
        other.scroll_to(Point::new(0.0, 60.0));
        assert!(runtime.note_programmatic(std::slice::from_ref(&other), ms(40)));
        let flushed = runtime.flush_frame(&other_areas, ms(40), None);
        assert_eq!(flushed.len(), 1);
        assert_eq!(flushed[0].1.offset, Point::new(0.0, 60.0));
    }

    #[test]
    fn scroll_placeholder_lays_content_by_offset_and_clips_hit_testing() {
        #[derive(Clone, Debug, PartialEq)]
        enum Msg {
            Scrolled,
        }
        let theme = theme();
        let state = ScrollState::new();
        // 内容：一个固定高度（比视口高）的 Box；视口：固定宽高的占位盒（经 ScrollArea 节点构造）。
        let content = LayoutBox::new().height(SizeRule::hug()).child(
            LayoutBox::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_10)),
        );
        let mut placeholder = LayoutBox::new()
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_7))
            .clip(true)
            .child(content);
        placeholder.layout = Some(Arc::new(ScrollViewportLayout::new(
            state.clone(),
            ScrollAxis::Vertical,
            ScrollBarVisibility::Always,
        )));
        let laid = placeholder.layout(&theme, Size::new(1280.0, 800.0));
        let viewport = state.viewport();
        assert!(
            viewport.width > 0.0 && viewport.height > 0.0,
            "视口由占位盒规则决定"
        );
        assert!(
            state.max_offset().y > 0.0,
            "内容自然高度大于视口 → 可滚动：{:?}",
            state.max_offset()
        );
        assert_eq!(state.axis(), ScrollAxis::Vertical, "arrange 写回滚动轴");
        assert_eq!(
            state.scrollbar_visibility(),
            ScrollBarVisibility::Always,
            "arrange 写回显隐策略"
        );
        assert_eq!(
            laid.children.len(),
            1,
            "占位盒的子项 = 平移/裁剪后的内容 laid 子树"
        );
        let viewport_rect = laid.geometry.border_box;
        let content_laid = &laid.children[0];
        // 未滚动：内容原点 = 视口原点；内容根的自然高度 > 视口高度（超出视口）。
        assert!((content_laid.geometry.border_box.origin.y - viewport_rect.origin.y).abs() < 1e-9);
        assert!(content_laid.geometry.border_box.size.height > viewport_rect.size.height);
        // 内容子树的有效裁剪 = 视口（祖先裁剪 ∩ 占位盒 clip）；被裁掉的部分不命中。
        let clip = viewport_rect;
        assert_eq!(content_laid.geometry.effective_clip, Some(clip));
        assert!(
            content_laid.geometry.hit_rect.size.height <= viewport_rect.size.height + 1e-9,
            "内容命中矩形裁到视口：{:?}",
            content_laid.geometry.hit_rect
        );
        // 滚动后内容整体上移：内容原点 = 视口原点 − 偏移；裁剪保持视口。
        state.scroll_to(Point::new(0.0, 20.0));
        let offset = state.offset();
        assert!(offset.y > 0.0);
        let laid = placeholder.layout(&theme, Size::new(1280.0, 800.0));
        let scrolled = &laid.children[0];
        assert!(
            (scrolled.geometry.border_box.origin.y - (viewport_rect.origin.y - offset.y)).abs()
                < 1e-9,
            "内容按偏移平移：{} vs {}",
            scrolled.geometry.border_box.origin.y,
            viewport_rect.origin.y - offset.y
        );
        assert_eq!(scrolled.geometry.effective_clip, Some(clip));
        // 内容里的子项（文本/交互目标路径下的节点）同样平移并裁到视口。
        assert_eq!(scrolled.children.len(), 1);
        let child = &scrolled.children[0];
        assert!(
            (child.geometry.border_box.origin.y - (viewport_rect.origin.y - offset.y)).abs() < 1e-9
        );
        assert_eq!(child.geometry.effective_clip, Some(clip));
        assert!(child.geometry.hit_rect.size.height <= viewport_rect.size.height + 1e-9);
        // 挂载元数据：共享句柄、滚动条策略、on_scroll 模板与 lowered 占位盒路径。
        let with: Element<Msg> = ScrollArea::new(state.clone())
            .on_scroll(Msg::Scrolled)
            .child(LayoutBox::new())
            .into();
        let node = with.as_scroll().expect("ScrollArea 产出 ScrollNode");
        let mount = ScrollMount::new(node, &[1, 0]);
        assert_eq!(mount.on_scroll, Some(Msg::Scrolled));
        assert_eq!(mount.box_path, vec![1, 0]);
        assert_eq!(
            mount.state.handle_id(),
            state.handle_id(),
            "挂载点共享同一句柄"
        );
        // 占位盒：与节点宽高规则一致、clip(true)、单一内容子项、layout 为滚动视口布局。
        let placeholder = scroll_placeholder(node, Some(LayoutBox::new()));
        assert_eq!(placeholder.children.len(), 1);
        assert!(placeholder.clip);
        assert!(placeholder.layout.is_some());
    }
}
