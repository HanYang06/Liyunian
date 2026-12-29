//! 图像节点绘制脚本（ImagePaintItem / ImageRunStep / run_image_script / build_image_scene）。
#[allow(clippy::wildcard_imports)]
use super::*;

use gelv_token::{Length, Token};

use crate::UiError;
use crate::box_model::Box as GelvBox;
use crate::geometry::{Point, Rect, Size};
use crate::image::{
    ImageFit, ImageFormat, ImageNode, ImageScene, ImageSceneItem, ImageSource, ImageState,
    PixelSize,
};
use crate::metrics::UiScale;
use crate::theme::Theme;

use super::render_cases::PixelRect;

// ---------- 图像节点绘制脚本（真实窗口；只经 crate 私有的图像适配层入口） ----------

/// 图像绘制脚本的一项：来源 + 适合模式 + 圆角 token + 绝对 dp 盒子 + 可选祖先裁剪。
///
/// 测试夹具（不是公共样式入口）：来源为 None 表示 Empty（保留盒子、不画占位）；宽高缺省时由
/// 来源声明逻辑尺寸或已缓存元数据给出固有尺寸。装饰性默认开启；信息性图像设置
/// `decorative = false` 与 `alt = Some(...)`。
#[derive(Clone, Debug)]
pub struct ImagePaintItem {
    /// 来源；None 表示 Empty。
    pub source: Option<ImageSource>,
    /// 适合模式（默认 Cover）。
    pub fit: ImageFit,
    /// 圆角 token；None 表示直角。
    pub radius: Option<Token<Length>>,
    /// 盒子左上角（dp，窗口坐标）。
    pub origin: Point,
    /// 显式宽（dp）；None 由固有逻辑尺寸决定。
    pub width: Option<f64>,
    /// 显式高（dp）；None 由固有逻辑尺寸决定。
    pub height: Option<f64>,
    /// 祖先裁剪矩形（dp，窗口坐标）；None 不裁剪。
    pub clip: Option<Rect>,
    /// 显式装饰性（默认 true）；与 alt 二选一。
    pub decorative: bool,
    /// 信息性 alt（非空）。
    pub alt: Option<String>,
}

impl ImagePaintItem {
    /// 以来源与原点构造：默认 Cover、无圆角、无显式尺寸、无裁剪、装饰性。
    #[must_use]
    pub fn new(source: ImageSource, origin: Point) -> Self {
        Self {
            source: Some(source),
            fit: ImageFit::Cover,
            radius: None,
            origin,
            width: None,
            height: None,
            clip: None,
            decorative: true,
            alt: None,
        }
    }

    /// 以空来源与显式盒子构造 Empty 项（保留盒子，不画占位）。
    #[must_use]
    pub fn empty(origin: Point, width: f64, height: f64) -> Self {
        Self {
            source: None,
            fit: ImageFit::Cover,
            radius: None,
            origin,
            width: Some(width),
            height: Some(height),
            clip: None,
            decorative: true,
            alt: None,
        }
    }
}

/// 图像绘制脚本的一步（一个真实窗口依次执行）。
///
/// Show 携带 Box 场景与图像项（最大的变体）；测试脚本步骤数量少、一次性构造，不做装箱。
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug)]
pub enum ImageRunStep {
    /// 设置主题与有效 UiScale（不改变图像项；之后切换主题可验证占位随主题变、图像像素不变）。
    Theme {
        /// 已预热主题。
        theme: Theme,
        /// 有效 UiScale。
        ui_scale: UiScale,
    },
    /// 设置背景 Box 场景与图像项：按索引对账挂载/卸载/来源切换（保留既有项运行时状态与缓存）。
    Show {
        /// 背景/周边 Box 场景（先于图像绘制）。
        scene: GelvBox,
        /// 图像项（按顺序；Show 之前必须已用 Theme 设置主题与 UiScale）。
        items: Vec<ImagePaintItem>,
    },
    /// 等待场景内全部图像项离开 Loading（Loaded/Error/Empty；超时返回 UiError）。
    WaitSettled,
    /// 只等下一帧渲染（配合 CloseGate 捕获 Loading 占位）。
    NextFrame,
    /// 关闭解码闸门：之后进入解码/栅格化的任务停在闸门前（用于稳定的 Loading 帧）。
    CloseGate,
    /// 释放解码闸门：放行被挡住的解码任务。
    ReleaseGate,
    /// 清空运行时内存缓存（显示中的条目保留固定）。
    ClearCache,
    /// 等一帧后截图并读回图像项状态、盒子/内容矩形与纹理/缓存统计。
    Capture(String),
}

