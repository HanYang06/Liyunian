//! 滚动条纯模型：`ScrollBarGeometry`/`ScrollBarPresence` 与 `ScrollState` 的几何、按下/拖动/释放、显隐与帧截止时间。

use std::time::Duration;

use crate::geometry::{Point, Rect};
use crate::motion::{ReducedMotion, StandardTransition, TransitionTokens};

use super::state::scroll_by_inner;
use super::{
    SCROLLBAR_IDLE_DELAY, ScrollBarDrag, ScrollBarOrientation, ScrollBarPart,
    ScrollBarPressOutcome, ScrollBarVisibility, ScrollState,
};

/// 滚动条几何（overlay 式）：轨道与 thumb 的命中矩形都由调用方给定的轨道矩形与最小可拖动长度算出，
/// 不参与内容布局；显隐与拖动都不改变内容宽度/视口/最大范围。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollBarGeometry {
    /// 滚动条方向。
    pub orientation: ScrollBarOrientation,
    /// 轨道矩形（调用方给的 overlay 轨道命中区）。
    pub track: Rect,
    /// thumb 的绘制/命中矩形（位于轨道内；长度不小于最小可拖动长度，除非轨道本身更短）。
    pub thumb: Rect,
    /// 轨道主轴长度（dp）。
    pub track_length: f64,
    /// thumb 主轴长度（dp，已夹最小可拖动长度）。
    pub thumb_length: f64,
    /// 生效的最小 thumb 长度（dp，已清洗为非负有限）。
    pub min_thumb_length: f64,
}

impl ScrollBarGeometry {
    /// 命中测试：先 thumb 后轨道；不在轨道/thumb 内返回 `None`。
    #[must_use]
    pub fn hit_test(&self, point: Point) -> Option<ScrollBarPart> {
        if self.thumb.contains(point) {
            Some(ScrollBarPart::Thumb)
        } else if self.track.contains(point) {
            Some(ScrollBarPart::Track)
        } else {
            None
        }
    }
}

/// 滚动条在某一时刻的显隐状态（由 [`ScrollState::scrollbar_presence`] 计算）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollBarPresence {
    /// 是否应绘制/可命中（淡出中仍为 true；完全淡出或 `Hidden` 为 false）。
    pub visible: bool,
    /// 透明度 `0.0..=1.0`：`Always`/刚活动时为 1，淡出中按 `ScrollbarFade` 的 `exit` 曲线从 1 降到 0。
    pub opacity: f64,
    /// 是否正处于 `ScrollbarFade` 淡出动画中。
    pub fading: bool,
}

impl ScrollBarPresence {
    /// 完全隐藏时的 presence（`visible = false`、`opacity = 0`、非淡出）。
    const HIDDEN: Self = Self {
        visible: false,
        opacity: 0.0,
        fading: false,
    };

    /// 完全显示时的 presence（`visible = true`、`opacity = 1`、非淡出）。
    const SHOWN: Self = Self {
        visible: true,
        opacity: 1.0,
        fading: false,
    };
}

