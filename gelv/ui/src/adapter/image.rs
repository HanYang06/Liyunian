//! 图像节点的适配层绘制（crate 私有）：每窗口图像阶段、纹理上传/缓存与占位绘制。
//!
//! 分工：平台无关的 ImageNode/ImageMount/ImageScene 与 ImageRuntime 在 crate::image；这里把
//! ImageRuntime 读回的直通 alpha sRGB RGBA8 位图转换成 GPUI RenderImage 并交给窗口绘制，同时管理
//! 每窗口的图像阶段（运行时 + 按索引对账的挂载项 + 纹理缓存）。GPUI 类型只出现在本文件与根视图。
//!
//! 纹理通道：GPUI RenderImage 期望直通（非预乘）BGRA 字节（gpui 的 decode_static_image 与
//! svg_renderer 在 RGBA 解码后只交换 R/B，不在 CPU 预乘）；本层把 ImageBitmap 的直通 RGBA8
//! 逐像素交换 R/B 得到直通 BGRA，alpha 保持不变，sRGB source-over 混合由 GPUI 的 D3D11 路径
//! （B8G8R8A8_UNORM + SRC_ALPHA/INV_SRC_ALPHA）完成，与 color-surfaces §2 一致。
//!
//! 绘制：Loaded 用 fit_image 求内容矩形（Cover 可超出盒子，由 paint_image 的 bounds 交集裁剪到
//! border box 并应用圆角；Contain/Original 在盒子内居中，Original 不放大）；圆角半径来自
//! radius token，经 RenderContext::radius_px 取整并夹到半边长后交给圆角。Loading 画
//! color.bg.subtle 的中性占位表面（无边框、无动画）；Error 在同一表面外加 1dp
//! color.danger.default 边框（错误图标与“无法加载图片”短文案由 M5 Image 组件/语义层叠加，本
//! 切片只保证语义表面与盒子不变）；Empty 不画任何内容。祖先裁剪由 ImageSceneItem 的可选 clip
//! 矩形映射为与 Box/文本相同的 overflow_hidden 容器（物理像素吸附）。

use std::collections::{HashMap, HashSet};
use std::sync::Arc;

use gpui::{
    AnyElement, Bounds, Corners, Div, IntoElement, ParentElement as _, RenderImage, Styled as _,
    canvas, div, point, px, size,
};

use gelv_token::{Length, Token};

use crate::UiError;
use crate::contract::{PhysicalRect, RenderContext};
use crate::geometry::{Point, Rect, Size};
use crate::icons::Icon;
use crate::image::{
    ImageBitmap, ImageIntrinsicKey, ImageMetadata, ImageMount, ImageNode, ImageRequestOptions,
    ImageRuntime, ImageRuntimeConfig, ImageScene, ImageSource, ImageState, fit_image,
    image_intrinsic_key,
};
use crate::tokens;

use super::paint::to_hsla;

#[cfg(feature = "test-support")]
use crate::image::ImageDecodeGate;

/// 纹理缓存键：来源身份 + 变体内容哈希 + 元数据密度 + 目标像素尺寸。
///
/// 相同键的位图内容与目标像素一致，可跨帧/跨项复用同一份 GPUI RenderImage；来源切换或卸载后
/// 不再被任何当前项引用，随即从缓存移除并释放。
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct TextureKey {
    id: String,
    version: u64,
    content_hash: u64,
    density_bits: u32,
    pixel_width: u32,
    pixel_height: u32,
}

/// 由来源与元数据构造纹理键。
fn texture_key(source: &ImageSource, metadata: ImageMetadata) -> TextureKey {
    let pixel_size = metadata.pixel_size();
    TextureKey {
        id: source.id().to_owned(),
        version: source.version(),
        content_hash: source.content_hash(),
        density_bits: metadata.density().to_bits(),
        pixel_width: pixel_size.width(),
        pixel_height: pixel_size.height(),
    }
}

/// 把直通 alpha 的 sRGB RGBA8 位图上传为 GPUI 的直通 BGRA RenderImage（单帧、不预乘）。
fn render_image_from_bitmap(bitmap: &ImageBitmap) -> Result<Arc<RenderImage>, UiError> {
    let size = bitmap.pixel_size();
    let mut bgra = bitmap.rgba8().to_vec();
    for pixel in bgra.chunks_mut(4) {
        pixel.swap(0, 2);
    }
    let buffer = ::image::RgbaImage::from_raw(size.width(), size.height(), bgra)
        .ok_or_else(|| UiError::new("Image 纹理缓冲长度与像素尺寸不一致"))?;
    Ok(Arc::new(RenderImage::new(vec![::image::Frame::new(
        buffer,
    )])))
}

