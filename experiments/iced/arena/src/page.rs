//! Arena 模拟页面：统一收件箱、阅读器、快速捕获、命令面板、模态、浮层、可编辑输入、
//! 长中文、10000 项虚拟列表、排版素材。颜色、尺寸、圆角、排版与阴影都从 ArenaTheme
//! （真实 token 快照）取；只有窗口骨架常量（SIDEBAR_WIDTH、overscan）和少量结构推导写在代码里。

use gelv_token::{TextStyle, Token};
use iced::advanced::layout::{self, Layout};
use iced::advanced::renderer::{self, Quad};
use iced::advanced::text::{LineHeight, Shaping, Wrapping};
use iced::advanced::widget::{self, Id, Widget};
use iced::widget::scrollable::{AutoScroll, Rail, Scroller};
use iced::widget::{
    Space, button, column, container, float, image, responsive, row, scrollable, stack, text,
    text_input,
};
use iced::{
    Border, Color, ContentFit, Element, Length, Padding, Pixels, Rectangle, Shadow, Size, Vector,
    alignment,
};

use crate::model::{
    ActiveField, CAPTURE_MAX, COMMANDS, Focus, Model, OVERSCAN, SIDEBAR_WIDTH, Scene, TOTAL_MAILS,
    mail_body, mail_preview, mail_sender, mail_subject, mail_time, mail_unread,
};
use crate::theme::{ArenaTheme, blend_over, color_to_iced, needs_cjk, profile_label};
use crate::tokens;

/// 页面产生的消息（一次性原型的交互入口，不是可交付 API）。
#[derive(Debug, Clone)]
pub enum Message {
    /// 快速捕获文本变化。
    CaptureChanged(String),
    /// 提交快速捕获。
    CaptureSubmit,
    /// 回复文本变化。
    ReplyChanged(String),
    /// 提交回复。
    ReplySubmit,
    /// 选中某封邮件。
    SelectMail(usize),
    /// 打开命令面板。
    OpenPalette,
    /// 关闭命令面板。
    ClosePalette,
    /// 命令面板搜索文本变化。
    PaletteQuery(String),
    /// 命令面板上移。
    PaletteUp,
    /// 命令面板下移。
    PaletteDown,
    /// 点击命令面板的某一项。
    PalettePick(usize),
    /// 执行当前命令。
    PaletteSubmit,
    /// 打开删除确认模态。
    OpenModal,
    /// 关闭模态。
    CloseModal,
    /// 确认删除。
    ConfirmDelete,
    /// 打开或关闭“移动到”浮层。
    TogglePopover,
    /// 关闭浮层。
    ClosePopover,
    /// 虚拟列表滚动偏移。
    Scrolled(f32),
    /// 订阅来的键盘事件（Ctrl+K、Ctrl+Z、Esc、上下键等）。
    Key(iced::keyboard::Key, iced::keyboard::Modifiers),
    /// 无操作占位。
    Noop,
}

type El = Element<'static, Message>;

/// 响应窗口尺寸的根视图；真实窗口与无头渲染共用同一个 build。
pub fn view(theme: ArenaTheme, model: Model) -> El {
    responsive(move |size| build(&theme, &model, size))
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// 尺寸类：由真实断点 token 判定。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SizeClass {
    /// 宽度小于 compact 断点。
    Compact,
    /// compact 与 expanded 之间。
    Medium,
    /// 大于等于 expanded 断点。
    Expanded,
}

/// 页面骨架度量（全部由主题 token 推导；overscan 与侧栏宽度是结构常量）。
#[derive(Debug, Clone, Copy)]
pub struct Metrics {
    /// 尺寸类。
    pub class: SizeClass,
    /// 顶栏高度。
    pub topbar_h: f32,
    /// 主体高度。
    pub body_h: f32,
    /// 虚拟列表行高。
    pub row_h: f32,
    /// 收件箱滚动视口高度。
    pub list_viewport_h: f32,
    /// 第一行已实现的逻辑下标。
    pub first_row: usize,
    /// 最后一行（不含）已实现的逻辑下标。
    pub last_row: usize,
    /// 已实现行数。
    pub rows_realized: usize,
    /// 收件箱表头高度。
    pub header_h: f32,
    /// 收件箱表尾高度。
    pub footer_h: f32,
    /// 收件箱列宽。
    pub list_w: f32,
    /// 阅读器列宽。
    pub reader_w: f32,
    /// 侧栏宽度（非 Expanded 时为 0）。
    pub sidebar_w: f32,
    /// 阅读器正文视口高度。
    pub reader_body_h: f32,
    /// 阅读器表头高度。
    pub reader_header_h: f32,
    /// 阅读器操作栏高度。
    pub actions_h: f32,
    /// 回复输入行高度（含焦点环余量）。
    pub reply_h: f32,
    /// 阅读器列左边界（窗口坐标）。
    pub reader_left: f32,
    /// 阅读器正文区顶边（窗口坐标）。
    pub reader_top: f32,
    /// 焦点环占位余量。
    pub ring_allowance: f32,
}

impl Metrics {
    /// 由主题、模型与逻辑视口尺寸计算骨架。
    pub fn compute(theme: &ArenaTheme, model: &Model, size: Size) -> Self {
        let compact_w = theme.dp(tokens::BREAKPOINT_COMPACT).max(1.0);
        let expanded_w = theme.dp(tokens::BREAKPOINT_EXPANDED).max(compact_w + 1.0);
        let class = if size.width < compact_w {
            SizeClass::Compact
        } else if size.width < expanded_w {
            SizeClass::Medium
        } else {
            SizeClass::Expanded
        };

        let s1 = theme.dp(tokens::SPACE_1);
        let s2 = theme.dp(tokens::SPACE_2);
        let s3 = theme.dp(tokens::SPACE_3);
        let s4 = theme.dp(tokens::SPACE_4);
        let topbar_h = theme.dp(tokens::CONTROL_LG) + s3;
        let body_h = (size.height - topbar_h).max(0.0);
        let row_h = theme.dp(tokens::CONTROL_LG) + theme.dp(tokens::SPACE_6) + s1;
        let ring_allowance = 2.0 * (s1 + theme.dp(tokens::BORDER_2));
        let control_lg = theme.dp(tokens::CONTROL_LG);
        let control_md = theme.dp(tokens::CONTROL_MD);

        let (sidebar_w, list_w, reader_w) = match class {
            SizeClass::Expanded => {
                let remaining = (size.width - SIDEBAR_WIDTH).max(0.0);
                let list_w = (remaining * 0.42)
                    .clamp(320.0, 520.0)
                    .min((remaining - 300.0).max(320.0));
                (SIDEBAR_WIDTH, list_w, remaining - list_w)
            }
            SizeClass::Medium => {
                let list_w = (size.width * 0.40)
                    .clamp(250.0, 380.0)
                    .min((size.width - 240.0).max(250.0));
                (0.0, list_w, size.width - list_w)
            }
            SizeClass::Compact => (0.0, 0.0, size.width),
        };

        let header_h =
            theme.line_height(tokens::TYPE_TITLE) + theme.line_height(tokens::TYPE_CAPTION) + s2;
        let footer_h = theme.line_height(tokens::TYPE_CAPTION);
        let list_pad = s4;
        let list_gaps = if class == SizeClass::Medium {
            3.0 * s2
        } else {
            2.0 * s2
        };
        let capture_extra = if class == SizeClass::Medium {
            control_lg
        } else {
            0.0
        };
        let list_viewport_h = if class == SizeClass::Compact {
            0.0
        } else {
            (body_h - 2.0 * list_pad - header_h - capture_extra - footer_h - list_gaps).max(40.0)
        };

        let reader_pad = s4;
        let reader_header_h =
            theme.line_height(tokens::TYPE_TITLE) + s2 + theme.line_height(tokens::TYPE_CAPTION);
        let actions_h = control_md;
        let reply_h = control_lg + ring_allowance;
        let reader_gaps = 3.0 * s3;
        let reader_body_h =
            (body_h - 2.0 * reader_pad - reader_header_h - actions_h - reply_h - reader_gaps)
                .max(56.0);

        let (first_row, last_row) = if class == SizeClass::Compact {
            (0, 0)
        } else {
            let total_h = row_h * TOTAL_MAILS as f32;
            let max_offset = (total_h - list_viewport_h).max(0.0);
            let offset = model.inbox_offset.clamp(0.0, max_offset);
            let first = ((offset / row_h).floor() as usize).min(TOTAL_MAILS - 1);
            let visible = (list_viewport_h / row_h).ceil() as usize + OVERSCAN;
            let last = (first + visible).min(TOTAL_MAILS);
            (first, last)
        };

        let reader_left = sidebar_w + list_w;
        let reader_top = topbar_h + reader_pad;

        Self {
            class,
            topbar_h,
            body_h,
            row_h,
            list_viewport_h,
            first_row,
            last_row,
            rows_realized: last_row.saturating_sub(first_row),
            header_h,
            footer_h,
            list_w,
            reader_w,
            sidebar_w,
            reader_body_h,
            reader_header_h,
            actions_h,
            reply_h,
            reader_left,
            reader_top,
            ring_allowance,
        }
    }
}

