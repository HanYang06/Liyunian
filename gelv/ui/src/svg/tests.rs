    use std::fmt::Write as _;

#[allow(clippy::wildcard_imports)]
    use super::*;

    /// 最小合法 SVG 文本（8×8 红底矩形）。
    const MINIMAL: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8' viewBox='0 0 8 8'><rect width='8' height='8' fill='#ff0000'/></svg>";

    /// 用默认配置与密度 1.0 栅格化，返回位图与元数据输入。
    fn raster(svg: &str) -> Result<RasterizedSvg, UiError> {
        let config = ImageRuntimeConfig::new();
        decode(svg.as_bytes(), 1.0, None, None, &config)
    }

    /// 断言错误消息包含关键词。
    fn assert_rejects(svg: &str, keyword: &str) {
        let Err(error) = raster(svg) else {
            panic!("应拒绝含 {keyword} 的 SVG");
        };
        assert!(
            error.message().contains(keyword),
            "错误消息应包含 {keyword}，实际：{}",
            error.message()
        );
    }

    #[test]
    fn detection_skips_bom_declaration_whitespace_and_comments() {
        assert!(looks_like_svg(
            b"\xEF\xBB\xBF  <?xml version='1.0' encoding='UTF-8'?>\n<!-- c -->\n<svg width='1' height='1'/>"
        ));
        assert!(looks_like_svg(b"<svg/>"));
        assert!(looks_like_svg(b"<svg >"));
        assert!(!looks_like_svg(b"<svgfoo/>"));
        assert!(!looks_like_svg(b"<SVG/>"));
        assert!(!looks_like_svg(b"<html><svg/></html>"));
        assert!(!looks_like_svg(b"<!-- unterminated <svg/>"));
        assert!(!looks_like_svg(b"<?xml version='1.0'"));
        // 带 DOCTYPE 的 SVG 仍识别为 SVG，交给校验阶段报 DTD 被拒绝。
        assert!(looks_like_svg(
            b"<?xml version='1.0'?><!DOCTYPE svg PUBLIC '-//W3C//DTD SVG 1.1//EN' 'http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd'><svg width='1' height='1'/>"
        ));
        assert!(!looks_like_svg(b"<!DOCTYPE html><html></html>"));
    }

    #[test]
    fn minimal_svg_rasterizes_to_straight_alpha_rgba8() {
        let result = raster(MINIMAL).expect("最小 SVG 可栅格化");
        assert_eq!(result.bitmap.pixel_size(), PixelSize::new(8, 8));
        assert_eq!(result.logical_size, Size::new(8.0, 8.0));
        assert_eq!(result.bitmap.rgba8(), &[255, 0, 0, 255].repeat(64)[..]);
    }

    #[test]
    fn forbidden_elements_and_attributes_are_rejected() {
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><script>alert(1)</script></svg>",
            "script",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8' onload='alert(1)'><rect width='8' height='8'/></svg>",
            "事件属性",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' style='fill:red'/></svg>",
            "style 属性",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><style>rect{fill:red}</style></svg>",
            "<style>",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' fill='currentColor'/></svg>",
            "currentcolor",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' fill='var(--x)'/></svg>",
            "var(",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><foreignObject width='8' height='8'/></svg>",
            "foreignObject",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><filter id='f'><feGaussianBlur stdDeviation='1'/></filter></svg>",
            "filter",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><text x='0' y='8'>hi</text></svg>",
            "<text>",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' unknown='1'/></svg>",
            "不允许的属性",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><unknown/></svg>",
            "不允许的元素",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><svg width='4' height='4'/></svg>",
            "嵌套",
        );
    }

    #[test]
    fn doctype_entities_and_processing_instructions_are_rejected() {
        assert_rejects(
            "<!DOCTYPE svg [<!ENTITY x 'y'>]><svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'/>",
            "DOCTYPE",
        );
        assert_rejects(
            "<?xml version='1.0'?><?xml-stylesheet href='http://example.com/a.css'?><svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'/>",
            "处理指令",
        );
    }

    #[test]
    fn external_and_invalid_references_are_rejected() {
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' width='8' height='8'><use xlink:href='https://example.com/a.svg#x'/></svg>",
            "外部",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' fill='url(https://example.com/a.svg#g)'/></svg>",
            "外部",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' fill='url(#missing)'/></svg>",
            "不存在",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect id='shape' width='8' height='8'/><rect width='8' height='8' fill='url(#shape)'/></svg>",
            "不允许的目标",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><defs><linearGradient id='g' href='#g'/></defs><rect width='8' height='8' fill='url(#g)'/></svg>",
            "环",
        );
    }

    #[test]
    fn use_cycles_and_depth_are_bounded() {
        // 两组互相 use：环。
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><defs><g id='a'><use href='#b'/></g><g id='b'><use href='#a'/></g></defs><use href='#a'/></svg>",
            "环",
        );
        // 9 层引用链：超过深度上限 8。
        let mut svg = String::from(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><defs><g id='g9'><rect width='1' height='1'/></g>",
        );
        for level in (1..9).rev() {
            write!(svg, "<g id='g{level}'><use href='#g{}'/></g>", level + 1)
                .expect("写入测试 SVG");
        }
        svg.push_str("</defs><use href='#g1'/></svg>");
        assert_rejects(&svg, "深度");
    }

    #[test]
    fn dimensions_and_limits_are_validated() {
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg'><rect width='8' height='8'/></svg>",
            "固有尺寸",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='100%' height='100%'/>",
            "width",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 0 8'/>",
            "viewBox",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='10000' height='8'/>",
            "单边上限",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8'/></svg><x/>",
            "XML",
        );
        // 像素上限：默认 16,777,216；这里用 1 像素上限配置直接验证拒绝。
        let config = ImageRuntimeConfig::new().with_decode_limits(8192, 1);
        let error = decode(MINIMAL.as_bytes(), 1.0, None, None, &config)
            .err()
            .expect("应拒绝");
        assert!(error.message().contains("像素上限"), "{}", error.message());
    }

    #[test]
    fn path_data_and_source_byte_limits_are_enforced() {
        let huge_path = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><path d='{}'/></svg>",
            "M0 0 ".repeat(60_000)
        );
        assert_rejects(&huge_path, "超过上限");
        let config = ImageRuntimeConfig::new().with_max_source_bytes(16);
        let error = decode(MINIMAL.as_bytes(), 1.0, None, None, &config)
            .err()
            .expect("应拒绝");
        assert!(
            error.message().contains("编码字节数"),
            "{}",
            error.message()
        );
    }