/// 一个已挂载的图像项：运行时句柄 + 当前节点属性 + 盒子几何与状态历史。
struct StageItem<M: Clone + 'static> {
    /// 稳定身份键（独立根为 `root`，图像脚本为 `scene:{index}`，布局叶为元素身份路径如 `/0/c`）。
    key: String,
    mount: ImageMount<M>,
    node: ImageNode<M>,
    origin: Point,
    clip: Option<Rect>,
    box_size: Size,
    /// 挂载/切换来源后是否曾观察到 Loading（缓存命中应保持 false）。
    ever_loading: bool,
}

/// 一次截图读回的一项（不含 GPUI 类型，供 test-support 转成公开报告）。
#[cfg_attr(not(feature = "test-support"), allow(dead_code))]
#[derive(Clone, Copy)]
pub(crate) struct ImageItemCapture {
    pub(crate) state: ImageState,
    pub(crate) border_box: PhysicalRect,
    pub(crate) content_box: Option<PhysicalRect>,
    pub(crate) pixel_size: Option<crate::image::PixelSize>,
    pub(crate) format: Option<crate::image::ImageFormat>,
    pub(crate) ever_loading: bool,
}

/// 一次截图读回（图像项 + 纹理/运行时统计）。
#[cfg_attr(not(feature = "test-support"), allow(dead_code))]
pub(crate) struct ImageStageCapture {
    pub(crate) items: Vec<ImageItemCapture>,
    pub(crate) texture_count: usize,
    pub(crate) upload_count: u64,
    pub(crate) runtime_cache_entries: usize,
    pub(crate) runtime_cache_bytes: usize,
}

/// 一次对账输入：稳定身份键 + 节点 + 几何；`box_size` 为 None 时按 `resolve_box`（含缓存元数据）解析，
/// 布局叶由运行时布局直接给出最终 border box（与布局测量一致）。
struct StageInput<M: Clone + 'static> {
    key: String,
    node: ImageNode<M>,
    origin: Point,
    clip: Option<Rect>,
    box_size: Option<Size>,
}

/// 每窗口图像阶段（泛型消息 M）：一个 ImageRuntime、按身份键对账的挂载项、纹理缓存与事件消息队列。
///
/// 视图重建（show/show_root/show_layout）时按身份键保留已有挂载并 sync 来源/选项/回调，消失的键
/// unmount 并释放纹理，新键挂载。宿主或测试驱动在每帧 render 调用 poll（应用后台完成、刷新状态
/// 快照、把 ImageMount::take_event 映射出的 on_load/on_error 消息收集进队列），再 drain_messages 投递、
/// 再 paint。UiRoot 图像脚本使用 ImageStage<()>（无消息）；ViewHost 运行时根与布局叶共用 ImageStage<M>。
///
/// 已加载来源的固有逻辑尺寸记在 `intrinsics`（窗口生命期内保留，随 `clear` 保留）：运行时降低尚未
/// 挂载的布局图像叶时从这里取缓存元数据，未命中再退回 `ImageSource::logical_size()`。
pub(crate) struct ImageStage<M: Clone + 'static> {
    runtime: ImageRuntime,
    items: Vec<StageItem<M>>,
    textures: HashMap<TextureKey, Arc<RenderImage>>,
    uploads: u64,
    messages: Vec<M>,
    intrinsics: HashMap<ImageIntrinsicKey, Size>,
}

