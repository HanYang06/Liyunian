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

// ---------- 公共纯值类型 ----------

/// 按内容识别出的 v0 图像格式。
///
/// 格式识别只看内容，不看文件名或扩展名：光栅格式看魔数；SVG 看 UTF-8 BOM、空白、可选 XML
/// 声明与注释之后的根元素 `<svg`。SVG 只接受受限静态子集（白名单与拒绝规则见 `svg` 模块），
/// 不满足子集的 SVG 会在解码阶段进入 error，而不是被当作其它格式。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ImageFormat {
    /// PNG（含 APNG 时只取首帧）。
    Png,
    /// JPEG。
    Jpeg,
    /// WebP（动画 WebP 只取首帧）。
    WebP,
    /// GIF（动画 GIF 只取首帧）。
    Gif,
    /// 受限静态 SVG 子集（按目标密度/尺寸栅格化为直通 alpha 的 RGBA8）。
    Svg,
}

impl ImageFormat {
    /// 按内容识别格式；未知、截断或不支持的格式返回 `None`。
    ///
    /// 识别 PNG 签名、JPEG `FF D8 FF`、`GIF87a`/`GIF89a`、`RIFF....WEBP`，以及根元素为 `<svg`
    /// 的 XML（跳过 UTF-8 BOM、空白、XML 声明、注释与 DOCTYPE 后判定）；不看扩展名。
    #[must_use]
    pub fn detect(bytes: &[u8]) -> Option<Self> {
        const PNG_SIGNATURE: [u8; 8] = [0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A];
        if bytes.starts_with(&PNG_SIGNATURE) {
            return Some(Self::Png);
        }
        if bytes.len() >= 3 && bytes[..3] == [0xFF, 0xD8, 0xFF] {
            return Some(Self::Jpeg);
        }
        if bytes.starts_with(b"GIF87a") || bytes.starts_with(b"GIF89a") {
            return Some(Self::Gif);
        }
        if bytes.len() >= 12 && &bytes[..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
            return Some(Self::WebP);
        }
        if crate::svg::looks_like_svg(bytes) {
            return Some(Self::Svg);
        }
        None
    }
}

/// 像素尺寸（物理像素）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct PixelSize {
    width: u32,
    height: u32,
}

impl PixelSize {
    /// 用宽高构造像素尺寸（允许 0，解码结果要求非零）。
    #[must_use]
    pub const fn new(width: u32, height: u32) -> Self {
        Self { width, height }
    }

    /// 宽度（物理像素）。
    #[must_use]
    pub const fn width(self) -> u32 {
        self.width
    }

    /// 高度（物理像素）。
    #[must_use]
    pub const fn height(self) -> u32 {
        self.height
    }
}

/// Image 的内部状态（不可交互，不参与焦点）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ImageState {
    /// 没有来源；保留布局盒子，不产生占位或语义节点。
    Empty,
    /// 像素未就绪；显示中性占位表面。
    Loading,
    /// 像素就绪；按 [`ImageFit`] 绘制。
    Loaded,
    /// 来源不可用、格式不支持、超限或解码失败；显示失败占位。
    Error,
}

/// 一次来源请求最多交付一次的结果事件。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum ImageEvent {
    /// `loading → loaded` 首次成立（包括来自缓存）时交付一次。
    Load,
    /// `loading → error` 首次成立时交付一次。
    Error,
}

/// Image 内容的适合模式（闭集语义）。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
#[non_exhaustive]
pub enum ImageFit {
    /// 填满盒子并保持比例，超出部分按盒子裁剪。
    Cover,
    /// 完整放入盒子并保持比例，空余由外层透明或语义表面承担。
    Contain,
    /// 原尺寸的受限模式：按固有逻辑尺寸显示，不放大，放不下时等比缩小。
    Original,
}

/// Image 拟合几何：返回内容矩形（dp，相对 Image 盒子左上角）。
///
/// `box_size` 是调用方在像素就绪前确定的布局盒子（由布局/组件给出）；`intrinsic` 是固有逻辑
/// 尺寸（清单元数据、缓存元数据或回退纵横比换出的尺寸）。本函数不读取解码状态，因此状态切换
/// 不会改变盒子或拟合输入。
///
/// - Cover：内容矩形可能超出盒子（原点为负），绘制层必须裁剪到盒子（并遵守圆角裁剪）；
/// - Contain：内容矩形完整位于盒子内并居中，保持纵横比；
/// - Original：在 Contain 的基础上不放大超过固有尺寸。
///
/// # Errors
///
/// 盒子或固有尺寸含非有限、零或负分量时返回 [`UiError`]。
pub fn fit_image(fit: ImageFit, box_size: Size, intrinsic: Size) -> Result<Rect, UiError> {
    validate_size(box_size, "Image 布局盒子")?;
    validate_size(intrinsic, "图像固有逻辑尺寸")?;
    let scale_x = box_size.width / intrinsic.width;
    let scale_y = box_size.height / intrinsic.height;
    let scale = match fit {
        ImageFit::Cover => scale_x.max(scale_y),
        ImageFit::Contain => scale_x.min(scale_y),
        ImageFit::Original => 1.0_f64.min(scale_x).min(scale_y),
    };
    let width = intrinsic.width * scale;
    let height = intrinsic.height * scale;
    Ok(Rect::new(
        (box_size.width - width) / 2.0,
        (box_size.height - height) / 2.0,
        width,
        height,
    ))
}

/// 已解码图像的元数据。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageMetadata {
    pixel_size: PixelSize,
    logical_size: Size,
    density: f32,
    format: Option<ImageFormat>,
}

impl ImageMetadata {
    /// 解码结果（或预解码位图）的像素尺寸；带目标像素上限时是栅格化后的尺寸。
    #[must_use]
    pub const fn pixel_size(self) -> PixelSize {
        self.pixel_size
    }

    /// 固有逻辑尺寸（dp）。来自清单声明；未声明时是像素尺寸 / 变体密度。
    #[must_use]
    pub const fn logical_size(self) -> Size {
        self.logical_size
    }

    /// 实际解码变体的像素密度（例如 2.0 表示 2 倍图）。
    #[must_use]
    pub const fn density(self) -> f32 {
        self.density
    }

    /// 渲染来源的格式；由调用方直接提供已解码位图时为 `None`。
    #[must_use]
    pub const fn format(self) -> Option<ImageFormat> {
        self.format
    }
}

/// 图像请求选项：参与请求键的目标密度与最大目标像素。
///
/// 选项只影响解码/栅格化，不改变来源标识，也不决定布局盒子。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ImageRequestOptions {
    density: f32,
    max_pixels: Option<PixelSize>,
}

impl ImageRequestOptions {
    /// 默认请求：密度 1.0（1 像素 = 1dp），不限制目标像素。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            density: 1.0,
            max_pixels: None,
        }
    }

    /// 设置变体选择与密度解释使用的密度（例如有效 UiScale）。
    ///
    /// # Errors
    ///
    /// 密度非有限或非正数时返回 [`UiError`]。
    pub fn with_density(mut self, density: f32) -> Result<Self, UiError> {
        validate_density(density)?;
        self.density = density;
        Ok(self)
    }

    /// 设置最大目标像素盒：解码结果超过时等比缩小到盒内，不放大。
    ///
    /// # Errors
    ///
    /// 任一边为 0 时返回 [`UiError`]。
    pub fn with_max_pixels(mut self, width: u32, height: u32) -> Result<Self, UiError> {
        if width == 0 || height == 0 {
            return Err(UiError::new("最大目标像素盒的宽高必须大于 0"));
        }
        self.max_pixels = Some(PixelSize::new(width, height));
        Ok(self)
    }

    /// 当前密度。
    #[must_use]
    pub const fn density(self) -> f32 {
        self.density
    }

    /// 当前最大目标像素盒；`None` 表示不限制。
    #[must_use]
    pub const fn max_pixels(self) -> Option<PixelSize> {
        self.max_pixels
    }
}

impl Default for ImageRequestOptions {
    fn default() -> Self {
        Self::new()
    }
}

/// 已解码位图：直通 alpha 的 sRGB RGBA8 缓冲。
///
/// 像素不被着色、不随主题变化、不做线性化或预乘；绘制层按 sRGB 编码值 source-over 将其叠到
/// 背景上。克隆只是共享同一份缓冲（引用计数），不复制像素。
#[derive(Clone)]
pub struct ImageBitmap {
    inner: Arc<BitmapInner>,
}

struct BitmapInner {
    pixel_size: PixelSize,
    rgba: Box<[u8]>,
}

impl ImageBitmap {
    /// 用行优先的 RGBA8 缓冲构造位图。
    ///
    /// # Errors
    ///
    /// 宽高为 0，或缓冲长度不等于 `宽 × 高 × 4` 时返回 [`UiError`]。
    pub fn from_rgba8(width: u32, height: u32, rgba: impl Into<Vec<u8>>) -> Result<Self, UiError> {
        if width == 0 || height == 0 {
            return Err(UiError::new("位图宽高必须大于 0"));
        }
        let rgba = rgba.into();
        let expected = u64::from(width)
            .checked_mul(u64::from(height))
            .and_then(|pixels| pixels.checked_mul(4))
            .and_then(|bytes| usize::try_from(bytes).ok())
            .ok_or_else(|| UiError::new("位图尺寸超出可寻址内存范围"))?;
        if rgba.len() != expected {
            return Err(UiError::new(format!(
                "位图缓冲长度不符：{width}×{height} 需要 {expected} 字节，收到 {}",
                rgba.len()
            )));
        }
        Ok(Self {
            inner: Arc::new(BitmapInner {
                pixel_size: PixelSize::new(width, height),
                rgba: rgba.into_boxed_slice(),
            }),
        })
    }

    /// 像素尺寸。
    #[must_use]
    pub fn pixel_size(&self) -> PixelSize {
        self.inner.pixel_size
    }

    /// 宽度（像素）。
    #[must_use]
    pub fn width(&self) -> u32 {
        self.inner.pixel_size.width
    }

    /// 高度（像素）。
    #[must_use]
    pub fn height(&self) -> u32 {
        self.inner.pixel_size.height
    }

    /// 行优先 RGBA8 像素（直通 alpha，sRGB 编码值）。
    #[must_use]
    pub fn rgba8(&self) -> &[u8] {
        &self.inner.rgba
    }

    /// 解码后像素缓冲的字节数（缓存预算按它计）。
    #[must_use]
    pub fn byte_len(&self) -> usize {
        self.inner.rgba.len()
    }
}

impl fmt::Debug for ImageBitmap {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ImageBitmap")
            .field("pixel_size", &self.inner.pixel_size)
            .field("byte_len", &self.inner.rgba.len())
            .finish()
    }
}

// ---------- ImageSource ----------

/// 不透明图像来源句柄：稳定 id + version、不可变内容与可选元数据。
///
/// 一个来源对应确定的字节内容或预解码位图；相同 id/version 必须始终对应同一份内容，字节变化
/// 需要新的 id 或 version。来源可以携带多个密度变体（共享同一逻辑尺寸），运行时按请求密度
/// 选择覆盖需求的最近变体。句柄不可变，克隆只增加引用计数；Image 离开树时最后一个引用释放。
#[derive(Clone)]
pub struct ImageSource {
    inner: Arc<SourceInner>,
}

struct SourceInner {
    id: String,
    version: u64,
    logical_size: Option<Size>,
    /// 按密度升序排列，至少一个变体。
    variants: Vec<Variant>,
    content_hash: u64,
}

#[derive(Clone)]
struct Variant {
    density: f32,
    payload: VariantPayload,
    content_hash: u64,
}

#[derive(Clone)]
enum VariantPayload {
    /// 尚未解码的编码字节（PNG/JPEG/WebP/GIF）。
    Encoded(Arc<[u8]>),
    /// 调用方已经解码好的位图。
    Decoded(ImageBitmap),
}