impl ScrollState {
    /// 计算一条 overlay 滚动条的几何（轨道/thumb 命中矩形与 thumb 长度）。
    ///
    /// `track` 是调用方给的 overlay 轨道矩形（通常贴视口右/下缘，不占内容布局）；
    /// `min_thumb_length` 是最小可拖动 thumb 长度（dp，由布局/token 层给出）。该轴不可滚动
    /// （最大偏移为 0）或轨道主轴长度为 0 时返回 `None`。thumb 长度 = 轨道长度 × 视口/内容占比，
    /// 夹到不小于 `min_thumb_length` 且不超过轨道长度；位置由偏移按可移动余量线性映射。
    #[must_use]
    pub fn scrollbar_geometry(
        &self,
        orientation: ScrollBarOrientation,
        track: Rect,
        min_thumb_length: f64,
    ) -> Option<ScrollBarGeometry> {
        let inner = self.lock();
        let vertical = matches!(orientation, ScrollBarOrientation::Vertical);
        let track_origin = if vertical {
            track.origin.y
        } else {
            track.origin.x
        };
        let track_length = if vertical {
            track.size.height
        } else {
            track.size.width
        };
        let max_axis = if vertical { inner.max.y } else { inner.max.x };
        let viewport_axis = if vertical {
            inner.viewport.height
        } else {
            inner.viewport.width
        };
        if max_axis <= 0.0 || !track_length.is_finite() || track_length <= 0.0 {
            return None;
        }
        let min_thumb = if min_thumb_length.is_finite() {
            min_thumb_length.max(0.0)
        } else {
            0.0
        };
        let content_axis = viewport_axis + max_axis;
        let ratio = if content_axis > 0.0 {
            (viewport_axis / content_axis).clamp(0.0, 1.0)
        } else {
            1.0
        };
        let thumb_length = (track_length * ratio).max(min_thumb).min(track_length);
        let travel = track_length - thumb_length;
        let offset_axis = if vertical {
            inner.offset.y
        } else {
            inner.offset.x
        };
        let thumb_start = if travel > 0.0 {
            track_origin + (offset_axis / max_axis).clamp(0.0, 1.0) * travel
        } else {
            track_origin
        };
        let thumb = if vertical {
            Rect::new(
                track.origin.x,
                thumb_start,
                track.size.width.max(0.0),
                thumb_length,
            )
        } else {
            Rect::new(
                thumb_start,
                track.origin.y,
                thumb_length,
                track.size.height.max(0.0),
            )
        };
        Some(ScrollBarGeometry {
            orientation,
            track,
            thumb,
            track_length,
            thumb_length,
            min_thumb_length: min_thumb,
        })
    }

    /// 处理滚动条上的指针按下：thumb → 开始拖动（捕获指针语义，本次不滚动）；轨道 → 按一页滚动；
    /// 轨道外 → `Outside`；滚动被锁定 → `Ignored`。
    ///
    /// 任何非 `Outside` 结果都消费指针（[`ScrollBarPressOutcome::consumes_pointer`]），指针接线层不得
    /// 把它转给内容选择/文本选中。`geometry` 必须是本状态刚算出的几何（[`scrollbar_geometry`](Self::scrollbar_geometry)）。
    /// 开始拖动会打断进行中的程序化动画（用户接管）。
    #[must_use]
    pub fn scrollbar_press(
        &self,
        geometry: &ScrollBarGeometry,
        point: Point,
    ) -> ScrollBarPressOutcome {
        let mut inner = self.lock();
        let vertical = matches!(geometry.orientation, ScrollBarOrientation::Vertical);
        let on_thumb = geometry.thumb.contains(point);
        let on_track = geometry.track.contains(point);
        if !on_thumb && !on_track {
            return ScrollBarPressOutcome::Outside;
        }
        if inner.locked {
            return ScrollBarPressOutcome::Ignored;
        }
        let point_axis = if vertical { point.y } else { point.x };
        let thumb_origin = if vertical {
            geometry.thumb.origin.y
        } else {
            geometry.thumb.origin.x
        };
        if on_thumb {
            inner.animation = None;
            inner.target = inner.offset;
            inner.drag = Some(ScrollBarDrag {
                orientation: geometry.orientation,
                track_origin: if vertical {
                    geometry.track.origin.y
                } else {
                    geometry.track.origin.x
                },
                track_length: geometry.track_length,
                thumb_length: geometry.thumb_length,
                grab: point_axis - thumb_origin,
            });
            ScrollBarPressOutcome::ThumbDragStarted
        } else {
            let max_axis = if vertical { inner.max.y } else { inner.max.x };
            let viewport_axis = if vertical {
                inner.viewport.height
            } else {
                inner.viewport.width
            };
            let page = if viewport_axis > 0.0 {
                viewport_axis
            } else {
                max_axis
            };
            let delta_axis = if point_axis < thumb_origin {
                -page
            } else {
                page
            };
            let delta = if vertical {
                Point::new(0.0, delta_axis)
            } else {
                Point::new(delta_axis, 0.0)
            };
            let leftover = scroll_by_inner(&mut inner, delta);
            ScrollBarPressOutcome::TrackPage {
                changed: leftover != delta,
            }
        }
    }

