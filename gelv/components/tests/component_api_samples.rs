//! M5 批 1/批 2/批 3/批 4/批 4b 纯 CPU 样例：只用公开组件名字构造 `Element<M>` 并 `validate()`；覆盖展示与操作组件
//! （Text 重导出、Icon/IconName、Surface、Divider、Badge、Button、IconButton、ControlSize、IconSize）、
//! 批 2 输入组件（TextField/TextArea/Checkbox/Switch/RadioGroup 与字段框架）、批 3 组织与集合组件
//! （ListRow、Tabs/TabItem、ScrollArea/ScrollState/ScrollAxis/ScrollBarVisibility/ScrollAlign、
//! VirtualListState/VirtualItemHeight 重导出、SplitPane/SplitDirection/SplitRatio/SplitState 重导出）、
//! 批 4 浮层与反馈组件（Tooltip/Popover/Menu/MenuItem/MenuEntry/Dialog/DialogSize/Toast/ToastHost/
//! Spinner/Progress，含契约样例三删除确认框）、批 4b 输入组件 Select/SelectOption（契约样例五的设置页摘要频率形状）
//! 与错误表的作者错误。不启动 GPUI 应用、不开窗口。
#![allow(clippy::doc_markdown, clippy::too_many_lines)]

use std::panic::{AssertUnwindSafe, catch_unwind};

use gelv_components::box_model::FillWeight;
use gelv_components::{
    AccessibleName, Badge, Box, Button, Checkbox, ControlSize, CrossAxis, Dialog, DialogSize,
    DismissReason, Divider, Element, HStack, Icon, IconButton, IconName, IconSize, Image, ImageFit,
    ImageSource, ListRow, MainAxis, Menu, MenuEntry, MenuItem, OverlayAlign, OverlayPlacement,
    OverlaySide, Popover, Progress, RadioGroup, RadioGroupDirection, RadioOption, ScrollAlign,
    ScrollArea, ScrollAxis, ScrollBarVisibility, ScrollState, Select, SelectOption, SizeRule,
    Spinner, SplitDirection, SplitPane, SplitRatio, SplitState, StatusTone, Surface, Switch,
    TabItem, Tabs, Text, TextArea, TextAreaHeight, TextField, TextInputState, TextTone, Toast,
    ToastEndReason, ToastHost, ToastHostState, ToastId, Tooltip, VStack, VirtualItemHeight,
    VirtualList, VirtualListState, tokens,
};
use gelv_ui::icons::IconGlyph;
use gelv_ui::{Icon as ClosedIcon, tokens as raw_tokens};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Compose,
    Send,
    CloseNotice,
}

/// 测试来源：纯 CPU 只校验形状，不解码（字节内容无关；行为像素由真实窗口测试用 `from_decoded`）。
fn sample_source(id: &str) -> ImageSource {
    ImageSource::from_bytes(id, 1, vec![0u8; 8]).expect("合法来源 id")
}

/// 批 1 组件组合视图：Surface + 布局 + Text/Icon/Divider/Badge + Button/IconButton + Image（邮件收件人
/// 头像与附件缩略图式用法；信息性头像带 alt、附件缩略图装饰性）。
fn batch1_view(count: usize, loading: bool, disabled: bool) -> Element<Msg> {
    Surface::raised()
        .padding(tokens::SPACE_5)
        .clip(true)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(
            VStack::<Msg>::new()
                .gap(tokens::SPACE_3)
                .child(
                    HStack::<Msg>::new()
                        .gap(tokens::SPACE_2)
                        .align(CrossAxis::Center)
                        .child(
                            Image::new(sample_source("mail-avatar"), "发件人头像")
                                .fit(ImageFit::Cover)
                                .width(SizeRule::fixed(tokens::SPACE_8))
                                .height(SizeRule::fixed(tokens::SPACE_8))
                                .on_load(Msg::Compose)
                                .on_error(Msg::Send),
                        )
                        .child(Text::title("收件箱"))
                        .child(Badge::accent(format!("{count} 个未读")).dot(true))
                        .child(
                            Icon::new(Icon::Info)
                                .size(IconSize::Sm)
                                .tone(TextTone::Secondary),
                        ),
                )
                .child(Divider::horizontal().inset(tokens::SPACE_4))
                .child(
                    HStack::<Msg>::new()
                        .gap(tokens::SPACE_3)
                        .align(CrossAxis::Center)
                        .child(Text::body("来自理与念的问候").tone(TextTone::Primary))
                        .child(
                            Image::decorative(sample_source("mail-attachment-thumb"))
                                .fit(ImageFit::Contain)
                                .width(SizeRule::fixed(tokens::SPACE_9))
                                .height(SizeRule::fixed(tokens::SPACE_8)),
                        ),
                )
                .child(
                    HStack::<Msg>::new()
                        .gap(tokens::SPACE_3)
                        .align(CrossAxis::Center)
                        .child(
                            Button::primary("发送")
                                .size(ControlSize::Md)
                                .leading_icon(Icon::Check)
                                .trailing_icon(Icon::ChevronDown)
                                .loading(loading)
                                .disabled(disabled)
                                .on_press(Msg::Send),
                        )
                        .child(
                            Button::secondary("存草稿")
                                .size(ControlSize::Sm)
                                .on_press(Msg::Compose),
                        )
                        .child(
                            Button::quiet("更多")
                                .trailing_icon(Icon::MoreHorizontal)
                                .width(SizeRule::fill(FillWeight::ONE)),
                        )
                        .child(
                            IconButton::new(Icon::Close, "关闭通知")
                                .size(ControlSize::Lg)
                                .tooltip("关闭通知")
                                .on_press(Msg::CloseNotice),
                        )
                        .child(IconButton::primary(Icon::Search, "搜索").loading(loading))
                        .child(IconButton::danger(Icon::Error, "删除").disabled(disabled)),
                )
                .child(
                    Surface::flat().padding(tokens::SPACE_3).child(
                        HStack::<Msg>::new()
                            .child(Icon::new(Icon::Warning).accessible_name("警告"))
                            .child(Text::caption("仅剩 3 个名额")),
                    ),
                ),
        )
        .into()
}

#[test]
fn batch1_samples_compile_and_validate() {
    let view: Element<Msg> = batch1_view(3, false, false);
    view.validate().expect("批 1 样例必须通过静态校验");
    let loading: Element<Msg> = batch1_view(0, true, false);
    loading.validate().expect("loading 样例合法");
    let disabled: Element<Msg> = batch1_view(0, false, true);
    disabled.validate().expect("disabled 样例合法");
}

/// Image 组件：信息性/装饰性构造、全链式可调项、alt 二选一与 `AccessibleName` 规则、作为布局子项。
#[test]
fn image_component_samples_alt_rules_and_contract_shape() {
    // 信息性图像：new(source, alt) + 全部可调项（fit/radius/width/height/on_load/on_error）→ Into<Element>。
    let informational: Element<Msg> = Image::new(sample_source("avatar"), "收件人头像")
        .fit(ImageFit::Contain)
        .radius(tokens::RADIUS_FULL)
        .width(SizeRule::fixed(tokens::SPACE_8))
        .height(SizeRule::hug())
        .on_load(Msg::Compose)
        .on_error(Msg::Send)
        .into();
    informational.validate().expect("信息性 Image 样例合法");
    // 装饰性图像：decorative(source)；作为 HStack 子项（与头像并排）。
    let row: Element<Msg> = HStack::<Msg>::new()
        .child(Image::<Msg>::new(
            sample_source("avatar-2"),
            "第二位收件人头像",
        ))
        .child(Image::<Msg>::decorative(sample_source("decor")))
        .into();
    row.validate().expect("HStack 内 Image 子项合法");
    // 默认（Cover + RADIUS_3 + Hug）也合法：仅给来源与 alt。
    let defaulted: Element<()> = Image::<()>::new(sample_source("plain"), "示例图像").into();
    defaulted.validate().expect("默认 Image 合法");
    // 动态 alt：AccessibleName::new 校验；空/仅空白返回可读 UiError 而不是 panic。
    let err = AccessibleName::new("   ").expect_err("仅空白名称必须失败");
    assert_eq!(err.message(), "可访问名称不能为空或仅空白");
    let name = AccessibleName::new("动态头像名称").expect("非空名称");
    let dynamic: Element<()> = Image::<()>::new(sample_source("dynamic"), name).into();
    dynamic
        .validate()
        .expect("动态 AccessibleName 作为 alt 合法");
    // 空字面量 alt：From<&str> 在构造处 panic（消息「可访问名称不能为空或仅空白」），不会产出缺 alt 的 Image。
    for literal in ["", "   "] {
        let panic = catch_unwind(AssertUnwindSafe(|| {
            let _ = Image::<()>::new(sample_source("empty-alt"), literal);
        }));
        let payload = panic.expect_err("空/仅空白字面量 alt 必须 panic");
        let message = payload
            .downcast_ref::<String>()
            .map(String::as_str)
            .or_else(|| payload.downcast_ref::<&str>().copied())
            .unwrap_or("");
        assert!(
            message.contains("可访问名称不能为空或仅空白"),
            "panic 消息应说明可访问名称规则，实际 {message:?}"
        );
    }
    // 非法来源 id（空/仅空白）在构造处返回可读 UiError。
    let bad = ImageSource::from_bytes("   ", 1, vec![0u8; 8]).expect_err("空白来源 id 必须失败");
    assert!(bad.message().contains("ImageSource 的 id"));
}