/// 宽字符判断（用于数据层预截断，不是排版层省略号）。
fn wide_char(ch: char) -> bool {
    matches!(
        ch as u32,
        0x2E80..=0x9FFF | 0xF900..=0xFAFF | 0xFF00..=0xFFEF | 0x20000..=0x2FA1F
    )
}

/// 按估算宽度在数据层截断文本（iced 没有省略号 API；真正的省略号归 M4 排版层）。
fn fit_text(content: &str, max_width: f32, font_size: f32) -> String {
    if max_width <= 0.0 {
        return String::new();
    }
    let mut width = 0.0;
    let mut out = String::new();
    for ch in content.chars() {
        let advance = if wide_char(ch) {
            font_size
        } else if ch.is_ascii_whitespace() {
            font_size * 0.32
        } else {
            font_size * 0.58
        };
        if width + advance > max_width - font_size {
            out.push('…');
            return out;
        }
        width += advance;
        out.push(ch);
    }
    out
}

/// 容器表面样式：背景 + 可选细边线 + 圆角。
fn surface_style(bg: Color, border: Option<(Color, f32)>, radius: f32) -> container::Style {
    let border = match border {
        Some((color, width)) => Border::default().rounded(radius).width(width).color(color),
        None => Border::default().rounded(radius),
    };
    container::Style {
        background: Some(bg.into()),
        border,
        ..Default::default()
    }
}

/// 正文文字：排版角色的字号/行高/字体 + 显式颜色。
fn text_with(
    theme: &ArenaTheme,
    role: Token<TextStyle>,
    color: Color,
    content: impl Into<String>,
) -> El {
    let content = content.into();
    let font = theme.font_for(role, &content);
    let size = theme.font_size(role);
    let line = theme.line_height(role);
    text(content)
        .font(font)
        .size(size)
        .line_height(LineHeight::Absolute(Pixels(line)))
        .color(color)
        .shaping(Shaping::Advanced)
        .wrapping(Wrapping::Word)
        .into()
}

/// 单行文字（不换行；调用方负责数据层预截断或保证放得下）。
fn line_text(
    theme: &ArenaTheme,
    role: Token<TextStyle>,
    color: Color,
    content: impl Into<String>,
) -> El {
    let content = content.into();
    let font = theme.font_for(role, &content);
    let size = theme.font_size(role);
    let line = theme.line_height(role);
    text(content)
        .font(font)
        .size(size)
        .line_height(LineHeight::Absolute(Pixels(line)))
        .color(color)
        .shaping(Shaping::Advanced)
        .wrapping(Wrapping::None)
        .into()
}

/// 横向细分隔线（border.1）。
fn divider(theme: &ArenaTheme) -> El {
    let color = theme.c(tokens::BORDER_SUBTLE);
    let width = theme.dp(tokens::BORDER_1);
    container(
        Space::new()
            .width(Length::Fill)
            .height(Length::Fixed(width)),
    )
    .width(Length::Fill)
    .height(Length::Fixed(width))
    .style(move |_| container::Style {
        background: Some(color.into()),
        ..Default::default()
    })
    .into()
}

/// 按钮类型。
#[derive(Clone, Copy)]
enum ButtonKind {
    Primary,
    Secondary,
    Danger,
    Row { selected: bool },
    PaletteRow { selected: bool },
    MailboxRow { selected: bool },
}

/// 一个按钮在四种状态下的配色（由 token 计算；状态层按 sRGB source-over 叠在底色上）。
#[derive(Clone, Copy)]
struct BtnPalette {
    base: Color,
    hover: Color,
    pressed: Color,
    text: Color,
    border: Color,
    border_width: f32,
    radius: f32,
}

impl BtnPalette {
    fn style(self, status: button::Status) -> button::Style {
        let background = match status {
            button::Status::Active => self.base,
            button::Status::Hovered => self.hover,
            button::Status::Pressed => self.pressed,
            button::Status::Disabled => self.base,
        };
        button::Style {
            background: Some(background.into()),
            text_color: self.text,
            border: Border::default()
                .rounded(self.radius)
                .width(self.border_width)
                .color(self.border),
            shadow: Shadow::default(),
            snap: false,
        }
    }
}

/// 由 token 推导按钮配色。
fn btn(theme: &ArenaTheme, kind: ButtonKind) -> BtnPalette {
    let radius = theme.dp(tokens::RADIUS_4);
    let bw = theme.dp(tokens::BORDER_1);
    let surface = theme.c(tokens::BG_SURFACE);
    let subtle = theme.c(tokens::BG_SUBTLE);
    let overlay = theme.c(tokens::BG_OVERLAY);
    let hover = theme.c(tokens::STATE_HOVER);
    let pressed = theme.c(tokens::STATE_PRESSED);
    let selected = theme.c(tokens::STATE_SELECTED);
    match kind {
        ButtonKind::Primary => BtnPalette {
            base: theme.c(tokens::ACCENT_DEFAULT),
            hover: theme.c(tokens::ACCENT_HOVER),
            pressed: theme.c(tokens::ACCENT_PRESSED),
            text: theme.c(tokens::ACCENT_ONACCENT),
            border: Color::TRANSPARENT,
            border_width: 0.0,
            radius,
        },
        ButtonKind::Secondary => BtnPalette {
            base: subtle,
            hover: blend_over(hover, subtle),
            pressed: blend_over(pressed, subtle),
            text: theme.c(tokens::TEXT_PRIMARY),
            border: theme.c(tokens::BORDER_DEFAULT),
            border_width: bw,
            radius,
        },
        ButtonKind::Danger => BtnPalette {
            base: theme.c(tokens::DANGER_DEFAULT),
            hover: theme.c(tokens::DANGER_HOVER),
            pressed: theme.c(tokens::DANGER_PRESSED),
            text: theme.c(tokens::DANGER_ON),
            border: Color::TRANSPARENT,
            border_width: 0.0,
            radius,
        },
        ButtonKind::Row {
            selected: is_selected,
        } => {
            let base = if is_selected {
                blend_over(selected, surface)
            } else {
                surface
            };
            BtnPalette {
                base,
                hover: blend_over(hover, base),
                pressed: blend_over(pressed, base),
                text: theme.c(tokens::TEXT_PRIMARY),
                border: Color::TRANSPARENT,
                border_width: 0.0,
                radius: theme.dp(tokens::RADIUS_2),
            }
        }
        ButtonKind::PaletteRow {
            selected: is_selected,
        } => {
            let base = if is_selected {
                blend_over(selected, overlay)
            } else {
                overlay
            };
            BtnPalette {
                base,
                hover: blend_over(hover, base),
                pressed: blend_over(pressed, base),
                text: theme.c(tokens::TEXT_PRIMARY),
                border: Color::TRANSPARENT,
                border_width: 0.0,
                radius: theme.dp(tokens::RADIUS_3),
            }
        }
        ButtonKind::MailboxRow {
            selected: is_selected,
        } => {
            let base = if is_selected {
                blend_over(selected, surface)
            } else {
                surface
            };
            BtnPalette {
                base,
                hover: blend_over(hover, base),
                pressed: blend_over(pressed, base),
                text: if is_selected {
                    theme.c(tokens::TEXT_PRIMARY)
                } else {
                    theme.c(tokens::TEXT_SECONDARY)
                },
                border: Color::TRANSPARENT,
                border_width: 0.0,
                radius: theme.dp(tokens::RADIUS_3),
            }
        }
    }
}

