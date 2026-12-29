//! 视图元素几何报告、节点类别、浮层与滚动条几何（ViewGeometry / ViewNodeKind 等）。

use crate::box_model::Overflow;
use crate::geometry::{Rect, Size};

// ===== ViewSession / ViewGeometry / ViewCapture（真实窗口 + 运行时闭环） =====

/// 视图元素几何节点的类别。
///
/// `Box` 覆盖 Box 元素以及布局/交互原语（HStack/VStack/Grid/Spacer/Adaptive/SplitPane、Pressable、
/// FocusScope 与透明语义包装下的被包装元素）；`Text` 是排版文本叶或 Text 根；`Divider` 是 SplitPane
/// 的合成视觉分隔条（非元素子项，但运行时为其登记独立身份）。`Image`/`Icon`/`Scroll` 已有对应变体；
/// 虚拟列表实现项按 Box 节点与 `/@<id>` 路径报告。枚举标 `#[non_exhaustive]`。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum ViewNodeKind {
    /// Box / 布局原语 / 交互原语节点（按元素身份路径报告最终盒几何）。
    Box,
    /// 文本节点：Text 根（按排版尺寸与首行基线）或布局中的 Text 叶（按 lowering 后 laid 盒/基线/裁剪）。
    Text,
    /// SplitPane 的合成视觉分隔条（`<split-key>#divider` 身份，另提供 div 的 border box 几何）。
    Divider,
    /// 图像叶节点（`ImageView` 元素；几何为 lowering 后的图像盒）。
    Image,
    /// 图标字形节点（`IconGlyph` 元素；几何为 lowering 后的图标盒）。
    Icon,
    /// 滚动区域节点（`ScrollArea` 占位盒；内容子树按 laid 子项 0 继续，滚动条见 `ViewGeometry::scrollbars`）。
    Scroll,
}

/// 一个视图元素的几何（逻辑 dp）：路径身份、border/padding/content box、基线、裁剪与溢出。
///
/// 路径约定与运行时元素身份一致（根为 "/"）：
/// - 布局/Box 子项按声明顺序追加 "/index"（如 "/0"、"/0/2"）；
/// - `Pressable`/`FocusScope` 的内容子树追加 "/c"（如 "/0/c"、"/0/c/1"）；语义包装
///   `Element::semantic_id`/`semantic_scope` 等透明，不增加路径段（被包装元素占用同一路径）；
/// - `Adaptive` 只报告选中方案的子树，路径使用该方案在 Adaptive 子项中的声明序号（未选方案不出现）；
/// - `SplitPane` 两个窗格为 "/0"、"/1"，合成视觉分隔条为 `<SplitPane 路径>#divider`（如 "/2#divider"，
///   与运行时身份表/语义记录中的分隔条键一致）；
/// - 虚拟列表实现项追加 `/@<id>` 稳定段（如 "/0/@7"），与运行时身份/焦点/语义路径一致。
///
/// 节点按先序（根 → 子项声明顺序；交互节点的内容紧随其交互父节点）排列，同一路径唯一。Text 根按
/// `TextLayout.size` 与首行基线报告；布局中的 Text 叶按 lowering 后的 laid 盒（内容框、基线、clip、
/// overflow）报告；Box/布局/交互节点与分隔条按最终布局几何报告。
#[derive(Clone, Debug, PartialEq)]
pub struct ViewNodeGeometry {
    /// 元素身份路径（与运行时 FocusId/SemanticRecord 键一致；详见类型文档的路径约定）。
    pub path: String,
    /// 节点类别。
    pub kind: ViewNodeKind,
    /// border box（逻辑 dp）。
    pub border_box: Rect,
    /// padding box（逻辑 dp）。
    pub padding_box: Rect,
    /// content box（逻辑 dp）。
    pub content_box: Rect,
    /// 基线绝对 y（dp；没有内容基线时为 border box 底边）。
    pub baseline: f64,
    /// 基线是否来自内容。
    pub has_baseline: bool,
    /// 本盒开启 clip 时的裁剪矩形（padding box）；未开启为 None。
    pub clip_rect: Option<Rect>,
    /// 本盒及其子树受到的有效裁剪（祖先裁剪与本盒 clip 的交集）。
    pub effective_clip: Option<Rect>,
    /// 测量阶段的溢出与诊断（Text 根当前为零）。
    pub overflow: Overflow,
}

