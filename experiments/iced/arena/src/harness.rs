//! Arena 的无头渲染与截图工具（tiny-skia 为基准后端，wgpu 可选）。
//!
//! 窗口物理尺寸固定 1200x800；100/125/150/200% 缩放时逻辑视口 = 物理尺寸 / 缩放，
//! 渲染器 scale_factor = 缩放。这样每张截图是同一物理窗口在不同有效 UiScale 下的样子，
//! 布局按真实断点 token 自适应（1200 -> Expanded，960/800 -> Medium，600 -> Compact）。

use std::fs::File;
use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::time::Instant;

use iced::advanced::renderer::Headless;
use iced::advanced::widget::{Id, operation};
use iced::theme::Base as _;
use iced::{Color, Element, Event, Font, Pixels, Size, Theme, mouse, window};
use iced_test::core::clipboard;
use iced_test::core::time::Instant as IcedInstant;
use iced_test::futures::futures::executor::block_on;
use iced_test::renderer::Renderer;
use iced_test::runtime::UserInterface;
use iced_test::runtime::user_interface;

use crate::model::{Model, Scene};
use crate::page::{Message, Metrics};
use crate::theme::{ArenaTheme, evidence_dir};
use crate::tokens;

/// 截图物理宽度。
pub const PHYSICAL_WIDTH: u32 = 1200;
/// 截图物理高度。
pub const PHYSICAL_HEIGHT: u32 = 800;

/// 有效缩放对应的逻辑视口（物理尺寸 / 缩放）。
pub fn logical_size(scale: f32) -> Size {
    Size::new(
        PHYSICAL_WIDTH as f32 / scale,
        PHYSICAL_HEIGHT as f32 / scale,
    )
}

/// 创建无头渲染器。backend 取 tiny-skia 或 wgpu。
pub fn new_renderer(backend: &'static str) -> Renderer {
    block_on(<Renderer as Headless>::new(
        Font::with_name("Noto Sans SC"),
        Pixels(16.0),
        Some(backend),
    ))
    .unwrap_or_else(|| panic!("无法创建无头渲染器：backend={backend}"))
}

/// 渲染一张截图，并把 UI 产生的消息一起返回。
pub fn render_with(
    renderer: &mut Renderer,
    theme: &ArenaTheme,
    model: &Model,
    scale: f32,
) -> (window::Screenshot, Vec<Message>) {
    let logical = logical_size(scale);
    let physical = Size::new(PHYSICAL_WIDTH, PHYSICAL_HEIGHT);
    let theme_iced = Theme::Light;
    let base = theme_iced.base();
    let element = crate::page::build(theme, model, logical);

    let mut ui = UserInterface::<Message, Theme, Renderer>::build(
        element,
        logical,
        user_interface::Cache::default(),
        renderer,
    );
    let mut messages = Vec::new();
    let _ = ui.update(
        &[Event::Window(window::Event::RedrawRequested(
            IcedInstant::now(),
        ))],
        mouse::Cursor::Unavailable,
        renderer,
        &mut clipboard::Null,
        &mut messages,
    );

    // 静态 Scrolled 场景：用真实 scrollable 操作把列表滚到模型偏移，再画。
    if model.scene == Scene::Scrolled {
        let mut scroll = operation::scrollable::scroll_to::<()>(
            Id::from("inbox-scroll"),
            operation::scrollable::AbsoluteOffset {
                x: None,
                y: Some(model.inbox_offset),
            },
        );
        ui.operate(renderer, &mut scroll);
        let _ = ui.update(
            &[Event::Window(window::Event::RedrawRequested(
                IcedInstant::now(),
            ))],
            mouse::Cursor::Unavailable,
            renderer,
            &mut clipboard::Null,
            &mut messages,
        );
    }

    ui.draw(
        renderer,
        &theme_iced,
        &iced::advanced::renderer::Style {
            text_color: theme.c(tokens::TEXT_PRIMARY),
        },
        mouse::Cursor::Unavailable,
    );

    let rgba = renderer.screenshot(physical, scale, theme.c(tokens::BG_CANVAS));
    let _ = base;
    (window::Screenshot::new(rgba, physical, scale), messages)
}

/// 一帧的耗时与实现行数（无头 tiny-skia，含 CPU 光栅化与读回；不含 PNG 编码）。
#[derive(Debug, Clone)]
pub struct FrameReport {
    /// 物理尺寸。
    pub physical: String,
    /// 逻辑视口尺寸。
    pub logical: (f32, f32),
    /// 布局/构建耗时（毫秒）。
    pub build_ms: f64,
    /// 整帧耗时（构建 + 更新 + 绘制 + 截图读回，毫秒）。
    pub total_ms: f64,
    /// 已实现行数（收件箱列表）。
    pub rows_realized: usize,
    /// build 后 UI 产生的消息数。
    pub messages: usize,
}