#[test]
fn component_names_and_constants_match_contract() {
    // IconName 闭集 14 个 PascalCase 变体；Icon::Close 等关联常量是 IconName 值。
    let names: [IconName; 14] = [
        Icon::Check,
        Icon::ChevronDown,
        Icon::ChevronLeft,
        Icon::ChevronRight,
        Icon::ChevronUp,
        Icon::Close,
        Icon::Error,
        Icon::Info,
        Icon::Minus,
        Icon::MoreHorizontal,
        Icon::Plus,
        Icon::Search,
        Icon::Success,
        Icon::Warning,
    ];
    assert_eq!(names.len(), 14);
    assert_eq!(Icon::Close, ClosedIcon::Close);
    assert_eq!(Icon::MoreHorizontal, ClosedIcon::MoreHorizontal);
    assert_eq!(Icon::Close.name(), "close");
    assert_eq!(IconSize::ALL.len(), 3);
    assert_eq!(ControlSize::ALL.len(), 3);
    let _ = (IconSize::Sm, IconSize::Md, IconSize::Lg);
    let _ = (ControlSize::Sm, ControlSize::Md, ControlSize::Lg);
    assert_eq!(tokens::SPACE_4.key(), "space.4");
    assert_eq!(raw_tokens::SPACE_4.key(), "space.4");
    let _ = MainAxis::Start;
}

#[test]
fn icon_component_and_glyph_semantics() {
    // Icon 默认装饰性；accessible_name 成为信息性（IconGlyph 属性可经 crate 接口读取）。
    let decorative: Element<Msg> = Icon::new(Icon::Check).size(IconSize::Sm).into();
    decorative.validate().expect("装饰性 Icon 合法");
    let informational: Element<()> = Icon::new(Icon::Warning)
        .size(IconSize::Lg)
        .tone(TextTone::Danger)
        .accessible_name("警告")
        .into();
    informational.validate().expect("信息性 Icon 合法");
    let glyph = IconGlyph::new(ClosedIcon::Warning).decorative(false);
    let missing: Element<()> = glyph.into();
    let error = missing.validate().expect_err("信息性缺名必须报错");
    assert!(error.message().contains("accessible_name"));
}

#[test]
fn error_table_author_errors_are_readable() {
    // Button 空标签：静态校验错误（契约错误表原文）。
    let empty: Element<()> = Button::<()>::primary("").into();
    let error = empty.validate().expect_err("Button 空标签必须报错");
    assert_eq!(
        error.message(),
        "Button 标签不能为空（可访问名称来源）；无文字按钮请用 IconButton"
    );
    let whitespace: Element<()> = Button::<()>::danger("   ").into();
    assert!(whitespace.validate().is_err(), "仅空白标签同样不可发布");
    // IconButton 空名称：AccessibleName 构造期拒绝 / 字面量 panic。
    assert!(AccessibleName::new("").is_err());
    assert!(AccessibleName::new("   ").is_err());
    let err = AccessibleName::new(" ").expect_err("空白名称必须 Err");
    assert!(err.message().contains("可访问名称不能为空"));
    let panic = catch_unwind(AssertUnwindSafe(|| {
        let _ = IconButton::<()>::new(Icon::Close, "");
    }));
    assert!(panic.is_err(), "空名称字面量构造期 panic");
    // Badge 空文本：按设计由文本承担含义，空文本是静态诊断。
    let badge: Element<()> = Badge::neutral(" ").into();
    let error = badge.validate().expect_err("Badge 空文本必须报错");
    assert!(error.message().contains("Badge 文本不能为空"));
    // Surface 缺省 child 合法（空表面）；Divider 默认与装饰均合法。
    let empty_surface: Element<()> = Surface::flat().into();
    empty_surface.validate().expect("空表面合法");
    let divider: Element<()> = Divider::horizontal().into();
    divider.validate().expect("分隔线合法");
    let decorative: Element<()> = Divider::vertical().decorative(true).into();
    decorative.validate().expect("装饰分隔线合法");
    // 布局/文本重导出是同一类型（页面经 gelv_components 使用）。
    let _: Element<()> = Box::new().background(tokens::BG_SURFACE).into();
    let _: Element<()> = Text::body("同一类型").into();
    // 只有测试用的窄约束：FillWeight 来自公开 box_model 模块（M5 页面写 SizeRule::fill 时同源）。
    let _ = SizeRule::fill(FillWeight::ONE);
}

// ===== 批 2 输入组件样例（不含 Select）=====

#[derive(Clone, Debug, PartialEq, Eq)]
enum Batch2Msg {
    Draft,
    Send,
    Submit,
    Check(bool),
    Switch(bool),
    Radio(u8),
    Focus,
    Blur,
}

/// 批 2 字段样例状态：单行字段各有独立句柄（同一句柄不能绑定两个已挂载控件）。
struct Batch2State {
    to: TextInputState,
    subject: TextInputState,
    body: TextInputState,
}

impl Batch2State {
    fn new() -> Self {
        Self {
            to: TextInputState::single_line(),
            subject: TextInputState::single_line(),
            body: TextInputState::multiline(),
        }
    }
}

/// 写邮件表单 + 设置项：TextField（描述/错误/图标/清除/必填/只读/禁用/尺寸/隐藏标签）、
/// TextArea（行数/自动增高/只读）、Checkbox（选中/混合/无效）、Switch、RadioGroup（纵/横、禁用项/选项、
/// 描述/错误/必填、受控值与回调）。
fn batch2_view(state: &Batch2State, checked: bool, radio: Option<u8>) -> Element<Batch2Msg> {
    Surface::flat()
        .padding(tokens::SPACE_4)
        .child(
            VStack::<Batch2Msg>::new()
                .gap(tokens::SPACE_4)
                .width(SizeRule::fill(FillWeight::ONE))
                .child(
                    TextField::new("收件人", state.to.clone())
                        .description("多个地址用逗号分隔")
                        .error(None::<String>)
                        .placeholder("name@example.com")
                        .required(true)
                        .read_only(false)
                        .disabled(false)
                        .size(ControlSize::Md)
                        .show_label(true)
                        .leading_icon(Icon::Search)
                        .trailing_icon(Icon::Close)
                        .clearable(true)
                        .on_change(Batch2Msg::Draft)
                        .on_submit(Batch2Msg::Send)
                        .on_focus(Batch2Msg::Focus)
                        .on_blur(Batch2Msg::Blur),
                )
                .child(
                    TextField::new("主题", state.subject.clone())
                        .error(Some("主题不能为空".to_owned()))
                        .size(ControlSize::Lg)
                        .show_label(false),
                )
                .child(
                    TextArea::new("正文", state.body.clone())
                        .description("支持多段文本")
                        .height(TextAreaHeight::auto_grow(6, 14))
                        .required(true)
                        .placeholder("写点什么")
                        .size(ControlSize::Md)
                        .on_change(Batch2Msg::Draft)
                        .on_submit(Batch2Msg::Submit)
                        .on_focus(Batch2Msg::Focus)
                        .on_blur(Batch2Msg::Blur),
                )
                .child(
                    TextArea::new("备注", state.body.clone())
                        .height(TextAreaHeight::rows(2))
                        .read_only(true)
                        .show_label(false),
                )
                .child(
                    Checkbox::new("接收通知")
                        .checked(checked)
                        .indeterminate(false)
                        .disabled(false)
                        .invalid(false)
                        .size(ControlSize::Md)
                        .on_change(Batch2Msg::Check),
                )
                .child(
                    Checkbox::new("部分选中")
                        .checked(false)
                        .indeterminate(true)
                        .invalid(true)
                        .size(ControlSize::Lg),
                )
                .child(
                    Switch::new("自动保存")
                        .checked(checked)
                        .disabled(false)
                        .invalid(false)
                        .size(ControlSize::Sm)
                        .on_change(Batch2Msg::Switch),
                )
                .child(
                    RadioGroup::new(
                        "摘要频率",
                        radio,
                        [
                            RadioOption::new(0_u8, "每天"),
                            RadioOption::new(1_u8, "每周"),
                            RadioOption::new(2_u8, "关闭").disabled(true),
                        ],
                    )
                    .description("选择摘要发送频率")
                    .error(None::<String>)
                    .required(true)
                    .disabled(false)
                    .direction(RadioGroupDirection::Horizontal)
                    .size(ControlSize::Lg)
                    .on_change(Batch2Msg::Radio),
                )
                .child(
                    RadioGroup::new(
                        "排序",
                        Some(1_u8),
                        [
                            RadioOption::new(1_u8, "升序"),
                            RadioOption::new(2_u8, "降序"),
                        ],
                    )
                    .error(Some("请重新选择".to_owned()))
                    .direction(RadioGroupDirection::Vertical)
                    .on_change(Batch2Msg::Radio),
                ),
        )
        .into()
}