impl<M: Clone + 'static> ImageStage<M> {
    /// 用默认运行时配置创建空阶段。
    ///
    /// 仅 test-support：若进程级运行时闸门已由 set_runtime_image_decode_gate 安装，则以它创建
    /// 运行时（供 ViewHost 真实窗口测试确定性捕获 Loading 占位）；否则普通运行时。
    pub(crate) fn new(config: ImageRuntimeConfig) -> Result<Self, UiError> {
        #[cfg(feature = "test-support")]
        let runtime = match crate::image::runtime_image_decode_gate() {
            Some(gate) => ImageRuntime::with_test_gate(config, gate)?,
            None => ImageRuntime::with_config(config)?,
        };
        #[cfg(not(feature = "test-support"))]
        let runtime = ImageRuntime::with_config(config)?;
        Ok(Self {
            runtime,
            items: Vec::new(),
            textures: HashMap::new(),
            uploads: 0,
            messages: Vec::new(),
            intrinsics: HashMap::new(),
        })
    }

    /// 测试支持：创建带可控解码闸门的阶段（真实窗口脚本用 CloseGate/ReleaseGate 捕获 Loading 占位）。
    #[cfg(feature = "test-support")]
    pub(crate) fn with_test_gate(
        config: ImageRuntimeConfig,
        gate: ImageDecodeGate,
    ) -> Result<Self, UiError> {
        Ok(Self {
            runtime: ImageRuntime::with_test_gate(config, gate)?,
            items: Vec::new(),
            textures: HashMap::new(),
            uploads: 0,
            messages: Vec::new(),
            intrinsics: HashMap::new(),
        })
    }

    /// 安装解码完成唤醒回调（后台 worker 完成后触发，用于请求下一帧；不忙轮询）。
    pub(crate) fn set_wake(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        self.runtime.set_wake(wake);
    }

    /// 运行时根节点：单个 Image 节点（身份键 `root`）挂在给定原点/祖先裁剪处；盒子由
    /// `ImageNode::resolve_box` 按显式 dp/固有逻辑尺寸解析（`ImageView` 的 SizeRule 已由调用方换算为 dp）。
    pub(crate) fn show_root(
        &mut self,
        node: ImageNode<M>,
        origin: Point,
        clip: Option<Rect>,
        density: f32,
    ) -> Result<(), UiError> {
        self.reconcile(
            vec![StageInput {
                key: "root".to_owned(),
                node,
                origin,
                clip,
                box_size: None,
            }],
            density,
        )
    }

    /// 布局内图像叶：每项由运行时布局给出身份键与最终 border box（dp）与有效裁剪；盒子不再由
    /// `resolve_box` 推导（与布局测量同一结果），像素与加载状态不改变盒子。
    pub(crate) fn show_layout(
        &mut self,
        items: &[crate::runtime::FrameImageItem<M>],
        density: f32,
    ) -> Result<(), UiError> {
        let inputs = items
            .iter()
            .map(|item| StageInput {
                key: item.key.clone(),
                node: item.node.clone(),
                origin: item.border_box.origin,
                clip: item.clip,
                box_size: Some(item.border_box.size),
            })
            .collect();
        self.reconcile(inputs, density)
    }

    /// 先解析全部项的盒子（任何一项失败则不改动已挂载状态），再按身份键对账挂载、
    /// 来源切换、卸载与纹理清理。density 由当前有效 UiScale 给出（100% = 1.0、200% = 2.0）。
    fn reconcile(&mut self, items: Vec<StageInput<M>>, density: f32) -> Result<(), UiError> {
        let options = ImageRequestOptions::new().with_density(density)?;
        let mut staged: Vec<StageInput<M>> = Vec::with_capacity(items.len());
        for mut input in items {
            if input.box_size.is_none() {
                let cached = input
                    .node
                    .source
                    .as_ref()
                    .and_then(|source| self.runtime.cached_metadata(source, options));
                input.box_size = Some(input.node.resolve_box(cached)?);
            }
            staged.push(input);
        }
        {
            let runtime = &mut self.runtime;
            let existing: Vec<Option<StageItem<M>>> = std::mem::take(&mut self.items)
                .into_iter()
                .map(Some)
                .collect();
            let mut recycled = existing;
            let mut next: Vec<StageItem<M>> = Vec::with_capacity(staged.len());
            for input in staged {
                let StageInput {
                    key,
                    node,
                    origin,
                    clip,
                    box_size,
                } = input;
                let box_size = box_size.expect("盒子已在上面解析");
                let position = recycled
                    .iter()
                    .position(|slot| slot.as_ref().is_some_and(|item| item.key == key));
                if let Some(position) = position {
                    if let Some(mut item) = recycled[position].take() {
                        item.mount.sync(runtime, &node, options);
                        item.node = node;
                        item.origin = origin;
                        item.clip = clip;
                        item.box_size = box_size;
                        if item.mount.state() == ImageState::Loading {
                            item.ever_loading = true;
                        }
                        next.push(item);
                    }
                } else {
                    let mount = ImageMount::mount(runtime, &node, options);
                    let ever_loading = mount.state() == ImageState::Loading;
                    next.push(StageItem {
                        key,
                        mount,
                        node,
                        origin,
                        clip,
                        box_size,
                        ever_loading,
                    });
                }
            }
            for leftover in recycled.into_iter().flatten() {
                leftover.mount.unmount(runtime);
            }
            self.items = next;
        }
        self.record_intrinsics();
        self.prune_textures();
        Ok(())
    }

    /// 把当前项已加载来源的固有逻辑尺寸记进 `intrinsics`（窗口生命期内保留，供布局 lowering 取缓存元数据）。
    fn record_intrinsics(&mut self) {
        for item in &self.items {
            let Some(handle) = item.mount.handle() else {
                continue;
            };
            let Some(metadata) = self.runtime.metadata(handle) else {
                continue;
            };
            if let Some(source) = item.mount.source() {
                self.intrinsics
                    .insert(image_intrinsic_key(source), metadata.logical_size());
            }
        }
    }

    /// 已记录的来源固有逻辑尺寸（来源 → 逻辑 dp 尺寸）；供运行时布局 lowering 查缓存元数据。
    pub(crate) fn intrinsics(&self) -> &HashMap<ImageIntrinsicKey, Size> {
        &self.intrinsics
    }

    /// 清空全部图像项：卸载句柄（取消请求、释放缓存固定）、丢弃未取走的消息并释放纹理缓存。
    /// 已加载来源的固有尺寸记录（`intrinsics`）保留到窗口结束，等同运行时已解码缓存的保留规则。
    pub(crate) fn clear(&mut self) {
        while let Some(item) = self.items.pop() {
            item.mount.unmount(&mut self.runtime);
        }
        self.textures.clear();
        self.messages.clear();
    }

    /// 每帧开头调用：排空后台完成、刷新状态快照与 ever_loading，把事件映射为消息并清理纹理。
    pub(crate) fn poll(&mut self) {
        self.runtime.poll();
        {
            let runtime = &mut self.runtime;
            for item in &mut self.items {
                item.mount.refresh_state(runtime);
                if item.mount.state() == ImageState::Loading {
                    item.ever_loading = true;
                }
            }
            for item in &mut self.items {
                if let Some(message) = item.mount.take_event(runtime) {
                    self.messages.push(message);
                }
            }
        }
        self.record_intrinsics();
        self.prune_textures();
    }

    /// 取走 poll 收集到的 on_load/on_error 消息（宿主投递到消息队列；空回调槽位不产生消息）。
    pub(crate) fn drain_messages(&mut self) -> Vec<M> {
        std::mem::take(&mut self.messages)
    }

    /// Error 状态图像项的身份键（根图像键为 `root`；布局内叶为元素身份路径）：运行时据此把失败图像的
    /// 语义节点描述为「无法加载图片」。
    pub(crate) fn failed_keys(&self) -> Vec<String> {
        self.items
            .iter()
            .filter(|item| item.mount.state() == ImageState::Error)
            .map(|item| item.key.clone())
            .collect()
    }

    /// Error 状态图像项的窗口几何（dp）：border box 与有效裁剪（供错误占位图标/文案绘制）。
    pub(crate) fn error_items(&self) -> Vec<ImageErrorItem> {
        self.items
            .iter()
            .filter(|item| item.mount.state() == ImageState::Error)
            .map(|item| ImageErrorItem {
                key: item.key.clone(),
                rect: Rect::new(
                    item.origin.x,
                    item.origin.y,
                    item.box_size.width,
                    item.box_size.height,
                ),
                clip: item.clip,
            })
            .collect()
    }

    /// 清理不再被任何当前 Loaded 项引用的纹理（卸载/来源切换/加载中旧图不保留）。
    fn prune_textures(&mut self) {
        let live: HashSet<TextureKey> = {
            let runtime = &self.runtime;
            self.items
                .iter()
                .filter_map(|item| current_texture_key(item, runtime))
                .collect()
        };
        self.textures.retain(|key, _| live.contains(key));
    }

    /// 场景内全部项是否已离开 Loading（Empty/Loaded/Error）。
    pub(crate) fn all_settled(&self) -> bool {
        self.items
            .iter()
            .all(|item| item.mount.state() != ImageState::Loading)
    }

    /// 清空运行时内存缓存（显示中的条目保留固定），返回移除条目数。
    pub(crate) fn clear_cache(&mut self) -> usize {
        self.runtime.clear_cache()
    }

    /// 读取截图/几何读回信息（不修改任何状态）。
    pub(crate) fn capture_info(&self, render: &RenderContext<'_>) -> ImageStageCapture {
        let items = self
            .items
            .iter()
            .map(|item| {
                let handle = item.mount.handle();
                let metadata = handle.and_then(|handle| self.runtime.metadata(handle));
                let border_box = render.physical_rect(Rect::new(
                    item.origin.x,
                    item.origin.y,
                    item.box_size.width,
                    item.box_size.height,
                ));
                let content_box = if item.mount.state() == ImageState::Loaded {
                    metadata
                        .and_then(|metadata| {
                            fit_image(item.node.fit, item.box_size, metadata.logical_size()).ok()
                        })
                        .map(|content| {
                            render.physical_rect(Rect::new(
                                item.origin.x + content.origin.x,
                                item.origin.y + content.origin.y,
                                content.size.width,
                                content.size.height,
                            ))
                        })
                } else {
                    None
                };
                ImageItemCapture {
                    state: item.mount.state(),
                    border_box,
                    content_box,
                    pixel_size: metadata.map(ImageMetadata::pixel_size),
                    format: metadata.and_then(ImageMetadata::format),
                    ever_loading: item.ever_loading,
                }
            })
            .collect();
        ImageStageCapture {
            items,
            texture_count: self.textures.len(),
            upload_count: self.uploads,
            runtime_cache_entries: self.runtime.cache_entry_count(),
            runtime_cache_bytes: self.runtime.cache_bytes(),
        }
    }

    /// 绘制全部图像项：返回按项顺序的绝对定位元素（Empty 不产生元素，但保留索引占位语义）。
    ///
    /// 单函数内按项依次处理 Empty/Loading/Error/Loaded 与可选祖先裁剪，状态分支共用同一份盒子/圆角
    /// 换算；拆分会把几何换算复制多次，整体放行 too_many_lines。
    pub(crate) fn paint(&mut self, render: &RenderContext<'_>) -> Result<Vec<AnyElement>, UiError> {
        self.paint_filtered(render, |_| true)
    }

    /// 绘制满足 `select(身份键)` 的子集图像项：基础树与浮层内容树共用同一阶段（同一身份键对账/解码/缓存），
    /// 但按各自层序分别绘制（基础场景绘制非 overlay 前缀项；浮层内容按自身键集合在其层序里绘制）。
    #[allow(clippy::too_many_lines)]
    pub(crate) fn paint_filtered(
        &mut self,
        render: &RenderContext<'_>,
        select: impl Fn(&str) -> bool,
    ) -> Result<Vec<AnyElement>, UiError> {
        let mut elements = Vec::with_capacity(self.items.len());
        let app_scale = render.app_scale();
        let runtime = &self.runtime;
        let textures = &mut self.textures;
        let uploads = &mut self.uploads;
        for item in &self.items {
            if !select(&item.key) {
                continue;
            }
            let box_rect = render.physical_rect(Rect::new(
                item.origin.x,
                item.origin.y,
                item.box_size.width,
                item.box_size.height,
            ));
            let window_left = render.physical_to_logical(box_rect.x);
            let window_top = render.physical_to_logical(box_rect.y);
            let box_width = render.physical_to_logical(box_rect.width);
            let box_height = render.physical_to_logical(box_rect.height);
            let radius_logical = item.node.radius.map_or(0.0, |token| {
                let radius_dp = render.layout_context().length_dp(token);
                let radius_px = render.radius_px(radius_dp, box_rect.width, box_rect.height);
                render.physical_to_logical(radius_px)
            });
            // 祖先裁剪：裁剪容器定位在 clip 矩形；元素坐标改为相对裁剪容器原点。
            let (left, top, clip_wrapper) = match item.clip {
                Some(clip) => {
                    let clip_px = render.physical_rect(clip);
                    let clip_left = render.physical_to_logical(clip_px.x);
                    let clip_top = render.physical_to_logical(clip_px.y);
                    (
                        window_left - clip_left,
                        window_top - clip_top,
                        Some((
                            clip_left,
                            clip_top,
                            render.physical_to_logical(clip_px.width),
                            render.physical_to_logical(clip_px.height),
                        )),
                    )
                }
                None => (window_left, window_top, None),
            };
            let state = item.mount.state();
            let element: AnyElement = match state {
                ImageState::Empty => continue,
                ImageState::Loading | ImageState::Error => placeholder(
                    render,
                    state,
                    left,
                    top,
                    box_width,
                    box_height,
                    radius_logical,
                )
                .into_any_element(),
                ImageState::Loaded => {
                    let Some(handle) = item.mount.handle() else {
                        continue;
                    };
                    let Some(bitmap) = runtime.bitmap(handle) else {
                        continue;
                    };
                    let Some(metadata) = runtime.metadata(handle) else {
                        continue;
                    };
                    let Some(source) = item.mount.source() else {
                        continue;
                    };
                    let key = texture_key(source, metadata);
                    let image = if let Some(cached) = textures.get(&key) {
                        Arc::clone(cached)
                    } else {
                        let created = render_image_from_bitmap(&bitmap)?;
                        textures.insert(key, Arc::clone(&created));
                        *uploads += 1;
                        created
                    };
                    let content = fit_image(item.node.fit, item.box_size, metadata.logical_size())?;
                    let rel_left = (content.origin.x * app_scale) as f32;
                    let rel_top = (content.origin.y * app_scale) as f32;
                    let rel_width = (content.size.width * app_scale) as f32;
                    let rel_height = (content.size.height * app_scale) as f32;
                    let corners = Corners::all(px(radius_logical));
                    let image_for_paint = Arc::clone(&image);
                    canvas(
                        |_, _, _| {},
                        move |bounds, (), window, _cx| {
                            let image_bounds = Bounds {
                                origin: point(
                                    bounds.origin.x + px(rel_left),
                                    bounds.origin.y + px(rel_top),
                                ),
                                size: size(px(rel_width), px(rel_height)),
                            };
                            let _ = window.paint_image(
                                bounds,
                                image_bounds,
                                corners,
                                Arc::clone(&image_for_paint),
                                0,
                                false,
                            );
                        },
                    )
                    .absolute()
                    .left(px(left))
                    .top(px(top))
                    .w(px(box_width))
                    .h(px(box_height))
                    .into_any_element()
                }
            };
            let element = match clip_wrapper {
                Some((clip_left, clip_top, clip_width, clip_height)) => div()
                    .absolute()
                    .left(px(clip_left))
                    .top(px(clip_top))
                    .w(px(clip_width))
                    .h(px(clip_height))
                    .overflow_hidden()
                    .child(element)
                    .into_any_element(),
                None => element,
            };
            elements.push(element);
        }
        Ok(elements)
    }
}

