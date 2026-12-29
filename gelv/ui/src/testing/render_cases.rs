//! Box 场景渲染用例与几何快照（RenderCase / GeometryReport / render_cases）。
#[allow(clippy::wildcard_imports)]
use super::*;

use crate::UiError;
use crate::adapter::test_support as raw;
use crate::box_model::{Box as GelvBox, LaidOutBox};
use crate::contract::RenderContext;
use crate::geometry::{Rect, Size};
use crate::metrics::UiScale;
use crate::theme::Theme;

/// 渲染一个基线用例：主题 + 有效 UiScale + Box 场景。
#[derive(Clone, Debug)]
pub struct RenderCase {
    /// 用例名（用于基准文件名与失败产物目录）。
    pub name: String,
    /// 已预热主题。
    pub theme: Theme,
    /// 有效 UiScale。
    pub ui_scale: UiScale,
    /// 场景根盒子。
    pub scene: GelvBox,
}

/// 物理像素矩形（整数，原点在窗口左上角）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PixelRect {
    /// 左边缘（物理像素）。
    pub x: i32,
    /// 上边缘（物理像素）。
    pub y: i32,
    /// 宽度（物理像素）。
    pub width: i32,
    /// 高度（物理像素）。
    pub height: i32,
}

impl PixelRect {
    /// 从内部物理像素矩形转换。
    fn from_internal(rect: crate::contract::PhysicalRect) -> Self {
        Self {
            x: rect.x,
            y: rect.y,
            width: rect.width,
            height: rect.height,
        }
    }

    /// 转换为 JSON 值：`{ "x", "y", "width", "height" }`。
    fn to_json(self) -> serde_json::Value {
        serde_json::json!({
            "x": self.x,
            "y": self.y,
            "width": self.width,
            "height": self.height,
        })
    }
}

/// 一个节点的物理像素几何（绘制时实际使用的取整结果）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct PhysicalGeometry {
    /// 吸附到物理像素网格后的 border box。
    pub border_box: PixelRect,
    /// 吸附后的 padding box（裁剪容器位置）。
    pub padding_box: PixelRect,
    /// 吸附后的边框线宽（物理像素）。
    pub border_width_px: i32,
    /// 夹取并吸附后的圆角半径（物理像素）。
    pub radius_px: i32,
    /// 有效裁剪矩形（物理像素，祖先与本盒交集）；`None` 表示不裁剪。
    pub effective_clip: Option<PixelRect>,
}

/// 一个 Box 节点的几何快照（dp 逻辑几何 + 物理像素几何）。
#[derive(Clone, Debug, PartialEq)]
pub struct NodeGeometry {
    /// 节点路径：根为 `0`，子项为 `0.0`、`0.0.1` 等。
    pub path: String,
    /// border box（dp）。
    pub border_box: Rect,
    /// padding box（dp）。
    pub padding_box: Rect,
    /// content box（dp）。
    pub content_box: Rect,
    /// 本节点开启裁剪时的矩形（dp，等于 padding box）；否则 `None`。
    pub clip_rect: Option<Rect>,
    /// 本节点子树受到的有效裁剪（祖先裁剪与本盒 clip 的交集，dp）；`None` 表示不裁剪。
    pub effective_clip: Option<Rect>,
    /// 边框线宽（dp）。
    pub border_width: f64,
    /// 内边距（dp）。
    pub padding: f64,
    /// 夹取后的圆角（dp）。
    pub radius: f64,
    /// 是否裁剪子项。
    pub clip: bool,
    /// 背景颜色 token 的 key。
    pub background: Option<String>,
    /// 边框颜色 token 的 key。
    pub border_color: Option<String>,
    /// 物理像素几何。
    pub physical: PhysicalGeometry,
}

fn rect_json(rect: Rect) -> serde_json::Value {
    serde_json::json!({
        "x": rect.origin.x,
        "y": rect.origin.y,
        "width": rect.size.width,
        "height": rect.size.height,
    })
}

fn optional_rect_json(rect: Option<Rect>) -> serde_json::Value {
    rect.map_or(serde_json::Value::Null, rect_json)
}

impl NodeGeometry {
    fn to_json(&self) -> serde_json::Value {
        serde_json::json!({
            "path": self.path,
            "border_box": rect_json(self.border_box),
            "padding_box": rect_json(self.padding_box),
            "content_box": rect_json(self.content_box),
            "clip_rect": optional_rect_json(self.clip_rect),
            "effective_clip": optional_rect_json(self.effective_clip),
            "border_width": self.border_width,
            "padding": self.padding,
            "radius": self.radius,
            "clip": self.clip,
            "background": self.background,
            "border_color": self.border_color,
            "physical": {
                "border_box": self.physical.border_box.to_json(),
                "padding_box": self.physical.padding_box.to_json(),
                "border_width_px": self.physical.border_width_px,
                "radius_px": self.physical.radius_px,
                "effective_clip": self
                    .physical
                    .effective_clip
                    .map_or(serde_json::Value::Null, PixelRect::to_json),
            },
        })
    }
}