#[test]
fn batch2_samples_compile_and_validate() {
    let state = Batch2State::new();
    state.to.set_text("a@example.com");
    state.body.set_text("第一行\n\n第二行");
    let view: Element<Batch2Msg> = batch2_view(&state, false, None);
    view.validate()
        .expect("批 2 样例（无选中/未勾选）必须通过静态校验");
    let view: Element<Batch2Msg> = batch2_view(&state, true, Some(1));
    view.validate()
        .expect("批 2 样例（选中/勾选/混合/无效/错误）必须通过静态校验");
}

/// 校验批 2 组件作者错误并返回可读诊断文本（组件只实现 Into<Element<M>>，不是 From）。
fn batch2_error<T: Into<Element<()>>>(value: T) -> String {
    value
        .into()
        .validate()
        .expect_err("作者错误必须失败")
        .message()
        .to_owned()
}

#[test]
fn batch2_error_table_author_errors_are_readable() {
    // 字段标签：空/仅空白是静态校验错误（契约错误表原文；TextArea 沿用同一格式）。
    assert_eq!(
        batch2_error(TextField::<()>::new("", TextInputState::single_line())),
        "TextField 缺少标签（可访问名称来源）"
    );
    assert_eq!(
        batch2_error(TextField::<()>::new("   ", TextInputState::single_line())),
        "TextField 缺少标签（可访问名称来源）"
    );
    assert_eq!(
        batch2_error(TextArea::<()>::new("", TextInputState::multiline())),
        "TextArea 缺少标签（可访问名称来源）"
    );
    // 句柄形状不匹配：TextField 需单行，TextArea 需多行（契约错误表原文/同格式诊断）。
    assert_eq!(
        batch2_error(TextField::<()>::new(
            "单行字段",
            TextInputState::multiline()
        )),
        "TextField 需要 TextInputState::single_line()，收到多行状态"
    );
    assert_eq!(
        batch2_error(TextArea::<()>::new(
            "多行字段",
            TextInputState::single_line()
        )),
        "TextArea 需要 TextInputState::multiline()，收到单行状态"
    );
    // Checkbox/Switch 标签：可见文本与可访问名称来源；空/仅空白静态诊断。
    assert_eq!(
        batch2_error(Checkbox::<()>::new(" ")),
        "Checkbox 缺少标签（可访问名称来源）"
    );
    assert_eq!(
        batch2_error(Switch::<()>::new("")),
        "Switch 缺少标签（可访问名称来源）"
    );
    // RadioGroup：空标签、缺选项、空选项标签、重复值（V 只有 Clone+PartialEq，重复诊断用序号而非 Debug）。
    assert_eq!(
        batch2_error(RadioGroup::<u8, ()>::new(
            "",
            None,
            [RadioOption::new(1_u8, "一")]
        )),
        "RadioGroup 缺少标签（可访问名称来源）"
    );
    assert_eq!(
        batch2_error(RadioGroup::<u8, ()>::new(
            "组",
            None::<u8>,
            Vec::<RadioOption<u8>>::new()
        )),
        "RadioGroup 缺少选项"
    );
    assert_eq!(
        batch2_error(RadioGroup::<u8, ()>::new(
            "组",
            None::<u8>,
            [RadioOption::new(1_u8, " ")]
        )),
        "RadioGroup 选项标签不能为空（可访问名称来源）"
    );
    assert_eq!(
        batch2_error(RadioGroup::<u8, ()>::new(
            "组",
            None::<u8>,
            [
                RadioOption::new(1_u8, "甲"),
                RadioOption::new(2_u8, "乙"),
                RadioOption::new(1_u8, "丙"),
            ]
        )),
        "RadioGroup 选项值重复：第 1 项与第 3 项"
    );
    // 空/空白 error 视为无错误；缺省 on_change 与禁用/只读组合仍合法。
    let state = Batch2State::new();
    let empty_error: Element<()> = TextField::new("空白错误", TextInputState::single_line())
        .error(Some("   ".to_owned()))
        .disabled(true)
        .into();
    empty_error.validate().expect("空白 error 视为无错误");
    let radio_disabled: Element<()> = RadioGroup::new(
        "禁用组",
        None::<u8>,
        [RadioOption::new(1_u8, "一"), RadioOption::new(2_u8, "二")],
    )
    .disabled(true)
    .error(Some("禁用时不显示".to_owned()))
    .into();
    radio_disabled.validate().expect("禁用组件状态合法");
    let text_area: Element<()> = TextArea::new("默认", state.body.clone()).into();
    text_area.validate().expect("TextArea 默认合法");
}

/// 批 3 标签 key：与页面 `Msg` 分开的组件键枚举。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Pane {
    List,
    Detail,
    Activity,
}

/// 批 3 组织与集合样例：ListRow 全槽位 + on_press、Tabs/TabItem/panel、重导出的 ScrollArea 与 SplitPane。
fn batch3_view(selected: Pane, disabled: bool) -> Element<Msg> {
    let rows = VStack::<Msg>::new()
        .gap(tokens::SPACE_1)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(
            ListRow::new("季度总结")
                .leading(Icon::new(Icon::Info).tone(TextTone::Secondary))
                .description("摘要文本")
                .meta("10:30")
                .trailing(IconButton::new(Icon::MoreHorizontal, "更多操作").on_press(Msg::Compose))
                .selected(true)
                .disabled(disabled)
                .fixed_height(tokens::SPACE_9)
                .on_press(Msg::Send),
        )
        .child(
            ListRow::new("无动作静态行")
                .description("仅展示，不显示可按压反馈")
                .leading(Icon::new(Icon::Check))
                .selected(false),
        )
        .child(
            ListRow::new("带元信息的静态行")
                .meta("昨天")
                .description("长文本会在单行省略")
                .fixed_height(tokens::SPACE_8),
        );
    let tabs = Tabs::new(
        selected,
        vec![
            TabItem::new(Pane::List, "邮件")
                .icon(Icon::Info)
                .panel(Text::body("邮件列表面板")),
            TabItem::new(Pane::Detail, "阅读").panel(Text::body("阅读面板")),
            TabItem::new(Pane::Activity, "活动")
                .icon(Icon::Warning)
                .disabled(true)
                .panel(Text::body("活动面板")),
        ],
    )
    .label("工作区视图")
    .size(ControlSize::Md)
    .width(SizeRule::fill(FillWeight::ONE))
    .height(SizeRule::fixed(tokens::SPACE_10))
    .on_change(|_pane| Msg::Compose);
    let scroll = ScrollArea::new(ScrollState::new())
        .axis(ScrollAxis::Vertical)
        .scrollbar(ScrollBarVisibility::Auto)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .on_scroll(Msg::Send)
        .child(rows);
    let split = SplitPane::new(
        SplitDirection::Horizontal,
        SplitState::new(SplitRatio::HALF),
    )
    .first(scroll)
    .second(tabs)
    .draggable(true)
    .on_resize(Msg::Compose)
    .on_reset(Msg::Send);
    VStack::<Msg>::new()
        .gap(tokens::SPACE_3)
        .width(SizeRule::fill(FillWeight::ONE))
        .child(split)
        .into()
}

#[test]
fn batch3_samples_compile_and_validate() {
    for selected in [Pane::List, Pane::Detail, Pane::Activity] {
        let view: Element<Msg> = batch3_view(selected, false);
        view.validate().expect("批 3 样例必须通过静态校验");
        let disabled: Element<Msg> = batch3_view(selected, true);
        disabled.validate().expect("disabled 行合法");
    }
    // 重导出的是 gelv_ui 同一批类型：与 gelv_ui 路径可互相赋值（同一类型，不是第二套壳）。
    let state: ScrollState = gelv_ui::ScrollState::new();
    let scroll: ScrollArea<Msg> = ScrollArea::new(state.clone());
    let _: gelv_ui::ScrollArea<Msg> = scroll;
    let _: ScrollAxis = gelv_ui::ScrollAxis::Vertical;
    let _: ScrollBarVisibility = gelv_ui::ScrollBarVisibility::Auto;
    let _: ScrollAlign = gelv_ui::ScrollAlign::Start;
    let split_state: SplitState = gelv_ui::SplitState::new(SplitRatio::HALF);
    let split: SplitPane<Msg> = SplitPane::new(SplitDirection::Horizontal, split_state);
    let _: gelv_ui::SplitPane<Msg> = split;
    let _: SplitDirection = gelv_ui::SplitDirection::Horizontal;
    let _: SplitRatio = gelv_ui::SplitRatio::HALF;
    let list: VirtualListState<u32> = VirtualListState::new();
    let _: gelv_ui::VirtualListState<u32> = list.clone();
    let height: VirtualItemHeight = VirtualItemHeight::fixed(tokens::SPACE_9);
    let _: gelv_ui::VirtualItemHeight = height;
    // 虚拟列表状态与 ScrollArea 共用同一份 ScrollState。
    let shared: ScrollArea<Msg> = ScrollArea::new(list.scroll_state());
    let _: Element<Msg> = shared.child(Text::body("共用滚动状态的内容")).into();
}

