//! `ScrollState` 的偏移/目标/夹取/程序化动画/锁定与滚动链实现，以及清洗、夹取与命令执行辅助。

use std::sync::{MutexGuard, PoisonError};
use std::time::Duration;

use crate::geometry::{Point, Rect, Size};
use crate::motion::{DurationRole, ReducedMotion, StandardTransition, TransitionTokens};

use super::{
    Arc, Mutex, SCROLL_TO_FULL_DISTANCE, ScrollAnimation, ScrollAxis, ScrollCommand,
    ScrollCommandOutcome, ScrollInner, ScrollKey, ScrollState,
};

impl ScrollState {
    /// 创建一份新的滚动句柄：零偏移、纵向轴、无内容、未锁定、参与滚动链、滚动条 `Auto`。
    #[must_use]
    pub fn new() -> Self {
        Self {
            inner: Arc::new(Mutex::new(ScrollInner::new())),
        }
    }

    /// 锁住内部状态；互斥锁中毒时取回内部值（本模块的临界区不会留下半改状态）。
    pub(super) fn lock(&self) -> MutexGuard<'_, ScrollInner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// 当前偏移（dp，始终夹在 `[0, max_offset]`）。
    #[must_use]
    pub fn offset(&self) -> Point {
        self.lock().offset
    }

    /// 当前目标偏移（dp）：程序化动画进行中是动画终点，否则等于当前偏移。
    #[must_use]
    pub fn target(&self) -> Point {
        self.lock().target
    }

    /// 当前最大偏移（dp）：`(content − viewport).max(0)` 按轴计算，非活动轴为 0。
    #[must_use]
    pub fn max_offset(&self) -> Point {
        self.lock().max
    }

    /// 当前视口尺寸（dp）。
    #[must_use]
    pub fn viewport(&self) -> Size {
        self.lock().viewport
    }

    /// 当前内容尺寸（dp）。
    #[must_use]
    pub fn content_size(&self) -> Size {
        self.lock().content
    }

    /// 当前滚动轴（`scroll_locked`/链是否参与之外的“方向”查询）。
    #[must_use]
    pub fn axis(&self) -> ScrollAxis {
        self.lock().axis
    }

    /// crate 内句柄身份：同一个共享句柄的克隆返回同一值（`Arc` 数据指针），不同句柄不同。
    ///
    /// 运行时按它把 `on_scroll` 节流状态与观察到的偏移跨重建绑定到父层持有的 `ScrollState`
    /// （同一句柄重建后节流基线/待通知偏移不丢；句柄卸载后记录可清理）。不是公开身份，不进入语义 id。
    #[must_use]
    pub(crate) fn handle_id(&self) -> usize {
        std::sync::Arc::as_ptr(&self.inner) as usize
    }

    /// 设置滚动轴；缩窄轴时立即按新的最大偏移夹取偏移与目标（被禁用轴的分量归 0）。
    pub fn set_axis(&self, axis: ScrollAxis) {
        let mut inner = self.lock();
        inner.axis = axis;
        reconcile_bounds(&mut inner);
    }

    /// 同时更新视口与内容尺寸并重新计算最大偏移、夹取偏移与目标（内容/视口变化的唯一入口）。
    ///
    /// 非有限或负的尺寸分量按 0 处理；内容缩短导致偏移越界时按新的最大值收敛；进行中的
    /// 程序化动画终点重新夹取，若已与当前偏移重合则结束动画。
    pub fn set_metrics(&self, viewport: Size, content: Size) {
        let mut inner = self.lock();
        inner.viewport = sanitize_size(viewport);
        inner.content = sanitize_size(content);
        reconcile_bounds(&mut inner);
    }

    /// 只更新视口尺寸（等价于 `set_metrics(viewport, 当前内容尺寸)`）。
    pub fn set_viewport(&self, viewport: Size) {
        let mut inner = self.lock();
        inner.viewport = sanitize_size(viewport);
        reconcile_bounds(&mut inner);
    }

    /// 只更新内容尺寸（等价于 `set_metrics(当前视口尺寸, content)`）。
    pub fn set_content_size(&self, content: Size) {
        let mut inner = self.lock();
        inner.content = sanitize_size(content);
        reconcile_bounds(&mut inner);
    }