/// 当前项在 Loaded 状态下对应的纹理键（未就绪返回 None）。
fn current_texture_key<M: Clone + 'static>(
    item: &StageItem<M>,
    runtime: &ImageRuntime,
) -> Option<TextureKey> {
    if item.mount.state() != ImageState::Loaded {
        return None;
    }
    let handle = item.mount.handle()?;
    let metadata = runtime.metadata(handle)?;
    let source = item.mount.source()?;
    Some(texture_key(source, metadata))
}

/// 错误占位短文案（image-assets §4 error：空间允许时显示；极小盒子只保留图标）。
pub(crate) const ERROR_LABEL: &str = "无法加载图片";

/// 一个 Error 状态图像项的窗口几何（dp）：border box 与有效裁剪（供错误占位 chrome 绘制）。
#[derive(Clone, Debug)]
pub(crate) struct ImageErrorItem {
    /// 图像叶身份键（基础树元素路径，或浮层内容叶的 overlay:<key>/... 前缀键）。
    pub(crate) key: String,
    /// 图像叶的 border box（dp，窗口坐标；布局图像已含滚动平移）。
    pub(crate) rect: Rect,
    /// 有效裁剪（dp；布局图像的祖先/视口裁剪）。
    pub(crate) clip: Option<Rect>,
}