#[test]
fn batch3_error_table_and_boundaries_are_readable() {
    // ListRow 空标题：静态校验错误（可访问名称来源）。
    let empty_row: Element<()> = ListRow::<()>::new("  ").into();
    let error = empty_row.validate().expect_err("ListRow 空标题必须报错");
    assert_eq!(error.message(), "ListRow 标题不能为空（可访问名称来源）");
    // 空标题即使带 on_press/槽位仍是同一诊断。
    let empty_interactive: Element<()> = ListRow::<()>::new("")
        .leading(Icon::new(Icon::Close))
        .on_press(())
        .into();
    assert_eq!(
        empty_interactive
            .validate()
            .expect_err("空标题仍报错")
            .message(),
        "ListRow 标题不能为空（可访问名称来源）"
    );
    // TabItem 空 label（即使该标签未选中也校验）。
    let empty_label: Element<()> = Tabs::new(
        0_u8,
        [
            TabItem::new(0_u8, "有效").panel(Text::body("面板")),
            TabItem::new(1_u8, "   ").panel(Text::body("未选面板")),
        ],
    )
    .into();
    assert_eq!(
        empty_label
            .validate()
            .expect_err("空 label 必须报错")
            .message(),
        "TabItem 标签不能为空（可访问名称来源）"
    );
    // 空 tabs。
    let empty_tabs: Element<()> = Tabs::<u8, ()>::new(0, Vec::<TabItem<u8, ()>>::new()).into();
    assert_eq!(
        empty_tabs
            .validate()
            .expect_err("空 tabs 必须报错")
            .message(),
        "Tabs 至少需要一个标签"
    );
    // 重复 key。
    let duplicate: Element<()> = Tabs::new(
        1_u8,
        [
            TabItem::new(1_u8, "甲").panel(Text::body("a")),
            TabItem::new(2_u8, "乙").panel(Text::body("b")),
            TabItem::new(1_u8, "丙").panel(Text::body("c")),
        ],
    )
    .into();
    assert_eq!(
        duplicate
            .validate()
            .expect_err("重复 key 必须报错")
            .message(),
        "Tabs 标签 key 重复"
    );
    // selected key 不在标签集合。
    let missing: Element<()> =
        Tabs::new(9_u8, [TabItem::new(1_u8, "甲").panel(Text::body("a"))]).into();
    assert_eq!(
        missing
            .validate()
            .expect_err("selected 不在集合必须报错")
            .message(),
        "Tabs 选中 key 不在标签集合"
    );
    // 选中标签缺少面板：静态错误；未选标签缺面板不影响（该面板不挂载）。
    let no_panel: Element<()> = Tabs::new(1_u8, [TabItem::new(1_u8, "甲")]).into();
    assert_eq!(
        no_panel
            .validate()
            .expect_err("选中标签缺面板必须报错")
            .message(),
        "Tabs 选中标签缺少面板"
    );
    let unselected_no_panel: Element<()> = Tabs::new(
        1_u8,
        [
            TabItem::new(1_u8, "甲").panel(Text::body("a")),
            TabItem::new(2_u8, "乙"),
        ],
    )
    .into();
    unselected_no_panel
        .validate()
        .expect("只有选中标签的面板必需；未选标签可缺面板");
    // 合法边界：无 on_press 静态行、单行省略字段、禁用标签、无 on_change 的 Tabs 都可发布。
    let static_row: Element<()> = ListRow::new("静态行")
        .description("很长的摘要")
        .meta("12:00")
        .selected(true)
        .disabled(true)
        .fixed_height(tokens::SPACE_8)
        .into();
    static_row.validate().expect("静态行合法");
    let tabs_no_callback: Element<()> = Tabs::new(
        0_u8,
        [
            TabItem::new(0_u8, "甲")
                .icon(Icon::Check)
                .panel(Text::body("a")),
            TabItem::new(1_u8, "乙")
                .disabled(true)
                .panel(Text::body("b")),
        ],
    )
    .into();
    tabs_no_callback
        .validate()
        .expect("无 on_change / 禁用标签合法");
    // 布局重导出仍是同一类型：VStack/HStack/Box/Text 可用于组合批 3 组件。
    let nested: Element<()> = VStack::<()>::new()
        .child(ListRow::new("行").on_press(()))
        .child(
            Tabs::new(
                0_u8,
                [TabItem::new(0_u8, "页").panel(HStack::<()>::new().child(Text::body("内容")))],
            )
            .on_change(|_key| ()),
        )
        .into();
    nested.validate().expect("组合样例合法");
}

/// 批 4 消息：浮层关闭协议、菜单选中、Toast 结束与样例按钮。
#[derive(Clone, Debug, PartialEq, Eq)]
enum Batch4Msg {
    Pressed,
    PopoverOpen(bool),
    PopoverDismiss(DismissReason),
    MenuOpen(bool),
    MenuDismiss(DismissReason),
    MenuSelected(u8),
    DialogOpen(bool),
    DismissDelete(DismissReason),
    CancelDelete,
    ConfirmDelete,
    ToastRemoved(ToastId, ToastEndReason),
}

/// 批 4 样例三：删除确认框（Dialog + `DialogSize::Sm` + body + 危险按钮 actions + 关闭协议）。
fn batch4_delete_confirm(confirm_open: bool, deleting: bool) -> Element<Batch4Msg> {
    Dialog::new("删除这封邮件？")
        .open(confirm_open)
        .size(DialogSize::Sm)
        .dismiss_on_outside_press(false)
        .body(Text::body("删除后无法恢复。"))
        .actions([
            Button::secondary("取消").on_press(Batch4Msg::CancelDelete),
            Button::danger("删除")
                .loading(deleting)
                .disabled(deleting)
                .on_press(Batch4Msg::ConfirmDelete),
        ])
        .on_open_change(Batch4Msg::DialogOpen)
        .on_dismiss(Batch4Msg::DismissDelete)
        .into()
}

/// 批 4 组合视图：Tooltip/Popover/Menu/Dialog/ToastHost/Spinner/Progress 各一个实例。
fn batch4_view(toasts: &ToastHostState<Batch4Msg>, layers_open: bool) -> Element<Batch4Msg> {
    let tooltip = Tooltip::new(
        Button::primary("保存").on_press(Batch4Msg::Pressed),
        "保存草稿",
    );
    let popover = Popover::new(Button::secondary("筛选").on_press(Batch4Msg::PopoverOpen(true)))
        .open(layers_open)
        .content(
            Surface::flat()
                .padding(tokens::SPACE_3)
                .child(Text::body("按发件人筛选")),
        )
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::Start,
        ))
        .dismiss_on_outside_press(true)
        .focus_content(false)
        .on_open_change(Batch4Msg::PopoverOpen)
        .on_dismiss(Batch4Msg::PopoverDismiss);
    let menu = Menu::<u8, Batch4Msg>::new(Button::secondary("操作").on_press(Batch4Msg::Pressed))
        .open(false)
        .items([
            MenuEntry::item(
                MenuItem::new(1_u8, "重命名")
                    .icon(Icon::Check)
                    .shortcut("F2"),
            ),
            MenuEntry::from(MenuItem::new(2_u8, "删除").disabled(true)),
            MenuEntry::separator(),
            MenuEntry::item(MenuItem::new(3_u8, "复制")),
        ])
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::End,
        ))
        .on_select(Batch4Msg::MenuSelected)
        .on_open_change(Batch4Msg::MenuOpen)
        .on_dismiss(Batch4Msg::MenuDismiss);
    let toast_host = ToastHost::new(toasts.clone()).on_remove(Batch4Msg::ToastRemoved);
    let spinner = Spinner::new("加载中")
        .size(ControlSize::Sm)
        .tone(StatusTone::Neutral);
    let progress = Progress::new("上传进度")
        .value(0.5)
        .label("正在上传")
        .size(ControlSize::Md)
        .tone(StatusTone::Success);

    VStack::<Batch4Msg>::new()
        .gap(tokens::SPACE_3)
        .child(tooltip)
        .child(popover)
        .child(menu)
        .child(batch4_delete_confirm(layers_open, false))
        .child(toast_host)
        .child(spinner)
        .child(progress)
        .into()
}