impl ImageSource {
    /// 用一个编码字节变体（密度 1.0）创建来源。
    ///
    /// # Errors
    ///
    /// id 为空或全空白时返回 [`UiError`]。字节内容是否可解码在请求时判定（错误进入 error 状态）。
    pub fn from_bytes(
        id: impl Into<String>,
        version: u64,
        bytes: impl Into<Vec<u8>>,
    ) -> Result<Self, UiError> {
        let id = validate_source_id(id.into())?;
        let bytes: Arc<[u8]> = Arc::from(bytes.into().into_boxed_slice());
        Self::assemble(
            id,
            version,
            None,
            vec![Variant {
                density: 1.0,
                payload: VariantPayload::Encoded(bytes),
                content_hash: 0,
            }],
        )
    }

    /// 用已解码位图创建来源（不再经过后台解码工作池）。
    ///
    /// # Errors
    ///
    /// id 为空或全空白，或密度非有限/非正数时返回 [`UiError`]。
    pub fn from_decoded(
        id: impl Into<String>,
        version: u64,
        bitmap: ImageBitmap,
        density: f32,
    ) -> Result<Self, UiError> {
        let id = validate_source_id(id.into())?;
        validate_density(density)?;
        Self::assemble(
            id,
            version,
            None,
            vec![Variant {
                density,
                payload: VariantPayload::Decoded(bitmap),
                content_hash: 0,
            }],
        )
    }

    /// 追加一个编码字节的密度变体（例如 2 倍图）；已有来源的句柄保持不变。
    ///
    /// # Errors
    ///
    /// 密度非有限/非正数或与已有变体重复时返回 [`UiError`]。
    pub fn with_variant(self, density: f32, bytes: impl Into<Vec<u8>>) -> Result<Self, UiError> {
        validate_density(density)?;
        if self
            .inner
            .variants
            .iter()
            .any(|variant| (variant.density - density).abs() < f32::EPSILON)
        {
            return Err(UiError::new(format!(
                "来源 `{}` 已有密度为 {density} 的变体",
                self.inner.id
            )));
        }
        let mut variants = self.inner.variants.clone();
        variants.push(Variant {
            density,
            payload: VariantPayload::Encoded(Arc::from(bytes.into().into_boxed_slice())),
            content_hash: 0,
        });
        Self::assemble(
            self.inner.id.clone(),
            self.inner.version,
            self.inner.logical_size,
            variants,
        )
    }

    /// 声明清单里的固有逻辑尺寸（dp）；未声明时逻辑尺寸由像素尺寸 / 变体密度得到。
    ///
    /// # Errors
    ///
    /// 宽高非有限或非正数时返回 [`UiError`]。
    pub fn with_logical_size(self, logical_size: Size) -> Result<Self, UiError> {
        validate_size(logical_size, "来源固有逻辑尺寸")?;
        Self::assemble(
            self.inner.id.clone(),
            self.inner.version,
            Some(logical_size),
            self.inner.variants.clone(),
        )
    }

    fn assemble(
        id: String,
        version: u64,
        logical_size: Option<Size>,
        mut variants: Vec<Variant>,
    ) -> Result<Self, UiError> {
        for variant in &variants {
            validate_density(variant.density)?;
        }
        variants.sort_by(|left, right| {
            left.density
                .partial_cmp(&right.density)
                .unwrap_or(Ordering::Equal)
        });
        for pair in variants.windows(2) {
            if (pair[0].density - pair[1].density).abs() < f32::EPSILON {
                return Err(UiError::new(format!(
                    "来源 `{id}` 的密度变体重复：{}",
                    pair[0].density
                )));
            }
        }
        for variant in &mut variants {
            variant.content_hash = hash_variant(variant.density, &variant.payload);
        }
        let content_hash = hash_source(&variants);
        Ok(Self {
            inner: Arc::new(SourceInner {
                id,
                version,
                logical_size,
                variants,
                content_hash,
            }),
        })
    }

    /// 稳定的来源标识。
    #[must_use]
    pub fn id(&self) -> &str {
        &self.inner.id
    }

    /// 来源版本；与 id 一起组成来源身份。
    #[must_use]
    pub fn version(&self) -> u64 {
        self.inner.version
    }

    /// 内容哈希（FNV-1a 64 位）：由按密度排序的全部变体（密度 + 字节或像素）决定，
    /// 相同内容得到相同哈希，用于打包清单与资源层去重。
    #[must_use]
    pub fn content_hash(&self) -> u64 {
        self.inner.content_hash
    }

    /// 清单元数据里声明的固有逻辑尺寸（dp）；未声明时为 `None`。
    #[must_use]
    pub fn logical_size(&self) -> Option<Size> {
        self.inner.logical_size
    }

    /// 所有密度变体的密度（升序）。
    #[must_use]
    pub fn density_variants(&self) -> Vec<f32> {
        self.inner
            .variants
            .iter()
            .map(|variant| variant.density)
            .collect()
    }

    /// 选出覆盖请求密度的最小变体；没有更大变体时退回最大密度。
    fn variant_for_density(&self, density: f32) -> &Variant {
        self.inner
            .variants
            .iter()
            .find(|variant| variant.density >= density)
            .unwrap_or_else(|| {
                // 一定至少有一个变体；用最后一个（最大密度）兜底。
                self.inner
                    .variants
                    .last()
                    .unwrap_or(&self.inner.variants[0])
            })
    }
}

impl PartialEq for ImageSource {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.inner, &other.inner)
            || (self.inner.id == other.inner.id
                && self.inner.version == other.inner.version
                && self.inner.content_hash == other.inner.content_hash)
    }
}

impl Eq for ImageSource {}

impl fmt::Debug for ImageSource {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("ImageSource")
            .field("id", &self.inner.id)
            .field("version", &self.inner.version)
            .field("content_hash", &self.inner.content_hash)
            .field("logical_size", &self.inner.logical_size)
            .field("density_variants", &self.density_variants())
            .finish()
    }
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

// ---------- 运行时配置 ----------

/// [`ImageRuntime`] 的资源上限与工作池配置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageRuntimeConfig {
    cache_byte_limit: usize,
    max_concurrent_decodes: usize,
    max_source_bytes: usize,
    max_dimension: u32,
    max_pixels: u64,
}

impl ImageRuntimeConfig {
    /// 默认已解码内存缓存上限：32 MiB。
    pub const DEFAULT_CACHE_BYTES: usize = 32 * 1024 * 1024;
    /// 默认后台解码并发（工作线程数）：2。
    pub const DEFAULT_MAX_CONCURRENT_DECODES: usize = 2;
    /// 默认单个来源编码字节上限：64 MiB。
    pub const DEFAULT_MAX_SOURCE_BYTES: usize = 64 * 1024 * 1024;
    /// 默认单边最大像素：8192。
    pub const DEFAULT_MAX_DIMENSION: u32 = 8192;
    /// 默认最大像素数：16,777,216（约 4096×4096）。
    pub const DEFAULT_MAX_PIXELS: u64 = 16 * 1024 * 1024;

    /// 用默认限制构造配置。
    #[must_use]
    pub const fn new() -> Self {
        Self {
            cache_byte_limit: Self::DEFAULT_CACHE_BYTES,
            max_concurrent_decodes: Self::DEFAULT_MAX_CONCURRENT_DECODES,
            max_source_bytes: Self::DEFAULT_MAX_SOURCE_BYTES,
            max_dimension: Self::DEFAULT_MAX_DIMENSION,
            max_pixels: Self::DEFAULT_MAX_PIXELS,
        }
    }

    /// 设置已解码缓存字节上限（0 表示不保留未被显示引用的缓存）。
    #[must_use]
    pub const fn with_cache_byte_limit(mut self, bytes: usize) -> Self {
        self.cache_byte_limit = bytes;
        self
    }

    /// 设置后台解码并发（工作线程数）。
    #[must_use]
    pub const fn with_max_concurrent_decodes(mut self, count: usize) -> Self {
        self.max_concurrent_decodes = count;
        self
    }

    /// 设置单个来源的编码字节上限。
    #[must_use]
    pub const fn with_max_source_bytes(mut self, bytes: usize) -> Self {
        self.max_source_bytes = bytes;
        self
    }

    /// 设置单边最大像素与最大像素数。
    #[must_use]
    pub const fn with_decode_limits(mut self, max_dimension: u32, max_pixels: u64) -> Self {
        self.max_dimension = max_dimension;
        self.max_pixels = max_pixels;
        self
    }

    /// 已解码缓存字节上限。
    #[must_use]
    pub const fn cache_byte_limit(self) -> usize {
        self.cache_byte_limit
    }

    /// 后台解码并发（工作线程数）。
    #[must_use]
    pub const fn max_concurrent_decodes(self) -> usize {
        self.max_concurrent_decodes
    }

    /// 单个来源编码字节上限。
    #[must_use]
    pub const fn max_source_bytes(self) -> usize {
        self.max_source_bytes
    }

    /// 单边最大像素。
    #[must_use]
    pub const fn max_dimension(self) -> u32 {
        self.max_dimension
    }

    /// 最大像素数。
    #[must_use]
    pub const fn max_pixels(self) -> u64 {
        self.max_pixels
    }

    fn validate(self) -> Result<(), UiError> {
        if self.max_concurrent_decodes == 0 || self.max_concurrent_decodes > 32 {
            return Err(UiError::new(format!(
                "后台解码并发必须在 1..=32 内，收到 {}",
                self.max_concurrent_decodes
            )));
        }
        if self.max_source_bytes == 0 {
            return Err(UiError::new("单个来源编码字节上限必须大于 0"));
        }
        if self.max_dimension == 0 || self.max_pixels == 0 {
            return Err(UiError::new("解码尺寸/像素上限必须大于 0"));
        }
        Ok(())
    }
}

impl Default for ImageRuntimeConfig {
    fn default() -> Self {
        Self::new()
    }
}

// ---------- 测试用可控解码闸门（仅 test-support） ----------

/// 测试专用的解码闸门：让后台解码工作线程在进入解码前阻塞，直到 [`release`](Self::release)。
///
/// 只在 `test-support` 特性下存在，供真实运行时测试验证“UI 线程不阻塞”、并发合并与取消/陈旧
/// 结果；生产构建没有任何闸门。通过 [`ImageRuntime::with_test_gate`] 安装到运行时。
#[cfg(feature = "test-support")]
#[derive(Clone, Default)]
pub struct ImageDecodeGate {
    inner: Arc<GateState>,
}

#[cfg(feature = "test-support")]
#[derive(Default)]
struct GateState {
    state: Mutex<GateInner>,
    cv: Condvar,
}

#[cfg(feature = "test-support")]
#[derive(Default)]
struct GateInner {
    open: bool,
    reached: usize,
    waiting: usize,
}

#[cfg(feature = "test-support")]
impl ImageDecodeGate {
    /// 新建一个初始关闭的闸门（后台解码会在进入解码前等待）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 重新关闭闸门：之后到达的解码线程会阻塞，直到再次 [`release`](Self::release)。
    pub fn close(&self) {
        let mut inner = lock(&self.inner.state);
        inner.open = false;
    }

    /// 打开闸门并唤醒所有等待中的解码线程；之后到达的线程直接通过。
    pub fn release(&self) {
        let mut inner = lock(&self.inner.state);
        inner.open = true;
        self.inner.cv.notify_all();
    }

    /// 已到达解码闸门的线程累计数（包括已放行的）。
    #[must_use]
    pub fn reached(&self) -> usize {
        lock(&self.inner.state).reached
    }

    /// 在 `timeout` 内等待所有已到达的线程离开闸门等待区（用于放行后安全地重新关闭闸门）。
    #[must_use]
    pub fn wait_idle(&self, timeout: Duration) -> bool {
        let deadline = std::time::Instant::now() + timeout;
        let mut inner = lock(&self.inner.state);
        loop {
            if inner.waiting == 0 {
                return true;
            }
            let now = std::time::Instant::now();
            if now >= deadline {
                return false;
            }
            let (next, _timeout) = self
                .inner
                .cv
                .wait_timeout(inner, deadline - now)
                .unwrap_or_else(PoisonError::into_inner);
            inner = next;
        }
    }

