//! 集合、媒体、指南与待补分节。

use gelv_components::box_model::FillWeight;
use gelv_components::{
    Badge, Button, Checkbox, ControlSize, CrossAxis, Divider, HStack, Icon, IconButton, IconSize,
    Image, ImageFit, ListRow, MainAxis, ScrollArea, ScrollBarVisibility, SizeRule, SplitDirection,
    SplitPane, Switch, TabItem, Tabs, Text, TextTone, TextWrap, VStack, VirtualItemHeight,
    VirtualList, tokens,
};
use gelv_ui::Frame;

use super::{
    El, block, caption, caption_lines, error_image_source, page_column, row, sample_image_source,
};
use crate::state::{AppState, Msg};

/// 集合分节：ListRow（静态/交互/槽位）、嵌套 Tabs、ScrollArea、VirtualList 与 SplitPane 示例。
pub(crate) fn collections(state: &AppState) -> El {
    let rows: Vec<El> = vec![
        ListRow::new("项目更新 · 收件箱")
            .description("长中文描述：设计评审记录、附件与下周计划摘要")
            .meta("09:20")
            .leading(Icon::new(Icon::Info).size(IconSize::Sm))
            .trailing(
                IconButton::secondary(Icon::MoreHorizontal, "更多操作")
                    .size(ControlSize::Sm)
                    .on_press(Msg::IconButton("行内更多")),
            )
            .selected(state.row == 0)
            .fixed_height(tokens::SPACE_8)
            .on_press(Msg::ListRow(0))
            .into(),
        ListRow::new("已发送 · 周报")
            .description("英文与 URL：https://example.com/reports/2026-q4")
            .meta("昨天")
            .selected(state.row == 1)
            .fixed_height(tokens::SPACE_8)
            .on_press(Msg::ListRow(1))
            .into(),
        ListRow::new("静态选中行（selected）")
            .description("没有 on_press：静态 Frame 行，不进入焦点与命中")
            .trailing(Badge::accent("3"))
            .selected(true)
            .fixed_height(tokens::SPACE_8)
            .into(),
        ListRow::new("禁用行")
            .description("disabled：不激活、不进入焦点顺序")
            .disabled(true)
            .fixed_height(tokens::SPACE_8)
            .into(),
    ];
    let list: El = VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_1)
        .children(rows)
        .into();
    let demo_tabs: El = Tabs::<u8, Msg>::new(
        state.demo_tab,
        [
            TabItem::new(0_u8, "概览")
                .icon(Icon::Info)
                .panel(caption("面板 A：概览内容（只挂载选中的标签面板）")),
            TabItem::new(1_u8, "详情").panel(caption("面板 B：详情内容与说明")),
            TabItem::new(2_u8, "禁用")
                .disabled(true)
                .panel(caption("禁用标签不可激活")),
        ],
    )
    .size(ControlSize::Sm)
    .width(SizeRule::fill(FillWeight::ONE))
    // Tabs 的 height 默认 Fill(1)：在纵向滚动容器内会吞掉剩余高度把后续条目顶出视口，示例固定为 64dp。
    .height(SizeRule::fixed(tokens::SPACE_9))
    .label("示例标签页")
    .on_change(Msg::DemoTab)
    .into();
    let scroll_content: El = VStack::<Msg>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .gap(tokens::SPACE_1)
        .children((1..=10).map(|index| -> El {
            caption(format!(
                "滚动内容第 {index} 行：验证 ScrollArea 的纵向滚动（滚轮/键盘），滚动条 Hidden 仍可滚动。"
            ))
        }))
        .into();
    let scroll: El = ScrollArea::<Msg>::new(state.demo_scroll.clone())
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .scrollbar(ScrollBarVisibility::Hidden)
        .child(scroll_content)
        .into();
    let scroll_frame: El = Frame::<Msg>::row()
        .width(SizeRule::fill(FillWeight::ONE))
        .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
        .radius(tokens::RADIUS_2)
        .clip(true)
        .child(scroll)
        .into();
    let pane = |text: &'static str, background| -> El {
        Frame::<Msg>::row()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .background(background)
            .justify(MainAxis::Center)
            .align(CrossAxis::Center)
            .child(
                Text::caption(text.to_owned())
                    .tone(TextTone::Secondary)
                    .wrap(TextWrap::NoWrap),
            )
            .into()
    };
    let split: El = SplitPane::<Msg>::new(SplitDirection::Horizontal, state.split.clone())
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .first(pane("左窗格 · 拖拽/方向键调整", tokens::BG_SUBTLE))
        .second(pane("右窗格", tokens::BG_SURFACE))
        .draggable(true)
        .divider_name("调整示例窗格")
        .into();
    // 虚拟列表：48 项、固定行高 48dp（SPACE_8）、视口固定 80dp；只实现可见 ± overscan 的行。
    // 行是带 on_press 的 ListRow（roving 焦点落点），Enter/Space/点击激活。
    let virtual_keys: Vec<u32> = (0..48).collect();
    let virtual_list: El = VirtualList::<u32, Msg>::new(virtual_keys.len(), move |index| {
        virtual_keys.get(index).copied().unwrap_or(0)
    })
    .item(|index| {
        ListRow::new(format!("虚拟列表第 {} 项", index + 1))
            .description(format!("逻辑索引 {index} · 共 48 项"))
            .selected(index == 0)
            .fixed_height(tokens::SPACE_8)
            .on_press(Msg::VirtualRow(index as u32))
            .into()
    })
    .state(state.virtual_list.clone())
    .item_height(VirtualItemHeight::estimated(tokens::SPACE_8))
    .selected_key(Some(0_u32))
    .overscan(4)
    .width(SizeRule::fill(FillWeight::ONE))
    .height(SizeRule::fixed(tokens::SPACE_10))
    .into();
    page_column()
        .child(block("ListRow · 静态与交互（选中 / 禁用 / 槽位）", vec![list]))
        .child(block(
            "Tabs · 标签与面板（嵌套示例，Sm 尺寸）",
            vec![
                demo_tabs,
                caption("点击标签或聚焦标签栏后用 ←/→、Home/End 切换；Tabs 的 on_change 仅激活另一个启用标签时发一次。"),
            ],
        ))
        .child(block(
            "ScrollArea · 纵向滚动（固定高 space.9 = 64dp，滚轮/键盘滚动，滚动条 Hidden）",
            vec![scroll_frame],
        ))
        .child(block(
            "VirtualList · 惰性实现与回收（48 项，固定行高 48dp，视口 80dp）",
            vec![
                virtual_list,
                caption("↑↓/Home/End/PageUp/PageDown 移动活动项并滚入视口；Enter/Space/点击激活行；只实现可见 ± overscan 的行。"),
            ],
        ))
        .child(block(
            "SplitPane · 可拖动分隔（横向左右窗格，固定高 64dp）",
            vec![
                split,
                caption("指针拖拽分隔条，或聚焦分隔条后用 ←/→（Home/End、双击复位）；本示例未接 on_resize/on_reset。"),
            ],
        ))
        .into()
}