/// Error 占位短文案的布局位置（dp，窗口坐标）：原点、最大宽与裁剪。
#[derive(Clone, Copy, Debug)]
pub(crate) struct ErrorLabelGeometry {
    pub(crate) origin: Point,
    pub(crate) max_width: f64,
    pub(crate) clip: Option<Rect>,
}

/// Error 占位 chrome 的几何（dp）：图标正方形与可选短文案。
#[derive(Clone, Copy, Debug, Default)]
struct ErrorChromeGeometry {
    icon: Option<Rect>,
    label: Option<ErrorLabelGeometry>,
}

/// 计算 Error 占位 chrome 几何（`length_dp` 解析主题 length token；纯函数）。
///
/// 规则（image-assets §4）：盒子短边 < space.4（12dp）不画 chrome（保留表面与边框）；否则内边距取
/// space.3（8dp；短边不足以容纳图标与两倍内边距时取 space.2=4dp），图标边长取
/// min(size.icon.md=20dp, 短边 − 2×内边距)，小于 space.3 时不画图标；宽 ≥ space.10（96dp）且
/// 高 ≥ space.8（48dp）时显示「无法加载图片」短文案（图标在上居中、文案在下居中），否则只保留
/// 居中图标。所有 chrome 都画在既有盒子内部，不改盒子尺寸或相邻布局。
fn error_chrome_geometry(
    length_dp: &impl Fn(Token<Length>) -> f64,
    rect: Rect,
    clip: Option<Rect>,
) -> ErrorChromeGeometry {
    let space_2 = length_dp(tokens::SPACE_2);
    let space_3 = length_dp(tokens::SPACE_3);
    let space_4 = length_dp(tokens::SPACE_4);
    let space_8 = length_dp(tokens::SPACE_8);
    let space_10 = length_dp(tokens::SPACE_10);
    let icon_md = length_dp(tokens::ICON_MD);
    let (width, height) = (rect.size.width, rect.size.height);
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return ErrorChromeGeometry::default();
    }
    let min_side = width.min(height);
    if min_side < space_4 {
        return ErrorChromeGeometry::default();
    }
    let padding = if min_side >= icon_md + 2.0 * space_3 {
        space_3
    } else {
        space_2
    };
    let side = icon_md.min(min_side - 2.0 * padding);
    if side < space_3 {
        return ErrorChromeGeometry::default();
    }
    let centered_x = rect.origin.x + (width - side) / 2.0;
    let centered_y = rect.origin.y + (height - side) / 2.0;
    if width >= space_10 && height >= space_8 {
        let icon_y = rect.origin.y + padding;
        ErrorChromeGeometry {
            icon: Some(Rect::new(centered_x, icon_y, side, side)),
            label: Some(ErrorLabelGeometry {
                origin: Point::new(rect.origin.x + padding, icon_y + side + space_2),
                max_width: (width - 2.0 * padding).max(0.0),
                clip,
            }),
        }
    } else {
        ErrorChromeGeometry {
            icon: Some(Rect::new(centered_x, centered_y, side, side)),
            label: None,
        }
    }
}

