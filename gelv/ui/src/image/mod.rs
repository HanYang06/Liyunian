//! 图像资源子系统：来源句柄、元数据、后台解码、取消、每窗口内存缓存、失败记录与拟合几何。
//!
//! 设计依据见 [image-assets.md](../../../docs/design/liyunian-gelv/image-assets.md)。这里只做资源层：
//! 来源是显式传入的不透明 [`ImageSource`]（稳定 id + version + 字节提供者/已解码结果），
//! 组件不打开文件、不解析路径、不发网络请求；像素解码在 UI 线程之外的有界工作池中完成。
//!
//! v0 支持的光栅格式是 PNG、JPEG、静态 WebP 与 GIF，以及受限静态 SVG 子集；格式按内容识别，
//! 不按扩展名猜测；GIF 与动画 WebP/APNG 只显示首帧，动图不播放。SVG 经同一来源/请求/工作池/
//! 缓存/失败/取消路径栅格化，白名单校验与目标尺寸规则见 crate 私有 `svg` 模块与 README §14；
//! 违反子集或其它未支持格式统一拒绝为解码错误。
//!
//! 颜色约定：解码结果是**直通 alpha** 的 sRGB RGBA8 缓冲（`ImageBitmap::rgba8`），不做线性化、
//! 预乘或主题着色；绘制层按 color-surfaces §2 的 sRGB 编码值 source-over 与背景合成。
//!
//! # 每窗口模型
//!
//! [`ImageRuntime`] 是一个窗口私有的运行时：它拥有有界的后台解码工作池、请求表、已解码内存缓存
//! 与失败记录，不写磁盘、不跨窗口共享，也没有任何全局可变状态。调用方（宿主或 M5 Image 组件）
//! 在 UI 线程上 [`mount`](ImageRuntime::mount) / [`unmount`](ImageRuntime::unmount) /
//! [`set_source`](ImageRuntime::set_source) / [`set_visible`](ImageRuntime::set_visible)，每帧或按需
//! 调用 [`poll`](ImageRuntime::poll)（非阻塞）或 [`poll_wait`](ImageRuntime::poll_wait)（测试/无事件
//! 循环宿主用）收集完成结果，再读取句柄的 [`state`](ImageRuntime::state)、
//! [`bitmap`](ImageRuntime::bitmap)、[`metadata`](ImageRuntime::metadata) 与
//! [`take_event`](ImageRuntime::take_event)。每个来源请求最多交付一次 [`ImageEvent`]。
//!
//! 缓存以请求键（来源 id/version + 所选变体内容哈希 + 密度 + 最大目标像素）为条目，按已解码字节
//! 上限做 LRU 淘汰；正在显示的条目被引用固定，不参与淘汰。失败按来源 id/version 记录，
//! 不自动重试；新来源标识或 [`clear_failures`](ImageRuntime::clear_failures) 后才重新请求。

use std::any::Any;

use std::cmp::Ordering;

use std::collections::{HashMap, HashSet, VecDeque};
use std::fmt;

use std::io::Cursor;

use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicBool, Ordering as AtomicOrdering};

use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};

use std::thread::{self, JoinHandle};
use std::time::Duration;

use ::image::{ImageFormat as RasterFormat, ImageReader, Limits};
use gelv_token::{Length, Token};

use crate::AccessibleName;

use crate::UiError;

use crate::box_model::{
    Box as GelvBox, Constraints, FillWeight, IntrinsicSize, LeafMeasure, MeasureResult, Overflow,
    SizeRule,
};

use crate::contract::LayoutContext;

use crate::element::{Element, ElementNode};
use crate::geometry::{Point, Rect, Size};

use crate::theme::Theme;

struct BitmapInner {
    pub(super) pixel_size: PixelSize,
    pub(super) rgba: Box<[u8]>,
}

struct SourceInner {
    pub(super) id: String,
    pub(super) version: u64,
    pub(super) logical_size: Option<Size>,
    /// 按密度升序排列，至少一个变体。
    pub(super) variants: Vec<Variant>,
    pub(super) content_hash: u64,
}

#[derive(Clone)]
struct Variant {
    pub(super) density: f32,
    pub(super) payload: VariantPayload,
    pub(super) content_hash: u64,
}

