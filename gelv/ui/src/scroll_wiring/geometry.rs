//! 滚动条 overlay 规格与滚动区域几何 `ScrollGeometry`：视口/裁剪、内容、偏移、滚动条轨道/thumb 与命中/按压/坐标映射。

use std::time::Duration;

use crate::box_model::LaidOutBox;
use crate::geometry::{Point, Rect, Size};
use crate::scroll::{
    ScrollAxis, ScrollBarGeometry, ScrollBarOrientation, ScrollBarPart, ScrollBarPressOutcome,
    ScrollBarVisibility, ScrollNode, ScrollState, VirtualListState,
};
use crate::theme::Theme;
use crate::tokens;

/// overlay 滚动条厚度在基础主题（`space.3` = 8dp）下的参考值：`from_theme` 从主题 token 解析，
/// 几何与命中只依赖 [`ScrollBarOverlaySpec`]；此常量仅作文档/测试对照。
#[allow(dead_code)] // 文档/单元测试对照常量：几何与命中只依赖 from_theme 解析出的规格。
pub(crate) const SCROLLBAR_OVERLAY_THICKNESS_DP: f64 = 8.0;

/// overlay 滚动条轨道内缩在基础主题（`space.1` = 2dp）下的参考值（`from_theme` 从主题 token 解析）。
#[allow(dead_code)] // 文档/单元测试对照常量：几何只依赖 from_theme 解析出的规格。
pub(crate) const SCROLLBAR_OVERLAY_INSET_DP: f64 = 2.0;

/// 滚动条 overlay 规格（crate 内）：轨道厚度、距视口边缘内缩与最小可拖动 thumb 长度（dp）。
///
/// 外观（颜色/圆角/粗细 token 化）由适配层/后续外观任务负责；这里只服务纯几何与命中。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct ScrollBarOverlaySpec {
    /// 轨道厚度（dp，> 0 才有可命中的轨道）。
    pub(crate) thickness: f64,
    /// 轨道距视口边缘的内缩（dp）。
    pub(crate) inset: f64,
    /// 最小可拖动 thumb 长度（dp）。
    pub(crate) min_thumb_length: f64,
}

impl ScrollBarOverlaySpec {
    /// 从主题解析 overlay 规格：厚度取 `space.3`、内缩取 `space.1`（基础主题 8dp/2dp；高对比/缩放下
    /// 仍由主题几何驱动），最小可拖动 thumb 长度取 `size.hit.min` token（保证命中区不小于最小命中区）。
    /// 绘制外观（颜色/圆角/透明度）由适配层 `adapter/scroll.rs` 用颜色/圆角 token 负责。
    #[must_use]
    pub(crate) fn from_theme(theme: &Theme) -> Self {
        let snapshot = theme.snapshot();
        Self {
            thickness: snapshot.get(tokens::SPACE_3).dp(),
            inset: snapshot.get(tokens::SPACE_1).dp(),
            min_thumb_length: snapshot.get(tokens::HIT_MIN).dp(),
        }
    }
}

/// 非有限或负值归 0 的有限非负长度。
pub(super) fn finite_nonneg(value: f64) -> f64 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// 坐标清洗：NaN 归 0，其余保留（无穷由几何构造方另行夹取/忽略）。
fn finite_coord(value: f64) -> f64 {
    if value.is_nan() { 0.0 } else { value }
}

/// 尺寸清洗：非有限或负值归 0。
pub(super) fn sanitize_size(size: Size) -> Size {
    Size::new(finite_nonneg(size.width), finite_nonneg(size.height))
}

