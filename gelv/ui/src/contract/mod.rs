//! 内部契约（crate 私有）：渲染上下文、布局上下文、元素树与响应模型。
//!
//! 这是各原语子系统共用的最小内部接口。底座类型只允许出现在 `adapter` 里；这里的类型
//! 不接触 `gpui`，只持有主题快照引用与平台无关的度量换算。后续子系统（排版、布局、焦点、
//! 滚动、浮层等）在这里扩展节点类型与响应模型，而不是各自发明第二套上下文。

use gelv_token::{Color, Length, Token};

use crate::box_model::{Box as GelvBox, LaidOutBox, layout};
use crate::color::{self, Srgb};
use crate::geometry::{Point, Rect, Size};
pub(crate) use crate::metrics::PhysicalRect;
use crate::metrics::UiScale;
use crate::theme::Theme;
use crate::typography::{ResolvedTextStyle, RunKind, Text as GelvText, TextLayout};

/// 渲染阶段的只读上下文：主题、单一有效 UiScale、系统 DPI 与窗口逻辑视口。
///
/// 适配器在每帧构造它；绘制与几何换算都从这里取换算规则，避免各处自行乘缩放。
#[derive(Clone, Copy)]
pub(crate) struct RenderContext<'a> {
    theme: &'a Theme,
    ui_scale: UiScale,
    system_scale: f32,
    viewport_logical: Size,
}

impl<'a> RenderContext<'a> {
    /// 构造渲染上下文；`viewport_logical` 是窗口逻辑像素尺寸（已含系统 DPI 换算）。
    pub(crate) fn new(
        theme: &'a Theme,
        ui_scale: UiScale,
        system_scale: f32,
        viewport_logical: Size,
    ) -> Self {
        Self {
            theme,
            ui_scale,
            system_scale,
            viewport_logical,
        }
    }

    /// 当前主题（后续原语从这里取已准备快照；与 `LayoutContext` 共用同一份主题）。
    #[allow(dead_code)]
    pub(crate) fn theme(&self) -> &'a Theme {
        self.theme
    }

    /// 单一有效 UiScale（dp → 物理像素）。
    #[allow(dead_code)]
    pub(crate) fn ui_scale(&self) -> UiScale {
        self.ui_scale
    }

    /// 系统 DPI 缩放（GPUI 窗口的 `scale_factor()`）。
    #[allow(dead_code)]
    pub(crate) fn system_scale(&self) -> f32 {
        self.system_scale
    }

    /// 窗口逻辑视口尺寸（逻辑像素）。
    #[allow(dead_code)]
    pub(crate) fn viewport_logical(&self) -> Size {
        self.viewport_logical
    }

    /// 应用缩放：token dp → 窗口逻辑像素的倍数（`UiScale / 系统 DPI`）。
    pub(crate) fn app_scale(&self) -> f64 {
        self.ui_scale.app_scale_f64(self.system_scale)
    }

    /// 视口的有效 dp 尺寸：`窗口逻辑宽度 / 应用缩放`。布局断点比较也用它。
    pub(crate) fn viewport_dp(&self) -> Size {
        self.ui_scale
            .viewport_dp(self.viewport_logical, self.system_scale)
    }

    /// 经已预热快照解析颜色 token，返回绘制与合成用的 sRGB 值。
    ///
    /// 角色解析集中在 `color::resolve`：页面不接触这个值类型，绘制分支只用它做转换与混合。
    pub(crate) fn color(&self, token: Token<Color>) -> Srgb {
        color::resolve(self.theme.snapshot(), token)
    }

    /// 把阴影长度（dp）换算成 GPUI 窗口逻辑像素（不吸附物理像素）。
    ///
    /// 偏移、高斯标准差 σ 与 spread 都用这一条换算：`dp × 应用缩放`，GPUI 的 D3D11 路径再按
    /// 系统 DPI 还原到物理像素，即 `dp × UiScale.effective`；100%–200% 缩放下每次按逻辑单位重算。
    pub(crate) fn shadow_logical_px(&self, dp: f64) -> f32 {
        crate::elevation::shadow_logical_px(dp, self.app_scale())
    }

    /// 布局上下文（dp 视口 + 主题）；测量/排布阶段只读它，不读坐标。
    pub(crate) fn layout_context(&self) -> LayoutContext<'a> {
        LayoutContext::new(self.theme, self.viewport_dp())
    }

    /// 用当前上下文对场景求几何（dp）。
    pub(crate) fn layout(&self, scene: &GelvBox) -> LaidOutBox {
        layout(scene, &self.layout_context())
    }

    /// dp 换算成物理像素（未取整）。
    #[allow(dead_code)]
    pub(crate) fn physical_px(&self, dp: f64) -> f64 {
        self.ui_scale.physical_px(dp)
    }

    /// dp 换算成物理像素并取整到整数物理像素（`metrics::UiScale::snap_len` 的唯一入口）。
    pub(crate) fn physical_len(&self, dp: f64) -> i32 {
        self.ui_scale.snap_len(dp)
    }

    /// 配置了边框时的物理线宽：取整后至少 1 物理像素（`border.hairline` 是 1px 的保留语义）。
    pub(crate) fn border_px(&self, dp: f64) -> i32 {
        self.ui_scale.border_px(dp)
    }

    /// `border.hairline` 的物理像素：恒为 1，不是固定 dp。
    ///
    /// 当前 Box 公开 API 还没有 hairline 入口，先保留上下文入口供后续 Box 核心原语调用；
    /// 数值来自 `UiScale::hairline_px`，不依赖本上下文，因此一并放行 `unused_self`。
    #[allow(dead_code, clippy::unused_self)]
    pub(crate) fn hairline_px(&self) -> i32 {
        UiScale::hairline_px()
    }

    /// 圆角物理像素：先取整，再夹到 `min(宽, 高) / 2`（物理像素）。
    pub(crate) fn radius_px(&self, radius_dp: f64, box_width_px: i32, box_height_px: i32) -> i32 {
        self.ui_scale
            .radius_px(radius_dp, box_width_px, box_height_px)
    }

    /// 把 dp 矩形吸附到物理像素网格后得到设备像素矩形（整数）。
    ///
    /// 实现集中在 `metrics::UiScale::snap_rect`：`x`、`y`、右边缘、下边缘分别取整，再求宽高，
    /// 以避免逐边累加误差（见 theme-metrics.md §4.1）。
    pub(crate) fn physical_rect(&self, rect: Rect) -> PhysicalRect {
        self.ui_scale.snap_rect(rect)
    }

    /// 把物理像素值换算回 GPUI 窗口逻辑像素（绘图用）。
    pub(crate) fn physical_to_logical(&self, physical: i32) -> f32 {
        UiScale::to_logical(physical, self.system_scale)
    }
}