#[derive(Clone)]
enum VariantPayload {
    /// 尚未解码的编码字节（PNG/JPEG/WebP/GIF）。
    Encoded(Arc<[u8]>),
    /// 调用方已经解码好的位图。
    Decoded(ImageBitmap),
}

// ---------- 校验与哈希 ----------

fn validate_source_id(id: String) -> Result<String, UiError> {
    if id.trim().is_empty() {
        return Err(UiError::new("ImageSource 的 id 不得为空或全空白"));
    }
    Ok(id)
}

fn validate_density(density: f32) -> Result<(), UiError> {
    if !density.is_finite() || density <= 0.0 {
        return Err(UiError::new(format!(
            "图像密度必须是有限正数，收到 {density}"
        )));
    }
    Ok(())
}

fn validate_size(size: Size, label: &str) -> Result<(), UiError> {
    if !size.width.is_finite()
        || !size.height.is_finite()
        || size.width <= 0.0
        || size.height <= 0.0
    {
        return Err(UiError::new(format!(
            "{label}的宽高必须是有限正数，收到 {}×{}",
            size.width, size.height
        )));
    }
    Ok(())
}

const FNV_OFFSET_BASIS: u64 = 0xcbf2_9ce4_8422_2325;

const FNV_PRIME: u64 = 0x0000_0100_0000_01b3;

/// FNV-1a 64 位更新：确定性、无随机种子、跨平台一致。
fn fnv1a_update(mut hash: u64, bytes: &[u8]) -> u64 {
    for &byte in bytes {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(FNV_PRIME);
    }
    hash
}

/// 计算一个变体的内容哈希（密度 + 字节内容或已解码像素）。
fn hash_variant(density: f32, payload: &VariantPayload) -> u64 {
    let mut hash = fnv1a_update(FNV_OFFSET_BASIS, &density.to_le_bytes());
    match payload {
        VariantPayload::Encoded(bytes) => {
            hash = fnv1a_update(hash, &(bytes.len() as u64).to_le_bytes());
            fnv1a_update(hash, bytes)
        }
        VariantPayload::Decoded(bitmap) => {
            hash = fnv1a_update(hash, &bitmap.width().to_le_bytes());
            hash = fnv1a_update(hash, &bitmap.height().to_le_bytes());
            fnv1a_update(hash, bitmap.rgba8())
        }
    }
}

/// 来源的整体内容哈希：按密度排序后的各变体哈希与变体数量。
fn hash_source(variants: &[Variant]) -> u64 {
    let mut hash = fnv1a_update(FNV_OFFSET_BASIS, &(variants.len() as u64).to_le_bytes());
    for variant in variants {
        hash = fnv1a_update(hash, &variant.content_hash.to_le_bytes());
    }
    hash
}

#[cfg(feature = "test-support")]
#[derive(Default)]
struct GateState {
    pub(super) state: Mutex<GateInner>,
    pub(super) cv: Condvar,
}

#[cfg(feature = "test-support")]
#[derive(Default)]
struct GateInner {
    pub(super) open: bool,
    pub(super) reached: usize,
    pub(super) waiting: usize,
}

/// 测试支持：为之后创建的运行时图像阶段安装解码闸门（进程级，仅 `test-support`）。
///
/// ViewHost 等真实窗口运行时的图像阶段由适配层内部创建；测试在创建窗口/会话前调用本函数并
/// 传入一个 `ImageDecodeGate`，即可确定性地捕获 Loading 占位、验证 UI 不阻塞与卸载取消；
/// `None` 清除。显式经 `ImageRuntime::with_test_gate` 安装的闸门与此独立。
#[cfg(feature = "test-support")]
static RUNTIME_IMAGE_GATE: Mutex<Option<ImageDecodeGate>> = Mutex::new(None);

#[cfg(feature = "test-support")]
type GateSlot = Option<ImageDecodeGate>;

#[cfg(not(feature = "test-support"))]
type GateSlot = ();

fn wait_for_gate(gate: &GateSlot) {
    #[cfg(feature = "test-support")]
    {
        if let Some(gate) = gate {
            gate.arrive_and_wait();
        }
    }
    #[cfg(not(feature = "test-support"))]
    {
        let _ = gate;
    }
}