/// 滚动视口的最终几何（crate 内运行协议）：视口/裁剪矩形、内容尺寸、最大/当前偏移、可滚动轴与
/// overlay 滚动条几何（轨道/thumb）。
///
/// 由 [`scroll_geometry`]（`ScrollArea`）或 [`virtual_list_geometry`]（虚拟列表）从共享 `ScrollState`
/// 每帧计算；不缓存布局、不读文件、不依赖 GPUI。`ScrollArea` 无 border/padding，`border_box` 与
/// `viewport`（内容可见区域/有效裁剪）相同。滚动条是 overlay：其轨道在视口边缘内侧，不占内容布局，
/// 显隐（`Hidden`/`Auto`）不改变视口/内容/最大偏移。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ScrollGeometry {
    /// 当前滚动轴（与共享 `ScrollState` 一致）。
    pub(crate) axis: ScrollAxis,
    /// 视口盒 border box（dp；等于 [`viewport`](Self::viewport)）。
    pub(crate) border_box: Rect,
    /// 内容可见区域 / 有效裁剪矩形（dp）；命中与绘制共用这一份裁剪。
    pub(crate) viewport: Rect,
    /// 内容尺寸（dp）。
    pub(crate) content: Size,
    /// 最大偏移（dp；非活动轴为 0）。
    pub(crate) max_offset: Point,
    /// 当前偏移（dp；构造时的快照）。
    pub(crate) offset: Point,
    /// 横向是否可滚动（`max_offset.x > 0`）。
    pub(crate) scrollable_x: bool,
    /// 纵向是否可滚动（`max_offset.y > 0`）。
    pub(crate) scrollable_y: bool,
    /// 纵向 overlay 滚动条几何（可滚动时为 `Some`；`Hidden` 只是不绘制/不命中，几何仍在）。
    pub(crate) vertical_bar: Option<ScrollBarGeometry>,
    /// 横向 overlay 滚动条几何（可滚动时为 `Some`）。
    pub(crate) horizontal_bar: Option<ScrollBarGeometry>,
}

/// 从共享 `ScrollState` 的当前指标构造几何：overlay 轨道贴视口右/下缘内缩 `inset`、厚度 `thickness`；
/// thumb 长度与位置复用 `ScrollState::scrollbar_geometry`（视口/内容占比、最小可拖长度、偏移映射）。
pub(crate) fn geometry_from_state(
    viewport_rect: Rect,
    state: &ScrollState,
    overlay: &ScrollBarOverlaySpec,
) -> ScrollGeometry {
    let origin_x = finite_coord(viewport_rect.origin.x);
    let origin_y = finite_coord(viewport_rect.origin.y);
    let width = finite_nonneg(viewport_rect.size.width);
    let height = finite_nonneg(viewport_rect.size.height);
    let viewport = Rect::new(origin_x, origin_y, width, height);
    let axis = state.axis();
    let content = state.content_size();
    let max_offset = state.max_offset();
    let offset = state.offset();
    let scrollable_x = max_offset.x > 0.0;
    let scrollable_y = max_offset.y > 0.0;
    let thickness = finite_nonneg(overlay.thickness);
    let inset = finite_nonneg(overlay.inset);
    let vertical_bar = if scrollable_y && thickness > 0.0 {
        let track = Rect::new(
            viewport.right() - inset - thickness,
            viewport.origin.y + inset,
            thickness,
            (height - 2.0 * inset).max(0.0),
        );
        state.scrollbar_geometry(
            ScrollBarOrientation::Vertical,
            track,
            overlay.min_thumb_length,
        )
    } else {
        None
    };
    let horizontal_bar = if scrollable_x && thickness > 0.0 {
        let track = Rect::new(
            viewport.origin.x + inset,
            viewport.bottom() - inset - thickness,
            (width - 2.0 * inset).max(0.0),
            thickness,
        );
        state.scrollbar_geometry(
            ScrollBarOrientation::Horizontal,
            track,
            overlay.min_thumb_length,
        )
    } else {
        None
    };
    ScrollGeometry {
        axis,
        border_box: viewport,
        viewport,
        content,
        max_offset,
        offset,
        scrollable_x,
        scrollable_y,
        vertical_bar,
        horizontal_bar,
    }
}

