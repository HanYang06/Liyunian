//! 陈列室页面：公共排版辅助、示例图片源与分节分发。
//!
//! 页面只用 `gelv_components` 根导出与 `gelv_ui` 公开原语构造 `Element<Msg>`；不接触 GPUI、
//! 不引入测试专用样式暗门。每个页面返回一棵 `Frame` 列（宽 Fill、子项按组排列）。

pub(crate) mod collections;
pub(crate) mod components;
pub(crate) mod feedback;
pub(crate) mod foundations;

use gelv_components::box_model::FillWeight;
use gelv_components::{
    CrossAxis, Element, HStack, SizeRule, Text, TextTone, TextWrap, VStack, tokens,
};
use gelv_ui::Frame;
use gelv_ui::image::{ImageBitmap, ImageSource};

use crate::scene::SectionId;
use crate::state::{AppState, Msg};

/// 页面元素的简写（消息类型固定为 [`Msg`]）。
pub(crate) type El = Element<Msg>;

/// 分节分发：按当前分节返回页面内容（不含外壳页头与导航标签）。
pub(crate) fn page(section: SectionId, state: &AppState) -> El {
    match section {
        SectionId::Overview => foundations::overview(state),
        SectionId::Colors => foundations::colors(),
        SectionId::Typography => foundations::typography(state),
        SectionId::Actions => components::actions(),
        SectionId::Display => components::display(),
        SectionId::Inputs => components::inputs(state),
        SectionId::Collections => collections::collections(state),
        SectionId::Media => collections::media(),
        SectionId::Feedback => feedback::feedback(state),
        SectionId::Guide => collections::guide(state),
        SectionId::Pending => collections::pending(),
    }
}

/// 页面根列：宽 Fill、组间距 `space.3`。
pub(crate) fn page_column() -> Frame<Msg> {
    Frame::<Msg>::column()
        .width(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_3)
}

/// 次要说明文字（caption + Secondary tone）。
pub(crate) fn caption(text: impl Into<String>) -> El {
    Text::caption(text.into())
        .tone(TextTone::Secondary)
        .wrap(TextWrap::NoWrap)
        .into()
}

/// 把若干短行转成一组说明文字（每行 caption + Secondary + NoWrap；每行应足够短以适配 200% 缩放）。
pub(crate) fn caption_lines(lines: &[&str]) -> Vec<El> {
    lines
        .iter()
        .map(|line| caption((*line).to_owned()))
        .collect()
}

/// 组内横向行：居中对齐、间距 `space.3`。
pub(crate) fn row(children: Vec<El>) -> El {
    HStack::<Msg>::new()
        .align(CrossAxis::Center)
        .gap(tokens::SPACE_3)
        .children(children)
        .into()
}

/// 紧凑横向行：间距 `space.2`（图标/徽标等小元素）。
pub(crate) fn row_tight(children: Vec<El>) -> El {
    HStack::<Msg>::new()
        .align(CrossAxis::Center)
        .gap(tokens::SPACE_2)
        .children(children)
        .into()
}

/// 一组示例：小节标题（label + Secondary）+ 子项（间距 `space.2`），宽 Fill。
pub(crate) fn block(title: &str, children: Vec<El>) -> El {
    VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_2)
        .child(
            Text::label(title.to_owned())
                .tone(TextTone::Secondary)
                .wrap(TextWrap::NoWrap),
        )
        .children(children)
        .into()
}

/// 确定性示例图像来源：48×32 的 RGBA 渐变位图（已解码，不走后台解码）。
///
/// 像素只用于演示 Image 的 Loaded 渲染；不参与布局（显式 Fixed 宽高在页面里给出）。
pub(crate) fn sample_image_source() -> ImageSource {
    let width = 48_u32;
    let height = 32_u32;
    let mut bytes = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let red = (x * 255 / (width - 1)) as u8;
            let green = (y * 255 / (height - 1)) as u8;
            bytes.extend_from_slice(&[red, green, 168, 255]);
        }
    }
    let bitmap = ImageBitmap::from_rgba8(width, height, bytes).expect("48×32 RGBA 位图合法");
    ImageSource::from_decoded("gallery/sample-gradient", 1, bitmap, 1.0)
        .expect("示例来源 id/density 合法")
}

/// 确定性错误来源：非图像字节（解码失败 → Image 的 Error 占位图标与短文案）。
pub(crate) fn error_image_source() -> ImageSource {
    ImageSource::from_bytes(
        "gallery/error-sample",
        1,
        b"gelv-gallery: not an image".to_vec(),
    )
    .expect("错误示例来源 id 合法")
}