// ---------- 内部状态 ----------

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct SourceKey {
    pub(super) id: String,
    pub(super) version: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct RequestKey {
    pub(super) source: SourceKey,
    pub(super) variant_hash: u64,
    pub(super) density_bits: u32,
    pub(super) max_pixels: Option<(u32, u32)>,
}

#[derive(Clone, Debug)]
struct DecodedPayload {
    pub(super) bitmap: ImageBitmap,
    pub(super) metadata: ImageMetadata,
}

struct Job {
    pub(super) id: u64,
    pub(super) key: RequestKey,
    pub(super) source: SourceKey,
    pub(super) bytes: Arc<[u8]>,
    pub(super) density: f32,
    pub(super) declared_logical: Option<Size>,
    pub(super) options: ImageRequestOptions,
    pub(super) cancelled: Arc<AtomicBool>,
}

struct CompletedJob {
    pub(super) id: u64,
    pub(super) key: RequestKey,
    pub(super) source: SourceKey,
    pub(super) result: Result<DecodedPayload, UiError>,
}

#[derive(Default)]
struct JobQueue {
    pub(super) jobs: VecDeque<Job>,
    pub(super) shutdown: bool,
}

struct WorkerShared {
    pub(super) queue: Mutex<JobQueue>,
    pub(super) cv: Condvar,
    pub(super) sender: Sender<CompletedJob>,
    pub(super) config: ImageRuntimeConfig,
    pub(super) gate: GateSlot,
    /// 解码完成唤醒回调（运行时的窗口适配层安装；后台任务把完成结果送入通道后调用）。
    pub(super) wake: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

struct CacheEntry {
    pub(super) bitmap: ImageBitmap,
    pub(super) metadata: ImageMetadata,
    pub(super) bytes: usize,
    pub(super) pins: usize,
    pub(super) last_used: u64,
}

#[derive(Default)]
struct Cache {
    pub(super) entries: HashMap<RequestKey, CacheEntry>,
    pub(super) total_bytes: usize,
    pub(super) tick: u64,
}

struct InflightJob {
    pub(super) job_id: u64,
    pub(super) subscribers: Vec<usize>,
    pub(super) cancelled: Arc<AtomicBool>,
}

struct HandleSlot {
    pub(super) generation: u32,
    pub(super) mounted: bool,
    pub(super) visible: bool,
    pub(super) source: Option<ImageSource>,
    pub(super) options: ImageRequestOptions,
    pub(super) state: ImageState,
    pub(super) request: Option<RequestKey>,
    pub(super) job_id: Option<u64>,
    pub(super) bitmap: Option<ImageBitmap>,
    pub(super) metadata: Option<ImageMetadata>,
    pub(super) event: Option<ImageEvent>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn request_key(source: &ImageSource, options: ImageRequestOptions) -> RequestKey {
    let variant = source.variant_for_density(options.density());
    RequestKey {
        source: SourceKey {
            id: source.id().to_owned(),
            version: source.version(),
        },
        variant_hash: variant.content_hash,
        density_bits: options.density().to_bits(),
        max_pixels: options
            .max_pixels()
            .map(|size| (size.width(), size.height())),
    }
}

impl Cache {
    /// 命中时更新 LRU 时间并返回位图/元数据克隆；未命中不修改任何条目。
    pub(super) fn touch(&mut self, key: &RequestKey) -> Option<(ImageBitmap, ImageMetadata)> {
        self.tick = self.tick.wrapping_add(1);
        let entry = self.entries.get_mut(key)?;
        entry.last_used = self.tick;
        Some((entry.bitmap.clone(), entry.metadata))
    }

    /// 插入已解码条目并指定初始固定引用数（显示中的句柄数）。
    pub(super) fn insert(
        &mut self,
        key: RequestKey,
        bitmap: ImageBitmap,
        metadata: ImageMetadata,
        pins: usize,
    ) {
        self.tick = self.tick.wrapping_add(1);
        let bytes = bitmap.byte_len();
        if let Some(old) = self.entries.insert(
            key,
            CacheEntry {
                bitmap,
                metadata,
                bytes,
                pins,
                last_used: self.tick,
            },
        ) {
            self.total_bytes = self.total_bytes.saturating_sub(old.bytes);
        }
        self.total_bytes = self.total_bytes.saturating_add(bytes);
    }

    /// 给条目增加一个显示固定引用。
    pub(super) fn pin(&mut self, key: &RequestKey) {
        if let Some(entry) = self.entries.get_mut(key) {
            entry.pins += 1;
        }
    }

    /// 释放一个显示固定引用；条目本身留给 LRU 淘汰或后续复用。
    pub(super) fn unpin(&mut self, key: &RequestKey) {
        if let Some(entry) = self.entries.get_mut(key) {
            entry.pins = entry.pins.saturating_sub(1);
        }
    }
}

/// 把一次完成的解码应用到仍订阅它的句柄；陈旧/取消的完成被静默丢弃。
fn apply_completion(runtime: &mut ImageRuntime, completion: CompletedJob, report: &mut ImagePoll) {
    let Some(inflight) = runtime.inflight.remove(&completion.key) else {
        return;
    };
    if inflight.job_id != completion.id {
        return;
    }
    if inflight.cancelled.load(AtomicOrdering::Acquire) {
        return;
    }
    let active: Vec<usize> = inflight
        .subscribers
        .into_iter()
        .filter(|&index| {
            runtime.handles.get(index).is_some_and(|slot| {
                slot.mounted
                    && slot.job_id == Some(completion.id)
                    && slot.request.as_ref() == Some(&completion.key)
            })
        })
        .collect();
    if active.is_empty() {
        return;
    }
    report.completed_jobs += 1;
    match completion.result {
        Ok(payload) => {
            runtime.cache.insert(
                completion.key,
                payload.bitmap.clone(),
                payload.metadata,
                active.len(),
            );
            for index in active {
                let slot = &mut runtime.handles[index];
                slot.state = ImageState::Loaded;
                slot.bitmap = Some(payload.bitmap.clone());
                slot.metadata = Some(payload.metadata);
                slot.job_id = None;
                slot.event = Some(ImageEvent::Load);
                report.changed_handles.push(ImageHandle {
                    index,
                    generation: slot.generation,
                });
            }
            runtime.evict_to_budget();
        }
        Err(_error) => {
            runtime.failures.insert(completion.source);
            for index in active {
                let slot = &mut runtime.handles[index];
                slot.state = ImageState::Error;
                slot.bitmap = None;
                slot.metadata = None;
                slot.request = None;
                slot.job_id = None;
                slot.event = Some(ImageEvent::Error);
                report.changed_handles.push(ImageHandle {
                    index,
                    generation: slot.generation,
                });
            }
        }
    }
}

// ---------- 后台工作池与默认光栅解码 ----------

fn worker_loop(shared: &WorkerShared) {
    loop {
        let job = {
            let mut queue = lock(&shared.queue);
            loop {
                if queue.shutdown {
                    return;
                }
                if let Some(job) = queue.jobs.pop_front() {
                    break job;
                }
                queue = shared
                    .cv
                    .wait(queue)
                    .unwrap_or_else(PoisonError::into_inner);
            }
        };
        if job.cancelled.load(AtomicOrdering::Acquire) {
            continue;
        }
        wait_for_gate(&shared.gate);
        if job.cancelled.load(AtomicOrdering::Acquire) {
            continue;
        }
        let result = decode_job(&shared.config, &job);
        if job.cancelled.load(AtomicOrdering::Acquire) {
            continue;
        }
        let completion = CompletedJob {
            id: job.id,
            key: job.key,
            source: job.source,
            result,
        };
        if shared.sender.send(completion).is_err() {
            return;
        }
        // 完成结果已入通道：唤醒窗口适配层请求一帧去 poll（未安装唤醒回调时无操作）。
        let wake = lock(&shared.wake).clone();
        if let Some(wake) = wake {
            wake();
        }
    }
}

/// 默认光栅解码：按内容识别格式、限制尺寸/像素/内存、只取首帧、转 RGBA8 并按需等比缩小。
fn decode_job(config: &ImageRuntimeConfig, job: &Job) -> Result<DecodedPayload, UiError> {
    let bytes = job.bytes.as_ref();
    if bytes.len() > config.max_source_bytes {
        return Err(UiError::new(format!(
            "图像编码字节数 {} 超过上限 {}",
            bytes.len(),
            config.max_source_bytes
        )));
    }
    let format = ImageFormat::detect(bytes).ok_or_else(|| {
        UiError::new("不支持的图像格式：按内容识别仅支持 PNG、JPEG、WebP、GIF 首帧与受限静态 SVG")
    })?;
    let raster_format = match format {
        ImageFormat::Png => RasterFormat::Png,
        ImageFormat::Jpeg => RasterFormat::Jpeg,
        ImageFormat::WebP => RasterFormat::WebP,
        ImageFormat::Gif => RasterFormat::Gif,
        ImageFormat::Svg => return decode_svg_job(config, job),
    };
    let mut limits = Limits::default();
    limits.max_image_width = Some(config.max_dimension);
    limits.max_image_height = Some(config.max_dimension);
    limits.max_alloc = Some(config.max_pixels.saturating_mul(4));
    let mut reader = ImageReader::with_format(Cursor::new(bytes), raster_format);
    reader.limits(limits);
    let decoded = catch_unwind(AssertUnwindSafe(|| reader.decode()))
        .map_err(|_payload| UiError::new("图片解码器异常终止，来源被拒绝"))?
        .map_err(|error| {
            let message = match error {
                ::image::ImageError::Limits(_) => {
                    format!("图片超过解码限制（尺寸/像素/内存上限）：{error}")
                }
                other => format!("图片解码失败：{other}"),
            };
            UiError::new(message)
        })?;
    let source_width = decoded.width();
    let source_height = decoded.height();
    if source_width == 0 || source_height == 0 {
        return Err(UiError::new("图片尺寸为 0，来源被拒绝"));
    }
    let pixel_count = u64::from(source_width).saturating_mul(u64::from(source_height));
    if source_width > config.max_dimension
        || source_height > config.max_dimension
        || pixel_count > config.max_pixels
    {
        return Err(UiError::new(format!(
            "图片尺寸 {source_width}×{source_height} 超过解码上限（单边 {}，像素 {}）",
            config.max_dimension, config.max_pixels
        )));
    }
    // 归一为直通 alpha 的 sRGB RGBA8；GIF/动画 WebP/APNG 的读取器只返回首帧，不播放动图。
    let rgba = decoded.into_rgba8();
    let (output_width, output_height, output_rgba) =
        resize_to_target(rgba, source_width, source_height, job.options.max_pixels());
    let bitmap = ImageBitmap::from_rgba8(output_width, output_height, output_rgba.into_raw())?;
    let logical_size = job.declared_logical.unwrap_or_else(|| {
        Size::new(
            f64::from(source_width) / f64::from(job.density),
            f64::from(source_height) / f64::from(job.density),
        )
    });
    Ok(DecodedPayload {
        bitmap,
        metadata: ImageMetadata {
            pixel_size: PixelSize::new(output_width, output_height),
            logical_size,
            density: job.density,
            format: Some(format),
        },
    })
}

/// 受限静态 SVG 子集：白名单校验后按请求密度与目标像素上限栅格化（在工作线程内完成）。
///
/// 目标像素 = 逻辑尺寸 × 请求密度（四舍五入到至少 1 像素），再按 `max_pixels` 等比夹到目标盒；
/// 逻辑尺寸取清单声明值，未声明时取 SVG 的 width/height（px 视为 dp）或 viewBox。
/// 元数据 `density` 记录请求密度，`format` 为 `Svg`，输出为直通 alpha 的 sRGB RGBA8。
fn decode_svg_job(config: &ImageRuntimeConfig, job: &Job) -> Result<DecodedPayload, UiError> {
    let density = job.options.density();
    let raster = crate::svg::decode(
        job.bytes.as_ref(),
        density,
        job.declared_logical,
        job.options.max_pixels(),
        config,
    )?;
    Ok(DecodedPayload {
        metadata: ImageMetadata {
            pixel_size: raster.bitmap.pixel_size(),
            logical_size: raster.logical_size,
            density: raster.density,
            format: Some(ImageFormat::Svg),
        },
        bitmap: raster.bitmap,
    })
}

/// 若设置了最大目标像素盒，等比缩小到盒内（不放大）；返回输出尺寸与像素。
fn resize_to_target(
    rgba: ::image::RgbaImage,
    width: u32,
    height: u32,
    max_pixels: Option<PixelSize>,
) -> (u32, u32, ::image::RgbaImage) {
    let Some(target) = max_pixels else {
        return (width, height, rgba);
    };
    if width <= target.width() && height <= target.height() {
        return (width, height, rgba);
    }
    let scale = (f64::from(target.width()) / f64::from(width))
        .min(f64::from(target.height()) / f64::from(height));
    let new_width = ((f64::from(width) * scale).round() as u32).clamp(1, width);
    let new_height = ((f64::from(height) * scale).round() as u32).clamp(1, height);
    let resized = ::image::imageops::resize(
        &rgba,
        new_width,
        new_height,
        ::image::imageops::FilterType::Triangle,
    );
    (new_width, new_height, resized)
}

impl<M: Clone + 'static> From<ImageNode<M>> for Element<M> {
    /// 把 Image 节点嵌入元素树；运行时挂载与适配层按 kind/as_any 下转型分派。
    fn from(node: ImageNode<M>) -> Self {
        Self::from_node(node)
    }
}

impl<M: Clone + 'static> Element<M> {
    /// crate 内：只读访问 Image 节点（非 Image 元素返回 None），供运行时挂载与适配层分派。
    #[allow(dead_code)] // 运行时挂载/适配层接线随后续任务使用。
    pub(crate) fn as_image(&self) -> Option<&ImageNode<M>> {
        self.node().as_any().downcast_ref::<ImageNode<M>>()
    }
}

impl<M: Clone + 'static> From<ImageView<M>> for Element<M> {
    /// 把公开低层图像原语嵌入元素树：根位置走独立图像根路径，布局容器内由运行时 LowerHook 降为图像叶。
    fn from(view: ImageView<M>) -> Self {
        Element::from(view.node)
    }
}