/// 媒体分节：Image 的 Loaded（已解码示例）/ Error 占位 / 装饰性 / 适合模式 / 圆角。
pub(crate) fn media() -> El {
    let sample = || sample_image_source();
    let fit_row = row(vec![
        Image::new(sample(), "示例图片：Cover 适合")
            .fit(ImageFit::Cover)
            .width(SizeRule::fixed(tokens::SPACE_9))
            .height(SizeRule::fixed(tokens::SPACE_8))
            .into(),
        Image::new(sample(), "示例图片：Contain 适合")
            .fit(ImageFit::Contain)
            .width(SizeRule::fixed(tokens::SPACE_9))
            .height(SizeRule::fixed(tokens::SPACE_8))
            .into(),
        Image::new(sample(), "示例图片：Original 适合")
            .fit(ImageFit::Original)
            .width(SizeRule::fixed(tokens::SPACE_9))
            .height(SizeRule::fixed(tokens::SPACE_8))
            .into(),
        Image::decorative(sample())
            .radius(tokens::RADIUS_FULL)
            .width(SizeRule::fixed(tokens::SPACE_8))
            .height(SizeRule::fixed(tokens::SPACE_8))
            .into(),
    ]);
    let error_row = row(vec![
        Image::new(error_image_source(), "无法加载的示例图片：请检查来源")
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_9))
            .into(),
        Image::new(sample(), "示例图片：信息性名称")
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_9))
            .into(),
    ]);
    let mut error_children = vec![error_row];
    error_children.extend(caption_lines(&[
        "Error 占位：error 图标（danger.default）+ 空间足够时短文案「无法加载图片」，不改变盒子/相邻布局。",
        "Loading 为 bg.subtle 中性表面；本页不固定 Loading 帧（异步解码中）。from_decoded 示例为 Loaded 立即可见。",
        "语义：信息性 Image::new(source, alt) 暴露 Role::Image（名称取 alt）；decorative 对辅助技术隐藏。",
    ]));
    page_column()
        .child(block(
            "Image · 适合模式与圆角（已解码示例；第 4 个为 decorative + radius.full）",
            vec![fit_row],
        ))
        .child(block("Image · Error 占位与语义说明", error_children))
        .into()
}

