//! svg 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 栅格化成功的 SVG 结果：位图、输出逻辑尺寸与栅格化使用的请求密度。
pub(crate) struct RasterizedSvg {
    /// 直通 alpha 的 sRGB RGBA8 位图。
    pub(crate) bitmap: ImageBitmap,
    /// 输出逻辑尺寸（dp）：清单声明值，未声明时为 SVG 固有尺寸。
    pub(crate) logical_size: Size,
    /// 目标像素所按的请求密度（元数据记录用）。
    pub(crate) density: f32,
}

/// 按内容判断字节是否像 SVG：跳过 UTF-8 BOM、XML 空白、可选 XML 声明、注释与 DOCTYPE 后，
/// 根元素以 `<svg` 开头且后接空白、`>` 或 `/`（只认小写 svg）。
///
/// 这里只做格式嗅探；白名单校验与拒绝在 [`decode`] 内完成。带 DOCTYPE 的 SVG 仍识别为 SVG，
/// 由校验阶段以 DTD/ENTITY 被拒绝报错。
pub(crate) fn looks_like_svg(bytes: &[u8]) -> bool {
    let mut rest = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    loop {
        rest = trim_xml_whitespace_start(rest);
        if let Some(after) = strip_ascii_prefix(rest, b"<?xml") {
            let Some(end) = find_bytes(after, b"?>") else {
                return false;
            };
            rest = &after[end + 2..];
            continue;
        }
        if let Some(after) = rest.strip_prefix(b"<!--") {
            let Some(end) = find_bytes(after, b"-->") else {
                return false;
            };
            rest = &after[end + 3..];
            continue;
        }
        break;
    }
    if let Some(after) = strip_ascii_prefix(rest, b"<!doctype") {
        let bracket = find_bytes(after, b"[");
        let close = match (bracket, find_bytes(after, b">")) {
            (Some(open), Some(gt)) if open < gt => {
                find_bytes(&after[open..], b"]>").map(|end| open + end + 2)
            }
            (_, Some(gt)) => Some(gt + 1),
            _ => None,
        };
        let Some(end) = close else {
            return false;
        };
        rest = trim_xml_whitespace_start(&after[end..]);
    }
    let Some(after) = rest.strip_prefix(b"<svg") else {
        return false;
    };
    after
        .first()
        .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/'))
}

/// 校验并栅格化一段 SVG 字节。
///
/// - `density` 是请求密度：目标像素 = 逻辑尺寸 × 密度（四舍五入、至少 1 像素）；
/// - `declared_logical` 是清单声明的逻辑尺寸，覆盖 SVG 固有尺寸作为输出逻辑尺寸；
/// - `max_pixels_box` 是请求的最大目标像素盒，只等比缩小、不放大；
/// - 编码字节、单边像素与总像素上限沿用 `config`（与光栅解码一致）。
///
/// # Errors
///
/// 超出源字节上限、不是合法 UTF-8/XML、违反白名单子集、引用缺失/成环/过深、尺寸或像素超限、
/// 栅格化资源分配失败或 usvg/resvg panic 兜底时返回可读的 [`UiError`]。
pub(crate) fn decode(
    bytes: &[u8],
    density: f32,
    declared_logical: Option<Size>,
    max_pixels_box: Option<PixelSize>,
    config: &ImageRuntimeConfig,
) -> Result<RasterizedSvg, UiError> {
    if bytes.len() > config.max_source_bytes() {
        return Err(UiError::new(format!(
            "SVG 编码字节数 {} 超过上限 {}",
            bytes.len(),
            config.max_source_bytes()
        )));
    }
    let raw = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(raw)
        .map_err(|error| UiError::new(format!("SVG 不是合法的 UTF-8 文本：{error}")))?;
    reject_forbidden_markup(text)?;
    let intrinsic = validate_document(text)?;
    let (target_width, target_height, logical_size) =
        compute_target(intrinsic, declared_logical, density, max_pixels_box, config)?;
    let raster = catch_unwind(AssertUnwindSafe(|| {
        rasterize(text, intrinsic, target_width, target_height)
    }))
    .map_err(|_| UiError::new("SVG 栅格化异常终止，来源被拒绝"))?;
    let rgba = raster?;
    let bitmap = ImageBitmap::from_rgba8(target_width, target_height, rgba)?;
    Ok(RasterizedSvg {
        bitmap,
        logical_size,
        density,
    })
}