#[test]
fn batch4_samples_compile_and_validate() {
    let toasts = ToastHostState::<Batch4Msg>::new();
    let closed: Element<Batch4Msg> = batch4_view(&toasts, false);
    closed
        .validate()
        .expect("批 4 样例（关闭态）必须通过静态校验");
    let open: Element<Batch4Msg> = batch4_view(&toasts, true);
    open.validate()
        .expect("批 4 样例（打开态）必须通过静态校验");
    let confirm: Element<Batch4Msg> = batch4_delete_confirm(true, false);
    confirm
        .validate()
        .expect("样例三删除确认框必须通过组件校验");
    let deleting: Element<Batch4Msg> = batch4_delete_confirm(true, true);
    deleting
        .validate()
        .expect("样例三加载态（按钮 loading+disabled）合法");

    // Dialog 全部尺寸档 + 描述 + 关闭按钮 + 动作 + 两种关闭协议都合法。
    for size in [DialogSize::Sm, DialogSize::Md, DialogSize::Lg] {
        let dialog: Element<()> = Dialog::new("标题")
            .open(true)
            .size(size)
            .description("说明文本")
            .body(Text::body("内容"))
            .actions([Button::primary("确定").on_press(())])
            .show_close_button(true)
            .dismiss_on_escape(true)
            .dismiss_on_outside_press(false)
            .on_open_change(|_| ())
            .on_dismiss(|_| ())
            .into();
        dialog.validate().expect("Dialog 全属性合法");
    }
    // Popover 全属性（含无 on_dismiss 的 on_open_change(false) 协议）合法。
    let popover: Element<()> = Popover::new(Button::primary("触发").on_press(()))
        .open(true)
        .content(
            Surface::flat()
                .padding(tokens::SPACE_2)
                .child(Text::body("内容")),
        )
        .placement(OverlayPlacement::new(
            OverlaySide::Right,
            OverlayAlign::Center,
        ))
        .dismiss_on_outside_press(false)
        .focus_content(true)
        .on_open_change(|_| ())
        .into();
    popover.validate().expect("Popover 全属性合法");
    // Menu：分隔线、禁用、图标、快捷键提示、选中/关闭回调；打开态静态合法。
    let menu: Element<()> = Menu::<u8, ()>::new(Button::primary("菜单").on_press(()))
        .open(true)
        .items([
            MenuEntry::item(MenuItem::new(1_u8, "一").shortcut("Ctrl+1")),
            MenuEntry::separator(),
            MenuEntry::item(MenuItem::new(2_u8, "二").disabled(true)),
        ])
        .placement(OverlayPlacement::new(OverlaySide::Top, OverlayAlign::End))
        .on_select(|_| ())
        .on_open_change(|_| ())
        .on_dismiss(|_| ())
        .into();
    menu.validate().expect("Menu 全属性合法");
    // Toast 四种语气、动作与关闭；动作后设覆盖先设；validate() 通过。
    for toast in [
        Toast::<()>::info("已保存"),
        Toast::success("成功").action("撤销", ()).dismissible(true),
        Toast::warning("注意")
            .action("旧动作", ())
            .action("新动作", ()),
        Toast::danger("失败").dismissible(true),
    ] {
        toast.validate().expect("合法 Toast 必须通过 validate()");
    }
    // ToastHost：带/不带 on_remove 均合法。
    let host: Element<()> = ToastHost::new(ToastHostState::<()>::new())
        .on_remove(|_, _| ())
        .into();
    host.validate().expect("ToastHost 合法");
    let host_no_callback: Element<()> = ToastHost::new(ToastHostState::<()>::new()).into();
    host_no_callback.validate().expect("无回调 ToastHost 合法");
    // Spinner：尺寸/语气组合合法。
    for size in [ControlSize::Sm, ControlSize::Md, ControlSize::Lg] {
        for tone in [
            StatusTone::Neutral,
            StatusTone::Accent,
            StatusTone::Success,
            StatusTone::Warning,
            StatusTone::Danger,
        ] {
            let spinner: Element<()> = Spinner::new("加载中").size(size).tone(tone).into();
            spinner.validate().expect("Spinner 全属性合法");
        }
    }
    // Progress：0/0.5/1、NaN、越界、不定、标签与尺寸/语气组合合法。
    for value in [0.0_f64, 0.5, 1.0, f64::NAN, 2.0, -1.0] {
        let progress: Element<()> = Progress::new("进度")
            .value(value)
            .label("正在处理")
            .size(ControlSize::Lg)
            .tone(StatusTone::Danger)
            .into();
        progress.validate().expect("Progress 确定模式合法");
    }
    let indeterminate: Element<()> = Progress::new("同步中")
        .indeterminate(true)
        .size(ControlSize::Sm)
        .tone(StatusTone::Warning)
        .into();
    indeterminate.validate().expect("Progress 不定模式合法");
}

/// 校验批 4 组件作者错误并返回可读诊断文本（组件只实现 Into<Element<M>>，不是 From）。
fn batch4_error<T: Into<Element<()>>>(value: T) -> String {
    value
        .into()
        .validate()
        .expect_err("作者错误必须失败")
        .message()
        .to_owned()
}

#[test]
fn batch4_error_table_author_errors_are_readable() {
    // Tooltip：空/仅空白文本是静态诊断（原语错误表原文）。
    assert_eq!(
        batch4_error(Tooltip::<()>::new(
            Button::primary("触发").on_press(()),
            "   "
        )),
        "Tooltip 提示文本不能为空"
    );
    // Popover：缺 content 是静态诊断（契约错误表原文）。
    assert_eq!(
        batch4_error(Popover::<()>::new(Button::primary("触发").on_press(()))),
        "Popover 缺少内容"
    );
    // Menu：无菜单项 / 只有分隔线 / 空标签 / 空字符串 key（&'static str 与 String）/ 重复 key。
    assert_eq!(
        batch4_error(Menu::<u8, ()>::new(Button::primary("菜单").on_press(()))),
        "Menu 缺少菜单项"
    );
    assert_eq!(
        batch4_error(
            Menu::<u8, ()>::new(Button::primary("菜单").on_press(()))
                .items([MenuEntry::separator()])
        ),
        "Menu 缺少菜单项"
    );
    assert_eq!(
        batch4_error(
            Menu::<u8, ()>::new(Button::primary("菜单").on_press(()))
                .items([MenuEntry::item(MenuItem::new(1_u8, "  "))])
        ),
        "MenuItem 缺少标签（可访问名称来源）"
    );
    assert_eq!(
        batch4_error(
            Menu::<&'static str, ()>::new(Button::primary("菜单").on_press(()))
                .items([MenuEntry::item(MenuItem::new("", "复制"))])
        ),
        "Menu 菜单项 key 不能为空"
    );
    assert_eq!(
        batch4_error(
            Menu::<String, ()>::new(Button::primary("菜单").on_press(()))
                .items([MenuEntry::item(MenuItem::new(String::new(), "复制"))])
        ),
        "Menu 菜单项 key 不能为空"
    );
    assert_eq!(
        batch4_error(
            Menu::<u8, ()>::new(Button::primary("菜单").on_press(())).items([
                MenuEntry::item(MenuItem::new(1_u8, "甲")),
                MenuEntry::separator(),
                MenuEntry::item(MenuItem::new(1_u8, "乙")),
            ])
        ),
        "Menu 菜单项 key 重复：第 1 项与第 2 项"
    );
    // Dialog：空/仅空白标题是静态诊断（契约错误表原文）。
    assert_eq!(
        batch4_error(Dialog::<()>::new("")),
        "Dialog 标题不能为空（可访问名称来源）"
    );
    assert_eq!(
        batch4_error(Dialog::<()>::new("   ")),
        "Dialog 标题不能为空（可访问名称来源）"
    );
    // Toast：空/仅空白消息与空动作标签通过 validate() 返回可读诊断。
    assert_eq!(
        Toast::<()>::info("")
            .validate()
            .expect_err("空消息必须失败")
            .message(),
        "Toast 消息不能为空"
    );
    assert_eq!(
        Toast::<()>::danger("  ")
            .validate()
            .expect_err("空白消息必须失败")
            .message(),
        "Toast 消息不能为空"
    );
    assert_eq!(
        Toast::<()>::success("已保存")
            .action("   ", ())
            .validate()
            .expect_err("空动作标签必须失败")
            .message(),
        "Toast 动作标签不能为空（可访问名称来源）"
    );
    // Spinner/Progress：名称必填 AccessibleName（空/仅空白构造期 panic，同批 1 IconButton 规则）。
    let spinner_panic = catch_unwind(AssertUnwindSafe(|| {
        let _ = Spinner::new("   ");
    }));
    assert!(
        spinner_panic.is_err(),
        "Spinner 空名称必须在构造期 panic（AccessibleName::from）"
    );
    let progress_panic = catch_unwind(AssertUnwindSafe(|| {
        let _ = Progress::new("");
    }));
    assert!(
        progress_panic.is_err(),
        "Progress 空名称必须在构造期 panic（AccessibleName::from）"
    );
    // Popover/Dialog 合法回调组合不报错。
    let popover: Element<()> = Popover::new(Button::primary("触发").on_press(()))
        .content(Text::body("内容"))
        .into();
    popover.validate().expect("Popover 带内容合法");
    let dialog: Element<()> = Dialog::new("确认").open(true).into();
    dialog.validate().expect("Dialog 最小合法");
}

/// 批 4b 摘要频率枚举（Select 的示例值类型；V: Clone + PartialEq + 'static，不需要 Debug）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Digest {
    Immediately,
    Daily,
    Weekly,
}

/// 批 4b 消息：Select 值变化与打开请求（契约样例五的形状）。
#[derive(Clone, Debug, PartialEq, Eq)]
enum SelectMsg {
    DigestChanged(Digest),
    DigestOpenChanged(bool),
}

