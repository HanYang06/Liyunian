# GPUI 0.3.0 DirectWrite emoji 源码核对（2026-12-26）

本文件记录实验结论对应的 GPUI 0.3.0 源码位置，便于复核。源码取自本机 Cargo 缓存：
`C:/Users/Hy06/.cargo/registry/src/index.crates.io-1949cf8c6b5b557f/gpui_platform_windows-0.3.0/src/direct_write.rs`（crates.io 的 `gpui_platform_windows 0.3.0`，Apache-2.0）。行号以该版本为准。

## 1. 工厂与着色路径

- 第 57、87、120 行：`DirectWriteTextSystem` 的 `factory` 是 `IDWriteFactory5`（`DWriteCreateFactory(DWRITE_FACTORY_TYPE_SHARED)`），不是支持 COLRv1 paint 的 `IDWriteFactory8`。
- 第 797–849 行 `color_layers`：注释 `// todo: support formats other than COLR`；调用 `components.factory.TranslateColorGlyphRun(origin, glyph_run, None, DWRITE_GLYPH_IMAGE_FORMATS_COLR, DWRITE_MEASURING_MODE_NATURAL, None, 0)`；`DWRITE_E_NOCOLOR` 返回空 `Vec::new()`；遍历返回的 run 时 `if image_format != DWRITE_GLYPH_IMAGE_FORMATS_COLR { continue; }`，即只接受 COLR 图像格式的彩色层。
- 第 860–874 行 `raster_bounds`：只有 `params.is_emoji` 为真时才尝试 `color_layers`；层为空时退回单色 `glyph_analysis` 量轮廓。
- 第 909–935 行 `rasterize_glyph`：`glyph_bounds` 宽或高为 0 直接 `bail!("glyph bounds are empty")`；`params.is_emoji` 为真时先 `rasterize_color`，失败再退回 `rasterize_monochrome`；否则只走单色。
- 第 1007–1010 行 `rasterize_color`：`color_layers` 为空时 `ensure!(!layers.is_empty(), "the glyph has no color layers")` 失败。

## 2. is_emoji 的判定

- 第 1470 行：`let color_font = unsafe { font_face.IsColorFont().as_bool() };`
- 第 1511–1512 行：`let is_emoji = color_font && is_color_glyph(font_face, id, &context.components.factory);`
- 第 1877–1911 行 `is_color_glyph`：用 `IDWriteFactory5::TranslateColorGlyphRun` 对单个字形尝试 `DWRITE_GLYPH_IMAGE_FORMATS_COLR | SVG | PNG | JPEG | PREMULTIPLIED_B8G8R8A8`，以 `.is_ok()` 判定（函数上方注释：`IDWriteFontFace4::GetGlyphImageFormats` 对某些字形不工作，例如 ❤）。

## 3. 与本次实测的对应关系

- 注册 Noto-COLRv1.ttf 后 `all_font_names()` 能看到 `Noto Color Emoji`；塑形 12 个 emoji 夹具全部命中该家族的单个字形（ZWJ 序列经 GSUB 合成单字形）、`tofu_glyphs=0`，但所有字形的 `is_emoji` 都是 `false`（见 `evidence/analysis/colr-fixtures.json`、`colr-sizes.json`、`colr-weights.json`）。
- 因此渲染走单色路径：`Noto-COLRv1.ttf` 的基字形 `glyf` 轮廓为空（用 fontTools 逐个核对 13 个夹具的基字形 `outlineContours=0`），`raster_bounds` 为空，`rasterize_glyph` 在 “glyph bounds are empty” 处结束 → 页面上 12 个 emoji 夹具所在行 0 墨迹（`colr-fixtures-pixels.json`）。脚本 `monochrome draw` 的路径解释了为什么没有任何墨迹，而不是单色字形。
- 作为对照，Twemoji Mozilla（COLR version 0）的 11 个彩色夹具在塑形时 `is_emoji=true`，像素分析 `flat_color_pixels` 为 113–392，说明 `is_color_glyph` 与 `color_layers` 的 COLR 路径对 COLRv0 生效；`color_layers` 只处理 COLR 也意味着 SVG/PNG/JPEG/COLRv1 paint 字形即使被 `is_color_glyph` 识别，也无法在 `color_layers` 里分组绘制。
- 微软文档：COLRv1 的彩色字形枚举由 `IDWriteFactory8::TranslateColorGlyphRun`（`dwrite_3.h`，Windows App SDK 1.2+，Windows 10 1809+）提供；GPUI 0.3.0 使用的是 `IDWriteFactory5` 的 `TranslateColorGlyphRun`，不经过新接口。参考：https://learn.microsoft.com/en-us/windows/windows-app-sdk/api/win32/dwrite_3/nf-dwrite_3-idwritefactory8-translatecolorglyphrun 。

## 4. 单色字形的“彩色像素”从哪来

- 第 1040 行起的 `rasterize_monochrome` 在 `params.subpixel_rendering` 为真时使用 `DWRITE_TEXTURE_CLEARTYPE_3x1` 次像素抗锯齿，会在笔画边缘产生彩色条纹。Noto Emoji 单色夹具的像素分析里 `chromatic_pixels` 有数百个，但 `flat_color_pixels`（3×3 同色实心块）全为 0；Twemoji 彩色 emoji 的 `flat_color_pixels` 为 113–392。因此像素分析用 `flat_color_pixels >= 20` 作为“真正的彩色字形填充”判据，避免把 ClearType 边缘误判为彩色 emoji。