/// 测一帧：构建、更新、绘制、截图。
pub fn time_frame(
    renderer: &mut Renderer,
    theme: &ArenaTheme,
    model: &Model,
    scale: f32,
) -> FrameReport {
    let logical = logical_size(scale);
    let physical = Size::new(PHYSICAL_WIDTH, PHYSICAL_HEIGHT);
    let theme_iced = Theme::Light;
    let metrics = Metrics::compute(theme, model, logical);
    let start = Instant::now();
    let element = crate::page::build(theme, model, logical);
    let mut ui = UserInterface::<Message, Theme, Renderer>::build(
        element,
        logical,
        user_interface::Cache::default(),
        renderer,
    );
    let build_ms = start.elapsed().as_secs_f64() * 1000.0;
    let mut messages = Vec::new();
    let _ = ui.update(
        &[Event::Window(window::Event::RedrawRequested(
            IcedInstant::now(),
        ))],
        mouse::Cursor::Unavailable,
        renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    ui.draw(
        renderer,
        &theme_iced,
        &iced::advanced::renderer::Style {
            text_color: theme.c(tokens::TEXT_PRIMARY),
        },
        mouse::Cursor::Unavailable,
    );
    let _rgba = renderer.screenshot(physical, scale, theme.c(tokens::BG_CANVAS));
    let total_ms = start.elapsed().as_secs_f64() * 1000.0;
    FrameReport {
        physical: format!("{}x{}", physical.width, physical.height),
        logical: (logical.width, logical.height),
        build_ms,
        total_ms,
        rows_realized: metrics.rows_realized,
        messages: messages.len(),
    }
}

/// 渲染一个独立的静态元素（字体/emoji 探针用）。
pub fn render_element(
    renderer: &mut Renderer,
    element: Element<'static, Message>,
    size: Size,
    scale: f32,
    background: Color,
    text_color: Color,
) -> window::Screenshot {
    let physical = Size::new(
        (size.width * scale).round() as u32,
        (size.height * scale).round() as u32,
    );
    let theme_iced = Theme::Light;
    let mut ui = UserInterface::<Message, Theme, Renderer>::build(
        element,
        size,
        user_interface::Cache::default(),
        renderer,
    );
    let mut messages = Vec::new();
    let _ = ui.update(
        &[Event::Window(window::Event::RedrawRequested(
            IcedInstant::now(),
        ))],
        mouse::Cursor::Unavailable,
        renderer,
        &mut clipboard::Null,
        &mut messages,
    );
    ui.draw(
        renderer,
        &theme_iced,
        &iced::advanced::renderer::Style { text_color },
        mouse::Cursor::Unavailable,
    );
    let rgba = renderer.screenshot(physical, scale, background);
    window::Screenshot::new(rgba, physical, scale)
}

/// 截图 RGBA 字节的 SHA-256。
pub fn sha256_hex(bytes: &[u8]) -> String {
    use sha2::{Digest, Sha256};
    let mut hasher = Sha256::new();
    hasher.update(bytes);
    format!("{:x}", hasher.finalize())
}

/// 保存 PNG。
pub fn save_png(path: &Path, shot: &window::Screenshot) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let file = File::create(path).map_err(|error| error.to_string())?;
    let mut encoder = png::Encoder::new(file, shot.size.width, shot.size.height);
    encoder.set_color(png::ColorType::Rgba);
    encoder.set_depth(png::BitDepth::Eight);
    let mut writer = encoder.write_header().map_err(|error| error.to_string())?;
    writer
        .write_image_data(&shot.rgba)
        .map_err(|error| error.to_string())?;
    writer.finish().map_err(|error| error.to_string())?;
    Ok(())
}

/// 读取 PNG 成 RGBA8。
pub fn load_png(path: &Path) -> Result<(u32, u32, Vec<u8>), String> {
    let file = File::open(path).map_err(|error| error.to_string())?;
    let decoder = png::Decoder::new(std::io::BufReader::new(file));
    let mut reader = decoder.read_info().map_err(|error| error.to_string())?;
    let mut buffer = vec![0; reader.output_buffer_size().unwrap_or(0)];
    let info = reader
        .next_frame(&mut buffer)
        .map_err(|error| error.to_string())?;
    buffer.truncate(info.buffer_size());
    Ok((info.width, info.height, buffer))
}

/// 两张 RGBA 图的差异统计：不同像素数、总绝对差、最大单通道差、共同尺寸。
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

/// 写证据 JSON：path 相对 experiments/iced/evidence/arena。
pub fn write_evidence(relative: &str, value: &serde_json::Value) -> Result<PathBuf, String> {
    let path = evidence_dir().join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    let mut file = File::create(&path).map_err(|error| error.to_string())?;
    file.write_all(
        serde_json::to_string_pretty(value)
            .map_err(|error| error.to_string())?
            .as_bytes(),
    )
    .map_err(|error| error.to_string())?;
    file.write_all(b"\n").map_err(|error| error.to_string())?;
    Ok(path)
}

/// 写纯文本证据。
pub fn write_text(relative: &str, text: &str) -> Result<PathBuf, String> {
    let path = evidence_dir().join(relative);
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent).map_err(|error| error.to_string())?;
    }
    std::fs::write(&path, text).map_err(|error| error.to_string())?;
    Ok(path)
}

/// 把 iced 颜色转成 #rrggbb。
pub fn hex(color: Color) -> String {
    format!(
        "#{:02x}{:02x}{:02x}",
        (color.r.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.g.clamp(0.0, 1.0) * 255.0).round() as u8,
        (color.b.clamp(0.0, 1.0) * 255.0).round() as u8
    )
}
