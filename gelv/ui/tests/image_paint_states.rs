#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::similar_names,
    clippy::float_cmp
)]
//! 图像节点真实窗口状态与生命周期：Loading 占位（解码闸门）、Error 占位与边框、Empty 不画占位、
//! 加载/失败/空/加载后盒子几何不变、占位随主题变、切换来源旧图不残留、缓存命中直接 Loaded
//! （不经过 Loading）、卸载释放纹理、ClearCache 清空运行时缓存。
//!
//! 一个测试二进制只启动一次真实 GPUI 会话（一个测试函数内顺序执行全部脚本步骤）。

use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::geometry::Point;
use gelv_ui::image::{ImageSource, ImageState};
use gelv_ui::testing::{self, CapturedImage, ImagePaintItem, ImageRenderCapture, ImageRunStep};
use gelv_ui::{Box, Theme, UiScale, tokens};

/// 仓库真实主题。
fn theme(profile: ThemeProfile) -> Theme {
    testing::repository_theme(profile).expect("真实主题可准备")
}

/// 取语义颜色 token 的 sRGB 8 位值。
fn rgb_of(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

/// 编码纯色 RGBA PNG。
fn png_solid(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    use image::ImageEncoder as _;
    let rgba = color.repeat((width * height) as usize);
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .expect("PNG 编码");
    bytes
}

/// 构造来源（id + version 1）。
fn source(id: &str, bytes: Vec<u8>) -> ImageSource {
    ImageSource::from_bytes(id, 1, bytes).expect("合法来源")
}

/// 构造指定盒子的图像项（默认 Cover、装饰性）。
fn item(source: ImageSource, x: f64, y: f64, width: f64, height: f64) -> ImagePaintItem {
    let mut item = ImagePaintItem::new(source, Point::new(x, y));
    item.width = Some(width);
    item.height = Some(height);
    item
}

/// 取像素 RGBA。
fn pix(image: &CapturedImage, x: i32, y: i32) -> [u8; 4] {
    image
        .pixel(x as u32, y as u32)
        .unwrap_or_else(|| panic!("像素 ({x},{y}) 应在截图内"))
}

/// 断言像素 RGB 在容差内等于期望值。
fn assert_rgb(
    capture: &ImageRenderCapture,
    x: i32,
    y: i32,
    expected: [u8; 3],
    tolerance: u8,
    context: &str,
) {
    let actual = pix(&capture.image, x, y);
    let close = actual[..3]
        .iter()
        .zip(expected.iter())
        .all(|(actual, expected)| actual.abs_diff(*expected) <= tolerance);
    assert!(
        close,
        "{context}：像素 ({x},{y}) 期望 RGB {expected:?}（容差 {tolerance}），实际 {actual:?}"
    );
}

/// 断言像素 RGBA 在容差内等于期望值。
fn assert_rgba(
    capture: &ImageRenderCapture,
    x: i32,
    y: i32,
    expected: [u8; 4],
    tolerance: u8,
    context: &str,
) {
    let actual = pix(&capture.image, x, y);
    let close = actual
        .iter()
        .zip(expected.iter())
        .all(|(actual, expected)| actual.abs_diff(*expected) <= tolerance);
    assert!(
        close,
        "{context}：像素 ({x},{y}) 期望 RGBA {expected:?}（容差 {tolerance}），实际 {actual:?}"
    );
}

/// 取某个捕获（按名称）。
fn capture<'a>(captures: &'a [ImageRenderCapture], name: &str) -> &'a ImageRenderCapture {
    captures
        .iter()
        .find(|capture| capture.name == name)
        .unwrap_or_else(|| panic!("缺少截图 {name}"))
}