// ---------- 图像叶 lowering 与度量（crate 内；runtime 的 Image 分支与根图像共用同一盒子规则） ----------

/// 图像节点在 lowering 时的每轴尺寸来源（legacy 显式 dp 仅来自内部/测试 builder）。
enum ImageAxis {
    /// `SizeRule::Fixed(token)`：由主题解析为 dp。
    FixedToken(Token<Length>),
    /// 显式 dp（legacy `ImageNode::width/height(f64)`）。
    FixedDp(f64),
    /// `SizeRule::Fill(weight)`：由父布局分配。
    Fill(FillWeight),
    /// `Hug`（缺省）：按固有逻辑尺寸或另一侧的纵横比补齐。
    Hug,
}

impl ImageAxis {
    /// 把规则或 legacy dp 归一为尺寸来源；非法 dp 返回可读错误。
    pub(super) fn resolve(
        rule: Option<SizeRule>,
        legacy: Option<f64>,
        label: &str,
    ) -> Result<Self, UiError> {
        match (rule, legacy) {
            (Some(SizeRule::Fixed(token)), _) => Ok(Self::FixedToken(token)),
            (Some(SizeRule::Fill(weight)), _) => Ok(Self::Fill(weight)),
            (Some(SizeRule::Hug), _) | (None, None) => Ok(Self::Hug),
            (None, Some(dp)) => {
                if !dp.is_finite() || dp <= 0.0 {
                    return Err(UiError::new(format!(
                        "Image 的显式{label}必须是有限正数，收到 {dp}"
                    )));
                }
                Ok(Self::FixedDp(dp))
            }
        }
    }
}

