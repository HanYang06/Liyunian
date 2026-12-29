#[allow(clippy::wildcard_imports)]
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
