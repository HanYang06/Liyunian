#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines
)]
//! Image 状态机与拟合几何：布局盒子先于像素确定，状态切换不改变盒子；Cover/Contain/Original 等比。

use std::time::Duration;

use gelv_ui::geometry::{Rect, Size};
use gelv_ui::image::{
    ImageEvent, ImageFit, ImageRequestOptions, ImageRuntime, ImageSource, ImageState, fit_image,
};
use image::ImageEncoder as _;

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

/// 编码一个纯色 RGBA PNG（测试不依赖外部图片文件）。
fn solid_png(width: u32, height: u32, color: [u8; 4]) -> Vec<u8> {
    let mut rgba = Vec::with_capacity((width * height * 4) as usize);
    for _ in 0..width * height {
        rgba.extend_from_slice(&color);
    }
    let mut bytes = Vec::new();
    image::codecs::png::PngEncoder::new(&mut bytes)
        .write_image(&rgba, width, height, image::ExtendedColorType::Rgba8)
        .expect("PNG 编码");
    bytes
}

#[test]
fn fit_modes_preserve_aspect_ratio_and_respect_bounds() {
    let intrinsic = Size::new(64.0, 32.0);
    let boxes = [
        Size::new(200.0, 200.0),
        Size::new(300.0, 50.0),
        Size::new(30.0, 300.0),
        Size::new(64.0, 32.0),
        Size::new(123.0, 77.0),
    ];
    for box_size in boxes {
        // Cover：覆盖整个盒子、宽高至少一边贴住盒子、比例不变；超出部分由绘制层裁剪。
        let cover = fit_image(ImageFit::Cover, box_size, intrinsic).expect("合法");
        assert_close(cover.size.width / cover.size.height, 2.0);
        assert!(cover.size.width >= box_size.width - 1e-9);
        assert!(cover.size.height >= box_size.height - 1e-9);
        assert!(
            (cover.size.width - box_size.width).abs() < 1e-9
                || (cover.size.height - box_size.height).abs() < 1e-9
        );
        assert_close(cover.origin.x, (box_size.width - cover.size.width) / 2.0);
        assert_close(cover.origin.y, (box_size.height - cover.size.height) / 2.0);

        // Contain：完整位于盒子内并居中，比例不变。
        let contain = fit_image(ImageFit::Contain, box_size, intrinsic).expect("合法");
        assert_close(contain.size.width / contain.size.height, 2.0);
        assert!(contain.origin.x >= -1e-9 && contain.origin.y >= -1e-9);
        assert!(contain.right() <= box_size.width + 1e-9);
        assert!(contain.bottom() <= box_size.height + 1e-9);
        assert_close(
            contain.origin.x,
            (box_size.width - contain.size.width) / 2.0,
        );
        assert_close(
            contain.origin.y,
            (box_size.height - contain.size.height) / 2.0,
        );
        assert!(
            (contain.size.width - box_size.width).abs() < 1e-9
                || (contain.size.height - box_size.height).abs() < 1e-9
        );

        // Original：不超过固有尺寸；盒子足够时按固有尺寸，放不下时等比缩小。
        let original = fit_image(ImageFit::Original, box_size, intrinsic).expect("合法");
        assert_close(original.size.width / original.size.height, 2.0);
        assert!(original.size.width <= intrinsic.width + 1e-9);
        assert!(original.size.height <= intrinsic.height + 1e-9);
        assert!(original.right() <= box_size.width + 1e-9);
        assert!(original.bottom() <= box_size.height + 1e-9);
        if box_size.width >= intrinsic.width && box_size.height >= intrinsic.height {
            assert_close(original.size.width, intrinsic.width);
            assert_close(original.size.height, intrinsic.height);
        }
    }

    // 同一盒子换不同纵横比的来源：只等比缩放，不拉伸。
    for (width, height) in [(100.0, 100.0), (32.0, 64.0), (160.0, 20.0)] {
        for fit in [ImageFit::Cover, ImageFit::Contain, ImageFit::Original] {
            let rect =
                fit_image(fit, Size::new(200.0, 100.0), Size::new(width, height)).expect("合法");
            assert_close(rect.size.width / rect.size.height, width / height);
        }
    }
}

