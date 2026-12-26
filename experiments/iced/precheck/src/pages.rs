//! 预检页面：每个页面只验证一类能力，便于截图、几何断言与像素探针复用。
//!
//! 这些页面不属于格律设计系统，颜色、字号与间距都是预检用的固定常量。

use iced::advanced::text::{LineHeight, Shaping, Wrapping};
use iced::font::Weight;
use iced::widget::{Space, button, column, container, image, row, scrollable, text, text_input};
use iced::{
    Border, Color, ContentFit, Element, Font, Length, Pixels, Rectangle, Shadow, Size, Vector,
};

use crate::widgets::{LayeredShadow, OverlayHost};
use crate::{DEFAULT_FONT, ProbeMessage};

/// 画布底色。
pub const CANVAS: Color = Color::from_rgb8(0xEC, 0xEF, 0xF4);
/// 表面色。
pub const SURFACE: Color = Color::from_rgb8(0xFF, 0xFF, 0xFF);
/// 正文色。
pub const INK: Color = Color::from_rgb8(0x1C, 0x24, 0x30);
/// 探针红。
pub const RED: Color = Color::from_rgb8(0xD9, 0x3A, 0x3A);
/// 探针绿。
pub const GREEN: Color = Color::from_rgb8(0x2E, 0x9E, 0x5B);
/// 探针蓝。
pub const BLUE: Color = Color::from_rgb8(0x2F, 0x6F, 0xD6);
/// 探针橙。
pub const ORANGE: Color = Color::from_rgb8(0xE0, 0x8A, 0x1E);

/// 预检页面清单。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Page {
    /// 中文排版、混排、换行、字体回退与塑形模式。
    Typography,
    /// 圆角裁剪与矩形裁剪的差别。
    RoundedClip,
    /// 单层、多层阴影与祖先裁剪。
    Shadows,
    /// 浮层逃逸父级裁剪与索引叠放。
    Overlay,
    /// 外部像素缓冲（RGBA）的嵌入桥。
    Embed,
    /// Row/Fill/min-max/容器边框与文本测量。
    Layout,
    /// 虚拟列表原型。
    VirtualList,
    /// 交互表单（IME、剪贴板、UIA 冒烟用）。
    Forms,
}

impl Page {
    /// 全部页面，供批量截图使用。
    pub const ALL: [Page; 8] = [
        Page::Typography,
        Page::RoundedClip,
        Page::Shadows,
        Page::Overlay,
        Page::Embed,
        Page::Layout,
        Page::VirtualList,
        Page::Forms,
    ];

    /// 页面文件名。
    pub const fn name(self) -> &'static str {
        match self {
            Page::Typography => "typography",
            Page::RoundedClip => "rounded-clip",
            Page::Shadows => "shadows",
            Page::Overlay => "overlay",
            Page::Embed => "embed",
            Page::Layout => "layout",
            Page::VirtualList => "virtual-list",
            Page::Forms => "forms",
        }
    }

    /// 该页截图用的视口逻辑尺寸。
    pub const fn size(self) -> Size {
        match self {
            Page::Typography => Size::new(760.0, 620.0),
            Page::RoundedClip => Size::new(480.0, 480.0),
            Page::Shadows => Size::new(760.0, 380.0),
            Page::Overlay => Size::new(620.0, 360.0),
            Page::Embed => Size::new(560.0, 360.0),
            Page::Layout => Size::new(760.0, 520.0),
            Page::VirtualList => Size::new(480.0, 380.0),
            Page::Forms => Size::new(520.0, 360.0),
        }
    }
}

/// 按页面构造视图。offset 只被虚拟列表演示页使用。
pub fn view(page: Page, offset: f32) -> Element<'static, ProbeMessage> {
    match page {
        Page::Typography => typography(),
        Page::RoundedClip => rounded_clip(),
        Page::Shadows => shadows(),
        Page::Overlay => overlay(),
        Page::Embed => embed(),
        Page::Layout => layout(),
        Page::VirtualList => virtual_list(offset),
        Page::Forms => forms(),
    }
}

/// 给内容套上固定底色画布，并留出 20dp 内边距。
fn canvas(content: impl Into<Element<'static, ProbeMessage>>) -> Element<'static, ProbeMessage> {
    container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(20)
        .style(|_| container::Style {
            text_color: Some(INK),
            background: Some(CANVAS.into()),
            ..Default::default()
        })
        .into()
}

/// 无内容、固定尺寸、纯色的方块。
fn tinted(width: f32, height: f32, color: Color) -> container::Container<'static, ProbeMessage> {
    container("")
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .style(move |_| container::Style {
            background: Some(color.into()),
            ..Default::default()
        })
}