/// 布局阶段的只读上下文：主题快照与有效 dp 视口。
///
/// 测量不能读最终坐标、不能读兄弟位置、不能有副作用；这里只给主题取值与可用视口。
#[derive(Clone, Copy)]
pub(crate) struct LayoutContext<'a> {
    theme: &'a Theme,
    viewport_dp: Size,
}

impl<'a> LayoutContext<'a> {
    /// 构造布局上下文。
    pub(crate) fn new(theme: &'a Theme, viewport_dp: Size) -> Self {
        Self { theme, viewport_dp }
    }

    /// 当前主题（供测量/排布阶段读取已解析的值，例如在排布时解析 elevation 配对）。
    pub(crate) fn theme(&self) -> &'a Theme {
        self.theme
    }

    /// 视口的有效 dp 尺寸。
    pub(crate) fn viewport_dp(&self) -> Size {
        self.viewport_dp
    }

    /// 取长度 token 的 dp 值。
    pub(crate) fn length_dp(&self, token: Token<Length>) -> f64 {
        self.theme.snapshot().get(token).dp()
    }
}

/// 进入渲染树的元素节点。
///
/// 已有 Box 与 Text；后续 Image、Icon 等原语把分支加到这里，由 `adapter::paint` 对应补绘制，
/// 公共 API 不暴露这棵树。
#[derive(Clone, Debug)]
#[allow(dead_code)]
pub(crate) enum Node {
    /// 一个已排布好的 Box 子树。
    ///
    /// 用 `Box` 装箱：Box 核心加入测量/排布协议后 `LaidOutBox` 变大，避免整个枚举随最大变体变宽
    ///（`clippy::large_enum_variant`）；节点仍在渲染期一次性构造，装箱开销可忽略。
    Box(Box<LaidOutBox>),
    /// 一个文本节点（可重复塑形的数据；绘制分支在 `adapter::paint::paint_text`）。
    Text(TextNode),
}