impl ViewNodeGeometry {
    /// 导出为稳定 JSON 值（几何失败产物用）。
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "path": self.path,
            "kind": match self.kind {
                ViewNodeKind::Box => "box",
                ViewNodeKind::Text => "text",
                ViewNodeKind::Divider => "divider",
                ViewNodeKind::Image => "image",
                ViewNodeKind::Icon => "icon",
                ViewNodeKind::Scroll => "scroll",
            },
            "border_box": view_rect_json(self.border_box),
            "padding_box": view_rect_json(self.padding_box),
            "content_box": view_rect_json(self.content_box),
            "baseline": self.baseline,
            "has_baseline": self.has_baseline,
            "clip_rect": self.clip_rect.map_or(serde_json::Value::Null, view_rect_json),
            "effective_clip": self.effective_clip.map_or(serde_json::Value::Null, view_rect_json),
            "overflow": {
                "width": self.overflow.width,
                "height": self.overflow.height,
                "unbounded_fill": self.overflow.unbounded_fill,
            },
        })
    }
}

/// 浮层区域几何：浮层宿主条目（Popup/Modal/Tooltip 的声明键，如 `root/3`）、Toast 堆叠条目
/// （`toast-item:<id>`）与已定位浮层内容的元素几何（元素树身份路径，如 `/3/0/1`；内容内访问路径
/// 与语义 origin 同一编码，Popup 内容子项下标 1、Modal 为 0）；矩形为窗口 dp。
#[derive(Clone, Debug, PartialEq)]
pub struct ViewOverlayGeometry {
    /// 浮层宿主/节点的身份路径。
    pub path: String,
    /// 浮层在窗口中的矩形（逻辑 dp）。
    pub rect: Rect,
}

/// 滚动条几何：某个滚动区域当前帧的纵向/横向 overlay 滚动条（窗口坐标 dp）。
///
/// `path` 为 `<滚动区域身份路径>#scrollbar-v` 或 `#scrollbar-h`（`area` 为滚动区域元素身份路径）；
/// `track`/`thumb` 为滚动条轨道与 thumb 矩形，`clip_rect` 为该区域有效可见区域；`visible`/`opacity`
/// 是本帧的显隐策略结果（`Hidden`/`Auto` 淡出）。纵向在前、横向在后；不可滚动轴没有条目；
/// 浮层内容内的滚动条不在此报告（见 `overlays()` 与浮层内容几何）。
#[derive(Clone, Debug, PartialEq)]
pub struct ViewScrollbarGeometry {
    /// 滚动条条目身份路径（`<area>#scrollbar-v` / `<area>#scrollbar-h`）。
    pub path: String,
    /// 所属滚动区域元素身份路径。
    pub area: String,
    /// 滚动条方向。
    pub orientation: crate::scroll::ScrollBarOrientation,
    /// 轨道矩形（dp，窗口坐标）。
    pub track: Rect,
    /// thumb 矩形（dp，窗口坐标）。
    pub thumb: Rect,
    /// 滚动区域有效可见区域（dp，窗口坐标）。
    pub clip_rect: Rect,
    /// 本帧是否应绘制/可命中。
    pub visible: bool,
    /// 本帧透明度 `0.0..=1.0`（淡出中按主题曲线递减）。
    pub opacity: f64,
}

/// 视图元素树几何报告：按元素身份路径报告 Box/Text/Divider/Image/Icon/Scroll 几何（布局原语、交互子树、
/// Text 叶、图像/图标叶与滚动区域）；
/// 与既有 Box 场景的 GeometryReport 完全独立，不改变其字段或 16 张基线。几何单位为逻辑 dp；
/// 捕获图像为物理像素（`image_size`），物理像素与 dp 的换算沿用既有 `UiScale`/系统 DPI 口径。
/// `overlays` 报告浮层宿主条目、Toast 条目与已定位浮层内容元素几何（见 [`ViewOverlayGeometry`]）；
/// 语义快照由 `ViewCapture::semantics` 单独提供。
#[derive(Clone, Debug, PartialEq)]
pub struct ViewGeometry {
    pub(crate) profile: String,
    pub(crate) ui_scale: f32,
    pub(crate) system_scale: f32,
    pub(crate) viewport_logical: Size,
    pub(crate) image_size: (u32, u32),
    pub(crate) nodes: Vec<ViewNodeGeometry>,
    pub(crate) overlays: Vec<ViewOverlayGeometry>,
    pub(crate) scrollbars: Vec<ViewScrollbarGeometry>,
}