    /// 在 `timeout` 内等待累计到达数至少为 `count`；超时返回 `false`。
    #[must_use]
    pub fn wait_reached(&self, count: usize, timeout: Duration) -> bool {
        if count == 0 {
            return true;
        }
        let deadline = std::time::Instant::now() + timeout;
        let mut inner = lock(&self.inner.state);
        loop {
            if inner.reached >= count {
                return true;
            }
            let now = std::time::Instant::now();
            if now >= deadline {
                return false;
            }
            let (next, _timeout) = self
                .inner
                .cv
                .wait_timeout(inner, deadline - now)
                .unwrap_or_else(PoisonError::into_inner);
            inner = next;
        }
    }

    /// 工作线程到达闸门并等待放行。
    pub(crate) fn arrive_and_wait(&self) {
        let mut inner = lock(&self.inner.state);
        inner.reached += 1;
        inner.waiting += 1;
        self.inner.cv.notify_all();
        while !inner.open {
            inner = self
                .inner
                .cv
                .wait(inner)
                .unwrap_or_else(PoisonError::into_inner);
        }
        inner.waiting = inner.waiting.saturating_sub(1);
        self.inner.cv.notify_all();
    }
}

/// 测试支持：为之后创建的运行时图像阶段安装解码闸门（进程级，仅 `test-support`）。
///
/// ViewHost 等真实窗口运行时的图像阶段由适配层内部创建；测试在创建窗口/会话前调用本函数并
/// 传入一个 `ImageDecodeGate`，即可确定性地捕获 Loading 占位、验证 UI 不阻塞与卸载取消；
/// `None` 清除。显式经 `ImageRuntime::with_test_gate` 安装的闸门与此独立。
#[cfg(feature = "test-support")]
static RUNTIME_IMAGE_GATE: Mutex<Option<ImageDecodeGate>> = Mutex::new(None);

/// 测试支持：设置/清除运行时图像阶段的进程级解码闸门（仅 `test-support`）。
///
/// # Panics
///
/// 不 panic；闸门锁中毒时按内部状态继续。
#[cfg(feature = "test-support")]
pub fn set_runtime_image_decode_gate(gate: Option<ImageDecodeGate>) {
    *lock(&RUNTIME_IMAGE_GATE) = gate;
}

/// crate 内：读取运行时图像阶段的测试用解码闸门。
#[cfg(feature = "test-support")]
pub(crate) fn runtime_image_decode_gate() -> Option<ImageDecodeGate> {
    lock(&RUNTIME_IMAGE_GATE).clone()
}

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

// ---------- 句柄与轮询报告 ----------

/// 运行时本地的 Image 句柄（Copy）；卸载或复用槽位后旧句柄失效。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImageHandle {
    index: usize,
    generation: u32,
}

/// 一次 [`ImageRuntime::poll`] / [`poll_wait`](ImageRuntime::poll_wait) 的摘要。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImagePoll {
    completed_jobs: usize,
    changed_handles: Vec<ImageHandle>,
}

impl ImagePoll {
    /// 本次轮询实际应用到存活请求的解码完成数（取消/陈旧完成不计）。
    #[must_use]
    pub const fn completed_jobs(&self) -> usize {
        self.completed_jobs
    }

    /// 本次轮询因完成而改变状态或事件的句柄。
    #[must_use]
    pub fn changed_handles(&self) -> &[ImageHandle] {
        &self.changed_handles
    }
}