    /// 程序化滚动到绝对偏移（dp）：立即落到目标并夹在 `[0, max]`；打断未完成的动画。
    ///
    /// 与用户滚动走同一份偏移/目标状态；不受滚动锁影响。
    pub fn scroll_to(&self, target: Point) {
        let mut inner = self.lock();
        let _ = scroll_to_inner(&mut inner, target);
    }

    /// 程序化纵向滚动到顶部（y = 0，保留横向偏移）。
    pub fn scroll_to_top(&self) {
        let mut inner = self.lock();
        let target = Point::new(inner.offset.x, 0.0);
        let _ = scroll_to_inner(&mut inner, target);
    }

    /// 程序化纵向滚动到底部（y = max.y，保留横向偏移）。
    pub fn scroll_to_bottom(&self) {
        let mut inner = self.lock();
        let target = Point::new(inner.offset.x, inner.max.y);
        let _ = scroll_to_inner(&mut inner, target);
    }

    /// 相对滚动（滚轮/触控板/拖动滚动条等用户输入，单位 dp）：按轴分别夹取，返回未消费的剩余量
    /// （供 [`scroll_chain`] 传给外层）。
    ///
    /// 滚动被锁定或轴不活动时该轴的分量原样返回（不消费）；有进行中的程序化动画时用户输入会
    /// 打断动画并从当前偏移继续。
    #[must_use = "返回未消费的剩余滚动量，滚动链需要把它传给外层"]
    pub fn scroll_by(&self, delta: Point) -> Point {
        let mut inner = self.lock();
        scroll_by_inner(&mut inner, delta)
    }

    /// 执行一条统一滚动命令（见 [`ScrollCommand`]）；`line_step` 是方向键的行步长（dp，非有限或负值按 0）。
    ///
    /// `scroll_to`/`scroll_by`/键盘命令都落到同一内部路径；返回是否实际改变偏移与剩余相对量。
    /// 程序化 `To`/`ToTop`/`ToBottom`/`Home`/`End` 不受滚动锁影响；相对命令受滚动锁与滚动链开关约束。
    #[must_use]
    pub fn apply_command(&self, command: ScrollCommand, line_step: f64) -> ScrollCommandOutcome {
        let mut inner = self.lock();
        apply_command_inner(&mut inner, command, line_step)
    }

    /// 把内容坐标中的矩形以最小必要滚动滚入视野（焦点进入被遮挡控件/活动项时使用）：
    /// 已完全可见时不滚；否则只滚到刚好露出对应边缘，不居中。返回偏移是否改变。
    ///
    /// 这是程序化定位（不受滚动锁影响），会打断进行中的程序化动画；非有限矩形不处理。
    #[must_use]
    pub fn scroll_rect_into_view(&self, content_rect: Rect) -> bool {
        let mut inner = self.lock();
        if !rect_is_finite(&content_rect) {
            return false;
        }
        let mut target = inner.offset;
        let viewport = inner.viewport;
        if inner.axis.scrolls_vertical() {
            let top = content_rect.origin.y;
            let bottom = content_rect.bottom();
            if top < inner.offset.y {
                target.y = top;
            } else if bottom > inner.offset.y + viewport.height {
                target.y = bottom - viewport.height;
            }
        }
        if inner.axis.scrolls_horizontal() {
            let left = content_rect.origin.x;
            let right = content_rect.right();
            if left < inner.offset.x {
                target.x = left;
            } else if right > inner.offset.x + viewport.width {
                target.x = right - viewport.width;
            }
        }
        let target = clamp_point(sanitize_point(target), inner.max);
        if target == inner.offset {
            return false;
        }
        inner.animation = None;
        inner.offset = target;
        inner.target = target;
        true
    }

