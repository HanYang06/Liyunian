//! image 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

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
    pub(super) width: u32,
    pub(super) height: u32,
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
    pub(super) pixel_size: PixelSize,
    pub(super) logical_size: Size,
    pub(super) density: f32,
    pub(super) format: Option<ImageFormat>,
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
    pub(super) density: f32,
    pub(super) max_pixels: Option<PixelSize>,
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
    pub(super) inner: Arc<BitmapInner>,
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
    pub(super) inner: Arc<SourceInner>,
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

    pub(super) fn assemble(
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
    pub(super) fn variant_for_density(&self, density: f32) -> &Variant {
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

// ---------- 运行时配置 ----------

/// [`ImageRuntime`] 的资源上限与工作池配置。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ImageRuntimeConfig {
    pub(super) cache_byte_limit: usize,
    pub(super) max_concurrent_decodes: usize,
    pub(super) max_source_bytes: usize,
    pub(super) max_dimension: u32,
    pub(super) max_pixels: u64,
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

    pub(super) fn validate(self) -> Result<(), UiError> {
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
    pub(super) inner: Arc<GateState>,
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

// ---------- 句柄与轮询报告 ----------

/// 运行时本地的 Image 句柄（Copy）；卸载或复用槽位后旧句柄失效。
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct ImageHandle {
    pub(super) index: usize,
    pub(super) generation: u32,
}

/// 一次 [`ImageRuntime::poll`] / [`poll_wait`](ImageRuntime::poll_wait) 的摘要。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ImagePoll {
    pub(super) completed_jobs: usize,
    pub(super) changed_handles: Vec<ImageHandle>,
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

/// 每窗口的图像运行时：后台解码池、请求合并、取消、内存缓存、失败记录与事件轮询。
///
/// 运行时不是全局资源，也不跨窗口共享。它只做资源与状态管理，不接触 GPUI、窗口系统或绘制；
/// M5 的 Image 组件与适配层把它的状态、位图和几何接到界面。
pub struct ImageRuntime {
    pub(super) config: ImageRuntimeConfig,
    pub(super) shared: Arc<WorkerShared>,
    pub(super) completion_rx: Receiver<CompletedJob>,
    pub(super) workers: Vec<JoinHandle<()>>,
    pub(super) handles: Vec<HandleSlot>,
    pub(super) free_slots: Vec<usize>,
    pub(super) inflight: HashMap<RequestKey, InflightJob>,
    pub(super) cache: Cache,
    pub(super) failures: HashSet<SourceKey>,
    pub(super) next_job_id: u64,
}