/// 指南分节：键盘操作、焦点顺序、四主题 × 四缩放矩阵与减少动态效果（短行 + NoWrap，避免运行时折行边界）。
pub(crate) fn guide(state: &AppState) -> El {
    let keyboard_lines = [
        "Tab / Shift+Tab：在可聚焦控件间移动焦点；焦点环由运行时窗口级绘制（不被裁剪吞掉）。",
        "Enter：激活按钮、列表行、复选框/开关/单选项（焦点在控件上时）。",
        "Space：在释放时激活 Button/Checkbox/Switch/Radio；真实窗口输入脚本只派发 key down。",
        "（无独立释放步骤）Space 的释放激活由键盘模型与组件测试覆盖。",
        "导航标签栏 Tabs：Tab 进入后落在当前选中标签；←/→ 在启用标签间移动并自动激活。",
        "（跳过禁用标签、首尾环绕）Home/End 跳到首/尾启用标签。",
        "ListRow：Tab 跳过静态行与禁用行；Enter 立即激活可交互行。",
        "行内 trailing IconButton 命中自身、不触发行激活。",
        "SplitPane：聚焦分隔条后 ←/→ 或 ↑/↓ 按 space.5 步进，Home/End 最小/最大。",
        "（双击复位；也可用指针拖拽分隔条）",
        "ScrollArea：滚轮或在焦点内滚动；本陈列室滚动条设为 Hidden（仍可滚动）以保证截图确定。",
        "焦点顺序 = 根视图声明顺序：页头（无焦点目标）→ 导航标签栏（roving 组占一个 Tab 停靠点）。",
        "→ 当前分节页面内的可聚焦控件（按声明顺序排列）→ 回到导航。",
        "浮层（Popover/Menu/Dialog）：触发器打开，Esc/外部点击/关闭按钮按唯一协议关闭；Dialog 有模态焦点陷阱与归还。",
        "基线以 ReducedMotion::Reduced 固定（状态层立即可见）；--reduced-motion full 可运行完整动态效果。",
    ];
    let demo = row(vec![
        Button::primary("指南演示按钮")
            .size(ControlSize::Sm)
            .on_press(Msg::Button("指南演示"))
            .into(),
        Checkbox::new("指南复选框")
            .checked(state.checked)
            .size(ControlSize::Sm)
            .on_change(Msg::Check)
            .into(),
        Switch::new("指南开关")
            .checked(state.switched)
            .size(ControlSize::Sm)
            .on_change(Msg::Switch)
            .into(),
    ]);
    let matrix_lines = [
        "确定性场景枚举：GalleryScene { profile: light|dark|light-high|dark-high, scale: 100|125|150|200, section }",
        "section 取 11 个分节名；scene_matrix() 给出 4×4 = 16 个 cell（概览页）。",
        "section_scenes() 给出 Light@100% 的全部分节（11 个分节用例）。",
        "应用入口：cargo run -p gelv-gallery -- --profile dark --scale 125 --section actions",
        "主题与缩放由宿主创建时注入（ViewHost::with_app_scale × 系统 DPI；系统 DPI 100% 时两者一致）。",
        "窗口内用导航标签切换分节；四主题 × 四缩放矩阵用分场会话（换参数重开宿主）。",
        "测试入口：tests/matrix_<profile>_<scale>.rs 对应 16 个 cell；tests/sections_light_100.rs 捕获全部分节。",
        "tests/keyboard_light_100.rs 覆盖指针/键盘脚本；tests/contrast.rs 与 tests/gallery_structure.rs 为纯 CPU 检查。",
        "基线更新：GELV_UPDATE_GALLERY_BASELINES=1（需逐项审阅差异）；失败产物在 target/gelv-gallery-failures/<case>/。",
    ];
    let mut keyboard_children = caption_lines(&keyboard_lines);
    keyboard_children.push(demo);
    page_column()
        .child(block("键盘操作与焦点顺序", keyboard_children))
        .child(block(
            "四主题 × 四缩放矩阵与场景驱动",
            caption_lines(&matrix_lines),
        ))
        .into()
}