/// 计算 `ScrollArea` 的最终几何（布局把视口盒放在 `viewport_rect` 之后每帧调用）：读取节点共享的
/// `ScrollState` 的偏移/最大偏移/内容尺寸与 overlay 滚动条几何。`viewport_rect` 的尺寸应与
/// [`measure_scroll_area`] 返回的 `viewport` 一致（由父布局排布给出 origin）。
#[must_use]
#[allow(dead_code)] // crate 内几何入口：当前由单元测试覆盖；运行时经 geometry_for_state 走同一套几何。
pub(crate) fn scroll_geometry<M: Clone + 'static>(
    node: &ScrollNode<M>,
    viewport_rect: Rect,
    overlay: &ScrollBarOverlaySpec,
) -> ScrollGeometry {
    geometry_from_state(viewport_rect, node.state(), overlay)
}

/// 运行时用：从共享 `ScrollState` 与父布局给出的视口矩形构造几何（[`scroll_geometry`] 的句柄版本）。
/// 运行时挂载滚动区域后每帧调用：`viewport_rect` 是视口盒在调用方坐标系（窗口坐标）里的最终矩形，
/// 几何里的视口/滚动条矩形都按它定位（占位盒 `ScrollViewportLayout` 已把视口/内容写回句柄）。
#[must_use]
pub(crate) fn geometry_for_state(
    state: &ScrollState,
    viewport_rect: Rect,
    overlay: &ScrollBarOverlaySpec,
) -> ScrollGeometry {
    geometry_from_state(viewport_rect, state, overlay)
}

/// 计算虚拟列表的最终几何：先以 `viewport_rect.size` 调用 `list.set_viewport`（把视口与总高度写回
/// 共享 `ScrollState` 的唯一路径），再按与 `ScrollArea` 同一套规则构造 `ScrollGeometry`（内容 =
/// `(视口宽, total_height)`，仅纵向）。虚拟列表与 `ScrollArea` 共用同一份 `ScrollState` 时，几何与
/// 输入/滚动条协议完全一致。
#[must_use]
#[allow(dead_code)] // 虚拟列表几何入口：当前由单元测试覆盖，与 ScrollArea 共用同一套 ScrollGeometry。
pub(crate) fn virtual_list_geometry<K: Clone + Eq + 'static>(
    list: &VirtualListState<K>,
    viewport_rect: Rect,
    overlay: &ScrollBarOverlaySpec,
) -> ScrollGeometry {
    list.set_viewport(Size::new(
        finite_nonneg(viewport_rect.size.width),
        finite_nonneg(viewport_rect.size.height),
    ));
    let state = list.scroll_state();
    geometry_from_state(viewport_rect, &state, overlay)
}

impl ScrollGeometry {
    /// 内容可见区域 / 有效裁剪矩形（dp）：绘制裁剪与命中测试共用。
    #[must_use]
    #[allow(dead_code)] // 几何查询：当前由单元测试覆盖，运行时直接读 ScrollGeometry::viewport。
    pub(crate) fn clip_rect(&self) -> Rect {
        self.viewport
    }

    /// 命中滚动条：先 thumb 后轨道（纵向优先于横向）；`Hidden` 不命中；`Auto` 仅在 `presence_visible`
    /// （`ScrollState::scrollbar_presence(...).visible`）时为真时命中；`Always` 命中。不可滚动轴没有
    /// 滚动条几何，自然不命中。返回命中的方向与部分（供指针接线决定捕获/翻页）。
    #[must_use]
    pub(crate) fn scrollbar_hit(
        &self,
        visibility: ScrollBarVisibility,
        presence_visible: bool,
        point: Point,
    ) -> Option<(ScrollBarOrientation, ScrollBarPart)> {
        let allowed = match visibility {
            ScrollBarVisibility::Hidden => false,
            ScrollBarVisibility::Always => true,
            ScrollBarVisibility::Auto => presence_visible,
        };
        if !allowed {
            return None;
        }
        let bars = [
            (ScrollBarOrientation::Vertical, self.vertical_bar.as_ref()),
            (
                ScrollBarOrientation::Horizontal,
                self.horizontal_bar.as_ref(),
            ),
        ];
        // thumb 优先于轨道（两轴都先看 thumb，再看轨道）。
        for (orientation, bar) in bars {
            if let Some(bar) = bar
                && bar.thumb.contains(point)
            {
                return Some((orientation, ScrollBarPart::Thumb));
            }
        }
        for (orientation, bar) in bars {
            if let Some(bar) = bar
                && bar.track.contains(point)
            {
                return Some((orientation, ScrollBarPart::Track));
            }
        }
        None
    }