/// 文本输入框的 token 样式：聚焦用 focus.ring 描边，选区用 selection.background。
fn input_style(theme: &ArenaTheme) -> impl Fn(text_input::Status) -> text_input::Style + 'static {
    let background = theme.c(tokens::BG_SURFACE);
    let border = theme.c(tokens::BORDER_DEFAULT);
    let focus = theme.c(tokens::FOCUS_RING);
    let placeholder = theme.c(tokens::TEXT_MUTED);
    let value = theme.c(tokens::TEXT_PRIMARY);
    let selection = theme.c(tokens::SELECTION_BACKGROUND);
    let radius = theme.dp(tokens::RADIUS_4);
    let bw = theme.dp(tokens::BORDER_1);
    let focus_w = theme.dp(tokens::BORDER_2);
    move |status| {
        let (color, width) = match status {
            text_input::Status::Focused { .. } => (focus, focus_w),
            text_input::Status::Hovered => (theme_border_hover(border), bw),
            text_input::Status::Active | text_input::Status::Disabled => (border, bw),
        };
        text_input::Style {
            background: background.into(),
            border: Border::default().rounded(radius).width(width).color(color),
            icon: placeholder,
            placeholder,
            value,
            selection,
        }
    }
}

/// 悬停时输入框边框保持不变（暂不引入彩色 hover 描边）。
fn theme_border_hover(border: Color) -> Color {
    border
}

/// 滚动条样式：overlay 轨道与 thumb 用 token 颜色，圆角全圆。
fn scroll_style(
    theme: &ArenaTheme,
) -> impl Fn(&iced::Theme, scrollable::Status) -> scrollable::Style + 'static {
    let rail_bg = theme.c(tokens::STATE_HOVER);
    let thumb_bg = theme.c(tokens::BORDER_DEFAULT);
    let surface = theme.c(tokens::BG_SURFACE);
    let primary = theme.c(tokens::TEXT_PRIMARY);
    let radius = theme.dp(tokens::RADIUS_FULL);
    let radius_small = theme.dp(tokens::RADIUS_4);
    move |_theme, _status| scrollable::Style {
        container: container::Style::default(),
        vertical_rail: Rail {
            background: Some(rail_bg.into()),
            border: Border::default().rounded(radius),
            scroller: Scroller {
                background: thumb_bg.into(),
                border: Border::default().rounded(radius),
            },
        },
        horizontal_rail: Rail {
            background: Some(rail_bg.into()),
            border: Border::default().rounded(radius),
            scroller: Scroller {
                background: thumb_bg.into(),
                border: Border::default().rounded(radius),
            },
        },
        gap: None,
        auto_scroll: AutoScroll {
            background: surface.into(),
            border: Border::default().rounded(radius_small),
            shadow: Shadow::default(),
            icon: primary,
        },
    }
}

/// 用一个焦点环包住控件（自建：iced 0.14 的 button/text_input 没有统一的焦点层）。
fn ring_wrap(theme: &ArenaTheme, inner: El) -> El {
    let ring = theme.c(tokens::FOCUS_RING);
    let offset = theme.c(tokens::FOCUS_RINGOFFSET);
    let bw = theme.dp(tokens::BORDER_2);
    let gap = theme.dp(tokens::SPACE_1) + bw;
    let radius = theme.dp(tokens::RADIUS_5);
    container(inner)
        .padding(gap)
        .style(move |_| container::Style {
            background: Some(offset.into()),
            border: Border::default().rounded(radius).width(bw).color(ring),
            ..Default::default()
        })
        .into()
}

/// 多层阴影 + 表面 + 边线的背景 widget（iced 的 Shadow 只有一个且没有 spread）。
struct ElevationBackdrop {
    shadows: Vec<Shadow>,
    surface: Color,
    border: Option<Color>,
    border_width: f32,
    radius: f32,
}

impl<Message, Theme, Renderer> Widget<Message, Theme, Renderer> for ElevationBackdrop
where
    Renderer: renderer::Renderer,
{
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(
        &mut self,
        _tree: &mut widget::Tree,
        _renderer: &Renderer,
        limits: &layout::Limits,
    ) -> layout::Node {
        layout::Node::new(limits.max())
    }

    fn draw(
        &self,
        _tree: &widget::Tree,
        renderer: &mut Renderer,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: iced::mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let bounds = layout.bounds();
        let radius: iced::border::Radius = self.radius.into();

        // 逐层画阴影（透明背景的 quad 只输出阴影），再画不透明表面。
        for shadow in &self.shadows {
            renderer.fill_quad(
                Quad {
                    bounds,
                    border: Border::default().rounded(radius),
                    shadow: *shadow,
                    snap: false,
                },
                Color::TRANSPARENT,
            );
        }

        let border = match self.border {
            Some(color) => Border::default()
                .rounded(radius)
                .width(self.border_width)
                .color(color),
            None => Border::default().rounded(radius),
        };
        renderer.fill_quad(
            Quad {
                bounds,
                border,
                shadow: Shadow::default(),
                snap: false,
            },
            self.surface,
        );
    }
}

impl From<ElevationBackdrop> for El {
    fn from(widget: ElevationBackdrop) -> Self {
        Element::new(widget)
    }
}

/// 固定尺寸的抬升面板：多层阴影背景 + 内容。
fn elevation_panel(
    theme: &ArenaTheme,
    elevation_token: Token<gelv_token::Elevation>,
    radius: f32,
    width: f32,
    height: f32,
    content: El,
) -> El {
    let elevation = theme.elevation(elevation_token);
    let backdrop = ElevationBackdrop {
        shadows: theme.shadows(elevation_token),
        surface: color_to_iced(elevation.surface),
        border: elevation.border.map(color_to_iced),
        border_width: theme.dp(tokens::BORDER_1),
        radius,
    };
    stack(vec![backdrop.into(), content])
        .width(Length::Fixed(width))
        .height(Length::Fixed(height))
        .into()
}

/// 全窗口遮罩。
fn scrim(theme: &ArenaTheme) -> El {
    let color = theme.c(tokens::BG_SCRIM);
    container(Space::new().width(Length::Fill).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(color.into()),
            ..Default::default()
        })
        .into()
}

/// 一个输入框（自带 token 样式与 Noto Sans SC 字体）。
fn input_el(
    theme: &ArenaTheme,
    id: &'static str,
    placeholder: &str,
    value: &str,
    on_input: fn(String) -> Message,
    on_submit: Option<Message>,
) -> El {
    let style = input_style(theme);
    let s2 = theme.dp(tokens::SPACE_2);
    let s3 = theme.dp(tokens::SPACE_3);
    let mut widget = text_input(placeholder, value)
        .id(Id::from(id))
        .on_input(on_input)
        .width(Length::Fill)
        .padding([s2, s3])
        .size(theme.font_size(tokens::TYPE_BODY))
        .font(theme.named_font("Noto Sans SC", 400))
        .line_height(LineHeight::Absolute(Pixels(
            theme.line_height(tokens::TYPE_BODY),
        )))
        .style(move |_theme, status| style(status));
    if let Some(message) = on_submit {
        widget = widget.on_submit(message);
    }
    widget.into()
}

