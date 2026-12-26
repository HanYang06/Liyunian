//! 可指定渲染后端、视口与缩放的无头截图工具。
//!
//! iced_test 的 Simulator::snapshot 固定使用 2x，且 Emulator 创建渲染器时后端参数为 None；
//! 这里直接复用 iced_test 再导出的 iced_runtime / iced_renderer，按需选择 tiny-skia 或 wgpu。

use std::error::Error;
use std::fs::File;
use std::io::Write;
use std::path::Path;

use iced::advanced::renderer::Headless;
use iced::theme::Base as _;
use iced::{Color, Event, Font, Pixels, Size, Theme, mouse, window};
use iced_test::core::clipboard;
use iced_test::core::time::Instant;
use iced_test::futures::futures::executor::block_on;
use iced_test::renderer::Renderer;
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface;

use crate::ProbeMessage;
use crate::pages::Page;

/// 用指定后端与缩放渲染一个预检页面，返回逻辑像素尺寸下的 RGBA 截图。
///
/// backend 取 Some("wgpu") 或 Some("tiny-skia")；Some 其他值会在 Renderer::new 处失败。
pub fn render(page: Page, offset: f32, scale: f32, backend: Option<&str>) -> window::Screenshot {
    let theme = Theme::Light;
    let base = theme.base();
    let size = page.size();

    let mut renderer = block_on(<Renderer as Headless>::new(
        Font::with_name(crate::DEFAULT_FONT),
        Pixels(16.0),
        backend,
    ))
    .unwrap_or_else(|| panic!("无法创建无头渲染器：backend={backend:?}"));

    let element = crate::pages::view(page, offset);

    let mut ui = UserInterface::<ProbeMessage, Theme, Renderer>::build(
        element,
        size,
        user_interface::Cache::default(),
        &mut renderer,
    );

    let mut messages = Vec::new();
    let _ = ui.update(
        &[Event::Window(
            window::Event::RedrawRequested(Instant::now()),
        )],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );

    ui.draw(
        &mut renderer,
        &theme,
        &iced::advanced::renderer::Style {
            text_color: base.text_color,
        },
        mouse::Cursor::Unavailable,
    );

    let physical = Size::new(
        (size.width * scale).round() as u32,
        (size.height * scale).round() as u32,
    );
    let rgba = renderer.screenshot(physical, scale, base.background_color);
    window::Screenshot::new(rgba, physical, scale)
}