/// 契约样例五（Select 部分）：设置页摘要频率；value 与 open 都是父层属性。
fn batch4b_select_sample(open: bool, disabled: bool, digest: Option<Digest>) -> Element<SelectMsg> {
    Select::new(
        "摘要频率",
        digest,
        [
            SelectOption::new(Digest::Immediately, "立即发送"),
            SelectOption::new(Digest::Daily, "每日汇总"),
            SelectOption::new(Digest::Weekly, "每周汇总").disabled(true),
        ],
    )
    .placeholder("请选择摘要频率")
    .description("选择摘要的发送节奏")
    .required(true)
    .size(ControlSize::Md)
    .show_label(true)
    .open(open)
    .disabled(disabled)
    .on_change(SelectMsg::DigestChanged)
    .on_open_change(SelectMsg::DigestOpenChanged)
    .into()
}

#[test]
fn batch4b_select_samples_compile_and_validate() {
    let closed: Element<SelectMsg> = batch4b_select_sample(false, false, Some(Digest::Daily));
    closed
        .validate()
        .expect("Select 样例（关闭/已选）必须通过静态校验");
    let open: Element<SelectMsg> = batch4b_select_sample(true, false, Some(Digest::Weekly));
    open.validate()
        .expect("Select 样例（打开/当前值禁用仍合法）必须通过静态校验");
    let none: Element<SelectMsg> = batch4b_select_sample(false, false, None);
    none.validate()
        .expect("Select 样例（value=None）必须通过静态校验");
    let disabled: Element<SelectMsg> = batch4b_select_sample(false, true, Some(Digest::Daily));
    disabled
        .validate()
        .expect("Select 禁用样例必须通过静态校验");
    // 全属性矩阵：全部尺寸/值是否在选项/只读/错误/隐藏标签。
    for size in ControlSize::ALL {
        for (value, error, read_only, show_label) in [
            (Some(1_u8), None, false, true),
            (Some(99_u8), Some("请选择有效频率".to_owned()), false, false),
            (None, None, true, true),
        ] {
            let view: Element<()> = Select::new(
                "频率",
                value,
                [
                    SelectOption::new(1_u8, "每天"),
                    SelectOption::new(2_u8, "每周").disabled(true),
                ],
            )
            .placeholder("请选择")
            .description("说明")
            .error(error)
            .required(true)
            .read_only(read_only)
            .disabled(false)
            .size(size)
            .show_label(show_label)
            .open(false)
            .on_change(|_| ())
            .on_open_change(|_| ())
            .into();
            view.validate().expect("Select 全属性合法");
        }
    }
    // 当前值不在选项中：显示 placeholder 而不是报错。
    let not_found: Element<()> =
        Select::new("频率", Some(3_u8), [SelectOption::new(1_u8, "每天")]).into();
    not_found.validate().expect("value 不在选项集合时仍合法");
}

/// 校验批 4b 组件作者错误并返回可读诊断文本。
fn select_error<T: Into<Element<()>>>(value: T) -> String {
    value
        .into()
        .validate()
        .expect_err("作者错误必须失败")
        .message()
        .to_owned()
}

#[test]
fn batch4b_select_error_table_is_readable() {
    // 空/空白字段标签。
    assert_eq!(
        select_error(Select::<u8, ()>::new(
            "",
            None,
            [SelectOption::new(1_u8, "每天")]
        )),
        "Select 缺少标签（可访问名称来源）"
    );
    assert_eq!(
        select_error(Select::<u8, ()>::new(
            "   ",
            None,
            [SelectOption::new(1_u8, "每天")]
        )),
        "Select 缺少标签（可访问名称来源）"
    );
    // 空选项集。
    assert_eq!(
        select_error(Select::<u8, ()>::new(
            "频率",
            None,
            Vec::<SelectOption<u8>>::new()
        )),
        "Select 缺少选项"
    );
    // 空/空白选项标签。
    assert_eq!(
        select_error(Select::<u8, ()>::new(
            "频率",
            None,
            [
                SelectOption::new(1_u8, "每天"),
                SelectOption::new(2_u8, "  "),
            ]
        )),
        "Select 选项标签不能为空（可访问名称来源）"
    );
    // 重复值（V 无 Debug 约束：用序号定位，与 RadioGroup 同口径）。
    assert_eq!(
        select_error(Select::<u8, ()>::new(
            "频率",
            None,
            [
                SelectOption::new(1_u8, "甲"),
                SelectOption::new(2_u8, "乙"),
                SelectOption::new(1_u8, "丙"),
            ]
        )),
        "Select 选项值重复：第 1 项与第 3 项"
    );
    // 重复标签（去空白后相同；标签是字符串，消息带标签文本与序号）。
    assert_eq!(
        select_error(Select::<u8, ()>::new(
            "频率",
            None,
            [
                SelectOption::new(1_u8, "每日汇总"),
                SelectOption::new(2_u8, "每周汇总"),
                SelectOption::new(3_u8, " 每日汇总 "),
            ]
        )),
        "Select 选项标签重复：第 1 项与第 3 项（每日汇总）"
    );
    // 禁用状态下 error 被字段框架抑制（不是作者错误），仍合法。
    let disabled_error: Element<()> = Select::new("频率", None, [SelectOption::new(1_u8, "每天")])
        .error(Some("禁用时不显示".to_owned()))
        .disabled(true)
        .into();
    disabled_error.validate().expect("禁用组件状态合法");
    // read_only + disabled 同时：静态合法；行为由组件（两者都强制不展开）决定。
    let both: Element<()> = Select::new("频率", None, [SelectOption::new(1_u8, "每天")])
        .read_only(true)
        .disabled(true)
        .into();
    both.validate().expect("read_only+disabled 合法");
}

/// 批 3b 样例：VirtualList 的精确构造形状、默认值与静态校验错误文本（纯 CPU，不开窗口）。
#[test]
fn batch3b_virtual_list_samples_and_error_table() {
    let keys: Vec<u32> = (0..10).collect();
    let state: VirtualListState<u32> = VirtualListState::new();
    let list: Element<Msg> = VirtualList::new(keys.len(), move |index| keys[index])
        .item(move |index| {
            ListRow::new(format!("第 {index} 项"))
                .selected(index == 0)
                .on_press(Msg::Compose)
                .into()
        })
        .state(state.clone())
        .item_height(VirtualItemHeight::estimated(tokens::SPACE_10))
        .selected_key(Some(0))
        .overscan(4)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .into();
    list.validate()
        .expect("批 3b VirtualList 样例必须通过静态校验");
    let same_keys: Vec<u32> = (0..10).collect();
    let same: gelv_ui::VirtualList<u32, Msg> =
        VirtualList::new(same_keys.len(), move |index| same_keys[index]);
    let _: Element<Msg> = same
        .item(|index| Text::body(format!("第 {index} 项")).into())
        .state(state.clone())
        .into();
    let missing_item: Element<Msg> =
        VirtualList::<u32, Msg>::new(3, |index| u32::try_from(index).unwrap_or_default())
            .state(state.clone())
            .into();
    assert_eq!(
        missing_item
            .validate()
            .expect_err("缺 item 必须报错")
            .message(),
        "VirtualList 缺少 item 构建器"
    );
    let missing_both: Element<Msg> =
        VirtualList::<u32, Msg>::new(3, |index| u32::try_from(index).unwrap_or_default()).into();
    assert_eq!(
        missing_both
            .validate()
            .expect_err("缺 item/state 先报 item")
            .message(),
        "VirtualList 缺少 item 构建器"
    );
    let missing_state: Element<Msg> =
        VirtualList::<u32, Msg>::new(3, |index| u32::try_from(index).unwrap_or_default())
            .item(|index| Text::body(format!("第 {index} 项")).into())
            .into();
    assert_eq!(
        missing_state
            .validate()
            .expect_err("缺 state 必须报错")
            .message(),
        "VirtualList 缺少 VirtualListState"
    );
    let empty: Element<Msg> =
        VirtualList::<u32, Msg>::new(0, |index| u32::try_from(index).unwrap_or_default())
            .item(|index| Text::body(format!("第 {index} 项")).into())
            .state(state)
            .into();
    empty.validate().expect("空虚拟列表静态合法");
}

// ---------------------------------------------------------------------------
// 契约 `6 五段样例的可编译落地（2026-12-27 API 审计）：按当前实际公开 API 原样编译。
// 与契约记录的文字差异（已写入 docs/notes/2026-12-26/2026-12-26-component-api-contract.md `12 与
// docs/notes/2026-12-27/2026-12-27-api-audit.md）：`SizeRule::fill` 的参数是 `FillWeight`（`FillWeight::ONE`）
// 而不是裸整数；其余调用形状与契约一致。每段只构造视图并调用 `Element::validate()`，不开窗口。
// ---------------------------------------------------------------------------

#[allow(dead_code)] // 样例页面状态/消息仅用于展示调用形状，不参与运行时读取
mod sample_mail_list {
    use std::sync::Arc;