/// 图像盒子无法确定时的统一错误消息（与 `ImageNode::resolve_box` 同一原文）。
fn image_box_missing() -> UiError {
    UiError::new("Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源")
}

/// 图像叶的叶度量：把 lowering 解析出的盒子（Hug 目标尺寸、纵横比或由实际宽度派生高度）报告给 Box。
///
/// Box 的测量顺序是先宽后高：宽度为 `Hug` 时用 `hug_w`（由固定高度或固有宽度给出）；高度为 `Hug` 且
/// 宽度为 `Fixed`/`Fill` 时由 `height_from_width` 按内容约束里的可用宽度（已解析的实际宽度）与纵横比
/// 计算高度；两侧都是 `Hug` 时返回固有逻辑尺寸。`Fill` 的盒子尺寸由父布局分配，本回调只提供无界
/// Fill 回退与固有宽度（Grid Auto 列/父 Hug 宽度消费）。
struct ImageLeafMeasure {
    /// 固有逻辑尺寸（来自已缓存元数据或来源声明）；缺失时 Hug 轴要求显式尺寸或纵横比不可得时报错。
    pub(super) intrinsic: Option<Size>,
    /// 宽度 `Hug` 时的 dp 目标（由固定高度按纵横比或固有宽度得到）。
    pub(super) hug_w: Option<f64>,
    /// 高度 `Hug` 且不按宽度派生时的 dp 目标（两侧都 Hug 的固有高度，或宽度 Hug 时的附带值）。
    pub(super) hug_h: Option<f64>,
    /// 固有宽高比（宽 / 高）。
    pub(super) ratio: Option<f64>,
    /// 高度 `Hug` 且宽度是 `Fixed`/`Fill`：高度 = 内容可用宽度 / 纵横比。
    pub(super) height_from_width: bool,
}

