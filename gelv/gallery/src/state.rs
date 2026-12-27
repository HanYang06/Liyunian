//! 陈列室应用状态、消息与更新函数：分节导航、交互演示状态与最近事件日志。
//!
//! 状态由 `ViewHost`/`ViewSession` 持有，`update` 只改状态并入队日志；`view`（见 `view.rs`）是
//! 纯函数。交互演示只用公开 API 的组件属性与回调解构：`on_press`/`on_change`/`on_change` 的消息
//! 由运行时（真实指针/键盘）派发，更新后再重建页面。

use gelv_components::{
    ScrollState, SplitRatio, SplitState, TextInputState, VirtualListState, tokens,
};
use gelv_theme::ThemeError;
use gelv_ui::{MessageSender, ReducedMotion};

use crate::scene::{GalleryScale, GalleryScene, SectionId};
use crate::theme_loader;

/// 最近事件日志最多保留的条数（页头只显示最后一条，测试可核对最近序列）。
pub const MAX_EVENTS: usize = 16;

/// 事件/标签文本的最大显示长度（超出按字符截断并加省略号，避免页头溢出）。
const MAX_EVENT_CHARS: usize = 48;

/// 主题自检与度量刻度的预计算文本（在 `initial_state` 时由真实主题快照解析一次）。
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TokenNotes {
    /// 长度类度量刻度行（间距/尺寸/圆角/线宽/断点），形如 `间距 space（dp）：0=0 1=2 …`。
    pub metric_lines: Vec<String>,
    /// 主题 prepare 时的对比度自检摘要（检查数/失败数/豁免数）。
    pub contrast_line: String,
}

/// 陈列室应用状态（`Clone + Send`，可交给 `ViewSession`/`ViewHost`）。
#[derive(Clone)]
pub struct AppState {
    /// 当前主题 profile（宿主创建时注入，运行期间不变）。
    pub profile: gelv_theme::ThemeProfile,
    /// 当前缩放档（展示用；实际缩放由宿主注入的 app scale × 系统 DPI 或 ViewSession 有效 UiScale 决定）。
    pub scale: GalleryScale,
    /// 减少动态效果（展示用；实际注入由宿主/测试传入）。
    pub reduced_motion: ReducedMotion,
    /// 当前分节。
    pub section: SectionId,
    /// 最近事件（按发生顺序，最多 [`MAX_EVENTS`] 条，页头显示最后一条）。
    pub events: Vec<String>,
    /// 分节内容滚动句柄（当前分节的 ScrollArea 共用；切分节时回到顶部）。
    pub scroll: ScrollState,
    /// 集合分节的示例滚动句柄（ScrollArea 演示）。
    pub demo_scroll: ScrollState,
    /// 交互演示：Checkbox 是否选中（初始未选）。
    pub checked: bool,
    /// 交互演示：Switch 是否开启（初始开启）。
    pub switched: bool,
    /// 交互演示：RadioGroup「摘要频率」选中值（0=每天，1=每周，2=仅重要；初始 1）。
    pub radio_freq: u8,
    /// 交互演示：RadioGroup「视图密度」选中值（0=舒适，1=紧凑；初始 0）。
    pub radio_density: u8,
    /// 交互演示：集合分节嵌套 Tabs 的选中标签（0=概览，1=详情）。
    pub demo_tab: u8,
    /// 交互演示：集合分节 ListRow 的选中行（0 或 1；初始 0）。
    pub row: u8,
    /// 交互演示：SplitPane 的共享分隔状态（拖拽/键盘调整保持）。
    pub split: SplitState,
    /// 集合分节：VirtualList 的共享状态（视口/偏移/活动项/选中项）。
    pub virtual_list: VirtualListState<u32>,
    /// 输入分节：TextField「收件人」文本状态（单行，预置示例文本）。
    pub field_to: TextInputState,
    /// 输入分节：TextField「主题」文本状态（单行，空值时显示 placeholder 并呈错误态）。
    pub field_subject: TextInputState,
    /// 输入分节：TextArea「正文」文本状态（多行，预置两行示例文本）。
    pub field_body: TextInputState,
    /// 输入分节：Select 当前值（0=每天，1=每周，2=每月；2 对应禁用项示例）。
    pub select_value: u8,
    /// 输入分节：Select 打开状态（父层持有；触发器/运行时协议写回）。
    pub select_open: bool,
    /// 反馈分节：Popover 打开状态（父层持有，由触发器 on_press / on_open_change 写回）。
    pub popover_open: bool,
    /// 反馈分节：Menu 打开状态。
    pub menu_open: bool,
    /// 反馈分节：Dialog 打开状态。
    pub dialog_open: bool,
    /// 度量刻度与主题自检文本。
    pub token_notes: TokenNotes,
}