/// 一个小按钮。
fn small_button(theme: &ArenaTheme, label: &str, kind: ButtonKind, message: Message) -> El {
    let palette = btn(theme, kind);
    let s2 = theme.dp(tokens::SPACE_2);
    let s3 = theme.dp(tokens::SPACE_3);
    button(text_with(theme, tokens::TYPE_LABEL, palette.text, label))
        .on_press(message)
        .style(move |_theme, status| palette.style(status))
        .padding([s2, s3])
        .into()
}

/// 顶栏。
fn topbar(theme: &ArenaTheme, _model: &Model, m: &Metrics) -> El {
    let s2 = theme.dp(tokens::SPACE_2);
    let s3 = theme.dp(tokens::SPACE_3);
    let s4 = theme.dp(tokens::SPACE_4);
    let primary = theme.c(tokens::TEXT_PRIMARY);
    let muted = theme.c(tokens::TEXT_MUTED);
    let bw = theme.dp(tokens::BORDER_1);
    let radius_full = theme.dp(tokens::RADIUS_FULL);

    let brand = text_with(theme, tokens::TYPE_TITLE, primary, "理与念 · 格律");
    let sub = text_with(theme, tokens::TYPE_CAPTION, muted, "iced 0.14 擂台");
    let chip_bg = theme.c(tokens::BG_SUBTLE);
    let chip_border = theme.c(tokens::BORDER_SUBTLE);
    let chip = container(text_with(
        theme,
        tokens::TYPE_LABEL,
        primary,
        format!("{} · iced", profile_label(theme.profile)),
    ))
    .padding([s2, s3])
    .style(move |_| surface_style(chip_bg, Some((chip_border, bw)), radius_full));

    let cmd_palette = btn(theme, ButtonKind::Secondary);
    let cmd = button(text_with(
        theme,
        tokens::TYPE_LABEL,
        cmd_palette.text,
        "命令面板  Ctrl+K",
    ))
    .on_press(Message::OpenPalette)
    .style(move |_theme, status| cmd_palette.style(status))
    .padding([s2, s3]);

    let content = row![brand, sub, Space::new().width(Length::Fill), chip, cmd]
        .spacing(s3)
        .align_y(alignment::Vertical::Center)
        .width(Length::Fill)
        .height(Length::Fill);

    let bg = theme.c(tokens::BG_SURFACE);
    let border = theme.c(tokens::BORDER_SUBTLE);
    container(content)
        .width(Length::Fill)
        .height(Length::Fixed(m.topbar_h))
        .padding([0.0, s4])
        .style(move |_| surface_style(bg, Some((border, bw)), 0.0))
        .into()
}

/// 侧栏：邮箱列表 + 快速捕获 + 已记下的念头 + 提示。
fn sidebar(theme: &ArenaTheme, model: &Model, m: &Metrics) -> El {
    let s1 = theme.dp(tokens::SPACE_1);
    let s2 = theme.dp(tokens::SPACE_2);
    let s3 = theme.dp(tokens::SPACE_3);
    let s4 = theme.dp(tokens::SPACE_4);
    let secondary = theme.c(tokens::TEXT_SECONDARY);
    let muted = theme.c(tokens::TEXT_MUTED);
    let radius_full = theme.dp(tokens::RADIUS_FULL);
    let control_lg = theme.dp(tokens::CONTROL_LG);
    let bw = theme.dp(tokens::BORDER_1);

    let mut children: Vec<El> = Vec::new();
    const MAILBOXES: [(&str, &str); 5] = [
        ("统一收件箱", "10,000"),
        ("已发送", ""),
        ("草稿", "3"),
        ("归档", ""),
        ("设置", ""),
    ];

    for (index, (label, count)) in MAILBOXES.iter().enumerate() {
        let selected = index == 0;
        let palette = btn(theme, ButtonKind::MailboxRow { selected });
        let dot_color = if selected {
            theme.c(tokens::ACCENT_DEFAULT)
        } else {
            theme.c(tokens::BORDER_SUBTLE)
        };
        let dot = container(
            Space::new()
                .width(Length::Fixed(s3))
                .height(Length::Fixed(s3)),
        )
        .style(move |_| container::Style {
            background: Some(dot_color.into()),
            border: Border::default().rounded(radius_full),
            ..Default::default()
        });
        let content = row![
            dot,
            text_with(theme, tokens::TYPE_LABEL, palette.text, *label),
            Space::new().width(Length::Fill),
            text_with(theme, tokens::TYPE_CAPTION, muted, *count)
        ]
        .spacing(s3)
        .align_y(alignment::Vertical::Center)
        .width(Length::Fill);
        let inner = container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center);
        children.push(
            button(inner)
                .width(Length::Fill)
                .height(Length::Fixed(control_lg))
                .padding([s1, s3])
                .on_press(Message::Noop)
                .style(move |_theme, status| palette.style(status))
                .into(),
        );
    }
    children.push(divider(theme));

    children.push(text_with(theme, tokens::TYPE_LABEL, secondary, "快速捕获"));
    let mut capture_input = input_el(
        theme,
        "capture-input",
        "记下一个念头…",
        &model.capture.value,
        Message::CaptureChanged,
        Some(Message::CaptureSubmit),
    );
    if model.focus == Focus::Capture {
        capture_input = ring_wrap(theme, capture_input);
    }
    let add = small_button(theme, "记下", ButtonKind::Primary, Message::CaptureSubmit);
    children.push(
        row![capture_input, add]
            .spacing(s2)
            .align_y(alignment::Vertical::Center)
            .width(Length::Fill)
            .into(),
    );

    if model.thoughts.is_empty() {
        children.push(text_with(
            theme,
            tokens::TYPE_CAPTION,
            muted,
            "还没有念头（Enter 记下，Ctrl+Z 撤销）",
        ));
    } else {
        for thought in model.thoughts.iter().take(CAPTURE_MAX) {
            let text_fit = fit_text(
                thought,
                SIDEBAR_WIDTH - 2.0 * s4 - s3 - s2,
                theme.font_size(tokens::TYPE_CAPTION),
            );
            children.push(
                row![
                    text_with(theme, tokens::TYPE_CAPTION, muted, "·"),
                    text_with(theme, tokens::TYPE_CAPTION, secondary, text_fit)
                ]
                .spacing(s2)
                .align_y(alignment::Vertical::Center)
                .width(Length::Fill)
                .into(),
            );
        }
    }

    children.push(Space::new().height(Length::Fill).into());
    children.push(text_with(
        theme,
        tokens::TYPE_CAPTION,
        muted,
        "Ctrl+K 命令 · Ctrl+Z 撤销（自建）",
    ));

    let column = column(children)
        .spacing(s2)
        .width(Length::Fill)
        .height(Length::Fill);
    let bg = theme.c(tokens::BG_SURFACE);
    let border = theme.c(tokens::BORDER_SUBTLE);
    container(column)
        .width(Length::Fixed(SIDEBAR_WIDTH))
        .height(Length::Fixed(m.body_h))
        .padding(s4)
        .style(move |_| surface_style(bg, Some((border, bw)), 0.0))
        .into()
}