/// 排版页：中文、混排、回退、换行、塑形。
pub fn typography() -> Element<'static, ProbeMessage> {
    let bold = Font {
        weight: Weight::Semibold,
        ..Font::with_name(DEFAULT_FONT)
    };
    let fira = Font::with_name(DEFAULT_FONT);

    let wrapped_cn = container(
        text("长中文换行：在有限的宽度里，中文标点与字词断行应当遵守 Unicode 断行规则；这段文字故意写得很长以触发多次换行，并观察行高与标点位置。")
            .size(15)
            .line_height(LineHeight::Absolute(Pixels(22.0)))
            .shaping(Shaping::Advanced)
            .wrapping(Wrapping::Word)
            .font(fira),
    )
    .width(Length::Fixed(300.0))
    .id("wrap-cn");

    let wrapped_url = container(
        text("unbreakable-URL: https://example.com/very/long/path/that/keeps/going/and/going")
            .size(14)
            .shaping(Shaping::Advanced)
            .wrapping(Wrapping::WordOrGlyph)
            .font(fira),
    )
    .width(Length::Fixed(220.0))
    .id("wrap-url");

    canvas(
        column![
            text("理与念 · 格律 — iced 0.14 预检")
                .size(24)
                .font(bold)
                .shaping(Shaping::Advanced),
            text("中文正文：格律是只属于理与念的闭集 UI 基座。ABCDEFGHIJKLM 0123456789")
                .size(16)
                .shaping(Shaping::Advanced)
                .font(fira),
            text("字体回退（Fira Sans 不含汉字）：这行仍应显示中文，由系统字体按脚本回退。")
                .size(16)
                .shaping(Shaping::Advanced)
                .font(fira),
            text("Emoji 与组合字符：😀 👨‍👩‍👧‍👦 e\u{0301} — ✓")
                .size(18)
                .shaping(Shaping::Advanced)
                .font(fira),
            row![wrapped_cn, wrapped_url].spacing(24.0),
            text("Basic 塑形（无字体回退）：中文不应显示")
                .size(14)
                .shaping(Shaping::Basic)
                .font(fira),
            text("Shaping::Auto 的纯 ASCII 行（office AVATAR To）")
                .size(18)
                .font(fira),
            text("Shaping::Advanced 的同一行（office AVATAR To）")
                .size(18)
                .shaping(Shaping::Advanced)
                .font(fira),
        ]
        .spacing(12.0),
    )
}

/// 圆角裁剪页：同一几何分别用圆角/直角容器裁剪子项。
pub fn rounded_clip() -> Element<'static, ProbeMessage> {
    let rounded = container(tinted(80.0, 80.0, RED))
        .width(Length::Fixed(240.0))
        .height(Length::Fixed(140.0))
        .padding(0)
        .clip(true)
        .id("clip-rounded")
        .style(|_| container::Style {
            background: Some(SURFACE.into()),
            border: Border::default().rounded(24.0),
            ..Default::default()
        });

    let square = container(tinted(80.0, 80.0, GREEN))
        .width(Length::Fixed(240.0))
        .height(Length::Fixed(140.0))
        .padding(0)
        .clip(true)
        .id("clip-square")
        .style(|_| container::Style {
            background: Some(SURFACE.into()),
            border: Border::default().rounded(0.0),
            ..Default::default()
        });

    // 第三张卡：子项比裁剪盒大，用来观察 clip(true) 是否真的裁掉四边形的溢出部分。
    let overflow = container(tinted(160.0, 160.0, ORANGE).id("overflow-child"))
        .width(Length::Fixed(120.0))
        .height(Length::Fixed(80.0))
        .padding(0)
        .clip(true)
        .id("clip-overflow")
        .style(|_| container::Style {
            background: Some(SURFACE.into()),
            border: Border::default().rounded(0.0),
            ..Default::default()
        });

    canvas(column![rounded, square, overflow].spacing(24.0))
}