/// 尝试用指定后端渲染；后端不可用时返回 None，不 panic。
pub fn try_render(
    page: Page,
    offset: f32,
    scale: f32,
    backend: Option<&str>,
) -> Option<window::Screenshot> {
    let theme = Theme::Light;
    let base = theme.base();
    let size = page.size();

    let mut renderer = block_on(<Renderer as Headless>::new(
        Font::with_name(crate::DEFAULT_FONT),
        Pixels(16.0),
        backend,
    ))?;

    let element = crate::pages::view(page, offset);
    let mut ui = UserInterface::<ProbeMessage, Theme, Renderer>::build(
        element,
        size,
        user_interface::Cache::default(),
        &mut renderer,
    );
    let mut messages = Vec::new();
    let _ = ui.update(
        &[Event::Window(
            window::Event::RedrawRequested(Instant::now()),
        )],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    ui.draw(
        &mut renderer,
        &theme,
        &iced::advanced::renderer::Style {
            text_color: base.text_color,
        },
        mouse::Cursor::Unavailable,
    );

    let physical = Size::new(
        (size.width * scale).round() as u32,
        (size.height * scale).round() as u32,
    );
    let rgba = renderer.screenshot(physical, scale, base.background_color);
    Some(window::Screenshot::new(rgba, physical, scale))
}

/// 直接渲染任意静态元素（供额外探针使用），返回截图。
pub fn render_element(
    element: impl Into<iced::Element<'static, ProbeMessage, Theme, Renderer>>,
    size: Size,
    scale: f32,
    backend: Option<&str>,
    background: Color,
    text_color: Color,
) -> window::Screenshot {
    let theme = Theme::Light;
    let mut renderer = block_on(<Renderer as Headless>::new(
        Font::with_name(crate::DEFAULT_FONT),
        Pixels(16.0),
        backend,
    ))
    .unwrap_or_else(|| panic!("无法创建无头渲染器：backend={backend:?}"));

    let mut ui = UserInterface::<ProbeMessage, Theme, Renderer>::build(
        element,
        size,
        user_interface::Cache::default(),
        &mut renderer,
    );

    let mut messages = Vec::new();
    let _ = ui.update(
        &[Event::Window(
            window::Event::RedrawRequested(Instant::now()),
        )],
        mouse::Cursor::Unavailable,
        &mut renderer,
        &mut clipboard::Null,
        &mut messages,
    );

    ui.draw(
        &mut renderer,
        &theme,
        &iced::advanced::renderer::Style { text_color },
        mouse::Cursor::Unavailable,
    );

    let physical = Size::new(
        (size.width * scale).round() as u32,
        (size.height * scale).round() as u32,
    );
    let rgba = renderer.screenshot(physical, scale, background);
    window::Screenshot::new(rgba, physical, scale)
}

/// 计算截图 RGBA 字节的 SHA-256。
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

/// 把截图写成 PNG 文件。
pub fn save_png(path: &Path, shot: &window::Screenshot) -> Result<(), Box<dyn Error>> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let file = File::create(path)?;
    let mut encoder = png::Encoder::new(file, shot.size.width, shot.size.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header()?;
    writer.write_image_data(&shot.rgba)?;
    writer.finish()?;
    Ok(())
}

/// 读取逻辑坐标处的像素（四舍五入到设备像素）。
pub fn pixel(shot: &window::Screenshot, logical_x: f32, logical_y: f32) -> [u8; 4] {
    let scale = shot.scale_factor;
    let max_x = shot.size.width.saturating_sub(1) as i32;
    let max_y = shot.size.height.saturating_sub(1) as i32;
    let x = ((logical_x * scale).round() as i32).clamp(0, max_x) as usize;
    let y = ((logical_y * scale).round() as i32).clamp(0, max_y) as usize;
    let width = shot.size.width as usize;
    let index = (y * width + x) * 4;
    [
        shot.rgba[index],
        shot.rgba[index + 1],
        shot.rgba[index + 2],
        shot.rgba[index + 3],
    ]
}

/// 比较两张相同尺寸截图的差异：返回不同像素数、总绝对差、最大单通道差。
pub fn diff_stats(a: &[u8], b: &[u8]) -> (usize, u64, u8) {
    let mut different = 0usize;
    let mut total = 0u64;
    let mut max = 0u8;
    for (pa, pb) in a.chunks_exact(4).zip(b.chunks_exact(4)) {
        let mut pixel_differs = false;
        for channel in 0..4 {
            let delta = pa[channel].abs_diff(pb[channel]);
            if delta != 0 {
                pixel_differs = true;
                total += u64::from(delta);
                max = max.max(delta);
            }
        }
        if pixel_differs {
            different += 1;
        }
    }
    (different, total, max)
}

/// 枚举 iced 全局字体系统里当前已加载的字体族名，返回（族名、字体数量）摘要。
/// 用于证明主字体、系统回退字体与回退机制的存在。
pub fn font_families() -> Vec<(String, usize)> {
    use std::collections::BTreeMap;

    let mut system = iced_graphics::text::font_system()
        .write()
        .expect("写入字体系统");
    let mut counts: BTreeMap<String, usize> = BTreeMap::new();
    for face in system.raw().db().faces() {
        for (family, _) in &face.families {
            *counts.entry(family.clone()).or_default() += 1;
        }
    }
    counts.into_iter().collect()
}

/// 递归地把 JSON 对象的键按字典序排列，数组元素同样递归处理。
///
/// serde_json 的 Map 默认是 BTreeMap（有序）；但同一个实验 workspace 里 gelv-theme
/// 启用了 serde_json/preserve_order（IndexMap），feature 统一后 Map 变成插入序。
/// 为了让证据文件不随 feature 组合改变键序，写出前在这里显式排序。
fn sorted_json(value: &serde_json::Value) -> serde_json::Value {
    use serde_json::Value;

    match value {
        Value::Object(map) => {
            let mut entries: Vec<(&String, &Value)> = map.iter().collect();
            entries.sort_by(|left, right| left.0.cmp(right.0));
            let mut sorted = serde_json::Map::new();
            for (key, item) in entries {
                sorted.insert(key.clone(), sorted_json(item));
            }
            Value::Object(sorted)
        }
        Value::Array(items) => Value::Array(items.iter().map(sorted_json).collect()),
        other => other.clone(),
    }
}

/// 把一个 JSON 值写成带缩进的文件（键按字典序，见 sorted_json）。
pub fn write_json(path: &Path, value: &serde_json::Value) -> Result<(), Box<dyn Error>> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut file = File::create(path)?;
    file.write_all(serde_json::to_string_pretty(&sorted_json(value))?.as_bytes())?;
    file.write_all(b"\n")?;
    Ok(())
}