/// 待补分节：已覆盖清单与当前未覆盖项/边界。
pub(crate) fn pending() -> El {
    let lines = caption_lines(&[
        "批 1：Text / Icon / Surface / Divider / Badge / Button / IconButton + IconGlyph（14 图标 × 3 档）已覆盖。",
        "（概览 / 操作 / 展示分节）",
        "批 2：TextField / TextArea（文本输入运行时已接）+ Checkbox / Switch / RadioGroup（方向、尺寸、状态、必填/错误/无效）已覆盖。",
        "批 3a / 3b：ListRow / Tabs / TabItem / ScrollArea / SplitPane / VirtualList 已覆盖（集合分节）。",
        "批 3b：Image（Loaded / Error / decorative / fit / radius）已覆盖（媒体分节）。",
        "批 4：Spinner / Progress / Tooltip / Popover / Menu / Dialog 已覆盖（反馈分节）；批 4b Select 已覆盖（输入分节，浮层内容 Listbox）。",
    ]);
    let pending_row = |badge: Badge, texts: &[&str]| -> El {
        HStack::<Msg>::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .align(CrossAxis::Start)
            .gap(tokens::SPACE_3)
            .child(badge)
            .child(
                VStack::<Msg>::new()
                    .gap(tokens::SPACE_1)
                    .children(caption_lines(texts)),
            )
            .into()
    };
    let pending = vec![
        pending_row(
            Badge::warning("ToastHost"),
            &[
                "ToastHostState 含 Rc<RefCell>（非 Send），ViewSession 要求状态 Send → 本陈列室未挂载 ToastHost/Toast 条目。",
                "Toast 的堆叠/动作/自动消失由 component_behavior_batch4 真实窗口测试覆盖；待宿主句柄可 Send 后补陈列室条目。",
            ],
        ),
        pending_row(
            Badge::warning("Image Loading"),
            &[
                "异步解码中为 bg.subtle 占位；不在固定截图矩阵中固定 Loading 帧。",
                "from_decoded 示例覆盖 Loaded，非法来源覆盖 Error。",
            ],
        ),
        pending_row(
            Badge::warning("文本折行缺陷"),
            &[
                "运行时文本折行缺陷（body/caption/heading 末字误折行）已由 task/m4-text-wrap-fix 修复并合入 integrate。",
                "本次已 rebase 到含修复的 integrate 并重生成全部 gallery 基线（截图/几何/语义）。",
            ],
        ),
        pending_row(
            Badge::warning("真实 UIA/读屏"),
            &[
                "语义树快照已覆盖（含信息性 Image 节点）；AccessKit/UIA 客户端与 Narrator 人工门禁未在陈列室测试内验证。",
            ],
        ),
        pending_row(
            Badge::warning("键盘-only 覆盖边界"),
            &[
                "陈列室键盘脚本覆盖导航标签栏（←/→/Home/End）、Tab 顺序与 Enter；浮层键盘流由 component_behavior_batch4 覆盖。",
                "Space 在真实窗口脚本中只派发 key down；其释放激活由键盘模型与组件测试覆盖。",
            ],
        ),
    ];
    let mut pending_children = vec![Divider::horizontal().decorative(true).into()];
    pending_children.extend(pending);
    page_column()
        .child(block("已合入组件覆盖", lines))
        .child(block(
            "待补与已知缺口（合入/修复后按同规格补条目 / 基线 / 语义 / 键盘测试）",
            pending_children,
        ))
        .into()
}