/// 一个用例的几何快照：dp 逻辑几何与物理像素几何，可导出为 JSON 当基线。
#[derive(Clone, Debug, PartialEq)]
pub struct GeometryReport {
    /// 主题 profile 名（如 `light`）。
    pub profile: String,
    /// 有效 UiScale。
    pub ui_scale: f32,
    /// 系统 DPI 缩放（窗口 `scale_factor()`）。
    pub system_scale: f32,
    /// 窗口逻辑视口（逻辑像素）。
    pub viewport_logical: Size,
    /// 图像尺寸（物理像素）。
    pub image_size: (u32, u32),
    /// 全部节点，按先序排列。
    pub nodes: Vec<NodeGeometry>,
}

impl GeometryReport {
    /// 导出为稳定 JSON 值（基准文件用）。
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
            "nodes": self.nodes.iter().map(NodeGeometry::to_json).collect::<Vec<_>>(),
        })
    }

    /// 按路径查找节点。
    #[must_use]
    pub fn node(&self, path: &str) -> Option<&NodeGeometry> {
        self.nodes.iter().find(|node| node.path == path)
    }
}

/// 一个用例的渲染结果。
#[derive(Clone, Debug)]
pub struct RenderedCase {
    /// 用例名。
    pub name: String,
    /// profile 名。
    pub profile: String,
    /// 有效 UiScale。
    pub ui_scale: UiScale,
    /// 读回的 RGBA 图像。
    pub image: CapturedImage,
    /// 几何快照。
    pub geometry: GeometryReport,
    /// 从改主题/UiScale/场景到下一帧回调的毫秒数（含该帧渲染与调度，不含读回截图）。
    pub switch_ms: f64,
}

/// 一次渲染会话的结果。
#[derive(Clone, Debug)]
pub struct RenderSession {
    /// 系统 DPI 缩放。
    pub system_scale: f32,
    /// 窗口逻辑视口。
    pub viewport_logical: Size,
    /// 进程内起点到首个 `on_next_frame` 回调的毫秒数。
    pub first_frame_ms: f64,
    /// 按输入顺序排列的用例结果。
    pub cases: Vec<RenderedCase>,
}

fn collect_geometry(
    render: &RenderContext<'_>,
    node: &LaidOutBox,
    path: &str,
    out: &mut Vec<NodeGeometry>,
) {
    let border_px = render.physical_rect(node.geometry.border_box);
    let padding_px = render.physical_rect(node.geometry.padding_box);
    let radius_px = render
        .physical_len(node.paint.radius)
        .min(border_px.width.min(border_px.height) / 2);
    out.push(NodeGeometry {
        path: path.to_string(),
        border_box: node.geometry.border_box,
        padding_box: node.geometry.padding_box,
        content_box: node.geometry.content_box,
        clip_rect: node.geometry.clip_rect,
        effective_clip: node.geometry.effective_clip,
        border_width: node.paint.border_width,
        padding: node.paint.padding,
        radius: node.paint.radius,
        clip: node.geometry.clip_rect.is_some(),
        background: node.paint.background.map(|token| token.key().to_string()),
        border_color: node.paint.border_color.map(|token| token.key().to_string()),
        physical: PhysicalGeometry {
            border_box: PixelRect::from_internal(border_px),
            padding_box: PixelRect::from_internal(padding_px),
            border_width_px: render.physical_len(node.paint.border_width),
            radius_px,
            effective_clip: node
                .geometry
                .effective_clip
                .map(|rect| PixelRect::from_internal(render.physical_rect(rect))),
        },
    });
    for (index, child) in node.children.iter().enumerate() {
        collect_geometry(render, child, &format!("{path}.{index}"), out);
    }
}

/// 打开一个真实窗口，按顺序渲染全部用例并读回图像、几何与切换耗时。
///
/// 会话开始时注册 13 个打包字体；每个用例复用同一窗口，改根视图状态后等下一帧回调再截图。
///
/// # Errors
///
/// 字体缺失、窗口创建、帧等待或截图读回失败时返回 [`UiError`]。
pub fn render_cases(cases: Vec<RenderCase>) -> Result<RenderSession, UiError> {
    let names: Vec<String> = cases.iter().map(|case| case.name.clone()).collect();
    let inputs: Vec<raw::RenderCaseRaw> = cases
        .into_iter()
        .map(|case| raw::RenderCaseRaw {
            theme: case.theme,
            ui_scale: case.ui_scale,
            scene: case.scene,
            text: None,
            text_scene: None,
        })
        .collect();
    let session = raw::run_render_session(inputs)?;
    let mut rendered = Vec::with_capacity(session.cases.len());
    for (name, case) in names.into_iter().zip(session.cases) {
        let image = CapturedImage::from_image(case.image);
        let image_size = (image.width(), image.height());
        let profile = case.theme.profile();
        let render = RenderContext::new(
            &case.theme,
            case.ui_scale,
            session.system_scale,
            session.viewport_logical,
        );
        let mut nodes = Vec::new();
        collect_geometry(&render, &case.layout, "0", &mut nodes);
        let geometry = GeometryReport {
            profile: profile.name().to_string(),
            ui_scale: case.ui_scale.effective(),
            system_scale: session.system_scale,
            viewport_logical: session.viewport_logical,
            image_size,
            nodes,
        };
        rendered.push(RenderedCase {
            name,
            profile: profile.name().to_string(),
            ui_scale: case.ui_scale,
            image,
            geometry,
            switch_ms: case.switch_ms,
        });
    }
    Ok(RenderSession {
        system_scale: session.system_scale,
        viewport_logical: session.viewport_logical,
        first_frame_ms: session.first_frame_ms,
        cases: rendered,
    })
}