#[allow(dead_code)]
impl Node {
    /// 从公开的 Box 场景建立节点（当前切片唯一的节点类型）。
    pub(crate) fn from_scene(scene: &GelvBox, render: &RenderContext<'_>) -> Self {
        Self::Box(Box::new(render.layout(scene)))
    }

    /// 把文本节点包成渲染树节点。
    pub(crate) fn from_text(node: TextNode) -> Self {
        Self::Text(node)
    }

    /// 取文本节点的数据；非文本节点返回 `None`。
    pub(crate) fn as_text(&self) -> Option<&TextNode> {
        match self {
            Self::Text(node) => Some(node),
            Self::Box(_) => None,
        }
    }
}

/// 文本 run 的显式塑形输入：主字体族名、字重与语义颜色 token。
///
/// 这里不做字体选择、回退链遍历或 emoji 呈现序列路由——那些是排版层（`typography`）的职责：
/// 它产出每行每段的 run 计划（哪一段用 `FontStack` 的哪个族、emoji 呈现序列标 `emoji: true`），
/// 适配层只按调用方显式给出的 family / weight / 字号塑形。`family` 必须是文本系统里真实存在
/// 的具体族名（例如 `FontStack` 里的 `Inter`、`Noto Sans SC`、`Twemoji Mozilla`），不能是
/// `sans-serif` 这类通用别名；打包字体只能作为主字体（DirectWrite 回退只查系统集合）。
#[derive(Clone, Debug)]
pub(crate) struct TextRunSpec {
    /// 该 run 的文本（UTF-8；不含换行符，换行由行计划拆好）。
    pub(crate) text: String,
    /// 显式主字体族名（来自主题 FontStack 的某一项）。
    pub(crate) family: String,
    /// 字重数值（1..=1000，如 400/500/600）。
    pub(crate) weight: u16,
    /// 语义颜色 token；塑形时按当前主题解析成实际颜色写入字形运行。
    pub(crate) color: Token<Color>,
    /// 是否是 emoji 呈现序列 run（由排版层路由到 `font.emoji` 后标记）。
    /// 为 `true` 时适配层强制以 400 字重塑形（M3 实测：DirectWrite 会对单字面彩色字体模拟加粗）。
    pub(crate) emoji: bool,
    /// 是否是省略号 run（排版层 `Ellipsis` 在行尾追加的 U+2026）；绘制与普通文字 run 相同。
    #[allow(dead_code)]
    pub(crate) ellipsis: bool,
    /// 是否由排版层判定为系统/通用族兜底（`MissingGlyph` 诊断）：为 `true` 时适配层不要求该族
    /// 已出现在文本系统中（交给 GPUI 的最后系统兜底解析）；`false` 时主字体族不可用会报错。
    pub(crate) fallback: bool,
}

/// 一行文本的 run 计划（显式行；断行由排版层负责，适配层不自动换行）。
#[derive(Clone, Debug)]
pub(crate) struct TextLineSpec {
    /// 这一行的 run，按从左到右顺序；文本不得含换行符。
    pub(crate) runs: Vec<TextRunSpec>,
    /// 对齐偏移（dp）：排版层按 `TextAlign` 相对参考宽度算好；适配层在行首 x 加上它。
    /// 低级夹具（未走排版层）传 0。
    pub(crate) offset_x: f64,
    /// 行基线相对行盒顶部的距离（dp）；`Some` 时适配层把各簇基线对齐到它（排版层已按最大
    /// ascent/descent + strut 算好），`None` 时由适配层按 GPUI 行度量推导（低级夹具兼容）。
    pub(crate) baseline: Option<f64>,
}

/// 一次文本塑形的平台无关请求（行计划 + 字号 + 行高，单位 dp）。
///
/// 由排版层产出、交给 `adapter::text::TextShaper::shape` 塑形；适配层不负责断行、字体回退
/// 与 emoji 路由。塑形结果里的宽/高/首行基线都换算回 dp。
#[derive(Clone, Debug)]
pub(crate) struct ShapeRequest {
    /// 显式行列表（每行的 run 已经由排版层按脚本/emoji 分段选好主字体）。
    pub(crate) lines: Vec<TextLineSpec>,
    /// 字号（dp，主题 TextStyle 的 font_size 经排版层换算后的值）。
    pub(crate) font_size: f64,
    /// 行高（dp，主题 TextStyle 的 line_height）。
    pub(crate) line_height: f64,
    /// 每簇字距（dp，可负）：排版核心按簇把 tracking 加到推进宽度；适配层逐簇推进，
    /// 使测量宽度与绘制字形位置保持一致（GPUI `TextRun` 没有 tracking 字段）。
    pub(crate) tracking: f64,
}