/// 是否存在足够大的 Error 盒需要短文案（ViewRoot 绘制前判断是否惰性准备字体目录）。
pub(crate) fn error_wants_label(theme: &crate::Theme, item: &ImageErrorItem) -> bool {
    let snapshot = theme.snapshot();
    let length_dp = |token: Token<Length>| snapshot.get(token).dp();
    error_chrome_geometry(&length_dp, item.rect, item.clip)
        .label
        .is_some()
}

/// Error 占位 chrome 的绘制产物：图标元素（绝对定位到窗口/裁剪容器内）与待排版的短文案几何。
pub(crate) struct ErrorChrome {
    pub(crate) icons: Vec<AnyElement>,
    pub(crate) labels: Vec<ErrorLabelGeometry>,
}

/// 生成 Error 占位图标元素（`error` 图标、danger.default 颜色矢量绘制，经与占位表面相同的祖先裁剪
/// 包装）与短文案几何（由 ViewRoot 用 `render_text_scene` 以 caption/text.primary、居中排版并追加）。
pub(crate) fn error_chrome(render: &RenderContext<'_>, items: &[ImageErrorItem]) -> ErrorChrome {
    let app_scale = render.app_scale();
    let color = render.color(tokens::DANGER_DEFAULT);
    let mut icons = Vec::new();
    let mut labels = Vec::new();
    for item in items {
        let geometry = error_chrome_geometry(
            &|token| render.layout_context().length_dp(token),
            item.rect,
            item.clip,
        );
        if let Some(label) = geometry.label {
            labels.push(label);
        }
        let Some(icon) = geometry.icon else {
            continue;
        };
        let box_px = render.physical_rect(item.rect);
        let box_left = render.physical_to_logical(box_px.x);
        let box_top = render.physical_to_logical(box_px.y);
        let rel_left = ((icon.origin.x - item.rect.origin.x) * app_scale) as f32;
        let rel_top = ((icon.origin.y - item.rect.origin.y) * app_scale) as f32;
        let side = (icon.size.width * app_scale) as f32;
        let (left, top, wrapper) = match item.clip {
            Some(clip) => {
                let clip_px = render.physical_rect(clip);
                let clip_left = render.physical_to_logical(clip_px.x);
                let clip_top = render.physical_to_logical(clip_px.y);
                (
                    box_left - clip_left + rel_left,
                    box_top - clip_top + rel_top,
                    Some((
                        clip_left,
                        clip_top,
                        render.physical_to_logical(clip_px.width),
                        render.physical_to_logical(clip_px.height),
                    )),
                )
            }
            None => (box_left + rel_left, box_top + rel_top, None),
        };
        let icon_element: AnyElement = canvas(
            |_, _, _| {},
            move |bounds, (), window, _cx| {
                super::icon::paint_icon(window, bounds, Icon::Error, color);
            },
        )
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(side))
        .h(px(side))
        .into_any_element();
        let element = match wrapper {
            Some((clip_left, clip_top, clip_width, clip_height)) => div()
                .absolute()
                .left(px(clip_left))
                .top(px(clip_top))
                .w(px(clip_width))
                .h(px(clip_height))
                .overflow_hidden()
                .child(icon_element)
                .into_any_element(),
            None => icon_element,
        };
        icons.push(element);
    }
    ErrorChrome { icons, labels }
}