// ---------- 内部状态 ----------

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct SourceKey {
    id: String,
    version: u64,
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct RequestKey {
    source: SourceKey,
    variant_hash: u64,
    density_bits: u32,
    max_pixels: Option<(u32, u32)>,
}

#[derive(Clone, Debug)]
struct DecodedPayload {
    bitmap: ImageBitmap,
    metadata: ImageMetadata,
}

struct Job {
    id: u64,
    key: RequestKey,
    source: SourceKey,
    bytes: Arc<[u8]>,
    density: f32,
    declared_logical: Option<Size>,
    options: ImageRequestOptions,
    cancelled: Arc<AtomicBool>,
}

struct CompletedJob {
    id: u64,
    key: RequestKey,
    source: SourceKey,
    result: Result<DecodedPayload, UiError>,
}

#[derive(Default)]
struct JobQueue {
    jobs: VecDeque<Job>,
    shutdown: bool,
}

struct WorkerShared {
    queue: Mutex<JobQueue>,
    cv: Condvar,
    sender: Sender<CompletedJob>,
    config: ImageRuntimeConfig,
    gate: GateSlot,
    /// 解码完成唤醒回调（运行时的窗口适配层安装；后台任务把完成结果送入通道后调用）。
    wake: Mutex<Option<Arc<dyn Fn() + Send + Sync>>>,
}

struct CacheEntry {
    bitmap: ImageBitmap,
    metadata: ImageMetadata,
    bytes: usize,
    pins: usize,
    last_used: u64,
}

#[derive(Default)]
struct Cache {
    entries: HashMap<RequestKey, CacheEntry>,
    total_bytes: usize,
    tick: u64,
}

struct InflightJob {
    job_id: u64,
    subscribers: Vec<usize>,
    cancelled: Arc<AtomicBool>,
}

struct HandleSlot {
    generation: u32,
    mounted: bool,
    visible: bool,
    source: Option<ImageSource>,
    options: ImageRequestOptions,
    state: ImageState,
    request: Option<RequestKey>,
    job_id: Option<u64>,
    bitmap: Option<ImageBitmap>,
    metadata: Option<ImageMetadata>,
    event: Option<ImageEvent>,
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

/// 每窗口的图像运行时：后台解码池、请求合并、取消、内存缓存、失败记录与事件轮询。
///
/// 运行时不是全局资源，也不跨窗口共享。它只做资源与状态管理，不接触 GPUI、窗口系统或绘制；
/// M5 的 Image 组件与适配层把它的状态、位图和几何接到界面。
pub struct ImageRuntime {
    config: ImageRuntimeConfig,
    shared: Arc<WorkerShared>,
    completion_rx: Receiver<CompletedJob>,
    workers: Vec<JoinHandle<()>>,
    handles: Vec<HandleSlot>,
    free_slots: Vec<usize>,
    inflight: HashMap<RequestKey, InflightJob>,
    cache: Cache,
    failures: HashSet<SourceKey>,
    next_job_id: u64,
}

impl ImageRuntime {
    /// 用默认配置创建工作池与空的每窗口缓存。
    ///
    /// # Errors
    ///
    /// 工作线程创建失败时返回 [`UiError`]。
    pub fn new() -> Result<Self, UiError> {
        Self::with_config(ImageRuntimeConfig::new())
    }

    /// 用给定配置创建工作池与空的每窗口缓存。
    ///
    /// # Errors
    ///
    /// 配置非法（并发不在 1..=32、尺寸/字节上限为 0）或工作线程创建失败时返回 [`UiError`]。
    pub fn with_config(config: ImageRuntimeConfig) -> Result<Self, UiError> {
        Self::create(config, GateSlot::default())
    }

    /// 测试专用：在工作池上安装一个可控解码闸门（仅 `test-support` 特性）。
    ///
    /// # Errors
    ///
    /// 配置非法或工作线程创建失败时返回 [`UiError`]。
    #[cfg(feature = "test-support")]
    pub fn with_test_gate(
        config: ImageRuntimeConfig,
        gate: ImageDecodeGate,
    ) -> Result<Self, UiError> {
        Self::create(config, Some(gate))
    }

    fn create(config: ImageRuntimeConfig, gate: GateSlot) -> Result<Self, UiError> {
        config.validate()?;
        let (sender, completion_rx) = mpsc::channel();
        let shared = Arc::new(WorkerShared {
            queue: Mutex::new(JobQueue::default()),
            cv: Condvar::new(),
            sender,
            config,
            gate,
            wake: Mutex::new(None),
        });
        let mut workers = Vec::with_capacity(config.max_concurrent_decodes);
        for index in 0..config.max_concurrent_decodes {
            let worker_shared = Arc::clone(&shared);
            match thread::Builder::new()
                .name(format!("gelv-image-{index}"))
                .spawn(move || worker_loop(&worker_shared))
            {
                Ok(worker) => workers.push(worker),
                Err(error) => {
                    {
                        let mut queue = lock(&shared.queue);
                        queue.shutdown = true;
                        queue.jobs.clear();
                        shared.cv.notify_all();
                    }
                    for worker in workers {
                        let _ = worker.join();
                    }
                    return Err(UiError::new(format!("创建图像解码工作线程失败：{error}")));
                }
            }
        }
        Ok(Self {
            config,
            shared,
            completion_rx,
            workers,
            handles: Vec::new(),
            free_slots: Vec::new(),
            inflight: HashMap::new(),
            cache: Cache::default(),
            failures: HashSet::new(),
            next_job_id: 0,
        })
    }

    /// 当前配置（只读副本）。
    #[must_use]
    pub const fn config(&self) -> ImageRuntimeConfig {
        self.config
    }

    /// 安装解码完成唤醒回调（窗口适配层用）：后台任务把完成结果送入通道后调用。
    ///
    /// 回调在 worker 线程执行，必须是非阻塞的唤醒（如通知消息邮箱请求一帧），且不会改变
    /// `poll` 的语义；未安装时完成结果只等待下一次 `poll`。
    pub(crate) fn set_wake(&self, wake: Arc<dyn Fn() + Send + Sync>) {
        *lock(&self.shared.wake) = Some(wake);
    }

    /// 挂载一个 Image：创建句柄并立即从缓存/失败记录/进行中的同键请求决定初始状态。
    ///
    /// 缓存命中时句柄直接处于 [`ImageState::Loaded`] 并排入一次 [`ImageEvent::Load`]；
    /// 否则为 [`ImageState::Loading`] 并（在需要时）排队一个后台解码请求。
    #[must_use]
    pub fn mount(&mut self, source: ImageSource, options: ImageRequestOptions) -> ImageHandle {
        let index = if let Some(index) = self.free_slots.pop() {
            let slot = &mut self.handles[index];
            slot.generation = slot.generation.wrapping_add(1).max(1);
            slot.mounted = true;
            slot.visible = true;
            slot.source = Some(source);
            slot.options = options;
            slot.state = ImageState::Loading;
            slot.request = None;
            slot.job_id = None;
            slot.bitmap = None;
            slot.metadata = None;
            slot.event = None;
            index
        } else {
            let index = self.handles.len();
            self.handles.push(HandleSlot {
                generation: 1,
                mounted: true,
                visible: true,
                source: Some(source),
                options,
                state: ImageState::Loading,
                request: None,
                job_id: None,
                bitmap: None,
                metadata: None,
                event: None,
            });
            index
        };
        let handle = ImageHandle {
            index,
            generation: self.handles[index].generation,
        };
        self.start_request(index);
        handle
    }

    /// 卸载一个 Image：释放来源引用、取消未完成请求、解除缓存固定并丢弃未交付事件。
    ///
    /// 卸载后该句柄的所有查询返回 `None`/`false`，不会再收到任何回调事件。返回该句柄此前是否有效。
    pub fn unmount(&mut self, handle: ImageHandle) -> bool {
        let Some(index) = self.valid_index(handle) else {
            return false;
        };
        self.release_request(index);
        let slot = &mut self.handles[index];
        slot.mounted = false;
        slot.visible = false;
        slot.source = None;
        slot.state = ImageState::Empty;
        slot.event = None;
        self.free_slots.push(index);
        true
    }

    /// 切换来源（`None` 回到 empty）；旧请求被取消，旧结果与旧事件不会落到新来源。
    ///
    /// 传入与当前身份相同的来源是空操作（不重启请求、不重复交付事件）。返回句柄是否有效。
    pub fn set_source(&mut self, handle: ImageHandle, source: Option<ImageSource>) -> bool {
        let Some(index) = self.valid_index(handle) else {
            return false;
        };
        if self.handles[index].source == source {
            return true;
        }
        self.release_request(index);
        let slot = &mut self.handles[index];
        slot.source = source;
        slot.state = if slot.source.is_some() {
            ImageState::Loading
        } else {
            ImageState::Empty
        };
        if slot.visible && slot.source.is_some() {
            self.start_request(index);
        }
        true
    }

    /// 修改请求选项（密度/目标像素）；键变化时取消旧请求并重新开始。
    ///
    /// 与当前选项相同是空操作。返回句柄是否有效。
    pub fn set_request_options(
        &mut self,
        handle: ImageHandle,
        options: ImageRequestOptions,
    ) -> bool {
        let Some(index) = self.valid_index(handle) else {
            return false;
        };
        if self.handles[index].options == options {
            return true;
        }
        self.release_request(index);
        let slot = &mut self.handles[index];
        slot.options = options;
        slot.state = if slot.source.is_some() {
            ImageState::Loading
        } else {
            ImageState::Empty
        };
        if slot.visible && slot.source.is_some() {
            self.start_request(index);
        }
        true
    }

    /// 设置可见性：隐藏时取消请求、释放缓存固定并丢弃像素；再次可见时按缓存/解码重新请求。
    ///
    /// 隐藏不是交互状态，只是虚拟化回收/不可见时的取消路径。返回句柄是否有效。
    pub fn set_visible(&mut self, handle: ImageHandle, visible: bool) -> bool {
        let Some(index) = self.valid_index(handle) else {
            return false;
        };
        if self.handles[index].visible == visible {
            return true;
        }
        if !visible {
            self.release_request(index);
            let slot = &mut self.handles[index];
            slot.visible = false;
            slot.event = None;
            slot.state = if slot.source.is_some() {
                ImageState::Loading
            } else {
                ImageState::Empty
            };
            return true;
        }
        self.handles[index].visible = true;
        self.handles[index].state = if self.handles[index].source.is_some() {
            ImageState::Loading
        } else {
            ImageState::Empty
        };
        if self.handles[index].source.is_some() {
            self.start_request(index);
        }
        true
    }

    /// 查询句柄当前状态；句柄无效或已卸载时为 `None`。
    #[must_use]
    pub fn state(&self, handle: ImageHandle) -> Option<ImageState> {
        self.slot(handle).map(|slot| slot.state)
    }

    /// 查询已就绪位图（`Loaded` 时为 `Some`）；共享同一份引用计数缓冲。
    #[must_use]
    pub fn bitmap(&self, handle: ImageHandle) -> Option<ImageBitmap> {
        self.slot(handle).and_then(|slot| slot.bitmap.clone())
    }

    /// 查询已解码元数据（`Loaded` 时为 `Some`）。
    #[must_use]
    pub fn metadata(&self, handle: ImageHandle) -> Option<ImageMetadata> {
        self.slot(handle).and_then(|slot| slot.metadata)
    }

    /// 取走当前请求待交付的事件；每个请求最多一次，取走后再次调用为 `None`。
    pub fn take_event(&mut self, handle: ImageHandle) -> Option<ImageEvent> {
        let index = self.valid_index(handle)?;
        self.handles[index].event.take()
    }

    /// 轮询已完成的解码并应用到存活请求（非阻塞）。
    ///
    /// 不依赖事件循环；宿主可以在每帧调用。返回本次应用的完成数与变化句柄。
    pub fn poll(&mut self) -> ImagePoll {
        self.drain_completions(None)
    }

    /// 最多等待 `timeout` 让至少一个解码完成，再排空其余完成（测试/无事件循环宿主用）。
    ///
    /// 超时未完成时返回空摘要；这不是轮询的必需路径，普通渲染循环使用 [`poll`](Self::poll)。
    pub fn poll_wait(&mut self, timeout: Duration) -> ImagePoll {
        match self.completion_rx.recv_timeout(timeout) {
            Ok(first) => self.drain_completions(Some(first)),
            Err(RecvTimeoutError::Timeout | RecvTimeoutError::Disconnected) => ImagePoll::default(),
        }
    }

    /// 当前缓存的已解码字节总数（显示中的固定条目也计入）。
    #[must_use]
    pub const fn cache_bytes(&self) -> usize {
        self.cache.total_bytes
    }

    /// 当前缓存条目数。
    #[must_use]
    pub fn cache_entry_count(&self) -> usize {
        self.cache.entries.len()
    }

    /// 某个来源 + 请求选项是否命中已解码缓存（不改变 LRU 顺序）。
    #[must_use]
    pub fn is_cached(&self, source: &ImageSource, options: ImageRequestOptions) -> bool {
        let key = request_key(source, options);
        self.cache.entries.contains_key(&key)
    }

    /// 读取已缓存元数据（布局前可查询固有尺寸，不改变 LRU 顺序）。
    #[must_use]
    pub fn cached_metadata(
        &self,
        source: &ImageSource,
        options: ImageRequestOptions,
    ) -> Option<ImageMetadata> {
        let key = request_key(source, options);
        self.cache.entries.get(&key).map(|entry| entry.metadata)
    }

    /// 清空未被显示固定（`pins == 0`）的缓存条目；返回移除的条目数。
    ///
    /// 显示中的条目固定不淘汰，仍由对应 Image 在卸载/隐藏/切换时释放；宿主退出登录等隐私清空
    /// 场景应先卸载 Image 再调用本方法（或使用 [`clear`](Self::clear)）。
    pub fn clear_cache(&mut self) -> usize {
        let before = self.cache.entries.len();
        self.cache.entries.retain(|_, entry| entry.pins > 0);
        self.cache.total_bytes = self.cache.entries.values().map(|entry| entry.bytes).sum();
        before - self.cache.entries.len()
    }

    /// 清除全部失败记录；返回被清除的来源数。之后同一坏来源会重新请求解码。
    pub fn clear_failures(&mut self) -> usize {
        let count = self.failures.len();
        self.failures.clear();
        count
    }

    /// 清空可清空的缓存并清除全部失败记录；返回移除的缓存条目数。
    pub fn clear(&mut self) -> usize {
        let removed = self.clear_cache();
        self.failures.clear();
        removed
    }

    fn valid_index(&self, handle: ImageHandle) -> Option<usize> {
        let slot = self.handles.get(handle.index)?;
        (slot.mounted && slot.generation == handle.generation).then_some(handle.index)
    }

    fn slot(&self, handle: ImageHandle) -> Option<&HandleSlot> {
        let slot = self.handles.get(handle.index)?;
        (slot.mounted && slot.generation == handle.generation).then_some(slot)
    }

    /// 开始（或从缓存/失败记录/进行中请求解析）当前槽位的请求。调用前旧请求必须已释放。
    ///
    /// 四种分支（失败记录、缓存命中、合并到进行中请求、新建请求）在一个入口里按优先级线性排列，
    /// 拆成多个辅助函数会让状态释放/订阅的先后更难核对，因此整体放行 `too_many_lines`。
    #[allow(clippy::too_many_lines)]
    fn start_request(&mut self, index: usize) {
        let Some(slot) = self.handles.get(index) else {
            return;
        };
        if !slot.mounted || !slot.visible {
            return;
        }
        let Some(source) = slot.source.clone() else {
            self.handles[index].state = ImageState::Empty;
            return;
        };
        let options = slot.options;
        let source_key = SourceKey {
            id: source.id().to_owned(),
            version: source.version(),
        };
        if self.failures.contains(&source_key) {
            let slot = &mut self.handles[index];
            slot.state = ImageState::Error;
            slot.event = Some(ImageEvent::Error);
            slot.request = None;
            slot.job_id = None;
            slot.bitmap = None;
            slot.metadata = None;
            return;
        }
        let key = request_key(&source, options);
        if let Some((bitmap, metadata)) = self.cache.touch(&key) {
            self.cache.pin(&key);
            let slot = &mut self.handles[index];
            slot.state = ImageState::Loaded;
            slot.bitmap = Some(bitmap);
            slot.metadata = Some(metadata);
            slot.request = Some(key);
            slot.job_id = None;
            slot.event = Some(ImageEvent::Load);
            self.evict_to_budget();
            return;
        }
        if let Some(inflight) = self.inflight.get_mut(&key) {
            inflight.subscribers.push(index);
            let job_id = inflight.job_id;
            let slot = &mut self.handles[index];
            slot.state = ImageState::Loading;
            slot.request = Some(key);
            slot.job_id = Some(job_id);
            slot.bitmap = None;
            slot.metadata = None;
            slot.event = None;
            return;
        }
        let variant = source.variant_for_density(options.density()).clone();
        match variant.payload {
            VariantPayload::Decoded(bitmap) => {
                let logical_size = source.logical_size().unwrap_or_else(|| {
                    Size::new(
                        f64::from(bitmap.width()) / f64::from(variant.density),
                        f64::from(bitmap.height()) / f64::from(variant.density),
                    )
                });
                let metadata = ImageMetadata {
                    pixel_size: bitmap.pixel_size(),
                    logical_size,
                    density: variant.density,
                    format: None,
                };
                self.cache.insert(key.clone(), bitmap.clone(), metadata, 1);
                let slot = &mut self.handles[index];
                slot.state = ImageState::Loaded;
                slot.bitmap = Some(bitmap);
                slot.metadata = Some(metadata);
                slot.request = Some(key);
                slot.job_id = None;
                slot.event = Some(ImageEvent::Load);
                self.evict_to_budget();
            }
            VariantPayload::Encoded(bytes) => {
                let job_id = self.next_job_id;
                self.next_job_id = self.next_job_id.wrapping_add(1);
                let cancelled = Arc::new(AtomicBool::new(false));
                let job = Job {
                    id: job_id,
                    key: key.clone(),
                    source: source_key,
                    bytes,
                    density: variant.density,
                    declared_logical: source.logical_size(),
                    options,
                    cancelled: Arc::clone(&cancelled),
                };
                self.inflight.insert(
                    key.clone(),
                    InflightJob {
                        job_id,
                        subscribers: vec![index],
                        cancelled,
                    },
                );
                {
                    let slot = &mut self.handles[index];
                    slot.state = ImageState::Loading;
                    slot.request = Some(key);
                    slot.job_id = Some(job_id);
                    slot.bitmap = None;
                    slot.metadata = None;
                    slot.event = None;
                }
                {
                    let mut queue = lock(&self.shared.queue);
                    queue.jobs.push_back(job);
                    self.shared.cv.notify_one();
                }
            }
        }
    }

    /// 释放句柄当前的请求订阅、进行中/已完成像素、缓存固定与未交付事件（不改 `mounted`/`visible`）。
    fn release_request(&mut self, index: usize) {
        let Some(slot) = self.handles.get(index) else {
            return;
        };
        let request = slot.request.clone();
        let job_id = slot.job_id;
        let was_loaded = slot.state == ImageState::Loaded;
        if let Some(key) = request {
            if let Some(job_id) = job_id
                && let Some(inflight) = self.inflight.get_mut(&key)
                && inflight.job_id == job_id
            {
                inflight
                    .subscribers
                    .retain(|&subscriber| subscriber != index);
                if inflight.subscribers.is_empty() {
                    inflight.cancelled.store(true, AtomicOrdering::Release);
                    self.inflight.remove(&key);
                }
            }
            if was_loaded {
                self.cache.unpin(&key);
            }
        }
        if let Some(slot) = self.handles.get_mut(index) {
            slot.request = None;
            slot.job_id = None;
            slot.bitmap = None;
            slot.metadata = None;
            slot.event = None;
        }
        if was_loaded {
            self.evict_to_budget();
        }
    }

    fn drain_completions(&mut self, first: Option<CompletedJob>) -> ImagePoll {
        let mut report = ImagePoll::default();
        if let Some(completion) = first {
            apply_completion(self, completion, &mut report);
        }
        while let Ok(completion) = self.completion_rx.try_recv() {
            apply_completion(self, completion, &mut report);
        }
        report
    }

    /// 在未固定（`pins == 0`）条目中淘汰最久未使用的，直到回到字节预算内或无可淘汰项。
    fn evict_to_budget(&mut self) {
        while self.cache.total_bytes > self.config.cache_byte_limit {
            let candidate = self
                .cache
                .entries
                .iter()
                .filter(|(_, entry)| entry.pins == 0)
                .min_by_key(|(_, entry)| entry.last_used)
                .map(|(key, _)| key.clone());
            let Some(key) = candidate else {
                break;
            };
            if let Some(entry) = self.cache.entries.remove(&key) {
                self.cache.total_bytes = self.cache.total_bytes.saturating_sub(entry.bytes);
            }
        }
    }
}

impl Drop for ImageRuntime {
    fn drop(&mut self) {
        {
            let mut queue = lock(&self.shared.queue);
            queue.shutdown = true;
            queue.jobs.clear();
            self.shared.cv.notify_all();
        }
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

impl Cache {
    /// 命中时更新 LRU 时间并返回位图/元数据克隆；未命中不修改任何条目。
    fn touch(&mut self, key: &RequestKey) -> Option<(ImageBitmap, ImageMetadata)> {
        self.tick = self.tick.wrapping_add(1);
        let entry = self.entries.get_mut(key)?;
        entry.last_used = self.tick;
        Some((entry.bitmap.clone(), entry.metadata))
    }

    /// 插入已解码条目并指定初始固定引用数（显示中的句柄数）。
    fn insert(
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
    fn pin(&mut self, key: &RequestKey) {
        if let Some(entry) = self.entries.get_mut(key) {
            entry.pins += 1;
        }
    }

    /// 释放一个显示固定引用；条目本身留给 LRU 淘汰或后续复用。
    fn unpin(&mut self, key: &RequestKey) {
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

// ---------- Image 节点、挂载协议与场景（crate 内；供运行时挂载、适配层绘制与后续 M5 组件） ----------

/// Image 节点的 crate 内描述（未来公开 Image 组件的原语表示，不进入公开 API）。
///
/// 对应 image-assets.md §3/§4/§8：来源句柄、适合模式、圆角 token、盒子规则（显式宽高或由来源/缓存
/// 元数据给出固有逻辑尺寸）、alt/装饰二选一属性，以及 on_load/on_error 消息槽位。语义树、错误图标
/// 与短文案由后续组件/语义任务叠加；本节点只携带与布局/绘制/回调相关的属性。
#[derive(Clone)]
pub(crate) struct ImageNode<M: Clone + 'static> {
    /// 来源；None 表示 Empty（保留盒子，不画占位）。
    pub(crate) source: Option<ImageSource>,
    /// 适合模式（默认 Cover）。
    pub(crate) fit: ImageFit,
    /// 圆角 token；None 表示直角（不裁剪圆角）。
    pub(crate) radius: Option<Token<Length>>,
    /// 显式宽（dp）；None 由固有逻辑尺寸决定。
    pub(crate) width: Option<f64>,
    /// 显式高（dp）；None 由固有逻辑尺寸决定。
    pub(crate) height: Option<f64>,
    /// 布局叶宽度规则（公开 `ImageView::width(SizeRule)`；None 时看 legacy `width`，都无则默认 Hug）。
    pub(crate) width_rule: Option<SizeRule>,
    /// 布局叶高度规则（公开 `ImageView::height(SizeRule)`；None 时看 legacy `height`，都无则默认 Hug）。
    pub(crate) height_rule: Option<SizeRule>,
    /// 信息性 alt（非空）；与 decorative 二选一。
    pub(crate) alt: Option<String>,
    /// 显式装饰性（对辅助技术隐藏）；与 alt 二选一。
    pub(crate) decorative: bool,
    /// loaded 首次成立时的消息；运行时或测试驱动取用。
    pub(crate) on_load: Option<M>,
    /// error 首次成立时的消息。
    pub(crate) on_error: Option<M>,
}

// 节点 builder 方法供本模块协议、测试与后续 M5 组件的 crate 内包装使用；当前批次部分方法只在
// 测试或后续任务消费，整体放行 dead_code。
#[allow(dead_code)]
impl<M: Clone + 'static> ImageNode<M> {
    /// 以来源构造 Image 节点：默认 Cover、无圆角、无显式尺寸、无回调；alt/装饰由调用方二选一。
    #[must_use]
    pub(crate) fn new(source: ImageSource) -> Self {
        Self {
            source: Some(source),
            fit: ImageFit::Cover,
            radius: None,
            width: None,
            height: None,
            width_rule: None,
            height_rule: None,
            alt: None,
            decorative: false,
            on_load: None,
            on_error: None,
        }
    }

    /// 无来源（Empty）的 Image 节点：保留调用方给出的盒子，不画占位，不产生语义节点。
    #[must_use]
    pub(crate) fn empty() -> Self {
        Self {
            source: None,
            fit: ImageFit::Cover,
            radius: None,
            width: None,
            height: None,
            width_rule: None,
            height_rule: None,
            alt: None,
            decorative: false,
            on_load: None,
            on_error: None,
        }
    }

    /// 设置适合模式。
    #[must_use]
    pub(crate) fn fit(mut self, fit: ImageFit) -> Self {
        self.fit = fit;
        self
    }

    /// 设置圆角 token。
    #[must_use]
    pub(crate) fn radius(mut self, radius: Token<Length>) -> Self {
        self.radius = Some(radius);
        self
    }

    /// 设置显式宽（dp；legacy/测试路径，清掉宽度规则）。
    #[must_use]
    pub(crate) fn width(mut self, width: f64) -> Self {
        self.width = Some(width);
        self.width_rule = None;
        self
    }

    /// 设置显式高（dp；legacy/测试路径，清掉高度规则）。
    #[must_use]
    pub(crate) fn height(mut self, height: f64) -> Self {
        self.height = Some(height);
        self.height_rule = None;
        self
    }

    /// 设置布局叶宽度规则（公开低层原语 `ImageView::width`；`SizeRule` 闭集，规则优先于 legacy dp）。
    #[must_use]
    pub(crate) fn width_rule(mut self, rule: SizeRule) -> Self {
        self.width_rule = Some(rule);
        self.width = None;
        self
    }

    /// 设置布局叶高度规则（公开低层原语 `ImageView::height`）。
    #[must_use]
    pub(crate) fn height_rule(mut self, rule: SizeRule) -> Self {
        self.height_rule = Some(rule);
        self.height = None;
        self
    }

    /// 设置信息性 alt（非空文本）；同时清除装饰性声明。
    #[must_use]
    pub(crate) fn alt(mut self, alt: impl Into<String>) -> Self {
        self.alt = Some(alt.into());
        self.decorative = false;
        self
    }

    /// 声明为装饰性；同时清除 alt。
    #[must_use]
    pub(crate) fn decorative(mut self) -> Self {
        self.decorative = true;
        self.alt = None;
        self
    }

    /// 设置 loaded 回调消息。
    #[must_use]
    pub(crate) fn on_load(mut self, message: M) -> Self {
        self.on_load = Some(message);
        self
    }

    /// 设置 error 回调消息。
    #[must_use]
    pub(crate) fn on_error(mut self, message: M) -> Self {
        self.on_error = Some(message);
        self
    }

    /// 解析布局盒子（dp）：显式宽高优先；缺的边按固有逻辑尺寸等比补齐；无显式尺寸时取固有尺寸。
    ///
    /// 固有逻辑尺寸来自已缓存元数据（若已缓存）或来源声明（ImageSource::logical_size）；两者都没有
    /// 且宽高不完整时返回可读 UiError，不等待像素撑开布局（image-assets.md §3）。
    pub(crate) fn resolve_box(&self, cached: Option<ImageMetadata>) -> Result<Size, UiError> {
        let intrinsic = cached
            .map(ImageMetadata::logical_size)
            .or_else(|| self.source.as_ref().and_then(ImageSource::logical_size));
        let (width, height) = match (self.width, self.height, intrinsic) {
            (Some(width), Some(height), _) => (width, height),
            (Some(width), None, Some(size)) => (width, width * size.height / size.width),
            (None, Some(height), Some(size)) => (height * size.width / size.height, height),
            (None, None, Some(size)) => (size.width, size.height),
            _ => {
                return Err(UiError::new(
                    "Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源",
                ));
            }
        };
        if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
            return Err(UiError::new(format!(
                "Image 的盒子宽高必须是有限正数，收到 {width}×{height}"
            )));
        }
        Ok(Size::new(width, height))
    }
}

impl<M: Clone + 'static> ElementNode<M> for ImageNode<M> {
    /// alt 二选一校验：没有非空 alt 也没有显式装饰性声明是作者用法错误（image-assets.md §8）。
    fn diagnostic(&self) -> Option<String> {
        if self.decorative
            || self
                .alt
                .as_deref()
                .is_some_and(|alt| !alt.trim().is_empty())
        {
            None
        } else {
            Some("Image 必须提供非空 alt 或显式声明为装饰性".to_owned())
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "image"
    }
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

/// 测试支持：构造一个 Image 根元素（ViewHost/ViewSession 真实窗口图像测试入口，仅 `test-support`）。
///
/// 正式公开的 `Image` 组件（M5 批 1）将提供契约 Builder 并重导出；本函数只是测试用的最小构造器：
/// 显式宽高、Cover、无圆角、装饰性、可选 on_load/on_error 消息。
#[cfg(feature = "test-support")]
pub fn test_image_element<M: Clone + 'static>(
    source: ImageSource,
    width: f64,
    height: f64,
    on_load: Option<M>,
    on_error: Option<M>,
) -> Element<M> {
    let mut node = ImageNode::<M>::new(source)
        .width(width)
        .height(height)
        .decorative();
    if let Some(message) = on_load {
        node = node.on_load(message);
    }
    if let Some(message) = on_error {
        node = node.on_error(message);
    }
    Element::from(node)
}

// ---------- 公开低层图像元素原语（供 M5 `Image` 组件包装） ----------

/// 低层公开图像元素原语：把来源、适合模式、圆角 token、尺寸规则与回调消息组成可直接嵌入
/// `Element<M>` 的图像叶，供 M5 `gelv_components` 的 `Image` 组件一对一转发。
///
/// - [`ImageView::new`]`(source, alt)` 是信息性图像（alt 经 [`AccessibleName`] 校验非空）；
///   [`ImageView::decorative`]`(source)` 声明装饰性（语义隐藏）。未提供非空 alt 且未声明装饰性时
///   `Element::validate()` 返回诊断「Image 必须提供非空 alt 或显式声明为装饰性」。
/// - `fit` 默认 `Cover`；`radius` 默认 `tokens::RADIUS_3`（与 component-api `Image` 默认一致）。
/// - `width`/`height` 接受闭集 [`SizeRule`]：默认 `Hug`（按来源固有逻辑尺寸；只在一侧为 `Fixed`/`Fill`
///   时另一侧按固有纵横比补齐）；`Fixed(token)` 为长度 token 解析后的 dp；`Fill(weight)` 在父布局的
///   有界约束内填充（`Fill` + 另一侧 `Hug` 时高度按实际宽度与纵横比、宽度 `Hug` + 高度 `Fill` 时取固有宽）。
///   两侧都 `Fixed` 或都 `Fill` 时不强制纵横比，由 `fit` 裁剪/留白。像素不参与加载后布局，盒子在
///   首帧 lowering（嵌套在布局容器内）或根挂载期确定；无法确定时返回可读 `UiError`。
/// - `on_load`/`on_error` 是每个来源请求至多一次的消息；切换来源/重建不重复交付，卸载/切源丢弃旧事件。
/// - 图像不可聚焦、不接收指针；`alt`/`decorative` 保存在节点属性，语义树（uia 运行时）后续消费。
///
/// 作为根元素与嵌套在 `HStack`/`VStack`/`Grid`/`Adaptive`/`SplitPane` 等布局容器内都受支持；
/// `ImageView` 本身不是组件层的 `Image`，页面经 `gelv_components` 使用后者。
#[derive(Clone)]
pub struct ImageView<M: Clone + 'static> {
    node: ImageNode<M>,
}

impl<M: Clone + 'static> ImageView<M> {
    /// 信息性图像：`alt` 经 `AccessibleName` 校验非空（空/仅空白的字面量在 `From` 处 panic，动态文本
    /// 先用 `AccessibleName::new` 拿到可读 `UiError`）；默认圆角 `tokens::RADIUS_3`、`Cover`、`Hug`。
    #[must_use]
    pub fn new(source: ImageSource, alt: impl Into<AccessibleName>) -> Self {
        let alt = alt.into();
        Self {
            node: ImageNode::new(source)
                .alt(alt.as_str().to_owned())
                .radius(crate::tokens::RADIUS_3),
        }
    }

    /// 装饰性图像（对辅助技术隐藏；同时清掉 alt）；默认圆角 `tokens::RADIUS_3`、`Cover`、`Hug`。
    #[must_use]
    pub fn decorative(source: ImageSource) -> Self {
        Self {
            node: ImageNode::new(source)
                .decorative()
                .radius(crate::tokens::RADIUS_3),
        }
    }

    /// 设置适合模式（默认 `Cover`）。
    #[must_use]
    pub fn fit(mut self, fit: ImageFit) -> Self {
        self.node.fit = fit;
        self
    }

    /// 设置圆角 token（默认 `tokens::RADIUS_3`；圆角同时裁剪内容与占位表面）。
    #[must_use]
    pub fn radius(mut self, radius: Token<Length>) -> Self {
        self.node.radius = Some(radius);
        self
    }

    /// 设置宽度规则（`SizeRule` 闭集：`Hug` 默认、`Fixed(token)`、`Fill(weight)`）。
    #[must_use]
    pub fn width(mut self, rule: SizeRule) -> Self {
        self.node.width = None;
        self.node.width_rule = Some(rule);
        self
    }

    /// 设置高度规则（`SizeRule` 闭集：`Hug` 默认、`Fixed(token)`、`Fill(weight)`）。
    #[must_use]
    pub fn height(mut self, rule: SizeRule) -> Self {
        self.node.height = None;
        self.node.height_rule = Some(rule);
        self
    }

    /// 设置 loaded 回调消息（每个来源请求至多一次）。
    #[must_use]
    pub fn on_load(mut self, message: M) -> Self {
        self.node.on_load = Some(message);
        self
    }

    /// 设置 error 回调消息（每个来源请求至多一次）。
    #[must_use]
    pub fn on_error(mut self, message: M) -> Self {
        self.node.on_error = Some(message);
        self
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
    fn resolve(rule: Option<SizeRule>, legacy: Option<f64>, label: &str) -> Result<Self, UiError> {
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

/// 已加载来源固有逻辑尺寸的键：来源 id + version + 内容哈希（与 `ImageSource` 相等性同口径）。
pub(crate) type ImageIntrinsicKey = (String, u64, u64);

/// 取来源的固有尺寸键。
pub(crate) fn image_intrinsic_key(source: &ImageSource) -> ImageIntrinsicKey {
    (
        source.id().to_owned(),
        source.version(),
        source.content_hash(),
    )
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
    intrinsic: Option<Size>,
    /// 宽度 `Hug` 时的 dp 目标（由固定高度按纵横比或固有宽度得到）。
    hug_w: Option<f64>,
    /// 高度 `Hug` 且不按宽度派生时的 dp 目标（两侧都 Hug 的固有高度，或宽度 Hug 时的附带值）。
    hug_h: Option<f64>,
    /// 固有宽高比（宽 / 高）。
    ratio: Option<f64>,
    /// 高度 `Hug` 且宽度是 `Fixed`/`Fill`：高度 = 内容可用宽度 / 纵横比。
    height_from_width: bool,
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

/// 把 Image 节点降为布局叶 Box（crate 内；runtime 的 `RuntimeHook::lower` 对 Image 元素调用）。
///
/// 盒子在 lowering 时确定，像素永不参与：`width_rule`/`height_rule`（公开 `ImageView` 的 `SizeRule`）
/// 或 legacy 显式 dp 优先；缺的一侧按固有纵横比补齐（一侧 `Fixed`/`Fill` 时另一侧 `Hug` 由纵横比给出）；
/// 都缺时取固有逻辑尺寸（`intrinsics` 为每窗口图像阶段报告的已缓存元数据逻辑尺寸，未命中退回
/// `ImageSource::logical_size()`）；仍缺失返回统一可读 `UiError`（「Image 无法确定布局盒子：请给
/// width/height 或提供带固有尺寸的来源」）。`Hug` 用 Box 的 Hug 规则与叶度量；`Fixed(token)` 直接
/// 交给 Box 的主题长度解析；`Fill(weight)` 交给父布局分配。
///
/// # Errors
///
/// 盒子无法确定（缺尺寸/纵横比/固有尺寸）或 legacy 显式 dp 非有限/非正时返回 `UiError`。
pub(crate) fn image_leaf_box<M: Clone + 'static>(
    node: &ImageNode<M>,
    theme: &Theme,
    intrinsics: &HashMap<ImageIntrinsicKey, Size>,
) -> Result<GelvBox, UiError> {
    let ctx = LayoutContext::new(theme, Size::new(0.0, 0.0));
    let intrinsic = node
        .source
        .as_ref()
        .and_then(|source| intrinsics.get(&image_intrinsic_key(source)).copied())
        .or_else(|| node.source.as_ref().and_then(ImageSource::logical_size))
        .filter(|size| size.width > 0.0 && size.height > 0.0);
    let ratio = intrinsic.map(|size| size.width / size.height);
    let width_axis = ImageAxis::resolve(node.width_rule, node.width, "宽")?;
    let height_axis = ImageAxis::resolve(node.height_rule, node.height, "高")?;
    let fixed_w = match width_axis {
        ImageAxis::FixedToken(token) => Some(ctx.length_dp(token)),
        ImageAxis::FixedDp(dp) => Some(dp),
        ImageAxis::Fill(_) | ImageAxis::Hug => None,
    };
    let fixed_h = match height_axis {
        ImageAxis::FixedToken(token) => Some(ctx.length_dp(token)),
        ImageAxis::FixedDp(dp) => Some(dp),
        ImageAxis::Fill(_) | ImageAxis::Hug => None,
    };
    let width_hug = matches!(width_axis, ImageAxis::Hug);
    let height_hug = matches!(height_axis, ImageAxis::Hug);
    let height_from_width = height_hug && !width_hug;
    if height_from_width && ratio.is_none() {
        return Err(image_box_missing());
    }
    let mut hug_w = None;
    if width_hug {
        let target = match fixed_h {
            Some(height) => height * ratio.ok_or_else(image_box_missing)?,
            None => intrinsic.ok_or_else(image_box_missing)?.width,
        };
        hug_w = Some(target);
    }
    let mut hug_h = None;
    if height_hug {
        if height_from_width {
            // 宽度是 Fixed/Fill：高度由 Box 传给叶度量的实际内容宽度按纵横比给出；hug_h 仅作回退。
            hug_h = intrinsic.map(|size| size.height);
        } else {
            let target = match fixed_w {
                Some(width) => width / ratio.ok_or_else(image_box_missing)?,
                None => intrinsic.ok_or_else(image_box_missing)?.height,
            };
            hug_h = Some(target);
        }
    }
    let box_rule = |axis: &ImageAxis| -> SizeRule {
        match axis {
            ImageAxis::FixedToken(token) => SizeRule::Fixed(*token),
            ImageAxis::Fill(weight) => SizeRule::Fill(*weight),
            ImageAxis::FixedDp(_) | ImageAxis::Hug => SizeRule::Hug,
        }
    };
    let leaf = ImageLeafMeasure {
        intrinsic,
        hug_w,
        hug_h,
        ratio,
        height_from_width,
    };
    let mut root = GelvBox::new();
    root.width = Some(box_rule(&width_axis));
    root.height = Some(box_rule(&height_axis));
    root.content = Some(Arc::new(leaf));
    Ok(root)
}

/// 根图像：把 `width_rule`/`height_rule` 换算为显式 dp，再交给 [`ImageNode::resolve_box`]。
///
/// 根没有父布局约束：`Fixed(token)` 取主题长度 dp、`Fill(_)` 取视口对应 dp、`Hug` 不设显式边（用
/// 固有尺寸或另一边的纵横比）；返回规则已清空的节点。布局叶不走这里（由 [`image_leaf_box`] 降为 Box）。
pub(crate) fn image_root_node<M: Clone + 'static>(
    node: &ImageNode<M>,
    theme: &Theme,
    viewport_dp: Size,
) -> ImageNode<M> {
    let ctx = LayoutContext::new(theme, viewport_dp);
    let mut out = node.clone();
    if let Some(rule) = node.width_rule {
        out.width = match rule {
            SizeRule::Fixed(token) => Some(ctx.length_dp(token)),
            SizeRule::Fill(_) => Some(viewport_dp.width),
            SizeRule::Hug => None,
        };
        out.width_rule = None;
    }
    if let Some(rule) = node.height_rule {
        out.height = match rule {
            SizeRule::Fixed(token) => Some(ctx.length_dp(token)),
            SizeRule::Fill(_) => Some(viewport_dp.height),
            SizeRule::Hug => None,
        };
        out.height_rule = None;
    }
    out
}

/// 一个已挂载 Image 的运行时接线：句柄、当前来源/选项、回调槽位与最近一次状态快照。
///
/// 生命周期：mount（挂载并按缓存/失败记录/进行中请求决定初始状态）→ sync（视图重建时按来源/
/// 选项/回调对账）→ 宿主每帧调用 ImageRuntime::poll 后调用 take_event（至多一次映射
/// on_load/on_error）→ 卸载/切源由 unmount/sync 取消旧请求；运行时保证旧事件不再交付。
/// 节点本身不持有运行时：每窗口一份 ImageRuntime 由调用方创建并传入（component-runtime §6.7）。
pub(crate) struct ImageMount<M: Clone + 'static> {
    handle: Option<ImageHandle>,
    source: Option<ImageSource>,
    options: ImageRequestOptions,
    on_load: Option<M>,
    on_error: Option<M>,
    state: ImageState,
}

// 挂载协议的取事件/可见性方法由宿主循环与后续运行时接线消费；当前批次部分由单元测试覆盖。
#[allow(dead_code)]
impl<M: Clone + 'static> ImageMount<M> {
    /// 按节点挂载一个 Image：有来源时向运行时 mount（缓存命中直接 Loaded，不经过 Loading 帧）；
    /// 无来源时保持 Empty，不分配句柄。options 通常由当前有效 UiScale 构造（density = effective）。
    pub(crate) fn mount(
        runtime: &mut ImageRuntime,
        node: &ImageNode<M>,
        options: ImageRequestOptions,
    ) -> Self {
        let mut mount = Self {
            handle: None,
            source: None,
            options,
            on_load: node.on_load.clone(),
            on_error: node.on_error.clone(),
            state: ImageState::Empty,
        };
        if let Some(source) = &node.source {
            let handle = runtime.mount(source.clone(), options);
            mount.handle = Some(handle);
            mount.source = Some(source.clone());
        }
        mount.refresh_state(runtime);
        mount
    }

    /// 视图重建时对账：来源切换走 set_source（旧请求取消、旧事件不落地、缓存命中直接 Loaded），
    /// 选项变化走 set_request_options，回调槽位更新为新节点的消息；相同来源/选项是空操作。
    pub(crate) fn sync(
        &mut self,
        runtime: &mut ImageRuntime,
        node: &ImageNode<M>,
        options: ImageRequestOptions,
    ) {
        self.on_load.clone_from(&node.on_load);
        self.on_error.clone_from(&node.on_error);
        match (self.handle, &node.source) {
            (Some(handle), Some(source)) => {
                if self.source.as_ref() != Some(source) {
                    runtime.set_source(handle, Some(source.clone()));
                    self.source = Some(source.clone());
                }
                if self.options != options {
                    runtime.set_request_options(handle, options);
                    self.options = options;
                }
            }
            (Some(handle), None) => {
                if self.source.is_some() {
                    runtime.set_source(handle, None);
                    self.source = None;
                }
                if self.options != options {
                    runtime.set_request_options(handle, options);
                    self.options = options;
                }
            }
            (None, Some(source)) => {
                let handle = runtime.mount(source.clone(), options);
                self.handle = Some(handle);
                self.source = Some(source.clone());
                self.options = options;
            }
            (None, None) => {
                self.source = None;
                self.options = options;
            }
        }
        self.refresh_state(runtime);
    }

    /// 可见性变化（虚拟化回收/隐藏）：隐藏取消请求并丢弃未交付事件；再次可见重新挂载请求。
    /// 返回句柄是否有效（无来源/空挂载返回 false）。
    pub(crate) fn set_visible(&mut self, runtime: &mut ImageRuntime, visible: bool) -> bool {
        let Some(handle) = self.handle else {
            return false;
        };
        let changed = runtime.set_visible(handle, visible);
        self.refresh_state(runtime);
        changed
    }

    /// 刷新状态快照（从运行时读回当前句柄状态；无句柄为 Empty）。
    pub(crate) fn refresh_state(&mut self, runtime: &ImageRuntime) {
        self.state = self
            .handle
            .and_then(|handle| runtime.state(handle))
            .unwrap_or(ImageState::Empty);
    }

    /// 取走本句柄当前请求的事件并映射为消息（Load → on_load、Error → on_error），至多一次。
    ///
    /// 事件已被取走或回调槽位为空时返回 None；同时刷新状态快照。调用前宿主应先 poll 运行时。
    pub(crate) fn take_event(&mut self, runtime: &mut ImageRuntime) -> Option<M> {
        let handle = self.handle?;
        self.refresh_state(runtime);
        match runtime.take_event(handle) {
            Some(ImageEvent::Load) => self.on_load.clone(),
            Some(ImageEvent::Error) => self.on_error.clone(),
            None => None,
        }
    }

    /// 卸载：取消未完成请求、丢弃未交付事件、解除缓存固定。
    pub(crate) fn unmount(mut self, runtime: &mut ImageRuntime) {
        if let Some(handle) = self.handle.take() {
            runtime.unmount(handle);
        }
        self.source = None;
        self.state = ImageState::Empty;
    }

    /// 最近一次状态快照（Empty/Loading/Loaded/Error）。
    pub(crate) fn state(&self) -> ImageState {
        self.state
    }

    /// 当前句柄（无来源时为 None）。
    pub(crate) fn handle(&self) -> Option<ImageHandle> {
        self.handle
    }

    /// 当前来源（无来源时为 None）。
    pub(crate) fn source(&self) -> Option<&ImageSource> {
        self.source.as_ref()
    }
}

/// Image 绘制场景：一组按绝对 dp 原点定位的图像项（测试绘制入口与后续运行时场景共用）。
#[derive(Clone)]
pub(crate) struct ImageScene {
    /// 图像项（按绘制顺序；每项有独立的盒子与状态）。
    pub(crate) items: Vec<ImageSceneItem>,
}

/// 场景中的一项：节点描述 + 盒子左上角（dp）+ 可选祖先裁剪矩形（dp，窗口坐标）。
#[derive(Clone)]
pub(crate) struct ImageSceneItem {
    /// Image 节点属性（无消息；测试/绘制场景用）。
    pub(crate) node: ImageNode<()>,
    /// 盒子左上角（dp，窗口坐标；与 Box 同一坐标体系）。
    pub(crate) origin: Point,
    /// 祖先裁剪矩形（dp，窗口坐标）；None 表示不裁剪。
    pub(crate) clip: Option<Rect>,
}

// 单元测试只覆盖纯值、配置校验、节点/挂载协议；真实解码、缓存、取消与线程生命周期在 tests/image_*.rs。
#[cfg(test)]
mod tests {
    use super::*;

    /// 断言两个 f64 在容差内相等。
    fn assert_close(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-9,
            "期望 {expected}，实际 {actual}"
        );
    }

    /// 断言矩形在容差内相等。
    fn assert_rect(actual: Rect, expected: (f64, f64, f64, f64)) {
        assert_close(actual.origin.x, expected.0);
        assert_close(actual.origin.y, expected.1);
        assert_close(actual.size.width, expected.2);
        assert_close(actual.size.height, expected.3);
    }

    #[test]
    fn format_detection_uses_content_magic_only() {
        assert_eq!(
            ImageFormat::detect(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]),
            Some(ImageFormat::Png)
        );
        assert_eq!(
            ImageFormat::detect(&[0xFF, 0xD8, 0xFF, 0xE0]),
            Some(ImageFormat::Jpeg)
        );
        assert_eq!(ImageFormat::detect(b"GIF87a"), Some(ImageFormat::Gif));
        assert_eq!(ImageFormat::detect(b"GIF89a"), Some(ImageFormat::Gif));
        assert_eq!(
            ImageFormat::detect(b"RIFF\0\0\0\0WEBPVP8L"),
            Some(ImageFormat::WebP)
        );
        assert_eq!(
            ImageFormat::detect(b"<svg xmlns='http://www.w3.org/2000/svg'"),
            Some(ImageFormat::Svg)
        );
        assert_eq!(
            ImageFormat::detect(b"\xEF\xBB\xBF  <?xml version='1.0'?>\n<!-- c -->\n<svg>"),
            Some(ImageFormat::Svg)
        );
        assert_eq!(ImageFormat::detect(b"<svgfoo></svgfoo>"), None);
        assert_eq!(ImageFormat::detect(b"<SVG></SVG>"), None);
        assert_eq!(ImageFormat::detect(b"<html><body/></html>"), None);
        assert_eq!(ImageFormat::detect(b"BM\0\0\0\0"), None);
        assert_eq!(ImageFormat::detect(b"\xFF\xD8"), None);
        assert_eq!(ImageFormat::detect(b"RIFF\0\0\0\0WAVE"), None);
        assert_eq!(ImageFormat::detect(b""), None);
    }

    #[test]
    fn source_validation_and_content_hash_are_deterministic() {
        assert!(ImageSource::from_bytes("", 1, vec![1u8, 2, 3]).is_err());
        assert!(ImageSource::from_bytes("   ", 1, vec![1u8, 2, 3]).is_err());
        assert!(ImageSource::from_bytes("a", 1, vec![1u8]).is_ok());
        let a = ImageSource::from_bytes("a", 1, vec![1u8, 2, 3]).expect("合法来源");
        let same = ImageSource::from_bytes("other", 9, vec![1u8, 2, 3]).expect("合法来源");
        let changed = ImageSource::from_bytes("a", 1, vec![1u8, 2, 4]).expect("合法来源");
        assert_eq!(a.id(), "a");
        assert_eq!(a.version(), 1);
        assert_eq!(a.content_hash(), same.content_hash());
        assert_ne!(a.content_hash(), changed.content_hash());
        assert_eq!(a.density_variants(), vec![1.0]);
        assert!(a.logical_size().is_none());
        assert!(a.clone().with_logical_size(Size::new(48.0, 24.0)).is_ok());
        assert!(a.clone().with_logical_size(Size::new(0.0, 24.0)).is_err());
        assert!(a.clone().with_variant(0.0, vec![1u8]).is_err());
        assert!(a.clone().with_variant(f32::NAN, vec![1u8]).is_err());
        assert!(a.clone().with_variant(1.0, vec![1u8]).is_err());
    }

    #[test]
    fn density_variants_sort_and_reject_duplicates() {
        let source = ImageSource::from_bytes("icon", 1, vec![1u8])
            .expect("合法来源")
            .with_variant(2.0, vec![2u8])
            .expect("新密度")
            .with_variant(1.5, vec![3u8])
            .expect("新密度");
        assert_eq!(source.density_variants(), vec![1.0, 1.5, 2.0]);
        assert!(source.clone().with_variant(2.0, vec![9u8]).is_err());
        let declared = source
            .with_logical_size(Size::new(24.0, 24.0))
            .expect("合法逻辑尺寸");
        assert_eq!(declared.logical_size(), Some(Size::new(24.0, 24.0)));
    }

    #[test]
    fn request_options_validate_density_and_target_pixels() {
        let defaults = ImageRequestOptions::new();
        assert!((defaults.density() - 1.0).abs() < f32::EPSILON);
        assert!(defaults.max_pixels().is_none());
        assert!(ImageRequestOptions::new().with_density(0.0).is_err());
        assert!(ImageRequestOptions::new().with_density(-1.0).is_err());
        assert!(ImageRequestOptions::new().with_density(f32::NAN).is_err());
        assert!(ImageRequestOptions::new().with_max_pixels(0, 10).is_err());
        let options = ImageRequestOptions::new()
            .with_density(1.5)
            .expect("合法密度")
            .with_max_pixels(64, 48)
            .expect("合法目标");
        assert!((options.density() - 1.5).abs() < f32::EPSILON);
        assert_eq!(options.max_pixels(), Some(PixelSize::new(64, 48)));
        assert!(ImageRuntimeConfig::default().validate().is_ok());
        assert!(
            ImageRuntimeConfig::new()
                .with_max_concurrent_decodes(0)
                .validate()
                .is_err()
        );
        assert!(
            ImageRuntimeConfig::new()
                .with_decode_limits(0, 1)
                .validate()
                .is_err()
        );
        assert!(
            ImageRuntimeConfig::new()
                .with_max_source_bytes(0)
                .validate()
                .is_err()
        );
    }

    #[test]
    fn bitmap_validation_checks_dimensions_and_buffer_length() {
        let bitmap = ImageBitmap::from_rgba8(2, 2, vec![0u8; 16]).expect("长度正确");
        assert_eq!(bitmap.pixel_size(), PixelSize::new(2, 2));
        assert_eq!(bitmap.rgba8().len(), 16);
        assert_eq!(bitmap.byte_len(), 16);
        assert!(ImageBitmap::from_rgba8(0, 1, Vec::<u8>::new()).is_err());
        assert!(ImageBitmap::from_rgba8(2, 2, vec![0u8; 15]).is_err());
    }

    #[test]
    fn fit_geometry_preserves_aspect_ratio_and_bounds() {
        let box_size = Size::new(200.0, 100.0);
        let square = Size::new(100.0, 100.0);
        assert_rect(
            fit_image(ImageFit::Cover, box_size, square).expect("合法"),
            (0.0, -50.0, 200.0, 200.0),
        );
        assert_rect(
            fit_image(ImageFit::Contain, box_size, square).expect("合法"),
            (50.0, 0.0, 100.0, 100.0),
        );
        assert_rect(
            fit_image(ImageFit::Original, box_size, square).expect("合法"),
            (50.0, 0.0, 100.0, 100.0),
        );
        let small_box = Size::new(50.0, 50.0);
        assert_rect(
            fit_image(ImageFit::Contain, small_box, square).expect("合法"),
            (0.0, 0.0, 50.0, 50.0),
        );
        assert_rect(
            fit_image(ImageFit::Original, small_box, square).expect("合法"),
            (0.0, 0.0, 50.0, 50.0),
        );
        // 小图在 Contain 下可放大铺入盒子，Original 不放大。
        let tiny = Size::new(20.0, 20.0);
        assert_rect(
            fit_image(ImageFit::Contain, box_size, tiny).expect("合法"),
            (50.0, 0.0, 100.0, 100.0),
        );
        assert_rect(
            fit_image(ImageFit::Original, box_size, tiny).expect("合法"),
            (90.0, 40.0, 20.0, 20.0),
        );
        // 约束变化下三种模式都保持比例、不拉伸。
        for fit in [ImageFit::Cover, ImageFit::Contain, ImageFit::Original] {
            for box_size in [
                Size::new(300.0, 50.0),
                Size::new(30.0, 300.0),
                Size::new(123.0, 77.0),
            ] {
                let rect = fit_image(fit, box_size, Size::new(64.0, 32.0)).expect("合法");
                assert_close(rect.size.width / rect.size.height, 2.0);
                if !matches!(fit, ImageFit::Cover) {
                    assert!(rect.origin.x >= -1e-9 && rect.origin.y >= -1e-9);
                    assert!(rect.right() <= box_size.width + 1e-9);
                    assert!(rect.bottom() <= box_size.height + 1e-9);
                }
                if matches!(fit, ImageFit::Original) {
                    assert!(rect.size.width <= 64.0 + 1e-9 && rect.size.height <= 32.0 + 1e-9);
                }
            }
        }
        assert!(fit_image(ImageFit::Cover, Size::new(0.0, 10.0), square).is_err());
        assert!(fit_image(ImageFit::Cover, box_size, Size::new(f64::NAN, 10.0)).is_err());
    }

    /// 测试用 2×2 纯色 PNG 来源。
    fn test_png(id: &str, color: [u8; 4]) -> ImageSource {
        use ::image::ImageEncoder as _;
        let rgba = color.repeat(4);
        let mut bytes = Vec::new();
        ::image::codecs::png::PngEncoder::new(&mut bytes)
            .write_image(&rgba, 2, 2, ::image::ExtendedColorType::Rgba8)
            .expect("PNG 编码");
        ImageSource::from_bytes(id, 1, bytes).expect("来源")
    }

    #[test]
    fn image_node_resolves_box_rules_and_validates_alt() {
        let bitmap =
            ImageBitmap::from_rgba8(2, 1, vec![10, 20, 30, 255, 40, 50, 60, 255]).expect("位图");
        let source = ImageSource::from_decoded("decoded", 1, bitmap, 1.0).expect("来源");
        let declared = source
            .clone()
            .with_logical_size(Size::new(24.0, 12.0))
            .expect("声明逻辑尺寸");

        let node: ImageNode<&'static str> = ImageNode::new(declared.clone()).decorative();
        assert_eq!(
            node.resolve_box(None).expect("声明逻辑尺寸作固有尺寸"),
            Size::new(24.0, 12.0)
        );
        // 只给宽：高按固有纵横比补齐；只给高：宽按比例补齐。
        assert_eq!(
            node.clone().width(48.0).resolve_box(None).expect("补齐高"),
            Size::new(48.0, 24.0)
        );
        assert_eq!(
            node.clone().height(6.0).resolve_box(None).expect("补齐宽"),
            Size::new(12.0, 6.0)
        );
        // 宽高都显式时覆盖固有尺寸。
        assert_eq!(
            node.clone()
                .width(10.0)
                .height(20.0)
                .resolve_box(None)
                .expect("显式覆盖"),
            Size::new(10.0, 20.0)
        );

        // 无声明逻辑尺寸且未缓存元数据：缺尺寸时报可读错误，不等待像素撑开布局。
        let unknown: ImageNode<&'static str> = ImageNode::new(source.clone()).decorative();
        let error = unknown.resolve_box(None).expect_err("无固有尺寸");
        assert!(
            error
                .message()
                .contains("Image 无法确定布局盒子：请给 width/height 或提供带固有尺寸的来源"),
            "{}",
            error.message()
        );
        // 已缓存元数据提供固有尺寸。
        let metadata = ImageMetadata {
            pixel_size: PixelSize::new(2, 1),
            logical_size: Size::new(2.0, 1.0),
            density: 1.0,
            format: None,
        };
        assert_eq!(
            unknown
                .resolve_box(Some(metadata))
                .expect("缓存元数据固有尺寸"),
            Size::new(2.0, 1.0)
        );
        // 宽高都显式时无需固有尺寸；零/负/非有限尺寸拒绝。
        assert_eq!(
            unknown
                .clone()
                .width(30.0)
                .height(20.0)
                .resolve_box(None)
                .expect("显式盒子"),
            Size::new(30.0, 20.0)
        );
        assert!(
            unknown
                .clone()
                .width(0.0)
                .height(20.0)
                .resolve_box(None)
                .is_err()
        );
        assert!(
            unknown
                .clone()
                .width(f64::NAN)
                .height(20.0)
                .resolve_box(None)
                .is_err()
        );

        // 节点进入元素树：kind 为 image，可下转型；alt/装饰二选一校验。
        let unnamed: Element<&'static str> = ImageNode::new(source.clone()).into();
        assert_eq!(unnamed.node().kind(), "image");
        assert!(unnamed.as_image().is_some());
        let error = unnamed.validate().expect_err("缺 alt/装饰");
        assert!(
            error.message().contains("alt") && error.message().contains("装饰性"),
            "{}",
            error.message()
        );
        let named: Element<&'static str> = ImageNode::new(source.clone()).alt("红色示例").into();
        assert!(named.validate().is_ok());
        assert_eq!(
            named.as_image().and_then(|node| node.alt.as_deref()),
            Some("红色示例")
        );
        let decorative: Element<&'static str> = ImageNode::<&'static str>::new(source.clone())
            .decorative()
            .into();
        assert!(decorative.validate().is_ok());
        let blank: Element<&'static str> = ImageNode::new(source).alt("   ").into();
        assert!(blank.validate().is_err(), "空白 alt 不算有效名称");
    }

    #[test]
    fn image_mount_maps_events_once_and_cache_hits_load_directly() {
        let mut runtime = ImageRuntime::new().expect("运行时");
        let options = ImageRequestOptions::new();
        let source = test_png("node", [255, 0, 0, 255]);
        let node: ImageNode<&'static str> = ImageNode::new(source.clone())
            .decorative()
            .on_load("load")
            .on_error("error");
        let mut mount: ImageMount<&'static str> = ImageMount::mount(&mut runtime, &node, options);
        assert_eq!(mount.state(), ImageState::Loading);
        assert!(mount.handle().is_some());
        assert_eq!(mount.source(), Some(&source));

        // 驱动后台完成：轮询并取事件，直到离开 Loading。
        let mut delivered = None;
        for _ in 0..300 {
            runtime.poll_wait(Duration::from_millis(20));
            mount.refresh_state(&runtime);
            if mount.state() != ImageState::Loading {
                delivered = mount.take_event(&mut runtime);
                break;
            }
        }
        assert_eq!(mount.state(), ImageState::Loaded);
        assert_eq!(delivered, Some("load"));
        assert_eq!(
            mount.take_event(&mut runtime),
            None,
            "同一请求的事件只交付一次"
        );
        assert!(runtime.bitmap(mount.handle().expect("句柄")).is_some());

        // 相同来源/选项重建对账是空操作：不重启请求、不重复回调。
        mount.sync(&mut runtime, &node, options);
        assert_eq!(mount.state(), ImageState::Loaded);
        assert_eq!(mount.take_event(&mut runtime), None);

        // 卸载后句柄失效；同来源再挂载走缓存直接 Loaded（无 Loading 帧）并交付一次 on_load。
        let handle = mount.handle().expect("句柄");
        mount.unmount(&mut runtime);
        assert!(runtime.state(handle).is_none());
        assert!(runtime.take_event(handle).is_none());
        let mut cached: ImageMount<&'static str> = ImageMount::mount(&mut runtime, &node, options);
        assert_eq!(
            cached.state(),
            ImageState::Loaded,
            "缓存命中直接 Loaded，不经过 Loading"
        );
        assert_eq!(cached.take_event(&mut runtime), Some("load"));
        assert_eq!(cached.take_event(&mut runtime), None);
        cached.unmount(&mut runtime);
    }

    #[test]
    fn image_mount_source_switch_unmount_and_visibility_drop_stale_events() {
        let mut runtime = ImageRuntime::new().expect("运行时");
        let options = ImageRequestOptions::new();
        let bad = ImageSource::from_bytes("bad", 1, b"not an image".to_vec()).expect("来源");
        let good = test_png("good", [0, 255, 0, 255]);
        let bad_node: ImageNode<&'static str> = ImageNode::new(bad)
            .decorative()
            .on_load("bad-load")
            .on_error("bad-error");
        let good_node: ImageNode<&'static str> = ImageNode::new(good.clone())
            .decorative()
            .on_load("good-load")
            .on_error("good-error");

        // 挂载坏来源后立即切到好来源：旧请求取消，旧失败/事件不落地。
        let mut mount: ImageMount<&'static str> =
            ImageMount::mount(&mut runtime, &bad_node, options);
        mount.sync(&mut runtime, &good_node, options);
        assert_eq!(mount.source(), Some(&good));
        for _ in 0..300 {
            runtime.poll_wait(Duration::from_millis(20));
            mount.refresh_state(&runtime);
            if mount.state() != ImageState::Loading {
                break;
            }
        }
        assert_eq!(mount.state(), ImageState::Loaded);
        assert_eq!(
            mount.take_event(&mut runtime),
            Some("good-load"),
            "只交付新来源的 on_load，旧来源的 on_error 不得到达"
        );
        assert_eq!(mount.take_event(&mut runtime), None);

        // 错误路径：坏来源交付一次 on_error；失败记录命中再次挂载直接 Error，不再解码。
        let mut failed: ImageMount<&'static str> =
            ImageMount::mount(&mut runtime, &bad_node, options);
        for _ in 0..300 {
            runtime.poll_wait(Duration::from_millis(20));
            failed.refresh_state(&runtime);
            if failed.state() != ImageState::Loading {
                break;
            }
        }
        assert_eq!(failed.state(), ImageState::Error);
        assert_eq!(failed.take_event(&mut runtime), Some("bad-error"));
        assert_eq!(failed.take_event(&mut runtime), None);
        let failed_handle = failed.handle().expect("句柄");
        failed.unmount(&mut runtime);
        assert!(runtime.take_event(failed_handle).is_none());
        let mut again: ImageMount<&'static str> =
            ImageMount::mount(&mut runtime, &bad_node, options);
        assert_eq!(
            again.state(),
            ImageState::Error,
            "失败记录命中直接 Error，不再进入解码"
        );
        assert_eq!(again.take_event(&mut runtime), Some("bad-error"));
        assert_eq!(again.take_event(&mut runtime), None);
        again.unmount(&mut runtime);

        // 卸载取消：挂载后立即卸载，运行时不再保留该句柄与事件。
        let pending: ImageMount<&'static str> =
            ImageMount::mount(&mut runtime, &good_node, options);
        let pending_handle = pending.handle().expect("句柄");
        pending.unmount(&mut runtime);
        runtime.poll_wait(Duration::from_millis(50));
        assert!(runtime.state(pending_handle).is_none());
        assert!(runtime.take_event(pending_handle).is_none());

        // 隐藏取消并丢弃未交付事件；再次可见按缓存直接 Loaded 并交付一次 on_load。
        let mut hidden: ImageMount<&'static str> =
            ImageMount::mount(&mut runtime, &good_node, options);
        assert_eq!(hidden.state(), ImageState::Loaded, "好来源已缓存");
        assert_eq!(hidden.take_event(&mut runtime), Some("good-load"));
        assert!(hidden.set_visible(&mut runtime, false));
        assert_eq!(hidden.state(), ImageState::Loading);
        assert_eq!(hidden.take_event(&mut runtime), None, "隐藏后不交付事件");
        assert!(hidden.set_visible(&mut runtime, true));
        assert_eq!(
            hidden.state(),
            ImageState::Loaded,
            "再次可见按缓存直接 Loaded"
        );
        assert_eq!(hidden.take_event(&mut runtime), Some("good-load"));
        assert_eq!(hidden.take_event(&mut runtime), None);
        hidden.unmount(&mut runtime);
    }
}