/// 阴影页：单层阴影、多层阴影与祖先裁剪。
pub fn shadows() -> Element<'static, ProbeMessage> {
    let single = container("")
        .width(Length::Fixed(200.0))
        .height(Length::Fixed(80.0))
        .padding(0)
        .id("shadow-single")
        .style(|_| container::Style {
            background: Some(SURFACE.into()),
            border: Border::default().rounded(16.0),
            shadow: Shadow {
                color: Color::from_rgba8(0, 0, 0, 0.4),
                offset: Vector::new(0.0, 8.0),
                blur_radius: 16.0,
            },
            snap: false,
            ..Default::default()
        });

    let layered = LayeredShadow::new(200.0, 80.0, 16.0, SURFACE)
        .shadow(Shadow {
            color: Color::from_rgba8(0, 0, 0, 0.28),
            offset: Vector::new(0.0, 1.0),
            blur_radius: 2.0,
        })
        .shadow(Shadow {
            color: Color::from_rgba8(0, 0, 0, 0.28),
            offset: Vector::new(0.0, 8.0),
            blur_radius: 24.0,
        })
        .border(Color::from_rgb8(0xD5, 0xDB, 0xE5), 1.0);

    // 用内置 container 的阴影验证“祖先 clip 是否裁掉子项四边形与阴影”。
    let clipped_child = container("")
        .width(Length::Fixed(120.0))
        .height(Length::Fixed(48.0))
        .padding(0)
        .style(|_| container::Style {
            background: Some(SURFACE.into()),
            border: Border::default().rounded(12.0),
            shadow: Shadow {
                color: Color::from_rgba8(0, 0, 0, 0.4),
                offset: Vector::new(0.0, 24.0),
                blur_radius: 20.0,
            },
            snap: false,
            ..Default::default()
        });

    let clipped = container(clipped_child)
        .width(Length::Fixed(200.0))
        .height(Length::Fixed(80.0))
        .padding(0)
        .clip(true)
        .id("shadow-clip")
        .style(|_| container::Style {
            background: Some(Color::from_rgb8(0xDD, 0xE3, 0xEC).into()),
            border: Border::default().rounded(8.0),
            ..Default::default()
        });

    canvas(column![row![single, layered].spacing(60.0), clipped].spacing(24.0))
}

/// 浮层页：浮层宿主嵌在被裁剪的容器里，浮层画在窗口坐标并盖住基础内容。
pub fn overlay() -> Element<'static, ProbeMessage> {
    let inner = container(
        column![
            tinted(200.0, 60.0, RED),
            OverlayHost::new(
                Rectangle {
                    x: 180.0,
                    y: 70.0,
                    width: 180.0,
                    height: 80.0,
                },
                BLUE,
                ORANGE,
                2.0,
            ),
            OverlayHost::new(
                Rectangle {
                    x: 240.0,
                    y: 40.0,
                    width: 140.0,
                    height: 70.0,
                },
                GREEN,
                SURFACE,
                1.0,
            ),
        ]
        .spacing(4.0),
    )
    .width(Length::Fixed(240.0))
    .height(Length::Fixed(140.0))
    .padding(0)
    .clip(true)
    .id("overlay-clip")
    .style(|_| container::Style {
        background: Some(SURFACE.into()),
        border: Border::default().rounded(16.0),
        ..Default::default()
    });

    canvas(
        column![
            inner,
            text("overlay host inside a clipped container")
                .size(14)
                .font(Font::with_name(DEFAULT_FONT)),
        ]
        .spacing(16.0),
    )
}

/// 嵌入页：把外部生成的 RGBA 缓冲显示为图片。
pub fn embed() -> Element<'static, ProbeMessage> {
    // 64x48 的四象限色块：红、绿 / 蓝、白。模拟一个外部渲染器产出的像素缓冲。
    let (width, height) = (64u32, 48u32);
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let (r, g, b) = match (x < width / 2, y < height / 2) {
                (true, true) => (255u8, 0u8, 0u8),
                (false, true) => (0u8, 255u8, 0u8),
                (true, false) => (0u8, 0u8, 255u8),
                (false, false) => (255u8, 255u8, 255u8),
            };
            pixels.extend_from_slice(&[r, g, b, 255]);
        }
    }

    let handle = image::Handle::from_rgba(width, height, pixels);

    canvas(
        column![
            container(
                image(handle)
                    .width(Length::Fixed(256.0))
                    .height(Length::Fixed(192.0))
                    .content_fit(ContentFit::Fill),
            )
            .id("embed-image"),
            text("RGBA buffer via image::Handle::from_rgba")
                .size(14)
                .font(Font::with_name(DEFAULT_FONT)),
        ]
        .spacing(12.0),
    )
}