    /// 拖动滚动条 thumb 到指针位置（指针已捕获，可离开轨道）：按按下时的抓取点与轨道几何把指针
    /// 位置线性映射到该轴偏移并夹取；返回偏移是否改变。
    ///
    /// 没有进行中的拖动、滚动被锁定、或该轴已不可滚动时返回 `false`（拖动状态保留到松开）。
    #[must_use]
    pub fn scrollbar_drag_to(&self, point: Point) -> bool {
        let mut inner = self.lock();
        let Some(drag) = inner.drag else {
            return false;
        };
        if inner.locked {
            return false;
        }
        let point_axis = if matches!(drag.orientation, ScrollBarOrientation::Vertical) {
            point.y
        } else {
            point.x
        };
        if !point_axis.is_finite() {
            return false;
        }
        let travel = drag.track_length - drag.thumb_length;
        let ratio = if travel > 0.0 {
            ((point_axis - drag.grab - drag.track_origin) / travel).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let vertical = matches!(drag.orientation, ScrollBarOrientation::Vertical);
        let max_axis = if vertical { inner.max.y } else { inner.max.x };
        let new_axis = (ratio * max_axis).clamp(0.0, max_axis);
        let before = inner.offset;
        if vertical {
            inner.offset.y = new_axis;
        } else {
            inner.offset.x = new_axis;
        }
        inner.target = inner.offset;
        inner.animation = None;
        inner.offset != before
    }

    /// 松开滚动条拖动（释放指针捕获）；返回之前是否在拖动。
    #[must_use]
    pub fn scrollbar_release(&self) -> bool {
        self.lock().drag.take().is_some()
    }

    /// 当前是否正在拖动滚动条 thumb（拖动期间滚动条恒显示、内容变化不强制锚定）。
    #[must_use]
    pub fn is_dragging_scrollbar(&self) -> bool {
        self.lock().drag.is_some()
    }

    /// 设置滚动条显示策略（只影响 [`scrollbar_presence`](Self::scrollbar_presence) 的显隐，不改滚动能力）。
    pub fn set_scrollbar_visibility(&self, visibility: ScrollBarVisibility) {
        self.lock().scrollbar_visibility = visibility;
    }

    /// 当前滚动条显示策略。
    #[must_use]
    pub fn scrollbar_visibility(&self) -> ScrollBarVisibility {
        self.lock().scrollbar_visibility
    }

    /// 记一次滚动条活动（滚动输入、观察到偏移变化、拖动/轨道点击等）：Auto 模式下立即显示，
    /// 并把空闲计时重置到 `now`（注入时钟）。滚动输入本身不带时间，接线层在每次滚动输入或
    /// 观察到偏移变化后调用本方法。
    pub fn note_scrollbar_activity(&self, now: Duration) {
        let mut inner = self.lock();
        inner.scrollbar_last_activity = Some(now);
    }

    /// 设置指针是否靠近滚动条（靠近期间 Auto 模式恒显示）；进入或离开都会把空闲计时重置到 `now`。
    pub fn set_scrollbar_pointer_near(&self, near: bool, now: Duration) {
        let mut inner = self.lock();
        inner.scrollbar_pointer_near = near;
        inner.scrollbar_last_activity = Some(now);
    }

    /// 计算 `now` 时刻滚动条的显隐与透明度（纯查询，不改状态）。
    ///
    /// `Always` 恒显示；`Hidden` 恒隐藏；`Auto` 在拖动中或指针靠近时完全显示，否则从最后一次
    /// 活动起空闲 [`SCROLLBAR_IDLE_DELAY`] 后按 `StandardTransition::ScrollbarFade`（`fast` + `exit`，
    /// 时长/曲线取自 `tokens`）淡出；减少动态效果时淡出时长按 0（空闲后立即隐藏）。
    /// 接线层用注入时钟与 [`TransitionTokens`] 查询，不需要真实 sleep，也不需要常驻定时器
    /// （只需在显示期间按剩余时间请求帧）。
    #[must_use]
    pub fn scrollbar_presence(
        &self,
        now: Duration,
        tokens: &TransitionTokens,
        reduced_motion: ReducedMotion,
    ) -> ScrollBarPresence {
        let inner = self.lock();
        match inner.scrollbar_visibility {
            ScrollBarVisibility::Always => ScrollBarPresence::SHOWN,
            ScrollBarVisibility::Hidden => ScrollBarPresence::HIDDEN,
            ScrollBarVisibility::Auto => {
                if inner.drag.is_some() || inner.scrollbar_pointer_near {
                    return ScrollBarPresence::SHOWN;
                }
                let Some(last) = inner.scrollbar_last_activity else {
                    return ScrollBarPresence::HIDDEN;
                };
                let idle = now.saturating_sub(last);
                if idle < SCROLLBAR_IDLE_DELAY {
                    return ScrollBarPresence::SHOWN;
                }
                let timing = StandardTransition::ScrollbarFade.timing();
                let fade = if reduced_motion.is_reduced() {
                    Duration::ZERO
                } else {
                    tokens.duration(timing.duration())
                };
                let fade_elapsed = idle.saturating_sub(SCROLLBAR_IDLE_DELAY);
                if fade.is_zero() || fade_elapsed >= fade {
                    return ScrollBarPresence::HIDDEN;
                }
                let progress = (fade_elapsed.as_secs_f64() / fade.as_secs_f64()).clamp(0.0, 1.0);
                let eased = tokens.easing(timing.easing()).sample(progress);
                let opacity = (1.0 - eased).clamp(0.0, 1.0);
                ScrollBarPresence {
                    visible: opacity > 0.0,
                    opacity,
                    fading: true,
                }
            }
        }
    }

    /// 帧调度查询：`Auto` 滚动条在 `now` 之后下一次需要刷新（隐藏或透明度变化）的时刻。
    ///
    /// 纯查询（不改状态）：`Always`/`Hidden`、拖动中、指针靠近或尚无活动记录时为 `None`（无需为
    /// 滚动条淡出请求帧）；空闲期间返回空闲延迟结束时刻，淡出期间返回淡出结束时刻，已隐藏后返回
    /// `None`（淡出结束当刻仍返回结束时刻一次，供结束帧重绘隐藏态）。减少动态效果或淡出时长为 0 时，
    /// 空闲结束即隐藏。运行时用注入时钟把返回值并入下一帧
    /// 截止时间（只需在显示/淡出期间请求帧，不需要常驻定时器）。
    #[must_use]
    pub(crate) fn scrollbar_next_deadline(
        &self,
        now: Duration,
        tokens: &TransitionTokens,
        reduced_motion: ReducedMotion,
    ) -> Option<Duration> {
        let inner = self.lock();
        if !matches!(inner.scrollbar_visibility, ScrollBarVisibility::Auto) {
            return None;
        }
        if inner.drag.is_some() || inner.scrollbar_pointer_near {
            return None;
        }
        let last = inner.scrollbar_last_activity?;
        let fade_start = last.checked_add(SCROLLBAR_IDLE_DELAY)?;
        if now < fade_start {
            return Some(fade_start);
        }
        let timing = StandardTransition::ScrollbarFade.timing();
        let fade = if reduced_motion.is_reduced() {
            Duration::ZERO
        } else {
            tokens.duration(timing.duration())
        };
        if fade.is_zero() {
            return None;
        }
        let fade_end = fade_start.checked_add(fade)?;
        // 含结束当刻：淡出结束的那一帧仍需重绘一次隐藏态（`presence` 在 now >= fade_end 时已隐藏），
        // 之后（now > fade_end）不再请求帧。
        if now <= fade_end {
            Some(fade_end)
        } else {
            None
        }
    }
}