/// 一封邮件的列表行。
fn mail_row(theme: &ArenaTheme, model: &Model, index: usize, inner_w: f32, m: &Metrics) -> El {
    let s1 = theme.dp(tokens::SPACE_1);
    let s2 = theme.dp(tokens::SPACE_2);
    let s3 = theme.dp(tokens::SPACE_3);
    let primary = theme.c(tokens::TEXT_PRIMARY);
    let secondary = theme.c(tokens::TEXT_SECONDARY);
    let muted = theme.c(tokens::TEXT_MUTED);
    let radius_full = theme.dp(tokens::RADIUS_FULL);
    let selected = index == model.selected_mail;
    let palette = btn(theme, ButtonKind::Row { selected });
    let unread = mail_unread(index);
    let (sender, _) = mail_sender(index);
    let sender_color = if unread { primary } else { secondary };
    let dot_color = if unread {
        theme.c(tokens::ACCENT_DEFAULT)
    } else {
        Color::TRANSPARENT
    };
    let dot = container(
        Space::new()
            .width(Length::Fixed(s3))
            .height(Length::Fixed(s3)),
    )
    .style(move |_| container::Style {
        background: Some(dot_color.into()),
        border: Border::default().rounded(radius_full),
        ..Default::default()
    });

    let subject = fit_text(
        &mail_subject(index),
        inner_w - 2.0 * s3,
        theme.font_size(tokens::TYPE_BODYSTRONG),
    );
    let preview = fit_text(
        mail_preview(index),
        inner_w - 2.0 * s3,
        theme.font_size(tokens::TYPE_CAPTION),
    );

    let line1 = row![
        dot,
        text_with(theme, tokens::TYPE_LABEL, sender_color, sender),
        Space::new().width(Length::Fill),
        text_with(theme, tokens::TYPE_CAPTION, muted, mail_time(index))
    ]
    .spacing(s2)
    .align_y(alignment::Vertical::Center)
    .width(Length::Fill);

    let content = column![
        line1,
        line_text(theme, tokens::TYPE_BODYSTRONG, primary, subject),
        line_text(theme, tokens::TYPE_CAPTION, muted, preview),
    ]
    .spacing(s1)
    .width(Length::Fill);

    let inner = container(content)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_y(alignment::Vertical::Center);
    button(inner)
        .width(Length::Fill)
        .height(Length::Fixed(m.row_h))
        .padding([s1, s3])
        .on_press(Message::SelectMail(index))
        .style(move |_theme, status| palette.style(status))
        .into()
}

/// 收件箱虚拟列表：按偏移只实现可见 + overscan 的行。
fn inbox_list(theme: &ArenaTheme, model: &Model, m: &Metrics, inner_w: f32) -> El {
    let s3 = theme.dp(tokens::SPACE_3);
    let mut children: Vec<El> = Vec::new();
    if m.first_row > 0 {
        children.push(
            Space::new()
                .width(Length::Fill)
                .height(Length::Fixed(m.first_row as f32 * m.row_h))
                .into(),
        );
    }
    for index in m.first_row..m.last_row {
        children.push(mail_row(theme, model, index, inner_w - 2.0 * s3, m));
    }
    if m.last_row < TOTAL_MAILS {
        children.push(
            Space::new()
                .width(Length::Fill)
                .height(Length::Fixed((TOTAL_MAILS - m.last_row) as f32 * m.row_h))
                .into(),
        );
    }
    let content = column(children).width(Length::Fill);
    scrollable(content)
        .id(Id::from("inbox-scroll"))
        .height(Length::Fixed(m.list_viewport_h))
        .on_scroll(|viewport| Message::Scrolled(viewport.absolute_offset().y))
        .style(scroll_style(theme))
        .into()
}

/// 中栏：收件箱表头、可选快速捕获（Medium）、虚拟列表、实现范围说明。
fn inbox_column(theme: &ArenaTheme, model: &Model, m: &Metrics) -> El {
    let s2 = theme.dp(tokens::SPACE_2);
    let s4 = theme.dp(tokens::SPACE_4);
    let primary = theme.c(tokens::TEXT_PRIMARY);
    let muted = theme.c(tokens::TEXT_MUTED);
    let bw = theme.dp(tokens::BORDER_1);
    let inner_w = m.list_w - 2.0 * s4;

    let mut children: Vec<El> = Vec::new();
    let header = row![
        text_with(theme, tokens::TYPE_TITLE, primary, "统一收件箱"),
        Space::new().width(Length::Fill),
        text_with(theme, tokens::TYPE_CAPTION, muted, "10,000 封")
    ]
    .align_y(alignment::Vertical::Center)
    .width(Length::Fill)
    .height(Length::Fixed(m.header_h));
    children.push(header.into());

    if m.class == SizeClass::Medium {
        let capture = input_el(
            theme,
            "capture-input",
            "快速捕获：记下一个念头…",
            &model.capture.value,
            Message::CaptureChanged,
            Some(Message::CaptureSubmit),
        );
        let add = small_button(theme, "记下", ButtonKind::Primary, Message::CaptureSubmit);
        children.push(
            row![capture, add]
                .spacing(s2)
                .align_y(alignment::Vertical::Center)
                .width(Length::Fill)
                .height(Length::Fixed(theme.dp(tokens::CONTROL_LG)))
                .into(),
        );
    }

    children.push(inbox_list(theme, model, m, inner_w));
    let range = if m.rows_realized == 0 {
        "未实现列表项（Compact 方案）".to_owned()
    } else {
        format!(
            "已实现 {}–{} 行 / 共 {} 行（overscan {}）",
            m.first_row + 1,
            m.last_row,
            TOTAL_MAILS,
            OVERSCAN
        )
    };
    children.push(
        container(text_with(theme, tokens::TYPE_CAPTION, muted, range))
            .height(Length::Fixed(m.footer_h))
            .align_y(alignment::Vertical::Center)
            .width(Length::Fill)
            .into(),
    );

    let column = column(children)
        .spacing(s2)
        .width(Length::Fill)
        .height(Length::Fill);
    let bg = theme.c(tokens::BG_SURFACE);
    let border = theme.c(tokens::BORDER_SUBTLE);
    container(column)
        .width(Length::Fixed(m.list_w))
        .height(Length::Fixed(m.body_h))
        .padding(s4)
        .style(move |_| surface_style(bg, Some((border, bw)), 0.0))
        .into()
}

/// “移动到”浮层的内容。
fn popover_panel(theme: &ArenaTheme, _model: &Model, width: f32) -> El {
    let s2 = theme.dp(tokens::SPACE_2);
    let s3 = theme.dp(tokens::SPACE_3);
    let s4 = theme.dp(tokens::SPACE_4);
    let primary = theme.c(tokens::TEXT_PRIMARY);
    let control_md = theme.dp(tokens::CONTROL_MD);
    let height =
        2.0 * s4 + theme.line_height(tokens::TYPE_LABEL) + s2 + 3.0 * control_md + 3.0 * s2;
    let mut rows: Vec<El> = Vec::new();
    for (index, label) in ["收件箱", "稍后处理", "归档"].iter().enumerate() {
        let selected = index == 0;
        let palette = btn(theme, ButtonKind::PaletteRow { selected });
        let content =
            row![text_with(theme, tokens::TYPE_LABEL, palette.text, *label)].width(Length::Fill);
        let inner = container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center);
        rows.push(
            button(inner)
                .width(Length::Fill)
                .height(Length::Fixed(control_md))
                .padding([0.0, s3])
                .on_press(Message::ClosePopover)
                .style(move |_theme, status| palette.style(status))
                .into(),
        );
    }
    let mut children: Vec<El> = Vec::new();
    children.push(text_with(theme, tokens::TYPE_LABEL, primary, "移动到"));
    children.extend(rows);
    let column = column(children)
        .spacing(s2)
        .width(Length::Fill)
        .height(Length::Fill);
    let content = container(column)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(s4);
    elevation_panel(
        theme,
        tokens::ELEVATION_OVERLAY,
        theme.dp(tokens::RADIUS_6),
        width,
        height,
        content.into(),
    )
}