/// 陈列室消息：导航切换、组件回调与交互事件。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Msg {
    /// 切换到分节（导航 Tabs 的 on_change）。
    Show(SectionId),
    /// 按钮激活（值为稳定的事件名，例如 `primary-sm`）。
    Button(&'static str),
    /// 图标按钮激活（值为稳定的事件名，例如 `primary-md`）。
    IconButton(&'static str),
    /// Checkbox 选中状态变化。
    Check(bool),
    /// Switch 开启状态变化。
    Switch(bool),
    /// RadioGroup「摘要频率」选中值变化。
    RadioFreq(u8),
    /// RadioGroup「视图密度」选中值变化。
    RadioDensity(u8),
    /// 集合分节嵌套 Tabs 的选中标签变化。
    DemoTab(u8),
    /// ListRow 激活（值为行号）。
    ListRow(u8),
    /// VirtualList 行激活（值为逻辑索引，0 起）。
    VirtualRow(u32),
    /// TextField「收件人」文本变更（运行时写共享 `TextInputState`；这里只记事件）。
    TextFieldChange,
    /// TextField「收件人」提交（Enter）。
    TextFieldSubmit,
    /// TextArea「正文」文本变更。
    TextAreaChange,
    /// Popover 打开状态写回（触发 on_press 发 true；浮层运行时关闭请求发 false）。
    PopoverOpen(bool),
    /// Menu 打开状态写回。
    MenuOpen(bool),
    /// Menu 选中项（值为菜单项 key）。
    MenuSelect(u8),
    /// Dialog 打开状态写回。
    DialogOpen(bool),
    /// Select 选中值写回。
    SelectChange(u8),
    /// Select 打开状态写回。
    SelectOpen(bool),
}

/// 预置文本的单行输入状态（陈列室示例数据；`TextInputState` 为共享句柄）。
fn seeded_single_line(text: &str) -> TextInputState {
    let state = TextInputState::single_line();
    state.set_text(text);
    state
}

/// 预置文本的多行输入状态（陈列室示例数据）。
fn seeded_multiline(text: &str) -> TextInputState {
    let state = TextInputState::multiline();
    state.set_text(text);
    state
}

/// 用场景与减少动态效果构造初始状态（`token_notes` 由真实主题快照解析）。
///
/// # Errors
///
/// 仓库主题无法准备时返回 `ThemeError`。
pub fn initial_state(
    scene: GalleryScene,
    reduced_motion: ReducedMotion,
) -> Result<AppState, ThemeError> {
    Ok(AppState {
        profile: scene.profile,
        scale: scene.scale,
        reduced_motion,
        section: scene.section,
        events: Vec::new(),
        scroll: ScrollState::new(),
        demo_scroll: ScrollState::new(),
        checked: false,
        switched: true,
        radio_freq: 1,
        radio_density: 0,
        demo_tab: 0,
        row: 0,
        split: SplitState::new(SplitRatio::HALF),
        virtual_list: VirtualListState::new(),
        field_to: seeded_single_line("格律 · 示例输入"),
        field_subject: TextInputState::single_line(),
        field_body: seeded_multiline("第一行：多行文本区域\n第二行：支持换行与 Enter"),
        select_value: 0,
        select_open: false,
        popover_open: false,
        menu_open: false,
        dialog_open: false,
        token_notes: token_notes(scene.profile)?,
    })
}

/// 由真实主题快照生成度量刻度行与对比度自检摘要。
///
/// # Errors
///
/// 仓库主题无法准备时返回 `ThemeError`。
pub fn token_notes(profile: gelv_theme::ThemeProfile) -> Result<TokenNotes, ThemeError> {
    let prepared = theme_loader::prepare_theme(profile)?;
    let snapshot = prepared.snapshot();
    let length_line =
        |title: &str, items: &[(&str, gelv_token::Token<gelv_token::Length>)]| -> String {
            let mut line = format!("{title}（dp）：");
            for (index, (name, token)) in items.iter().enumerate() {
                if index > 0 {
                    line.push(' ');
                }
                line.push_str(name);
                line.push('=');
                line.push_str(&fmt_number(snapshot.get(*token).dp()));
            }
            line
        };
    let space = [
        ("0", tokens::SPACE_0),
        ("1", tokens::SPACE_1),
        ("2", tokens::SPACE_2),
        ("3", tokens::SPACE_3),
        ("4", tokens::SPACE_4),
        ("5", tokens::SPACE_5),
        ("6", tokens::SPACE_6),
        ("7", tokens::SPACE_7),
        ("8", tokens::SPACE_8),
        ("9", tokens::SPACE_9),
        ("10", tokens::SPACE_10),
    ];
    let sizes = [
        ("control.sm", tokens::CONTROL_SM),
        ("control.md", tokens::CONTROL_MD),
        ("control.lg", tokens::CONTROL_LG),
        ("icon.sm", tokens::ICON_SM),
        ("icon.md", tokens::ICON_MD),
        ("icon.lg", tokens::ICON_LG),
        ("hit.min", tokens::HIT_MIN),
    ];
    let radii = [
        ("1", tokens::RADIUS_1),
        ("2", tokens::RADIUS_2),
        ("3", tokens::RADIUS_3),
        ("4", tokens::RADIUS_4),
        ("5", tokens::RADIUS_5),
        ("6", tokens::RADIUS_6),
        ("full", tokens::RADIUS_FULL),
    ];
    let borders = [
        ("1", tokens::BORDER_1),
        ("2", tokens::BORDER_2),
        ("3", tokens::BORDER_3),
    ];
    let breakpoints = [
        ("compact", tokens::BREAKPOINT_COMPACT),
        ("expanded", tokens::BREAKPOINT_EXPANDED),
    ];
    let report = prepared.contrast_report();
    Ok(TokenNotes {
        metric_lines: vec![
            length_line("间距 space", &space),
            length_line("控件/图标/命中尺寸 size", &sizes),
            length_line("圆角 radius", &radii),
            length_line("线宽 border", &borders),
            length_line("响应式断点 layout.breakpoint", &breakpoints),
        ],
        contrast_line: format!(
            "主题 prepare 自检：对比度{}（检查 {} 项，失败 {}，豁免 {}）",
            if report.is_ok() {
                "通过"
            } else {
                "未通过"
            },
            report.checks().len(),
            report.failure_count(),
            report.exempt_count()
        ),
    })
}

/// 数字的紧凑显示（整数不带小数点，其余两位小数）。
fn fmt_number(value: f64) -> String {
    if (value.fract()).abs() < 1e-9 {
        format!("{}", value.round() as i64)
    } else {
        format!("{value:.2}")
    }
}

/// 过滤控制/截断后的事件文本（避免页头溢出与日志无限增长）。
fn push_event(events: &mut Vec<String>, text: impl Into<String>) {
    let mut text: String = text.into();
    if text.chars().count() > MAX_EVENT_CHARS {
        text = text.chars().take(MAX_EVENT_CHARS - 1).collect::<String>() + "…";
    }
    if events.len() >= MAX_EVENTS {
        events.remove(0);
    }
    events.push(text);
}

/// 摘要频率选项的中文名。
#[must_use]
pub const fn radio_freq_label(value: u8) -> &'static str {
    match value {
        0 => "每天",
        1 => "每周",
        _ => "仅重要",
    }
}

