//! 每帧滚动区域快照 `ScrollAreaFrame` 与滚动链查询辅助。

use std::time::Duration;

use crate::geometry::{Point, Rect};
use crate::motion::{ReducedMotion, TransitionTokens};
use crate::scroll::{
    ScrollBarOrientation, ScrollBarPart, ScrollBarPresence, ScrollBarVisibility, ScrollState,
};
use crate::scroll_wiring::ScrollGeometry;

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