/// 右栏：邮件表头、操作栏、正文（含嵌入图像与长中文）、回复输入；Popover 用 Float 逃逸裁剪。
fn reader_column(theme: &ArenaTheme, model: &Model, m: &Metrics) -> El {
    let s2 = theme.dp(tokens::SPACE_2);
    let s3 = theme.dp(tokens::SPACE_3);
    let s4 = theme.dp(tokens::SPACE_4);
    let primary = theme.c(tokens::TEXT_PRIMARY);
    let secondary = theme.c(tokens::TEXT_SECONDARY);
    let muted = theme.c(tokens::TEXT_MUTED);
    let bw = theme.dp(tokens::BORDER_1);
    let inner_w = m.reader_w - 2.0 * s4;

    let subject = fit_text(
        &mail_subject(model.selected_mail),
        inner_w,
        theme.font_size(tokens::TYPE_TITLE),
    );
    let (sender, _) = mail_sender(model.selected_mail);
    let meta = format!("{sender} · {} · 标签：更新", mail_time(model.selected_mail));
    let header = column![
        line_text(theme, tokens::TYPE_TITLE, primary, subject),
        line_text(theme, tokens::TYPE_CAPTION, muted, meta),
    ]
    .spacing(s2)
    .width(Length::Fill)
    .height(Length::Fixed(m.reader_header_h));

    let actions = row![
        small_button(theme, "回复", ButtonKind::Secondary, Message::Noop),
        small_button(theme, "转发", ButtonKind::Secondary, Message::Noop),
        small_button(
            theme,
            "移动到",
            ButtonKind::Secondary,
            Message::TogglePopover
        ),
        Space::new().width(Length::Fill),
        small_button(theme, "删除", ButtonKind::Danger, Message::OpenModal),
    ]
    .spacing(s2)
    .align_y(alignment::Vertical::Center)
    .width(Length::Fill)
    .height(Length::Fixed(m.actions_h));

    let mut body_children: Vec<El> = Vec::new();
    body_children.push(
        image(model.banner.clone())
            .width(Length::Fill)
            .height(Length::Fixed(theme.dp(tokens::SPACE_9)))
            .content_fit(ContentFit::Fill)
            .into(),
    );
    body_children.push(text_with(
        theme,
        tokens::TYPE_CAPTION,
        muted,
        "嵌入正文图像（外部 RGBA 缓冲；HTML 引擎未接入，交互式正文未实现）",
    ));
    for paragraph in mail_body(model.selected_mail) {
        body_children.push(text_with(theme, tokens::TYPE_BODY, primary, paragraph));
    }
    body_children.push(text_with(
        theme,
        tokens::TYPE_CODE,
        secondary,
        "cargo test --workspace --locked",
    ));
    let body_content = column(body_children)
        .spacing(s3)
        .width(Length::Fill)
        .padding(Padding {
            top: 0.0,
            right: s2,
            bottom: s3,
            left: 0.0,
        });
    let body_scroll = scrollable(body_content)
        .id(Id::from("reader-scroll"))
        .height(Length::Fixed(m.reader_body_h))
        .style(scroll_style(theme));

    let mut reply_input = input_el(
        theme,
        "reply-input",
        "回复这封邮件…",
        &model.reply.value,
        Message::ReplyChanged,
        Some(Message::ReplySubmit),
    );
    if model.focus == Focus::Reply {
        reply_input = ring_wrap(theme, reply_input);
    }
    let send = small_button(theme, "发送", ButtonKind::Primary, Message::ReplySubmit);
    let reply_row = row![reply_input, send]
        .spacing(s2)
        .align_y(alignment::Vertical::Center)
        .width(Length::Fill)
        .height(Length::Fixed(m.reply_h));

    let children: Vec<El> = vec![
        header.into(),
        actions.into(),
        body_scroll.into(),
        reply_row.into(),
    ];

    let column = column(children)
        .spacing(s3)
        .width(Length::Fill)
        .height(Length::Fill);
    let bg = theme.c(tokens::BG_SURFACE);
    let border = theme.c(tokens::BORDER_SUBTLE);
    let width = if m.class == SizeClass::Compact {
        Length::Fill
    } else {
        Length::Fixed(m.reader_w)
    };
    container(column)
        .width(width)
        .height(Length::Fixed(m.body_h))
        .padding(s4)
        .style(move |_| surface_style(bg, Some((border, bw)), 0.0))
        .into()
}

/// “移动到”浮层：作为根 Stack 的一层，用 Float 的翻译走 iced overlay 通道（不受父容器裁剪）。
fn popover_layer(theme: &ArenaTheme, model: &Model, m: &Metrics) -> El {
    let s5 = theme.dp(tokens::SPACE_5);
    let panel = popover_panel(theme, model, 200.0);
    // 目标位置故意跨过列表/阅读器的分界，直观看到浮层画在基础内容之上。
    let target_x = (m.reader_left - 80.0).max(s5);
    let target_y = m.reader_top + m.reader_header_h + m.actions_h + s5;
    float(panel)
        .translate(move |bounds, _viewport| Vector::new(target_x - bounds.x, target_y - bounds.y))
        .into()
}

/// 主工作区的基础层（不含 palette/modal 浮层）。
fn workspace_base(theme: &ArenaTheme, model: &Model, _size: Size, m: &Metrics) -> El {
    let top = topbar(theme, model, m);
    let body: El = match m.class {
        SizeClass::Expanded => {
            let sidebar = sidebar(theme, model, m);
            let inbox = inbox_column(theme, model, m);
            let reader = reader_column(theme, model, m);
            row![sidebar, inbox, reader]
                .width(Length::Fill)
                .height(Length::Fixed(m.body_h))
                .into()
        }
        SizeClass::Medium => {
            let inbox = inbox_column(theme, model, m);
            let reader = reader_column(theme, model, m);
            row![inbox, reader]
                .width(Length::Fill)
                .height(Length::Fixed(m.body_h))
                .into()
        }
        SizeClass::Compact => reader_column(theme, model, m),
    };
    let page = column![top, body].width(Length::Fill).height(Length::Fill);
    let bg = theme.c(tokens::BG_CANVAS);
    let ink = theme.c(tokens::TEXT_PRIMARY);
    container(page)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(move |_| container::Style {
            background: Some(bg.into()),
            text_color: Some(ink),
            ..Default::default()
        })
        .into()
}