/// 截图读回的一项（图像项状态 + 物理像素几何 + 像素/格式元数据）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ImageItemReport {
    /// 当前状态（Empty/Loading/Loaded/Error）。
    pub state: ImageState,
    /// 吸附到物理像素网格后的盒子（border box）。
    pub border_box: PixelRect,
    /// Loaded 时 fit_image 求出的内容矩形（物理像素，Cover 可超出盒子）；其它状态为 None。
    pub content_box: Option<PixelRect>,
    /// Loaded 时的位图像素尺寸。
    pub pixel_size: Option<PixelSize>,
    /// Loaded 时的格式。
    pub format: Option<ImageFormat>,
    /// 本次挂载/切换来源后是否曾观察到 Loading（缓存命中应为 false）。
    pub ever_loading: bool,
}

/// 一次 Capture 的读回：截图 + 每项报告 + 纹理/缓存计数。
#[derive(Clone, Debug)]
pub struct ImageRenderCapture {
    /// 截图名称。
    pub name: String,
    /// 主题 profile 名。
    pub profile: String,
    /// 有效 UiScale。
    pub ui_scale: UiScale,
    /// 窗口截图（物理像素）。
    pub image: CapturedImage,
    /// 每个图像项的报告（顺序与 Show 的 items 一致）。
    pub items: Vec<ImageItemReport>,
    /// 当前纹理缓存条目数（卸载/切源后旧纹理释放）。
    pub texture_count: usize,
    /// 累计纹理上传次数（每次新建 RenderImage 计一次）。
    pub upload_count: u64,
    /// 运行时已解码缓存条目数。
    pub runtime_cache_entries: usize,
    /// 运行时已解码缓存字节数。
    pub runtime_cache_bytes: usize,
}

/// 图像绘制脚本会话的结果。
#[derive(Clone, Debug)]
pub struct ImageRenderSession {
    /// 系统 DPI 缩放。
    pub system_scale: f32,
    /// 窗口逻辑视口。
    pub viewport_logical: Size,
    /// 进程内起点到首个 on_next_frame 回调的毫秒数。
    pub first_frame_ms: f64,
    /// 按顺序的截图读回。
    pub captures: Vec<ImageRenderCapture>,
}

/// 在真实窗口运行图像绘制脚本（一次应用运行，按步骤装配/等待/闸门/截图）。
///
/// # Errors
///
/// 字体/窗口/渲染失败、Show 前未设置 Theme、盒子无法确定、等待加载或落定超时、读取截图失败时
/// 返回 [`UiError`]。
pub fn run_image_script(steps: Vec<ImageRunStep>) -> Result<ImageRenderSession, UiError> {
    crate::adapter::image_test_support::run_image_script(steps)
}

/// 把公开测试夹具项转换成 crate 内的图像场景（供适配层脚本使用）。
pub(crate) fn build_image_scene(items: &[ImagePaintItem]) -> Result<ImageScene, UiError> {
    let mut scene_items = Vec::with_capacity(items.len());
    for item in items {
        if !item.decorative && item.alt.as_deref().is_none_or(|alt| alt.trim().is_empty()) {
            return Err(UiError::new(
                "ImagePaintItem 必须提供非空 alt 或显式声明为装饰性",
            ));
        }
        let mut node: ImageNode<()> = match &item.source {
            Some(source) => ImageNode::new(source.clone()),
            None => ImageNode::empty(),
        };
        node.fit = item.fit;
        node.radius = item.radius;
        node.width = item.width;
        node.height = item.height;
        if item.decorative {
            node.decorative = true;
            node.alt = None;
        } else {
            node.decorative = false;
            node.alt.clone_from(&item.alt);
        }
        scene_items.push(ImageSceneItem {
            node,
            origin: item.origin,
            clip: item.clip,
        });
    }
    Ok(ImageScene { items: scene_items })
}