/// 视图密度选项的中文名。
#[must_use]
pub const fn radio_density_label(value: u8) -> &'static str {
    if value == 1 { "紧凑" } else { "舒适" }
}

/// 纯状态迁移：把消息应用到状态（不直接调用 `view`，由宿主重建）；`update` 与 CPU 测试共用。
pub fn apply_message(state: &mut AppState, message: Msg) {
    match message {
        Msg::Show(section) => {
            if state.section != section {
                state.section = section;
                state.scroll.scroll_to_top();
                push_event(
                    &mut state.events,
                    format!("切换到分节「{}」", section.label()),
                );
            }
        }
        Msg::Button(name) => push_event(&mut state.events, format!("按钮「{name}」激活")),
        Msg::IconButton(name) => push_event(&mut state.events, format!("图标按钮「{name}」激活")),
        Msg::Check(checked) => {
            state.checked = checked;
            push_event(
                &mut state.events,
                format!("复选框 → {}", if checked { "已选" } else { "未选" }),
            );
        }
        Msg::Switch(on) => {
            state.switched = on;
            push_event(
                &mut state.events,
                format!("开关 → {}", if on { "开启" } else { "关闭" }),
            );
        }
        Msg::RadioFreq(value) => {
            state.radio_freq = value;
            push_event(
                &mut state.events,
                format!("摘要频率 → {}", radio_freq_label(value)),
            );
        }
        Msg::RadioDensity(value) => {
            state.radio_density = value;
            push_event(
                &mut state.events,
                format!("视图密度 → {}", radio_density_label(value)),
            );
        }
        Msg::DemoTab(tab) => {
            state.demo_tab = tab;
            push_event(&mut state.events, format!("示例标签页 → {tab}"));
        }
        Msg::ListRow(row) => {
            state.row = row;
            push_event(&mut state.events, format!("列表行 {row} 激活"));
        }
        Msg::VirtualRow(index) => {
            push_event(&mut state.events, format!("虚拟列表项 {} 激活", index + 1));
        }
        Msg::TextFieldChange => {
            push_event(&mut state.events, "TextField 收件人 → 变更".to_owned());
        }
        Msg::TextFieldSubmit => {
            push_event(&mut state.events, "TextField 收件人 → 提交".to_owned());
        }
        Msg::TextAreaChange => {
            push_event(&mut state.events, "TextArea 正文 → 变更".to_owned());
        }
        Msg::PopoverOpen(open) => {
            state.popover_open = open;
            push_event(
                &mut state.events,
                format!("Popover → {}", if open { "打开" } else { "关闭" }),
            );
        }
        Msg::MenuOpen(open) => {
            state.menu_open = open;
            push_event(
                &mut state.events,
                format!("Menu → {}", if open { "打开" } else { "关闭" }),
            );
        }
        Msg::MenuSelect(key) => {
            // 选中后页面关闭菜单（Menu 的 on_select 与 on_open_change 同型写回；不移除会保持打开）。
            state.menu_open = false;
            let label = match key {
                0 => "新建",
                1 => "复制",
                _ => "其他",
            };
            push_event(&mut state.events, format!("菜单选择 → {label}"));
        }
        Msg::DialogOpen(open) => {
            state.dialog_open = open;
            push_event(
                &mut state.events,
                format!("Dialog → {}", if open { "打开" } else { "关闭" }),
            );
        }
        Msg::SelectChange(value) => {
            state.select_value = value;
            // 选中后页面关闭下拉（Select 的 on_change 要求页面同时把 open 置 false）。
            state.select_open = false;
            let label = match value {
                0 => "每天",
                1 => "每周",
                _ => "每月",
            };
            push_event(&mut state.events, format!("Select → {label}"));
        }
        Msg::SelectOpen(open) => {
            state.select_open = open;
            push_event(
                &mut state.events,
                format!("Select → {}", if open { "打开" } else { "关闭" }),
            );
        }
    }
}

/// 视图宿主的更新函数：经 `apply_message` 应用消息（`MessageSender` 目前未在陈列室直接使用）。
pub fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    apply_message(state, message);
}
