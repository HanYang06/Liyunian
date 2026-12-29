//! 截图图像值对象、PNG 读写与逐像素差异（CapturedImage / save_png / load_png / diff_images）。

use std::path::Path;

use crate::UiError;

/// 一张读回的 RGBA 图像（测试环境值对象，不暴露底层图像库类型）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapturedImage {
    width: u32,
    height: u32,
    rgba: Vec<u8>,
}

impl CapturedImage {
    /// 由 RGBA 缓冲构造图像。
    #[must_use]
    pub fn from_rgba(width: u32, height: u32, rgba: Vec<u8>) -> Self {
        Self {
            width,
            height,
            rgba,
        }
    }

    /// 图像宽度（物理像素）。
    #[must_use]
    pub fn width(&self) -> u32 {
        self.width
    }

    /// 图像高度（物理像素）。
    #[must_use]
    pub fn height(&self) -> u32 {
        self.height
    }

    /// 取某个像素的 RGBA；越界返回 `None`。
    #[must_use]
    pub fn pixel(&self, x: u32, y: u32) -> Option<[u8; 4]> {
        if x >= self.width || y >= self.height {
            return None;
        }
        let offset = ((y * self.width + x) as usize) * 4;
        let slice = self.rgba.get(offset..offset + 4)?;
        Some([slice[0], slice[1], slice[2], slice[3]])
    }

    /// 整张图的 RGBA 缓冲（行优先，每像素 4 字节）。
    #[must_use]
    pub fn pixels(&self) -> &[u8] {
        &self.rgba
    }

    /// 转成内部图像库类型（写 PNG 用）。
    fn to_image(&self) -> Result<image::RgbaImage, UiError> {
        image::RgbaImage::from_raw(self.width, self.height, self.rgba.clone())
            .ok_or_else(|| UiError::new("图像缓冲长度与宽高不一致"))
    }

    /// 从内部图像库类型构造。
    pub(crate) fn from_image(image: image::RgbaImage) -> Self {
        let (width, height) = image.dimensions();
        Self {
            width,
            height,
            rgba: image.into_raw(),
        }
    }
}

/// 把图像写成 PNG 文件（父目录不存在时自动创建）。
///
/// # Errors
///
/// 缓冲不合法或写盘失败时返回 [`UiError`]。
pub fn save_png(path: impl AsRef<Path>, image: &CapturedImage) -> Result<(), UiError> {
    let path = path.as_ref();
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)
            .map_err(|error| UiError::new(format!("创建目录失败 {}: {error}", parent.display())))?;
    }
    image
        .to_image()?
        .save(path)
        .map_err(|error| UiError::new(format!("保存 PNG 失败 {}: {error}", path.display())))
}

/// 读取一张 PNG 作为 [`CapturedImage`]。
///
/// # Errors
///
/// 文件缺失或不是合法 PNG 时返回 [`UiError`]。
pub fn load_png(path: impl AsRef<Path>) -> Result<CapturedImage, UiError> {
    let path = path.as_ref();
    let image = image::open(path)
        .map_err(|error| UiError::new(format!("读取 PNG 失败 {}: {error}", path.display())))?
        .to_rgba8();
    Ok(CapturedImage::from_image(image))
}

/// 两张图的逐像素差异。
#[derive(Clone, Debug)]
pub struct ImageDiff {
    /// 两张图尺寸是否一致。
    pub same_size: bool,
    /// 不同的像素数；尺寸不一致时为较大一张的像素总数。
    pub diff_pixels: usize,
    /// 任一通道的最大差值。
    pub max_channel_diff: u8,
    /// 差异图：相同像素为黑，不同像素为亮红；尺寸不一致时为实际图。
    pub diff_image: CapturedImage,
}

/// 逐像素比较 `actual` 与 `expected`（同机逐字节基准用零容差断言）。
#[must_use]
pub fn diff_images(expected: &CapturedImage, actual: &CapturedImage) -> ImageDiff {
    if expected.width != actual.width || expected.height != actual.height {
        return ImageDiff {
            same_size: false,
            diff_pixels: expected
                .width
                .saturating_mul(expected.height)
                .max(actual.width.saturating_mul(actual.height)) as usize,
            max_channel_diff: u8::MAX,
            diff_image: actual.clone(),
        };
    }
    let mut diff_pixels = 0usize;
    let mut max_channel_diff = 0u8;
    let mut diff_rgba = vec![0u8; actual.rgba.len()];
    for (index, (expected_px, actual_px)) in expected
        .rgba
        .as_chunks::<4>()
        .0
        .iter()
        .zip(actual.rgba.as_chunks::<4>().0.iter())
        .enumerate()
    {
        if expected_px != actual_px {
            diff_pixels += 1;
            for channel in 0..4 {
                let delta = expected_px[channel].abs_diff(actual_px[channel]);
                max_channel_diff = max_channel_diff.max(delta);
            }
            diff_rgba[index * 4] = 255;
            diff_rgba[index * 4 + 3] = 255;
        }
    }
    ImageDiff {
        same_size: true,
        diff_pixels,
        max_channel_diff,
        diff_image: CapturedImage {
            width: actual.width,
            height: actual.height,
            rgba: diff_rgba,
        },
    }
}