#[test]
fn image_states_placeholders_geometry_switching_cache_and_texture_release() {
    let light_theme = theme(ThemeProfile::Light);
    let dark_theme = theme(ThemeProfile::Dark);
    let canvas_light = rgb_of(&light_theme, tokens::BG_CANVAS);
    let canvas_dark = rgb_of(&dark_theme, tokens::BG_CANVAS);
    let subtle_light = rgb_of(&light_theme, tokens::BG_SUBTLE);
    let subtle_dark = rgb_of(&dark_theme, tokens::BG_SUBTLE);
    let danger_light = rgb_of(&light_theme, tokens::DANGER_DEFAULT);
    let danger_dark = rgb_of(&dark_theme, tokens::DANGER_DEFAULT);
    let scene = Box::new().background(tokens::BG_CANVAS);

    let bad_node = || {
        item(
            source("state-bad", b"not an image".to_vec()),
            240.0,
            40.0,
            64.0,
            64.0,
        )
    };
    let empty_item = ImagePaintItem::empty(Point::new(140.0, 40.0), 64.0, 64.0);
    let loading_item = || {
        item(
            source("state-loading", png_solid(8, 8, [255, 0, 0, 255])),
            40.0,
            40.0,
            64.0,
            64.0,
        )
    };
    let dark_loading_item = || {
        item(
            source("state-dark-loading", png_solid(8, 8, [255, 0, 0, 255])),
            340.0,
            40.0,
            64.0,
            64.0,
        )
    };

    let switch_red = || {
        item(
            source("switch-red", png_solid(8, 8, [255, 0, 0, 255])),
            40.0,
            40.0,
            64.0,
            64.0,
        )
    };
    let switch_blue = || {
        item(
            source("switch-blue", png_solid(8, 8, [0, 0, 255, 255])),
            40.0,
            40.0,
            64.0,
            64.0,
        )
    };

    let steps = vec![
        // ---- 场景 A：错误/空/加载/加载后状态与主题 ----
        ImageRunStep::Theme {
            theme: light_theme,
            ui_scale: UiScale::ONE,
        },
        // 闸门默认放行：先让坏来源进入失败记录并进入 Error。
        ImageRunStep::Show {
            scene: scene.clone(),
            items: vec![bad_node(), empty_item.clone()],
        },
        ImageRunStep::WaitSettled,
        ImageRunStep::Capture("error-empty".to_string()),
        // 关闭闸门：新来源停在 Loading；坏来源命中失败记录仍直接 Error。
        ImageRunStep::CloseGate,
        ImageRunStep::Show {
            scene: scene.clone(),
            items: vec![loading_item(), empty_item.clone(), bad_node()],
        },
        ImageRunStep::NextFrame,
        ImageRunStep::Capture("loading".to_string()),
        ImageRunStep::ReleaseGate,
        ImageRunStep::WaitSettled,
        ImageRunStep::Capture("loaded".to_string()),
        // 深色主题：同一场景、同一来源（对账为空操作），占位随主题变、图像像素不变。
        ImageRunStep::Theme {
            theme: dark_theme.clone(),
            ui_scale: UiScale::ONE,
        },
        ImageRunStep::Show {
            scene: scene.clone(),
            items: vec![loading_item(), empty_item.clone(), bad_node()],
        },
        ImageRunStep::Capture("dark".to_string()),
        // 深色下再捕获一次 Loading 占位（新来源 + 关闭闸门）。
        ImageRunStep::CloseGate,
        ImageRunStep::Show {
            scene: scene.clone(),
            items: vec![
                loading_item(),
                empty_item.clone(),
                bad_node(),
                dark_loading_item(),
            ],
        },
        ImageRunStep::NextFrame,
        ImageRunStep::Capture("dark-loading".to_string()),
        ImageRunStep::ReleaseGate,
        ImageRunStep::WaitSettled,
        ImageRunStep::Capture("dark-loaded".to_string()),
        // ---- 场景 B：来源切换、卸载、缓存命中与清空 ----
        ImageRunStep::Theme {
            theme: theme(ThemeProfile::Light),
            ui_scale: UiScale::ONE,
        },
        ImageRunStep::Show {
            scene: scene.clone(),
            items: vec![switch_red()],
        },
        ImageRunStep::WaitSettled,
        ImageRunStep::Capture("switch-red".to_string()),
        ImageRunStep::Show {
            scene: scene.clone(),
            items: vec![switch_blue()],
        },
        ImageRunStep::WaitSettled,
        ImageRunStep::Capture("switch-blue".to_string()),
        // 卸载全部：纹理缓存清空，运行时缓存保留已解码条目。
        ImageRunStep::Show {
            scene: scene.clone(),
            items: Vec::new(),
        },
        ImageRunStep::Capture("unmounted".to_string()),
        // 同一来源再次挂载：缓存命中直接 Loaded，不经过 Loading 帧。
        ImageRunStep::Show {
            scene: scene.clone(),
            items: vec![switch_blue()],
        },
        ImageRunStep::NextFrame,
        ImageRunStep::Capture("cache-hit".to_string()),
        ImageRunStep::Show {
            scene,
            items: Vec::new(),
        },
        ImageRunStep::ClearCache,
        ImageRunStep::Capture("cleared".to_string()),
    ];
    let session = testing::run_image_script(steps).expect("图像状态脚本");
    let captures = &session.captures;
    let error_empty = capture(captures, "error-empty");
    let loading = capture(captures, "loading");
    let loaded = capture(captures, "loaded");
    let dark = capture(captures, "dark");
    let dark_loading = capture(captures, "dark-loading");
    let dark_loaded = capture(captures, "dark-loaded");
    let switch_red_capture = capture(captures, "switch-red");
    let switch_blue_capture = capture(captures, "switch-blue");
    let unmounted = capture(captures, "unmounted");
    let cache_hit = capture(captures, "cache-hit");
    let cleared = capture(captures, "cleared");

    // ---- 状态序列 ----
    let states = |capture: &ImageRenderCapture| -> Vec<ImageState> {
        capture.items.iter().map(|item| item.state).collect()
    };
    assert_eq!(
        states(error_empty),
        vec![ImageState::Error, ImageState::Empty]
    );
    assert_eq!(
        states(loading),
        vec![ImageState::Loading, ImageState::Empty, ImageState::Error]
    );
    assert_eq!(
        states(loaded),
        vec![ImageState::Loaded, ImageState::Empty, ImageState::Error]
    );
    assert_eq!(
        states(dark),
        vec![ImageState::Loaded, ImageState::Empty, ImageState::Error]
    );
    assert_eq!(
        states(dark_loading),
        vec![
            ImageState::Loaded,
            ImageState::Empty,
            ImageState::Error,
            ImageState::Loading
        ]
    );
    assert_eq!(
        states(dark_loaded),
        vec![
            ImageState::Loaded,
            ImageState::Empty,
            ImageState::Error,
            ImageState::Loaded
        ]
    );

    // ---- 盒子几何在所有状态/主题/来源切换下不变 ----
    let boxes = |capture: &ImageRenderCapture| -> Vec<(i32, i32, i32, i32)> {
        capture
            .items
            .iter()
            .map(|item| {
                (
                    item.border_box.x,
                    item.border_box.y,
                    item.border_box.width,
                    item.border_box.height,
                )
            })
            .collect()
    };
    assert_eq!(
        boxes(error_empty),
        vec![(240, 40, 64, 64), (140, 40, 64, 64)],
        "error-empty 的盒子几何"
    );
    let expected_boxes = vec![(40, 40, 64, 64), (140, 40, 64, 64), (240, 40, 64, 64)];
    for (name, capture) in [("loading", loading), ("loaded", loaded), ("dark", dark)] {
        assert_eq!(
            boxes(capture),
            expected_boxes,
            "{name} 的盒子几何应保持不变"
        );
    }
    for capture in [dark_loading, dark_loaded] {
        let mut expected = expected_boxes.clone();
        expected.push((340, 40, 64, 64));
        assert_eq!(boxes(capture), expected, "第四项加入后盒子几何仍稳定");
    }
    // 只有 Loaded 项有内容矩形与像素元数据；Loading/Error/Empty 都没有。
    assert!(error_empty.items[0].content_box.is_none());
    assert!(error_empty.items[0].pixel_size.is_none());
    assert!(loading.items[0].content_box.is_none());
    assert!(loading.items[2].content_box.is_none());
    assert_eq!(
        loaded.items[0]
            .content_box
            .map(|rect| (rect.x, rect.y, rect.width, rect.height)),
        Some((40, 40, 64, 64)),
        "Loaded 内容矩形（Contain 放大填满方形盒）"
    );
    assert_eq!(
        loaded.items[0]
            .pixel_size
            .map(|size| (size.width(), size.height())),
        Some((8, 8))
    );
    assert!(loaded.items[2].content_box.is_none(), "Error 不画内容");
    assert!(error_empty.items[0].ever_loading);

    // ---- 占位像素 ----
    // Error：中性表面 + danger 边框（浅色主题）。
    let bad_box = error_empty.items[0].border_box;
    assert_rgb(
        error_empty,
        bad_box.x + 32,
        bad_box.y + 32,
        subtle_light,
        2,
        "Error 占位表面（浅色）",
    );
    assert_rgb(
        error_empty,
        bad_box.x,
        bad_box.y,
        danger_light,
        2,
        "Error 边框（浅色）",
    );
    assert_rgb(
        error_empty,
        bad_box.x + 2,
        bad_box.y + 2,
        subtle_light,
        2,
        "Error 边框内表面",
    );
    // Loading：只有中性表面，没有边框。
    let loading_box = loading.items[0].border_box;
    assert_rgb(
        loading,
        loading_box.x + 32,
        loading_box.y + 32,
        subtle_light,
        2,
        "Loading 占位表面（浅色）",
    );
    assert_rgb(
        loading,
        loading_box.x,
        loading_box.y,
        subtle_light,
        2,
        "Loading 占位无边框（浅色）",
    );
    // Loaded：真实像素（红色）覆盖盒子，无占位。
    let loaded_box = loaded.items[0].border_box;
    assert_rgba(
        loaded,
        loaded_box.x + 32,
        loaded_box.y + 32,
        [255, 0, 0, 255],
        2,
        "Loaded 中心红色",
    );
    assert_rgba(
        loaded,
        loaded_box.x + 4,
        loaded_box.y + 4,
        [255, 0, 0, 255],
        2,
        "Loaded 近左上角红色（内缩 4px）",
    );
    // Empty：不画任何东西（背景色）。
    let empty_box = loading.items[1].border_box;
    assert_rgb(
        loading,
        empty_box.x + 32,
        empty_box.y + 32,
        canvas_light,
        2,
        "Empty 不画占位（浅色）",
    );
    assert_rgb(
        loading,
        empty_box.x,
        empty_box.y,
        canvas_light,
        2,
        "Empty 角落为背景（浅色）",
    );

    // ---- 深色主题：占位与边框随主题变，Loaded 图像像素不变 ----
    let dark_bad_box = dark.items[2].border_box;
    assert_rgb(
        dark,
        dark_bad_box.x + 32,
        dark_bad_box.y + 32,
        subtle_dark,
        2,
        "Error 占位表面（深色）",
    );
    assert_rgb(
        dark,
        dark_bad_box.x,
        dark_bad_box.y,
        danger_dark,
        2,
        "Error 边框（深色）",
    );
    let dark_loaded_box = dark.items[0].border_box;
    assert_rgba(
        dark,
        dark_loaded_box.x + 32,
        dark_loaded_box.y + 32,
        [255, 0, 0, 255],
        2,
        "深色下 Loaded 像素不变",
    );
    let dark_empty_box = dark.items[1].border_box;
    assert_rgb(
        dark,
        dark_empty_box.x + 32,
        dark_empty_box.y + 32,
        canvas_dark,
        2,
        "深色下 Empty 为深色背景",
    );
    let dark_loading_box = dark_loading.items[3].border_box;
    assert_rgb(
        dark_loading,
        dark_loading_box.x + 32,
        dark_loading_box.y + 32,
        subtle_dark,
        2,
        "Loading 占位（深色）",
    );
    assert_rgb(
        dark_loading,
        dark_loading_box.x,
        dark_loading_box.y,
        subtle_dark,
        2,
        "Loading 无边框（深色）",
    );
    let dark_reloaded_box = dark_loaded.items[3].border_box;
    assert_rgba(
        dark_loaded,
        dark_reloaded_box.x + 32,
        dark_reloaded_box.y + 32,
        [255, 0, 0, 255],
        2,
        "深色下新 Loaded 像素",
    );
    assert!(
        dark_loading.items[3].ever_loading,
        "被闸门挡住的来源观察到 Loading"
    );
    assert_eq!(
        dark_loaded.texture_count, 2,
        "红色 state-loading 与深色新来源各一张纹理"
    );

    // ---- 来源切换、卸载、缓存命中与清空 ----
    assert_eq!(states(switch_red_capture), vec![ImageState::Loaded]);
    let switch_box = switch_red_capture.items[0].border_box;
    assert_eq!(
        (
            switch_box.x,
            switch_box.y,
            switch_box.width,
            switch_box.height
        ),
        (40, 40, 64, 64)
    );
    assert_rgba(
        switch_red_capture,
        switch_box.x + 32,
        switch_box.y + 32,
        [255, 0, 0, 255],
        2,
        "切换前红色",
    );
    assert_eq!(switch_red_capture.texture_count, 1);
    assert!(switch_red_capture.items[0].ever_loading);

    assert_eq!(states(switch_blue_capture), vec![ImageState::Loaded]);
    let switch_box = switch_blue_capture.items[0].border_box;
    assert_rgba(
        switch_blue_capture,
        switch_box.x + 32,
        switch_box.y + 32,
        [0, 0, 255, 255],
        2,
        "切换后蓝色，旧红图不残留",
    );
    assert_rgb(
        switch_blue_capture,
        switch_box.x + 4,
        switch_box.y + 4,
        [0, 0, 255],
        2,
        "切换后近左上角也为蓝色（旧红图不残留）",
    );
    assert_eq!(
        switch_blue_capture.texture_count, 1,
        "切换来源后旧纹理被释放"
    );
    assert_eq!(
        switch_blue_capture.upload_count,
        switch_red_capture.upload_count + 1,
        "新来源上传一张纹理，旧纹理不残留"
    );
    assert!(
        switch_blue_capture.runtime_cache_entries >= 2,
        "运行时缓存保留已解码条目"
    );

    assert_eq!(unmounted.items.len(), 0, "卸载后没有图像项");
    assert_eq!(unmounted.texture_count, 0, "卸载后纹理全部释放");
    assert!(
        unmounted.runtime_cache_entries >= 2,
        "卸载只释放纹理；成功结果留在运行时内存缓存"
    );

    assert_eq!(states(cache_hit), vec![ImageState::Loaded]);
    assert!(
        !cache_hit.items[0].ever_loading,
        "缓存命中直接 Loaded，不经过 Loading 帧"
    );
    let cache_box = cache_hit.items[0].border_box;
    assert_rgba(
        cache_hit,
        cache_box.x + 32,
        cache_box.y + 32,
        [0, 0, 255, 255],
        2,
        "缓存命中仍为蓝图",
    );
    assert_eq!(cache_hit.texture_count, 1);
    assert_eq!(
        cache_hit.upload_count,
        switch_red_capture.upload_count + 2,
        "卸载后重新挂载按新纹理上传一次（运行时解码来自缓存）"
    );
    assert!(cache_hit.runtime_cache_entries >= 2);

    assert_eq!(cleared.items.len(), 0, "清空缓存前已卸载全部项");
    assert_eq!(cleared.texture_count, 0);
    assert_eq!(
        cleared.runtime_cache_entries, 0,
        "ClearCache 在全部卸载后清空运行时缓存"
    );
}