/// 占位表面：Loading 用 color.bg.subtle 中性表面；Error 另加 1dp color.danger.default 边框。
/// 两者都不改变盒子（由调用方按同一 border box 定位），不做动画。
fn placeholder(
    render: &RenderContext<'_>,
    state: ImageState,
    left: f32,
    top: f32,
    width: f32,
    height: f32,
    radius: f32,
) -> Div {
    let mut element = div()
        .absolute()
        .left(px(left))
        .top(px(top))
        .w(px(width))
        .h(px(height))
        .bg(to_hsla(render.color(tokens::BG_SUBTLE)));
    if radius > 0.0 {
        element = element.rounded(px(radius));
    }
    if state == ImageState::Error {
        let border_dp = render.layout_context().length_dp(tokens::BORDER_1);
        let border_px = render.border_px(border_dp);
        let border_logical = render.physical_to_logical(border_px);
        element = element
            .border(px(border_logical))
            .border_color(to_hsla(render.color(tokens::DANGER_DEFAULT)));
    }
    element
}

impl ImageStage<()> {
    /// UiRoot 图像脚本入口：把 ImageScene（无消息场景）转给泛型对账逻辑；按声明索引键（`scene:{i}`）
    /// 对账，保持脚本按索引切换来源/卸载的语义。
    pub(crate) fn show(&mut self, scene: ImageScene, density: f32) -> Result<(), UiError> {
        let inputs = scene
            .items
            .into_iter()
            .enumerate()
            .map(|(index, item)| StageInput {
                key: format!("scene:{index}"),
                node: item.node,
                origin: item.origin,
                clip: item.clip,
                box_size: None,
            })
            .collect();
        self.reconcile(inputs, density)
    }
}

#[cfg(test)]
mod tests {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    #[test]
    fn bitmap_upload_swaps_red_and_blue_and_preserves_straight_alpha() {
        let bitmap =
            ImageBitmap::from_rgba8(2, 1, vec![10, 20, 30, 40, 200, 100, 50, 128]).expect("位图");
        let image = render_image_from_bitmap(&bitmap).expect("纹理转换");
        assert_eq!(image.frame_count(), 1);
        assert_eq!(image.size(0).width.0, 2);
        assert_eq!(image.size(0).height.0, 1);
        assert_eq!(
            image.as_bytes(0),
            Some(&[30u8, 20, 10, 40, 50, 100, 200, 128][..]),
            "直通 RGBA → 直通 BGRA：交换 R/B、不预乘、不改 alpha"
        );
    }
}