/// 布局页：FillPortion、容器边框与 padding、max_width、文本换行测量。
pub fn layout() -> Element<'static, ProbeMessage> {
    let fixed100 = tinted(100.0, 40.0, RED).id("fixed100");
    let fill2 = container("")
        .width(Length::FillPortion(2))
        .height(Length::Fixed(40.0))
        .id("fill2")
        .style(|_| container::Style {
            background: Some(GREEN.into()),
            ..Default::default()
        });
    let fill3 = container("")
        .width(Length::FillPortion(3))
        .height(Length::Fixed(40.0))
        .id("fill3")
        .style(|_| container::Style {
            background: Some(BLUE.into()),
            ..Default::default()
        });
    let fixed120 = tinted(120.0, 40.0, ORANGE).id("fixed120");

    let row = row![fixed100, fill2, fill3, fixed120]
        .spacing(10.0)
        .width(Length::Fixed(520.0));

    let padded = container(tinted(40.0, 40.0, RED).id("inner-border"))
        .width(Length::Fixed(200.0))
        .height(Length::Fixed(80.0))
        .padding(10)
        .id("pad-border")
        .style(|_| container::Style {
            background: Some(SURFACE.into()),
            border: Border {
                color: Color::from_rgb8(0x33, 0x33, 0x33),
                width: 4.0,
                radius: 0.0.into(),
            },
            ..Default::default()
        });

    let max_width = container("")
        .width(Length::Fill)
        .max_width(300.0)
        .height(Length::Fixed(40.0))
        .id("max-width")
        .style(|_| container::Style {
            background: Some(Color::from_rgb8(0x9A, 0xA6, 0xB8).into()),
            ..Default::default()
        });

    let wrapped = container(
        text("基于约束的文本测量与换行：中文内容在固定宽度里换行。")
            .size(15)
            .shaping(Shaping::Advanced)
            .wrapping(Wrapping::Word)
            .width(Length::Fixed(160.0)),
    )
    .id("text-wrap-box");

    canvas(column![row, padded, max_width, wrapped].spacing(20.0))
}

/// 虚拟列表原型页：10,000 项的逻辑高度里只实现视口附近的固定行高行。
pub fn virtual_list(offset: f32) -> Element<'static, ProbeMessage> {
    const TOTAL: usize = 10_000;
    const ROW_HEIGHT: f32 = 32.0;
    const VIEWPORT: f32 = 280.0;

    // 只实现视口覆盖的行；真实列表里这里应由滚动状态里的偏移驱动。
    let first = (offset / ROW_HEIGHT).floor().max(0.0) as usize;
    let visible = (VIEWPORT / ROW_HEIGHT).ceil() as usize + 2;
    let last = (first + visible).min(TOTAL);

    let mut items: Vec<Element<'static, ProbeMessage>> = Vec::new();
    items.push(
        Space::new()
            .width(Length::Fill)
            .height(Length::Fixed(first as f32 * ROW_HEIGHT))
            .into(),
    );
    for index in first..last {
        items.push(
            container(
                text(format!("第 {index} 项 · 只实现视口附近的行"))
                    .size(14)
                    .shaping(Shaping::Advanced),
            )
            .width(Length::Fill)
            .height(Length::Fixed(ROW_HEIGHT))
            .padding([0, 8])
            .into(),
        );
    }
    let tail = TOTAL.saturating_sub(last) as f32 * ROW_HEIGHT;
    items.push(
        Space::new()
            .width(Length::Fill)
            .height(Length::Fixed(tail))
            .into(),
    );

    let list = container(column(items)).width(Length::Fill).padding(8);

    let scroller = scrollable(list)
        .id("virtual-scroll")
        .height(Length::Fixed(VIEWPORT))
        .on_scroll(move |viewport| ProbeMessage::Scrolled(viewport.absolute_offset().y));

    canvas(
        column![
            text(format!(
                "虚拟列表原型：逻辑共 {TOTAL} 项，当前偏移 {offset}dp，只实现 {first}..{last} 项"
            ))
            .size(14)
            .shaping(Shaping::Advanced),
            scroller,
        ]
        .spacing(12.0),
    )
}

/// 交互表单页：真实窗口里用于 IME、剪贴板与 UIA 冒烟。
pub fn forms() -> Element<'static, ProbeMessage> {
    canvas(
        column![
            text("设置 · 表单（iced 预检）")
                .size(20)
                .shaping(Shaping::Advanced),
            text_input("请输入名称", "")
                .id("name-input")
                .on_input(ProbeMessage::Input)
                .on_submit(ProbeMessage::Submit),
            button(text("保存").shaping(Shaping::Advanced)).on_press(ProbeMessage::Pressed),
            text("iced 没有内置的无障碍语义树，也没有内置的多行文本编辑器内核。")
                .size(13)
                .shaping(Shaping::Advanced),
        ]
        .spacing(12.0)
        .width(Length::Fixed(360.0)),
    )
}