    use gelv_components::box_model::FillWeight;
    use gelv_components::{
        Element, Icon, IconButton, ListRow, SizeRule, Surface, TextTone, VirtualItemHeight,
        VirtualList, VirtualListState, tokens,
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct MailId(u64);

    struct Mail {
        id: MailId,
        subject: String,
        snippet: String,
        time: String,
        flagged: bool,
    }

    #[derive(Clone)]
    enum Msg {
        Open(MailId),
        More(MailId),
    }

    struct MailListState {
        mails: Arc<[Mail]>,
        selected: Option<MailId>,
        list: VirtualListState<MailId>,
    }

    /// 邮件列表：虚拟列表 + 业务行（ListRow 组合）。
    fn mail_list(state: &MailListState) -> Element<Msg> {
        let selected = state.selected;
        let keys = state.mails.clone();
        let items = state.mails.clone();
        Surface::flat()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(
                VirtualList::new(state.mails.len(), move |index| keys[index].id)
                    .state(state.list.clone())
                    .item_height(VirtualItemHeight::fixed(tokens::SPACE_9))
                    .overscan(4)
                    .selected_key(selected)
                    .item(move |index| {
                        let mail = &items[index];
                        let row = ListRow::new(mail.subject.clone())
                            .description(mail.snippet.clone())
                            .meta(mail.time.clone())
                            .trailing(
                                IconButton::new(Icon::MoreHorizontal, "更多操作")
                                    .on_press(Msg::More(mail.id)),
                            )
                            .fixed_height(tokens::SPACE_9)
                            .selected(selected == Some(mail.id))
                            .on_press(Msg::Open(mail.id));
                        let row = if mail.flagged {
                            row.leading(
                                Icon::new(Icon::Warning)
                                    .tone(TextTone::Danger)
                                    .accessible_name("已标记"),
                            )
                        } else {
                            row
                        };
                        row.into()
                    }),
            )
            .into()
    }

    #[test]
    fn mail_list_sample_compiles_and_validates() {
        let state = MailListState {
            mails: Arc::from(vec![Mail {
                id: MailId(1),
                subject: "项目周报".to_owned(),
                snippet: "本周完成三栏工作台与虚拟列表。".to_owned(),
                time: "09:30".to_owned(),
                flagged: false,
            }]),
            selected: Some(MailId(1)),
            list: VirtualListState::new(),
        };
        mail_list(&state)
            .validate()
            .expect("邮件列表样例必须通过组件校验");
    }
}

#[allow(dead_code)] // 样例页面状态/消息仅用于展示调用形状，不参与运行时读取
mod sample_compose_form {
    use gelv_components::box_model::FillWeight;
    use gelv_components::{
        Button, Element, HStack, SizeRule, Spacer, Surface, Text, TextArea, TextAreaHeight,
        TextField, TextInputState, TextTone, VStack, tokens,
    };

    #[derive(Clone)]
    enum Msg {
        DraftChanged,
        Send,
        Cancel,
    }

    struct ComposeState {
        to: TextInputState,
        subject: TextInputState,
        body: TextInputState,
        to_error: Option<String>,
        subject_error: Option<String>,
        sending: bool,
    }

    impl ComposeState {
        fn can_send(&self) -> bool {
            !self.sending
                && self.to_error.is_none()
                && self.subject_error.is_none()
                && !self.to.text().trim().is_empty()
        }
    }

    /// 写邮件表单：字段框架 + 字数 + 发送/取消操作区。
    fn compose_form(state: &ComposeState) -> Element<Msg> {
        let body_chars = state.body.text().chars().count();
        Surface::raised()
            .padding(tokens::SPACE_5)
            .width(SizeRule::fill(FillWeight::ONE))
            .child(
                VStack::new()
                    .gap(tokens::SPACE_4)
                    .width(SizeRule::fill(FillWeight::ONE))
                    .child(Text::title("写邮件"))
                    .child(
                        TextField::new("收件人", state.to.clone())
                            .description("多个地址用逗号分隔")
                            .error(state.to_error.clone())
                            .required(true)
                            .disabled(state.sending)
                            .on_change(Msg::DraftChanged)
                            .on_submit(Msg::Send),
                    )
                    .child(
                        TextField::new("主题", state.subject.clone())
                            .error(state.subject_error.clone())
                            .disabled(state.sending)
                            .on_change(Msg::DraftChanged),
                    )
                    .child(
                        TextArea::new("正文", state.body.clone())
                            .height(TextAreaHeight::auto_grow(6, 14))
                            .disabled(state.sending)
                            .on_change(Msg::DraftChanged),
                    )
                    .child(
                        HStack::new()
                            .gap(tokens::SPACE_2)
                            .width(SizeRule::fill(FillWeight::ONE))
                            .child(Text::caption(format!("{body_chars} 字")).tone(TextTone::Muted))
                            .child(Spacer::new())
                            .child(
                                Button::secondary("取消")
                                    .disabled(state.sending)
                                    .on_press(Msg::Cancel),
                            )
                            .child(
                                Button::primary("发送")
                                    .disabled(!state.can_send())
                                    .loading(state.sending)
                                    .on_press(Msg::Send),
                            ),
                    ),
            )
            .into()
    }

    #[test]
    fn compose_form_sample_compiles_and_validates() {
        let state = ComposeState {
            to: TextInputState::single_line(),
            subject: TextInputState::single_line(),
            body: TextInputState::multiline(),
            to_error: None,
            subject_error: Some("主题不能为空".to_owned()),
            sending: false,
        };
        state.to.set_text("friend@example.com");
        compose_form(&state)
            .validate()
            .expect("写邮件样例必须通过组件校验");
    }
}

#[allow(dead_code)] // 样例页面状态/消息仅用于展示调用形状，不参与运行时读取
mod sample_delete_dialog {
    use gelv_components::{
        Button, Dialog, DialogSize, DismissReason, Element, HStack, Text, tokens,
    };

    #[derive(Clone)]
    #[allow(clippy::enum_variant_names)] // 四个变体都以 Delete 结尾，直接对应删除确认流程的四类回调消息。
    enum Msg {
        RequestDelete,
        CancelDelete,
        ConfirmDelete,
        DismissDelete(DismissReason),
    }

    struct MailScreenState {
        confirm_open: bool,
        deleting: bool,
    }

    /// 邮件阅读区操作条：触发按钮；点它把 confirm_open 置为 true。
    fn reader_actions() -> Element<Msg> {
        HStack::new()
            .gap(tokens::SPACE_2)
            .child(Button::danger("删除").on_press(Msg::RequestDelete))
            .into()
    }

    /// 删除确认框：危险动作放最后，初始焦点落在第一个可交互项（取消）。
    fn delete_confirm(state: &MailScreenState) -> Element<Msg> {
        Dialog::new("删除这封邮件？")
            .open(state.confirm_open)
            .size(DialogSize::Sm)
            .dismiss_on_outside_press(false)
            .body(Text::body("删除后无法恢复。"))
            .actions([
                Button::secondary("取消").on_press(Msg::CancelDelete),
                Button::danger("删除")
                    .loading(state.deleting)
                    .disabled(state.deleting)
                    .on_press(Msg::ConfirmDelete),
            ])
            .on_dismiss(Msg::DismissDelete)
            .into()
    }

    #[test]
    fn delete_dialog_sample_compiles_and_validates() {
        let state = MailScreenState {
            confirm_open: true,
            deleting: false,
        };
        reader_actions()
            .validate()
            .expect("触发按钮必须通过组件校验");
        delete_confirm(&state)
            .validate()
            .expect("删除确认框必须通过组件校验");
    }
}

#[allow(dead_code)] // 样例页面状态/消息仅用于展示调用形状，不参与运行时读取
mod sample_workbench {
    use std::sync::Arc;

    use gelv_components::box_model::FillWeight;
    use gelv_components::{
        Adaptive, Element, ListRow, ScrollArea, ScrollAxis, ScrollState, SizeRule, SplitDirection,
        SplitPane, SplitRatio, SplitState, Surface, TabItem, Tabs, Text, TextTone, VStack,
        VirtualItemHeight, VirtualList, VirtualListState, tokens,
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    struct MailId(u64);

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Folder {
        Inbox,
        Drafts,
        Sent,
    }

    impl Folder {
        fn label(self) -> &'static str {
            match self {
                Folder::Inbox => "收件箱",
                Folder::Drafts => "草稿",
                Folder::Sent => "已发送",
            }
        }
    }

    #[derive(Clone, Copy, PartialEq, Eq)]
    enum Pane {
        List,
        Detail,
    }

    struct Mail {
        id: MailId,
        subject: String,
        snippet: String,
        time: String,
        body: String,
    }

    #[derive(Clone)]
    enum Msg {
        OpenFolder(Folder),
        OpenMail(MailId),
        PaneChanged(Pane),
        SplitResized,
    }

    struct WorkbenchState {
        folder: Folder,
        mails: Arc<[Mail]>,
        selected: Option<MailId>,
        pane: Pane,
        sidebar_scroll: ScrollState,
        list_scroll: VirtualListState<MailId>,
        detail_scroll: ScrollState,
        outer_split: SplitState,
        inner_split: SplitState,
    }