impl ViewGeometry {
    /// 主题 profile 名（如 light）。
    #[must_use]
    pub fn profile(&self) -> &str {
        &self.profile
    }

    /// 有效 UiScale。
    #[must_use]
    pub fn ui_scale(&self) -> f32 {
        self.ui_scale
    }

    /// 系统 DPI 缩放（窗口 scale_factor）。
    #[must_use]
    pub fn system_scale(&self) -> f32 {
        self.system_scale
    }

    /// 窗口逻辑视口（逻辑像素）。
    #[must_use]
    pub fn viewport_logical(&self) -> Size {
        self.viewport_logical
    }

    /// 截图图像尺寸（物理像素）。
    #[must_use]
    pub fn image_size(&self) -> (u32, u32) {
        self.image_size
    }

    /// 全部节点，按先序（根 → 子项声明顺序）排列。
    #[must_use]
    pub fn nodes(&self) -> &[ViewNodeGeometry] {
        &self.nodes
    }

    /// 按身份路径查找节点。
    #[must_use]
    pub fn node(&self, path: &str) -> Option<&ViewNodeGeometry> {
        self.nodes.iter().find(|node| node.path == path)
    }

    /// 浮层区域（宿主条目、Toast 条目与已定位浮层内容元素几何，按报告顺序；无浮层时为空）。
    #[must_use]
    pub fn overlays(&self) -> &[ViewOverlayGeometry] {
        &self.overlays
    }

    /// 滚动条几何（基础树滚动区域的纵向/横向 overlay 滚动条，按滚动区域先序、纵向在前）。
    #[must_use]
    pub fn scrollbars(&self) -> &[ViewScrollbarGeometry] {
        &self.scrollbars
    }

    /// 按身份路径查找滚动条条目（`<area>#scrollbar-v` / `#scrollbar-h`）。
    #[must_use]
    pub fn scrollbar(&self, path: &str) -> Option<&ViewScrollbarGeometry> {
        self.scrollbars.iter().find(|bar| bar.path == path)
    }

    /// 导出为稳定 JSON 值（几何失败产物用）。
    #[must_use]
    pub fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "profile": self.profile,
            "ui_scale": self.ui_scale,
            "system_scale": self.system_scale,
            "viewport_logical": {
                "width": self.viewport_logical.width,
                "height": self.viewport_logical.height,
            },
            "image_size": [self.image_size.0, self.image_size.1],
            "nodes": self.nodes.iter().map(ViewNodeGeometry::to_json).collect::<Vec<_>>(),
            "overlays": self.overlays.iter().map(|overlay| {
                serde_json::json!({
                    "path": overlay.path,
                    "rect": view_rect_json(overlay.rect),
                })
            }).collect::<Vec<_>>(),
            "scrollbars": self.scrollbars.iter().map(|bar| {
                serde_json::json!({
                    "path": bar.path,
                    "area": bar.area,
                    "orientation": match bar.orientation {
                        crate::scroll::ScrollBarOrientation::Vertical => "vertical",
                        _ => "horizontal",
                    },
                    "track": view_rect_json(bar.track),
                    "thumb": view_rect_json(bar.thumb),
                    "clip_rect": view_rect_json(bar.clip_rect),
                    "visible": bar.visible,
                    "opacity": bar.opacity,
                })
            }).collect::<Vec<_>>(),
        })
    }

    /// 导出为稳定 JSON 文本（失败产物 geometry.json 用）。
    #[must_use]
    pub fn to_json_string(&self) -> String {
        serde_json::to_string_pretty(&self.to_json()).unwrap_or_else(|_| "{}".to_owned())
    }
}

/// 几何矩形的 JSON 表示（x/y/width/height，dp）。
fn view_rect_json(rect: Rect) -> serde_json::Value {
    serde_json::json!({
        "x": rect.origin.x,
        "y": rect.origin.y,
        "width": rect.size.width,
        "height": rect.size.height,
    })
}