impl LeafMeasure for ImageLeafMeasure {
    fn measure(&self, constraints: Constraints) -> MeasureResult {
        let width = self
            .hug_w
            .or_else(|| self.intrinsic.map(|size| size.width))
            .unwrap_or(0.0);
        let height = if self.height_from_width {
            match self.ratio {
                Some(ratio) if ratio > 0.0 && constraints.available_width.is_finite() => {
                    constraints.available_width / ratio
                }
                _ => self
                    .hug_h
                    .or_else(|| self.intrinsic.map(|size| size.height))
                    .unwrap_or(0.0),
            }
        } else {
            self.hug_h
                .or_else(|| self.intrinsic.map(|size| size.height))
                .unwrap_or(0.0)
        };
        let width = if width.is_finite() && width > 0.0 {
            width
        } else {
            0.0
        };
        let height = if height.is_finite() && height > 0.0 {
            height
        } else {
            0.0
        };
        MeasureResult {
            size: Size::new(width, height),
            baseline: 0.0,
            has_baseline: false,
            intrinsic: IntrinsicSize {
                min_width: width,
                max_width: width,
            },
            overflow: Overflow::default(),
        }
    }
}

mod image_format;
mod image_leaf_box;
mod image_runtime;
pub use image_format::ImageBitmap;
#[cfg(feature = "test-support")]
pub use image_format::ImageDecodeGate;
pub use image_format::ImageEvent;
pub use image_format::ImageFit;
pub use image_format::ImageFormat;
pub use image_format::ImageHandle;
pub use image_format::ImageMetadata;
pub use image_format::ImagePoll;
pub use image_format::ImageRequestOptions;
pub use image_format::ImageRuntime;
pub use image_format::ImageRuntimeConfig;
pub use image_format::ImageSource;
pub use image_format::ImageState;
pub use image_format::PixelSize;
pub use image_format::fit_image;
#[allow(unused_imports)]
#[cfg(feature = "test-support")]
pub(crate) use image_format::runtime_image_decode_gate;
#[cfg(feature = "test-support")]
pub use image_format::set_runtime_image_decode_gate;
#[allow(unused_imports)]
pub(crate) use image_leaf_box::ImageMount;
#[allow(unused_imports)]
pub(crate) use image_leaf_box::ImageScene;
#[allow(unused_imports)]
pub(crate) use image_leaf_box::ImageSceneItem;
#[allow(unused_imports)]
pub(crate) use image_leaf_box::image_leaf_box;
#[allow(unused_imports)]
pub(crate) use image_leaf_box::image_root_node;
#[allow(unused_imports)]
pub(crate) use image_runtime::ImageIntrinsicKey;
#[allow(unused_imports)]
pub(crate) use image_runtime::ImageNode;
pub use image_runtime::ImageView;
#[allow(unused_imports)]
pub(crate) use image_runtime::image_intrinsic_key;
#[cfg(feature = "test-support")]
pub use image_runtime::test_image_element;