    fn sidebar(state: &WorkbenchState) -> Element<Msg> {
        let folder = state.folder;
        let folders = [Folder::Inbox, Folder::Drafts, Folder::Sent];
        Surface::flat()
            .padding(tokens::SPACE_2)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(
                ScrollArea::new(state.sidebar_scroll.clone())
                    .axis(ScrollAxis::Vertical)
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fill(FillWeight::ONE))
                    .child(
                        VStack::new()
                            .gap(tokens::SPACE_1)
                            .width(SizeRule::fill(FillWeight::ONE))
                            .children(folders.into_iter().map(move |candidate| {
                                ListRow::new(candidate.label())
                                    .selected(folder == candidate)
                                    .on_press(Msg::OpenFolder(candidate))
                            })),
                    ),
            )
            .into()
    }

    fn mail_list(state: &WorkbenchState) -> Element<Msg> {
        let selected = state.selected;
        let keys = state.mails.clone();
        let items = state.mails.clone();
        Surface::flat()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(
                VirtualList::new(state.mails.len(), move |index| keys[index].id)
                    .state(state.list_scroll.clone())
                    .item_height(VirtualItemHeight::fixed(tokens::SPACE_9))
                    .selected_key(selected)
                    .item(move |index| {
                        let mail = &items[index];
                        ListRow::new(mail.subject.clone())
                            .description(mail.snippet.clone())
                            .meta(mail.time.clone())
                            .fixed_height(tokens::SPACE_9)
                            .selected(selected == Some(mail.id))
                            .on_press(Msg::OpenMail(mail.id))
                            .into()
                    }),
            )
            .into()
    }

    fn reading_pane(state: &WorkbenchState) -> Element<Msg> {
        let content: Element<Msg> = match state
            .selected
            .and_then(|id| state.mails.iter().find(|mail| mail.id == id))
        {
            Some(mail) => VStack::new()
                .gap(tokens::SPACE_3)
                .width(SizeRule::fill(FillWeight::ONE))
                .child(Text::title(mail.subject.clone()))
                .child(Text::caption(mail.time.clone()).tone(TextTone::Muted))
                .child(Text::body(mail.body.clone()))
                .into(),
            None => VStack::new()
                .gap(tokens::SPACE_3)
                .width(SizeRule::fill(FillWeight::ONE))
                .child(Text::body("选择一封邮件开始阅读。"))
                .into(),
        };
        Surface::flat()
            .padding(tokens::SPACE_5)
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(
                ScrollArea::new(state.detail_scroll.clone())
                    .axis(ScrollAxis::Vertical)
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fill(FillWeight::ONE))
                    .child(content),
            )
            .into()
    }

    fn plan_compact(state: &WorkbenchState) -> Element<Msg> {
        Tabs::new(
            state.pane,
            [
                TabItem::new(Pane::List, "邮件").panel(mail_list(state)),
                TabItem::new(Pane::Detail, "阅读").panel(reading_pane(state)),
            ],
        )
        .label("工作台面板")
        .on_change(Msg::PaneChanged)
        .into()
    }

    fn plan_two_column(state: &WorkbenchState) -> Element<Msg> {
        SplitPane::new(SplitDirection::Horizontal, state.inner_split.clone())
            .min_first(tokens::SPACE_10)
            .min_second(tokens::SPACE_10)
            .divider_name("调整列表宽度")
            .on_resize(Msg::SplitResized)
            .first(mail_list(state))
            .second(reading_pane(state))
            .into()
    }

    fn plan_three_column(state: &WorkbenchState) -> Element<Msg> {
        SplitPane::new(SplitDirection::Horizontal, state.outer_split.clone())
            .min_first(tokens::SPACE_9)
            .min_second(tokens::SPACE_10)
            .divider_name("调整侧栏宽度")
            .on_resize(Msg::SplitResized)
            .first(sidebar(state))
            .second(
                SplitPane::new(SplitDirection::Horizontal, state.inner_split.clone())
                    .min_first(tokens::SPACE_10)
                    .min_second(tokens::SPACE_10)
                    .divider_name("调整列表宽度")
                    .on_resize(Msg::SplitResized)
                    .first(mail_list(state))
                    .second(reading_pane(state)),
            )
            .into()
    }

    /// 工作台：Expanded 三栏（嵌套 SplitPane）、Medium 两栏、Compact 单栏 Tabs。
    /// 三套方案引用同一组父层句柄，断点切换保留滚动、焦点与选中；Adaptive 只挂载当前方案。
    fn workbench(state: &WorkbenchState) -> Element<Msg> {
        Surface::flat()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(
                Adaptive::new()
                    .compact(plan_compact(state))
                    .medium(plan_two_column(state))
                    .expanded(plan_three_column(state)),
            )
            .into()
    }

    #[test]
    fn workbench_sample_compiles_and_validates() {
        let state = WorkbenchState {
            folder: Folder::Inbox,
            mails: Arc::from(vec![Mail {
                id: MailId(1),
                subject: "项目周报".to_owned(),
                snippet: "本周进展".to_owned(),
                time: "09:30".to_owned(),
                body: "正文……".to_owned(),
            }]),
            selected: Some(MailId(1)),
            pane: Pane::List,
            sidebar_scroll: ScrollState::new(),
            list_scroll: VirtualListState::new(),
            detail_scroll: ScrollState::new(),
            outer_split: SplitState::new(SplitRatio::percent(20)),
            inner_split: SplitState::new(SplitRatio::HALF),
        };
        workbench(&state)
            .validate()
            .expect("工作台样例必须通过组件校验");
    }
}

#[allow(dead_code)] // 样例页面状态/消息仅用于展示调用形状，不参与运行时读取
mod sample_settings {
    use gelv_components::box_model::FillWeight;
    use gelv_components::{
        Button, Checkbox, Element, HStack, Select, SelectOption, SizeRule, Spacer, Surface, Switch,
        Text, TextTone, VStack, tokens,
    };

    #[derive(Clone, Copy, Debug, PartialEq, Eq)]
    enum Digest {
        Immediately,
        Daily,
        Weekly,
    }

    #[derive(Clone)]
    enum Msg {
        NotificationsChanged(bool),
        SoundChanged(bool),
        AutoReplyChanged(bool),
        DigestChanged(Digest),
        DigestOpenChanged(bool),
        Save,
        Reset,
    }

    #[allow(clippy::struct_excessive_bools)] // 设置页的独立开关/保存标记都是父层受控状态，逐项具名更清楚。
    struct SettingsState {
        notifications: bool,
        sound: bool,
        auto_reply: bool,
        digest: Digest,
        digest_open: bool,
        saving: bool,
    }

    /// 设置页：所有控件都是父层受控状态，事件带出“下一次的值”。
    fn settings(state: &SettingsState) -> Element<Msg> {
        Surface::raised()
            .padding(tokens::SPACE_5)
            .width(SizeRule::fill(FillWeight::ONE))
            .child(
                VStack::new()
                    .gap(tokens::SPACE_4)
                    .width(SizeRule::fill(FillWeight::ONE))
                    .child(Text::title("通知设置"))
                    .child(
                        HStack::new()
                            .gap(tokens::SPACE_3)
                            .width(SizeRule::fill(FillWeight::ONE))
                            .child(
                                Switch::new("新邮件通知")
                                    .checked(state.notifications)
                                    .on_change(Msg::NotificationsChanged),
                            )
                            .child(Spacer::new())
                            .child(
                                Text::caption(if state.notifications {
                                    "已开启"
                                } else {
                                    "已关闭"
                                })
                                .tone(TextTone::Muted),
                            ),
                    )
                    .child(
                        Checkbox::new("播放提示音")
                            .checked(state.sound)
                            .disabled(state.saving)
                            .on_change(Msg::SoundChanged),
                    )
                    .child(
                        Checkbox::new("自动回复")
                            .checked(state.auto_reply)
                            .disabled(state.saving)
                            .on_change(Msg::AutoReplyChanged),
                    )
                    .child(
                        Select::new(
                            "摘要频率",
                            Some(state.digest),
                            [
                                SelectOption::new(Digest::Immediately, "立即发送"),
                                SelectOption::new(Digest::Daily, "每日汇总"),
                                SelectOption::new(Digest::Weekly, "每周汇总"),
                            ],
                        )
                        .open(state.digest_open)
                        .disabled(state.saving)
                        .on_change(Msg::DigestChanged)
                        .on_open_change(Msg::DigestOpenChanged),
                    )
                    .child(
                        HStack::new()
                            .gap(tokens::SPACE_2)
                            .width(SizeRule::fill(FillWeight::ONE))
                            .child(Spacer::new())
                            .child(
                                Button::secondary("恢复默认")
                                    .disabled(state.saving)
                                    .on_press(Msg::Reset),
                            )
                            .child(
                                Button::primary("保存")
                                    .disabled(state.saving)
                                    .loading(state.saving)
                                    .on_press(Msg::Save),
                            ),
                    ),
            )
            .into()
    }

    #[test]
    fn settings_sample_compiles_and_validates() {
        let state = SettingsState {
            notifications: true,
            sound: false,
            auto_reply: true,
            digest: Digest::Daily,
            digest_open: false,
            saving: false,
        };
        settings(&state)
            .validate()
            .expect("设置页样例必须通过组件校验");
    }
}