/// 命令面板层（scrim + 面板；面板用 elevation.overlay 的多层阴影）。
fn palette_layer(theme: &ArenaTheme, model: &Model, size: Size) -> El {
    let s2 = theme.dp(tokens::SPACE_2);
    let s3 = theme.dp(tokens::SPACE_3);
    let s4 = theme.dp(tokens::SPACE_4);
    let s5 = theme.dp(tokens::SPACE_5);
    let muted = theme.c(tokens::TEXT_MUTED);
    let control_lg = theme.dp(tokens::CONTROL_LG);
    let control_md = theme.dp(tokens::CONTROL_MD);
    let row_h = control_md + s2;
    let footer_h = theme.line_height(tokens::TYPE_CAPTION);
    let pad = s4;
    let width = 560.0_f32.min((size.width - 2.0 * s5).max(260.0));
    let height = 2.0 * pad + control_lg + s2 + COMMANDS.len() as f32 * row_h + s2 + footer_h;

    let search = input_el(
        theme,
        "palette-input",
        "输入命令…",
        &model.palette_query,
        Message::PaletteQuery,
        Some(Message::PaletteSubmit),
    );
    let search_box = container(search)
        .width(Length::Fill)
        .height(Length::Fixed(control_lg))
        .align_y(alignment::Vertical::Center);

    let mut rows: Vec<El> = Vec::new();
    for (index, (label, hint, _)) in COMMANDS.iter().enumerate() {
        let selected = index == model.palette_selected;
        let palette = btn(theme, ButtonKind::PaletteRow { selected });
        let content = row![
            text_with(theme, tokens::TYPE_LABEL, palette.text, *label),
            Space::new().width(Length::Fill),
            text_with(theme, tokens::TYPE_CAPTION, muted, *hint)
        ]
        .spacing(s3)
        .align_y(alignment::Vertical::Center)
        .width(Length::Fill);
        let inner = container(content)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center);
        rows.push(
            button(inner)
                .width(Length::Fill)
                .height(Length::Fixed(row_h))
                .padding([0.0, s3])
                .on_press(Message::PalettePick(index))
                .style(move |_theme, status| palette.style(status))
                .into(),
        );
    }

    let footer = text_with(
        theme,
        tokens::TYPE_CAPTION,
        muted,
        "↑↓ 选择 · Enter 执行 · Esc 关闭 · Ctrl+Z 撤销（自建）",
    );
    let content = container(
        column![search_box, column(rows).width(Length::Fill), footer]
            .spacing(s2)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(pad);

    let panel = elevation_panel(
        theme,
        tokens::ELEVATION_OVERLAY,
        theme.dp(tokens::RADIUS_6),
        width,
        height,
        content.into(),
    );
    let top = (size.height * 0.12).max(s5);
    container(panel)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(Padding {
            top,
            right: 0.0,
            bottom: 0.0,
            left: 0.0,
        })
        .align_x(alignment::Horizontal::Center)
        .into()
}