#[test]
fn fit_rejects_invalid_sizes() {
    let ok = Size::new(10.0, 10.0);
    for fit in [ImageFit::Cover, ImageFit::Contain, ImageFit::Original] {
        assert!(fit_image(fit, Size::new(0.0, 10.0), ok).is_err());
        assert!(fit_image(fit, Size::new(-1.0, 10.0), ok).is_err());
        assert!(fit_image(fit, Size::new(f64::NAN, 10.0), ok).is_err());
        assert!(fit_image(fit, ok, Size::new(10.0, f64::INFINITY)).is_err());
        assert!(fit_image(fit, ok, Size::new(10.0, 0.0)).is_err());
    }
}

#[test]
fn box_and_fit_geometry_stay_identical_across_empty_loading_loaded_error() {
    // 盒子由调用方在像素就绪前确定（例如 200×100dp）；固有尺寸来自清单声明，不来自解码像素。
    let fixed_box = Size::new(200.0, 100.0);
    let declared = Size::new(100.0, 100.0);
    let valid = ImageSource::from_bytes("valid", 1, solid_png(2, 2, [1, 2, 3, 255]))
        .expect("来源")
        .with_logical_size(declared)
        .expect("声明逻辑尺寸");
    let broken = ImageSource::from_bytes("broken", 1, b"not an image".to_vec())
        .expect("来源")
        .with_logical_size(declared)
        .expect("声明逻辑尺寸");
    assert_eq!(valid.logical_size(), Some(declared), "元数据在像素之前可用");
    assert_eq!(broken.logical_size(), Some(declared));

    let mut runtime = ImageRuntime::new().expect("运行时");
    let handle = runtime.mount(valid, ImageRequestOptions::new());
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    let cover_loading = fit_image(ImageFit::Cover, fixed_box, declared).expect("合法");
    let contain_loading = fit_image(ImageFit::Contain, fixed_box, declared).expect("合法");
    let original_loading = fit_image(ImageFit::Original, fixed_box, declared).expect("合法");
    assert_rect(cover_loading, (0.0, -50.0, 200.0, 200.0));

    // loading → loaded：盒子与内容矩形不变；元数据逻辑尺寸仍是声明的 100×100（不是 2×2 像素）。
    runtime.poll_wait(Duration::from_secs(10));
    assert_eq!(runtime.state(handle), Some(ImageState::Loaded));
    assert_eq!(runtime.take_event(handle), Some(ImageEvent::Load));
    let metadata = runtime.metadata(handle).expect("元数据");
    assert_eq!(metadata.logical_size(), declared);
    assert_eq!(
        fit_image(ImageFit::Cover, fixed_box, metadata.logical_size()).expect("合法"),
        cover_loading
    );
    assert_eq!(
        fit_image(ImageFit::Contain, fixed_box, metadata.logical_size()).expect("合法"),
        contain_loading
    );
    assert_eq!(
        fit_image(ImageFit::Original, fixed_box, metadata.logical_size()).expect("合法"),
        original_loading
    );

    // loaded → error：换成坏来源，几何输入仍取同一个声明尺寸，盒子与拟合结果不变。
    assert!(runtime.set_source(handle, Some(broken)));
    assert_eq!(runtime.state(handle), Some(ImageState::Loading));
    runtime.poll_wait(Duration::from_secs(10));
    assert_eq!(runtime.state(handle), Some(ImageState::Error));
    assert_eq!(runtime.take_event(handle), Some(ImageEvent::Error));
    assert_eq!(
        fit_image(ImageFit::Cover, fixed_box, declared).expect("合法"),
        cover_loading
    );

    // error → empty：清空来源后盒子不变，状态为空且不产生事件。
    assert!(runtime.set_source(handle, None));
    assert_eq!(runtime.state(handle), Some(ImageState::Empty));
    assert!(runtime.bitmap(handle).is_none());
    assert_eq!(runtime.take_event(handle), None);
    assert_eq!(
        fit_image(ImageFit::Cover, fixed_box, declared).expect("合法"),
        cover_loading
    );
    assert_eq!(
        fixed_box,
        Size::new(200.0, 100.0),
        "状态切换不改变调用方确定的盒子"
    );
}