    /// 滚动条命中优先于内容：点在视口裁剪内且不落在（当前可见的）滚动条上时，返回对应的**内容坐标**
    /// （`点 − 视口原点 + 当前偏移`）；点在滚动条上或视口外返回 `None`（滚动条/裁剪消费指针，不触发内容
    /// 选择/点击）。`Hidden` 或 `Auto` 不可见时滚动条不命中，指针落到内容。
    #[must_use]
    #[allow(dead_code)] // 命中坐标映射：当前由单元测试覆盖，等待指针接线消费。
    pub(crate) fn content_point(
        &self,
        visibility: ScrollBarVisibility,
        presence_visible: bool,
        point: Point,
    ) -> Option<Point> {
        if self
            .scrollbar_hit(visibility, presence_visible, point)
            .is_some()
        {
            return None;
        }
        if !self.viewport.contains(point) {
            return None;
        }
        Some(Point::new(
            point.x - self.viewport.origin.x + self.offset.x,
            point.y - self.viewport.origin.y + self.offset.y,
        ))
    }

    /// 在内容最终布局 `LaidOutBox` 上做命中：先按 [`content_point`](Self::content_point) 叠加滚动条
    /// 优先与视口裁剪，再把内容坐标交给 `LaidOutBox::hit_test`（与绘制共用最终几何与 Box 自身裁剪）。
    #[must_use]
    #[allow(dead_code)] // 内容命中查询：当前由单元测试覆盖，等待指针接线消费。
    pub(crate) fn hit_test_content_box<'a>(
        &self,
        content: &'a LaidOutBox,
        visibility: ScrollBarVisibility,
        presence_visible: bool,
        point: Point,
    ) -> Option<&'a LaidOutBox> {
        let content_point = self.content_point(visibility, presence_visible, point)?;
        content.hit_test(content_point)
    }

    /// 处理滚动条上的指针按下：命中的滚动条（thumb → 开始拖动；轨道 → 按页）调用
    /// `ScrollState::scrollbar_press`；`ThumbDragStarted`/`TrackPage` 记一次滚动条活动（`now`）；
    /// 锁定 → `Ignored`（消费指针、不滚动）；不可见/不可滚动/轨道外 → `Outside`（指针交给内容或忽略）。
    /// 非 `Outside` 结果都消费指针（`ScrollBarPressOutcome::consumes_pointer`），不得转给内容选择/点击；
    /// 指针捕获由运行时/指针模型在此结果上保持，拖动期间用 [`drag_scrollbar`] 继续、[`release_scrollbar`] 释放。
    #[must_use]
    pub(crate) fn press_scrollbar(
        &self,
        state: &ScrollState,
        visibility: ScrollBarVisibility,
        presence_visible: bool,
        point: Point,
        now: Duration,
    ) -> ScrollBarPressOutcome {
        let Some((orientation, _)) = self.scrollbar_hit(visibility, presence_visible, point) else {
            return ScrollBarPressOutcome::Outside;
        };
        let bar = match orientation {
            ScrollBarOrientation::Vertical => self.vertical_bar.as_ref(),
            ScrollBarOrientation::Horizontal => self.horizontal_bar.as_ref(),
        };
        let Some(bar) = bar else {
            return ScrollBarPressOutcome::Outside;
        };
        let outcome = state.scrollbar_press(bar, point);
        match outcome {
            ScrollBarPressOutcome::ThumbDragStarted | ScrollBarPressOutcome::TrackPage { .. } => {
                state.note_scrollbar_activity(now);
            }
            ScrollBarPressOutcome::Outside | ScrollBarPressOutcome::Ignored => {}
        }
        outcome
    }
}