/// 删除确认模态层（scrim + 居中面板；焦点环自建）。
fn modal_layer(theme: &ArenaTheme, model: &Model, size: Size) -> El {
    let s3 = theme.dp(tokens::SPACE_3);
    let s4 = theme.dp(tokens::SPACE_4);
    let s5 = theme.dp(tokens::SPACE_5);
    let primary = theme.c(tokens::TEXT_PRIMARY);
    let secondary = theme.c(tokens::TEXT_SECONDARY);
    let width = 420.0_f32.min((size.width - 2.0 * s5).max(280.0));
    let button_h = theme.dp(tokens::CONTROL_MD) + m_ring_allowance(theme);
    let title_h = theme.line_height(tokens::TYPE_TITLE);
    let body_h = 2.0 * theme.line_height(tokens::TYPE_BODY);
    let height = 2.0 * s5 + title_h + s4 + body_h + s4 + button_h;

    let title = text_with(theme, tokens::TYPE_TITLE, primary, "删除这封邮件？");
    let body = container(text_with(
        theme,
        tokens::TYPE_BODY,
        secondary,
        "删除后无法恢复。这封邮件将从收件箱中移除，且不会进入废纸篓。",
    ))
    .width(Length::Fill)
    .height(Length::Fixed(body_h))
    .align_y(alignment::Vertical::Top);

    let mut cancel = small_button(theme, "取消", ButtonKind::Secondary, Message::CloseModal);
    if model.focus == Focus::ModalCancel {
        cancel = ring_wrap(theme, cancel);
    }
    let mut delete = small_button(theme, "删除", ButtonKind::Danger, Message::ConfirmDelete);
    if model.focus == Focus::ModalConfirm {
        delete = ring_wrap(theme, delete);
    }
    let buttons = row![Space::new().width(Length::Fill), cancel, delete]
        .spacing(s3)
        .align_y(alignment::Vertical::Center)
        .width(Length::Fill)
        .height(Length::Fixed(button_h));

    let content = container(
        column![title, body, buttons]
            .spacing(s4)
            .width(Length::Fill)
            .height(Length::Fill),
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(s5);

    let panel = elevation_panel(
        theme,
        tokens::ELEVATION_MODAL,
        theme.dp(tokens::RADIUS_6),
        width,
        height,
        content.into(),
    );
    container(panel)
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(alignment::Horizontal::Center)
        .align_y(alignment::Vertical::Center)
        .into()
}

/// 焦点环带来的高度余量（与 Metrics 中的公式保持一致）。
fn m_ring_allowance(theme: &ArenaTheme) -> f32 {
    2.0 * (theme.dp(tokens::SPACE_1) + theme.dp(tokens::BORDER_2))
}

/// 排版 / 颜色 / 抬升 / 嵌入素材页。
fn typography_scene(theme: &ArenaTheme, model: &Model, size: Size) -> El {
    let s1 = theme.dp(tokens::SPACE_1);
    let s2 = theme.dp(tokens::SPACE_2);
    let s3 = theme.dp(tokens::SPACE_3);
    let s4 = theme.dp(tokens::SPACE_4);
    let s5 = theme.dp(tokens::SPACE_5);
    let s6 = theme.dp(tokens::SPACE_6);
    let primary = theme.c(tokens::TEXT_PRIMARY);
    let secondary = theme.c(tokens::TEXT_SECONDARY);
    let muted = theme.c(tokens::TEXT_MUTED);
    let bw = theme.dp(tokens::BORDER_1);
    let radius = theme.dp(tokens::RADIUS_2);

    let mut children: Vec<El> = Vec::new();
    children.push(text_with(
        theme,
        tokens::TYPE_HEADING,
        primary,
        "理与念 · 格律 — iced 0.14 排版与主题素材",
    ));
    children.push(text_with(
        theme,
        tokens::TYPE_CAPTION,
        muted,
        format!(
            "profile = {} · 字体来自 assets/fonts（注册进 iced 全局字体系统）· type.* / font.* / elevation.* 来自真实主题快照",
            profile_label(theme.profile)
        ),
    ));

    let samples: [(Token<TextStyle>, &str, &str); 7] = [
        (
            tokens::TYPE_HEADING,
            "type.heading",
            "标题：把注意力还给阅读",
        ),
        (tokens::TYPE_TITLE, "type.title", "面板标题：统一收件箱"),
        (
            tokens::TYPE_BODY,
            "type.body",
            "正文：格律是只属于理与念的闭集 UI 基座。",
        ),
        (
            tokens::TYPE_BODYSTRONG,
            "type.bodystrong",
            "强调：未读消息 12 封",
        ),
        (tokens::TYPE_LABEL, "type.label", "标签：收件箱 · 已同步"),
        (tokens::TYPE_CAPTION, "type.caption", "说明：更新于 10:24"),
        (
            tokens::TYPE_CODE,
            "type.code",
            "fn main() { println!(`格律`); }",
        ),
    ];
    let mut type_rows: Vec<El> = Vec::new();
    for (role, key, sample) in samples {
        let sample = if role == tokens::TYPE_CODE {
            // 代码示例带中文时，arena 的按脚本选族会整段选 Noto Sans SC（失去等宽）；
            // 这里用 ASCII 示例展示打包的 JetBrains Mono。
            "cargo test --workspace --locked".to_owned()
        } else {
            sample.to_owned()
        };
        let row = row![
            container(text_with(theme, tokens::TYPE_CAPTION, muted, key))
                .width(Length::Fixed(132.0)),
            text_with(theme, role, primary, sample)
        ]
        .spacing(s4)
        .align_y(alignment::Vertical::Center)
        .width(Length::Fill);
        type_rows.push(row.into());
    }
    children.push(column(type_rows).spacing(s3).width(Length::Fill).into());
    children.push(divider(theme));

    children.push(text_with(
        theme,
        tokens::TYPE_LABEL,
        secondary,
        "长中文断行与混排（type.body，Word 换行）",
    ));
    children.push(text_with(
        theme,
        tokens::TYPE_BODY,
        primary,
        "长中文正文：格律是只属于理与念的闭集 UI 基座。token 是句柄，不是值；主题是整套已预热的快照，切换时整份替换。中文标点、英文单词、数字 1,280 dp 与全角标点混排时，基线保持一致。",
    ));
    children.push(text_with(
        theme,
        tokens::TYPE_BODY,
        primary,
        "URL 与长串：https://example.com/very/long/path/that/keeps/going/and/going —— iced 的 Text 只有 Wrapping::Word / Glyph / WordOrGlyph，没有省略号与最大行数；截断与省略号要由格律排版层自建。",
    ));
    children.push(text_with(
        theme,
        tokens::TYPE_CODE,
        secondary,
        "cargo test --workspace --locked",
    ));
    children.push(divider(theme));

    children.push(text_with(
        theme,
        tokens::TYPE_LABEL,
        secondary,
        "Emoji 与回退：UI 字体栈 vs 打包 emoji 字体（Noto Color Emoji 是 CBDT 彩色位图）",
    ));
    children.push(text_with(
        theme,
        tokens::TYPE_BODY,
        primary,
        "😀 👨‍👩‍👧‍👦 ❤️ ⚠️ ☀ 1️⃣ 🇨🇳",
    ));
    for (label, family) in [
        ("Noto Color Emoji（打包，CBDT 彩色）", "Noto Color Emoji"),
        ("Noto Emoji（打包，单色回退）", "Noto Emoji"),
        ("Segoe UI Emoji（系统，对照）", "Segoe UI Emoji"),
    ] {
        let emoji = text("😀 👨‍👩‍👧‍👦 ❤️ ⚠️ ☀")
            .font(theme.named_font(family, 400))
            .size(theme.font_size(tokens::TYPE_BODY) + 10.0)
            .line_height(LineHeight::Absolute(Pixels(
                theme.line_height(tokens::TYPE_BODY) + 10.0,
            )))
            .color(primary)
            .shaping(Shaping::Advanced);
        let row = row![
            container(text_with(theme, tokens::TYPE_CAPTION, muted, label))
                .width(Length::Fixed(250.0)),
            emoji
        ]
        .spacing(s4)
        .align_y(alignment::Vertical::Center)
        .width(Length::Fill);
        children.push(row.into());
    }
    children.push(divider(theme));

    children.push(text_with(
        theme,
        tokens::TYPE_LABEL,
        secondary,
        "嵌入的邮件正文图像（离屏 RGBA 缓冲 → image::Handle::from_rgba）",
    ));
    children.push(
        image(model.banner.clone())
            .width(Length::Fixed(360.0))
            .height(Length::Fixed(72.0))
            .content_fit(ContentFit::Fill)
            .into(),
    );

    children.push(text_with(
        theme,
        tokens::TYPE_LABEL,
        secondary,
        "elevation.* 四级（多层阴影；spread 在 iced 中被忽略）",
    ));
    let mut cards: Vec<El> = Vec::new();
    for (label, token) in [
        ("elevation.raised", tokens::ELEVATION_RAISED),
        ("elevation.overlay", tokens::ELEVATION_OVERLAY),
        ("elevation.modal", tokens::ELEVATION_MODAL),
    ] {
        let content = container(text_with(theme, tokens::TYPE_LABEL, primary, label))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(alignment::Horizontal::Center)
            .align_y(alignment::Vertical::Center);
        cards.push(elevation_panel(
            theme,
            token,
            theme.dp(tokens::RADIUS_5),
            180.0,
            84.0,
            content.into(),
        ));
    }
    let card_area: El = if size.width >= 820.0 {
        container(row(cards).spacing(s6))
            .padding(Padding {
                top: s5,
                right: s4,
                bottom: s5,
                left: s4,
            })
            .into()
    } else {
        container(column(cards).spacing(s5))
            .padding(Padding {
                top: s5,
                right: s4,
                bottom: s5,
                left: s4,
            })
            .into()
    };
    children.push(card_area);

    children.push(text_with(
        theme,
        tokens::TYPE_LABEL,
        secondary,
        "颜色角色摘录（随 profile 变化）",
    ));
    let swatches: [(&str, Color); 10] = [
        ("bg.canvas", theme.c(tokens::BG_CANVAS)),
        ("bg.surface", theme.c(tokens::BG_SURFACE)),
        ("bg.raised", theme.c(tokens::BG_RAISED)),
        ("bg.overlay", theme.c(tokens::BG_OVERLAY)),
        ("accent", theme.c(tokens::ACCENT_DEFAULT)),
        ("danger", theme.c(tokens::DANGER_DEFAULT)),
        ("text.primary", theme.c(tokens::TEXT_PRIMARY)),
        ("text.muted", theme.c(tokens::TEXT_MUTED)),
        ("border.default", theme.c(tokens::BORDER_DEFAULT)),
        ("focus.ring", theme.c(tokens::FOCUS_RING)),
    ];
    let border_subtle = theme.c(tokens::BORDER_SUBTLE);
    let mut swatch_rows: Vec<El> = Vec::new();
    for chunk in swatches.chunks(5) {
        let mut row_children: Vec<El> = Vec::new();
        for &(label, color) in chunk {
            let card = column![
                container(Space::new().width(Length::Fill).height(Length::Fixed(28.0)))
                    .width(Length::Fixed(96.0))
                    .style(move |_| surface_style(color, Some((border_subtle, bw)), radius)),
                text_with(theme, tokens::TYPE_CAPTION, muted, label)
            ]
            .spacing(s1);
            row_children.push(card.into());
        }
        swatch_rows.push(
            row(row_children)
                .spacing(s3)
                .align_y(alignment::Vertical::Center)
                .into(),
        );
    }
    children.push(column(swatch_rows).spacing(s3).width(Length::Fill).into());

    // 说明文字之后留一点底部空间。
    children.push(
        Space::new()
            .width(Length::Fill)
            .height(Length::Fixed(s2))
            .into(),
    );

    let content = column(children)
        .spacing(s4)
        .width(Length::Fill)
        .padding(Padding {
            top: 0.0,
            right: s3,
            bottom: s5,
            left: 0.0,
        });
    let pad = s6;
    let scroll = scrollable(content)
        .id(Id::from("typography-scroll"))
        .height(Length::Fixed((size.height - 2.0 * pad).max(60.0)))
        .style(scroll_style(theme));
    let bg = theme.c(tokens::BG_CANVAS);
    let ink = theme.c(tokens::TEXT_PRIMARY);
    container(scroll)
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(pad)
        .style(move |_| container::Style {
            background: Some(bg.into()),
            text_color: Some(ink),
            ..Default::default()
        })
        .into()
}

/// 顶层页面构造：基础层 + palette/modal 浮层；Typography 场景走专门素材页。
pub fn build(theme: &ArenaTheme, model: &Model, size: Size) -> El {
    if model.scene == Scene::Typography {
        return typography_scene(theme, model, size);
    }
    let m = Metrics::compute(theme, model, size);
    let mut layers: Vec<El> = Vec::new();
    layers.push(workspace_base(theme, model, size, &m));
    if model.popover_open {
        layers.push(popover_layer(theme, model, &m));
    }
    if model.palette_open {
        layers.push(scrim(theme));
        layers.push(palette_layer(theme, model, size));
    }
    if model.modal_open {
        layers.push(scrim(theme));
        layers.push(modal_layer(theme, model, size));
    }
    stack(layers)
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
}

/// 让编译期确认 ActiveField 在页面里被使用（模型字段的语义提示，不参与渲染）。
#[allow(dead_code)]
fn active_field_hint(model: &Model) -> ActiveField {
    model.active_field
}

/// 让编译期确认 needs_cjk 在页面里被使用（排版层后续按脚本分段时会用到）。
#[allow(dead_code)]
fn cjk_hint(text: &str) -> bool {
    needs_cjk(text)
}