/// 文本节点：可重复塑形的数据（[`ShapeRequest`]）+ 在窗口坐标系中的位置与可选矩形裁剪。
///
/// 节点不缓存 GPUI 塑形结果：每次渲染由适配器用当前窗口文本系统重新塑形（窗口/字体/主题变化
/// 后自然生效），绘制时用同一份 `RenderContext` 取色与换算缩放。
#[derive(Clone, Debug)]
pub(crate) struct TextNode {
    /// 塑形请求（行/run 计划、字号、行高）。
    pub(crate) request: ShapeRequest,
    /// 首行行盒左上角（dp，窗口坐标；与 Box 同一坐标体系）。
    pub(crate) origin: Point,
    /// 本节点的矩形裁剪（dp，窗口坐标）；`None` 表示不裁剪。
    pub(crate) clip: Option<Rect>,
}

impl TextNode {
    /// 构造文本节点。
    pub(crate) fn new(request: ShapeRequest, origin: Point, clip: Option<Rect>) -> Self {
        Self {
            request,
            origin,
            clip,
        }
    }

    /// 从排版层的 [`TextLayout`] 构造节点：每行、每个 run 映射成显式行计划，携带对齐偏移
    /// `offset_x`、行基线、每簇 `tracking`、emoji 标记与省略号 run，颜色取排版风格解析出的语义
    /// token（`style.color_token` = tone 映射的 `color.text.*`）。空文本得到 0 行计划（不绘制）。
    pub(crate) fn from_layout(
        layout: &TextLayout,
        style: &ResolvedTextStyle,
        origin: Point,
        clip: Option<Rect>,
    ) -> Self {
        let lines = layout
            .lines
            .iter()
            .map(|line| TextLineSpec {
                runs: line
                    .runs
                    .iter()
                    .map(|run| TextRunSpec {
                        text: run.text.clone(),
                        family: run.family.clone(),
                        weight: run.weight,
                        color: style.color_token,
                        emoji: run.kind == RunKind::Emoji,
                        ellipsis: run.ellipsis,
                        fallback: run.fallback,
                    })
                    .collect(),
                offset_x: line.offset_x,
                baseline: Some(line.baseline),
            })
            .collect();
        Self {
            request: ShapeRequest {
                lines,
                font_size: style.font_size,
                line_height: style.line_height,
                tracking: style.tracking,
            },
            origin,
            clip,
        }
    }
}

/// 一次由公开 `Text` 原语驱动的文本场景（测试与后续运行时使用）：若干文本项按给定 dp 原点绘制。
#[derive(Clone, Debug)]
pub(crate) struct TextScene {
    /// 文本项（按绘制顺序；每项是独立的 `Node::Text`）。
    pub(crate) items: Vec<TextSceneItem>,
}

/// 场景里的一个文本项：公开 `Text` + 首行行盒左上角（dp，窗口坐标）+ 可用宽度 + 可选矩形裁剪。
///
/// `max_width` 为 `None` 时不按宽度换行、对齐参考宽度取最宽行；`Some(w)` 时用于按宽度换行与对齐参考
/// （与 [`Text::layout`](crate::typography::Text::layout) 的 `max_width` 参数一致）。
#[derive(Clone, Debug)]
pub(crate) struct TextSceneItem {
    /// 公开 `Text` 原语（语义构造器 + tone/align/wrap/max_lines/overflow）。
    pub(crate) text: GelvText,
    /// 首行行盒左上角（dp，窗口坐标；与 Box 同一坐标体系）。
    pub(crate) origin: Point,
    /// 可用宽度（dp）；`None` 表示不按宽度换行。
    pub(crate) max_width: Option<f64>,
    /// 本项的矩形裁剪（dp，窗口坐标）；`None` 表示不裁剪。
    pub(crate) clip: Option<Rect>,
}

/// 交互响应模型的最小占位：焦点/指针子系统接入时在这里补全。
///
/// 响应只在内核层流转，不进入公共 API；保留类型位置是为了让后续子系统有统一挂点，
/// 而不是各自定义一套响应结构。
#[derive(Clone, Copy, Debug, Default)]
#[allow(dead_code)]
pub(crate) struct Response {
    /// 该节点当前是否持有焦点（焦点子系统接入后填充）。
    pub(crate) focused: bool,
}