    /// 可选的程序化滚动动画（`ScrollTo` 角色）：设置目标并按距离缩短时长；返回是否启动了动画。
    ///
    /// 立即完成（返回 `false` 并直接落到目标）的情形：目标与当前偏移相同、减少动态效果
    /// （[`ReducedMotion::is_reduced`]）或算出的时长为 0。时长规则：`fast` 起步，随主轴距离在
    /// [`SCROLL_TO_FULL_DISTANCE`] 内线性增长到 `ScrollTo` 的 `deliberate` 上界；缓动取 `ScrollTo` 的
    /// `standard` 曲线。动画期间每帧调用 [`advance`](Self::advance) 推进；滚轮等用户输入、
    /// 新的 `scroll_to`/`scroll_to_animated` 会替代它。
    #[must_use]
    pub fn scroll_to_animated(
        &self,
        target: Point,
        tokens: &TransitionTokens,
        reduced_motion: ReducedMotion,
        now: Duration,
    ) -> bool {
        let mut inner = self.lock();
        let to = clamp_point(sanitize_point(target), inner.max);
        if to == inner.offset {
            inner.animation = None;
            inner.target = inner.offset;
            return false;
        }
        let timing = StandardTransition::ScrollTo.timing();
        let full = tokens.duration(timing.duration());
        let base = tokens.duration(DurationRole::Fast).min(full);
        let easing = tokens.easing(timing.easing());
        let distance = (to.x - inner.offset.x)
            .abs()
            .max((to.y - inner.offset.y).abs());
        let ratio = if distance.is_finite() {
            (distance / SCROLL_TO_FULL_DISTANCE).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let span = full.saturating_sub(base);
        let duration = base.saturating_add(span.mul_f64(ratio));
        if reduced_motion.is_reduced() || duration.is_zero() {
            inner.animation = None;
            inner.offset = to;
            inner.target = to;
            return false;
        }
        inner.animation = Some(ScrollAnimation {
            from: inner.offset,
            to,
            start: now,
            duration,
            easing,
        });
        inner.target = to;
        true
    }

    /// 用注入时钟推进程序化滚动动画一步；返回偏移是否改变。
    ///
    /// 无动画时不做任何事。到达或超过终点时间时落到目标并结束动画；时钟倒退（`now < start`）
    /// 按进度 0 处理。
    #[must_use]
    pub fn advance(&self, now: Duration) -> bool {
        let mut inner = self.lock();
        let Some(animation) = inner.animation else {
            return false;
        };
        let offset = if now.saturating_sub(animation.start) >= animation.duration {
            inner.animation = None;
            inner.target = animation.to;
            animation.to
        } else {
            let total = animation.duration.as_secs_f64();
            let elapsed = now.saturating_sub(animation.start).as_secs_f64();
            let progress = if total > 0.0 {
                (elapsed / total).clamp(0.0, 1.0)
            } else {
                1.0
            };
            let eased = animation.easing.sample(progress);
            let candidate = Point::new(
                animation.from.x + (animation.to.x - animation.from.x) * eased,
                animation.from.y + (animation.to.y - animation.from.y) * eased,
            );
            clamp_point(sanitize_point(candidate), inner.max)
        };
        if offset == inner.offset {
            return false;
        }
        inner.offset = offset;
        true
    }

    /// 当前是否有进行中的程序化滚动动画。
    #[must_use]
    pub fn is_animating(&self) -> bool {
        self.lock().animation.is_some()
    }

    /// crate 内帧调度查询：程序化滚动动画的结束时刻（注入时钟）；没有进行中的动画时为 `None`。
    ///
    /// 运行时把它并入下一帧截止时间：动画期间逐帧请求帧，结束时刻到达后 `advance` 落到目标并清除动画。
    #[must_use]
    pub(crate) fn animation_end(&self) -> Option<Duration> {
        let inner = self.lock();
        inner
            .animation
            .as_ref()
            .and_then(|animation| animation.start.checked_add(animation.duration))
    }

    /// 取消进行中的程序化滚动动画（偏移停在当前值，目标回到当前偏移）；返回是否取消了一段动画。
    #[must_use]
    pub fn cancel_scroll_animation(&self) -> bool {
        let mut inner = self.lock();
        if inner.animation.take().is_some() {
            inner.target = inner.offset;
            true
        } else {
            false
        }
    }

    /// 设置滚动锁（只阻止用户发起的滚动：滚轮/触控板/键盘/滚动条/滚动链；程序化滚动不受影响）。
    pub fn set_scroll_locked(&self, locked: bool) {
        self.lock().locked = locked;
    }

    /// 当前是否锁定用户滚动。
    #[must_use]
    pub fn is_scroll_locked(&self) -> bool {
        self.lock().locked
    }

    /// 设置是否参与滚动链/键盘滚动（false 时 [`scroll_chain`] 与 [`scroll_by_key`] 跳过本容器；
    /// 直接调用 [`scroll_by`](Self::scroll_by) 不受影响）。
    pub fn set_chain_enabled(&self, enabled: bool) {
        self.lock().chain_enabled = enabled;
    }

    /// 当前是否参与滚动链。
    #[must_use]
    pub fn is_chain_enabled(&self) -> bool {
        self.lock().chain_enabled
    }
}

/// 把点/偏移清洗为有限值：NaN 按 0，无穷保留（由夹取处理）。
pub(super) fn sanitize_point(point: Point) -> Point {
    Point::new(
        if point.x.is_nan() { 0.0 } else { point.x },
        if point.y.is_nan() { 0.0 } else { point.y },
    )
}

/// 把尺寸清洗为非负有限值：非有限或负值按 0。
pub(super) fn sanitize_size(size: Size) -> Size {
    let width = if size.width.is_finite() {
        size.width.max(0.0)
    } else {
        0.0
    };
    let height = if size.height.is_finite() {
        size.height.max(0.0)
    } else {
        0.0
    };
    Size::new(width, height)
}

/// 计算最大偏移：`(content − viewport).max(0)`，非活动轴为 0。
pub(super) fn compute_max(viewport: Size, content: Size, axis: ScrollAxis) -> Point {
    let x = if axis.scrolls_horizontal() {
        (content.width - viewport.width).max(0.0)
    } else {
        0.0
    };
    let y = if axis.scrolls_vertical() {
        (content.height - viewport.height).max(0.0)
    } else {
        0.0
    };
    Point::new(x, y)
}

/// 把偏移夹进 `[0, max]`（先清洗 NaN；无穷由夹取收敛到边界）。
pub(super) fn clamp_point(point: Point, max: Point) -> Point {
    let point = sanitize_point(point);
    Point::new(
        point.x.clamp(0.0, max.x.max(0.0)),
        point.y.clamp(0.0, max.y.max(0.0)),
    )
}

/// 矩形是否由有限值构成（非有限矩形不参与焦点滚入，避免把偏移推到 NaN 或 0）。
pub(super) fn rect_is_finite(rect: &Rect) -> bool {
    rect.origin.x.is_finite()
        && rect.origin.y.is_finite()
        && rect.size.width.is_finite()
        && rect.size.height.is_finite()
}

/// 内容/视口/轴变化后的统一收敛：重算最大值、夹取偏移与目标、重新夹取进行中的动画。
fn reconcile_bounds(inner: &mut ScrollInner) {
    inner.max = compute_max(inner.viewport, inner.content, inner.axis);
    inner.offset = clamp_point(inner.offset, inner.max);
    let Some(mut animation) = inner.animation.take() else {
        inner.target = inner.offset;
        return;
    };
    animation.from = clamp_point(animation.from, inner.max);
    animation.to = clamp_point(animation.to, inner.max);
    if animation.to == inner.offset {
        inner.target = inner.offset;
    } else {
        inner.target = animation.to;
        inner.animation = Some(animation);
    }
}

/// 程序化立即落点：清洗并夹取目标、取消动画、设置偏移与目标；返回偏移是否改变。
fn scroll_to_inner(inner: &mut ScrollInner, target: Point) -> bool {
    let clamped = clamp_point(sanitize_point(target), inner.max);
    inner.animation = None;
    let changed = inner.offset != clamped;
    inner.offset = clamped;
    inner.target = clamped;
    changed
}

/// 用户相对滚动（锁定/轴不活动时原样返回未消费量）；返回未消费的剩余量。
pub(super) fn scroll_by_inner(inner: &mut ScrollInner, delta: Point) -> Point {
    let delta = sanitize_point(delta);
    if inner.locked {
        return delta;
    }
    // 用户输入接管：打断进行中的程序化动画。
    inner.animation = None;
    let mut consumed = Point::new(0.0, 0.0);
    if inner.axis.scrolls_horizontal() {
        let old = inner.offset.x;
        let new = (old + delta.x).clamp(0.0, inner.max.x);
        inner.offset.x = new;
        consumed.x = new - old;
    }
    if inner.axis.scrolls_vertical() {
        let old = inner.offset.y;
        let new = (old + delta.y).clamp(0.0, inner.max.y);
        inner.offset.y = new;
        consumed.y = new - old;
    }
    inner.offset = clamp_point(inner.offset, inner.max);
    inner.target = inner.offset;
    Point::new(delta.x - consumed.x, delta.y - consumed.y)
}

/// 执行一条相对滚动命令（`By`/`Line*`/`Page*`）：返回是否改变与未消费量。
fn relative_command(inner: &mut ScrollInner, delta: Point) -> ScrollCommandOutcome {
    let delta = sanitize_point(delta);
    let leftover = scroll_by_inner(inner, delta);
    ScrollCommandOutcome {
        changed: leftover != delta,
        leftover,
    }
}

/// 嵌套滚动链：从 `states[0]`（最内层）到最外层依次消费 `delta`，返回最终未消费的剩余量。
///
/// 每层按轴独立消费（到边界后的该轴剩余量继续传给外层）；`scroll_locked` 或 `chain_enabled == false`
/// 的容器被跳过（不消费，剩余量原样传给下一层）。横向与纵向分别判断，一个轴滚不动不影响另一个轴。
/// 不反弹：边界处只夹取，剩余量继续向外（或作为返回值交给调用方）。
#[must_use]
pub fn scroll_chain(states: &[ScrollState], delta: Point) -> Point {
    let mut leftover = sanitize_point(delta);
    for state in states {
        if leftover.x == 0.0 && leftover.y == 0.0 {
            break;
        }
        let mut inner = state.lock();
        if !inner.chain_enabled {
            continue;
        }
        leftover = scroll_by_inner(&mut inner, leftover);
    }
    leftover
}

/// 键盘滚动：`states` 是按“最近的滚动祖先 → 更外层”排列的容器列表，只让**第一个**能真正改变
/// 偏移的容器消费该键（不一次滚两个父容器）；已到边界、轴不活动、被锁定或不参与链的容器被跳过。
///
/// 返回消费该键的 `states` 下标；没有容器能消费时返回 `None` 且不改任何状态。`line_step` 是方向键
/// 的行步长（dp）；`PageUp`/`PageDown` 按该容器自己的视口长度翻页；`Home`/`End` 到纵向首/尾。
/// 方向键/Home/End 是否先由焦点控件消费由焦点子系统决定，只有未被消费的键才交给这里。
#[must_use]
pub fn scroll_by_key(states: &[ScrollState], key: ScrollKey, line_step: f64) -> Option<usize> {
    let command = key.command();
    for (index, state) in states.iter().enumerate() {
        let mut inner = state.lock();
        if inner.locked || !inner.chain_enabled {
            continue;
        }
        // 先在副本上试算：只有真正改变偏移的容器才消费该键。
        let mut trial = inner.clone();
        let outcome = apply_command_inner(&mut trial, command, line_step);
        if outcome.changed {
            let _ = apply_command_inner(&mut inner, command, line_step);
            return Some(index);
        }
    }
    None
}

/// 在已加锁的内部状态上执行一条滚动命令（[`scroll_by_key`] 的试算与正式执行共用）。
fn apply_command_inner(
    inner: &mut ScrollInner,
    command: ScrollCommand,
    line_step: f64,
) -> ScrollCommandOutcome {
    let line = if line_step.is_finite() {
        line_step.max(0.0)
    } else {
        0.0
    };
    let page = inner.viewport.height;
    match command {
        ScrollCommand::To(target) => ScrollCommandOutcome {
            changed: scroll_to_inner(inner, target),
            leftover: Point::new(0.0, 0.0),
        },
        ScrollCommand::ToTop | ScrollCommand::Home => {
            let target = Point::new(inner.offset.x, 0.0);
            ScrollCommandOutcome {
                changed: scroll_to_inner(inner, target),
                leftover: Point::new(0.0, 0.0),
            }
        }
        ScrollCommand::ToBottom | ScrollCommand::End => {
            let target = Point::new(inner.offset.x, inner.max.y);
            ScrollCommandOutcome {
                changed: scroll_to_inner(inner, target),
                leftover: Point::new(0.0, 0.0),
            }
        }
        ScrollCommand::By(delta) => relative_command(inner, delta),
        ScrollCommand::LineUp => relative_command(inner, Point::new(0.0, -line)),
        ScrollCommand::LineDown => relative_command(inner, Point::new(0.0, line)),
        ScrollCommand::LineLeft => relative_command(inner, Point::new(-line, 0.0)),
        ScrollCommand::LineRight => relative_command(inner, Point::new(line, 0.0)),
        ScrollCommand::PageUp => relative_command(inner, Point::new(0.0, -page)),
        ScrollCommand::PageDown => relative_command(inner, Point::new(0.0, page)),
    }
}
