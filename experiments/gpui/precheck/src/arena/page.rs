//! M3 擂台 GPUI 模拟页面：统一收件箱、阅读器、快速捕获、命令面板、模态与浮层、可编辑输入。
//!
//! 这是一次性原型：所有颜色、字号、行高、间距、圆角、线宽、阴影与动效时长都从 `ArenaTheme`
//! （真实 `gelv-token` 快照）取值；仅窗口尺寸、栏宽系数、邮件/念头样例数据与少量结构常量
//! （见各常量注释）写成字面量。页面不导出可交付 API，不进入产品架构。

use std::collections::VecDeque;
use std::fs::OpenOptions;
use std::io::Write;
use std::ops::Range;
use std::sync::OnceLock;
use std::time::{Duration as StdDuration, Instant};

use gelv_token::{TextStyle, Token};
use gpui::{
    Anchor, AnyElement, App, ClickEvent, Context, Div, Entity, FocusHandle, Hsla,
    InteractiveElement, IntoElement, MouseButton, MouseDownEvent, ParentElement, Render, Role,
    ScrollStrategy, SharedString, Stateful, Styled, UniformListScrollHandle, Window, actions,
    anchored, deferred, div, point, prelude::*, px, uniform_list,
};

use super::input::{InputStyle, TextInput};
use super::theme::{ArenaTheme, Profile, TextAttrs, with_text};
use super::tokens::*;

actions!(
    arena,
    [
        TogglePalette,
        CloseOverlay,
        SelectPrev,
        SelectNext,
        Activate,
        SaveThought,
        NextFocus,
        PrevFocus,
        Quit,
    ]
);

static START: OnceLock<Instant> = OnceLock::new();

/// 在 `main` 最开始调用，记录进程起点（启动耗时测量用）。
pub fn mark_start() {
    let _ = START.set(Instant::now());
}

/// 距离 `mark_start` 的毫秒数；未标记时返回 None。
pub fn elapsed_since_start() -> Option<f64> {
    START
        .get()
        .map(|start| start.elapsed().as_secs_f64() * 1000.0)
}

/// 窗口逻辑尺寸（结构常量：擂台固定画幅；缩放由应用级 ui_scale 与系统 DPI 处理）。
pub const WINDOW_WIDTH: f32 = 1280.0;
/// 窗口逻辑高度。
pub const WINDOW_HEIGHT: f32 = 800.0;
/// 虚拟列表总条数（一万行）。
pub const INBOX_TOTAL: usize = 10_000;
/// Toast 停留时间（结构常量，不是动效时长 token；原型 2 秒）。
const TOAST_DWELL: StdDuration = StdDuration::from_millis(2000);
/// 快速捕获最多保留的念头条数（原型限制）。
const CAPTURE_MAX: usize = 5;

/// 三档响应式布局，断点取 `layout.breakpoint.*` 两个 token。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutMode {
    /// >= expanded：三栏（收件箱 / 阅读器 / 快速捕获）。
    Three,
    /// >= compact：两栏（收件箱 / 阅读器 + 顶部紧凑捕获条）。
    Two,
    /// < compact：单栏（只显示阅读器 + 紧凑捕获条）。
    One,
}

/// 启动时预置的浮层状态（截图与 UIA 冒烟用）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InitialOverlay {
    /// 不预置。
    None,
    /// 预置命令面板。
    Palette,
    /// 预置删除确认模态。
    Modal,
    /// 预置 Toast。
    Toast,
}

/// 启动配置。
#[derive(Clone, Copy)]
pub struct ArenaConfig {
    /// 初始 profile。
    pub profile: Profile,
    /// 应用级 UI 缩放（1.0 / 1.25 / 1.5 / 2.0）。
    pub ui_scale: f32,
    /// 可选的传播演示 override CSS（只用于擂台实验）。
    pub override_css: Option<&'static str>,
    /// 启动时预置的浮层状态。
    pub initial_overlay: InitialOverlay,
}

/// 往 `evidence/arena/events.log` 追加一条事件（UIA/键盘流程测试核对用）。
pub fn log_event(line: &str) {
    let path = crate::evidence_dir("arena").join("events.log");
    if let Ok(mut file) = OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(file, "{line}");
    }
}

/// 清空事件日志（每个进程开始时调用）。
pub fn reset_event_log() {
    let path = crate::evidence_dir("arena").join("events.log");
    let _ = std::fs::write(path, "");
}

const SENDERS: [(&str, &str); 8] = [
    ("林知远", "lin@liyunian.example"),
    ("周予同", "zhou@liyunian.example"),
    ("沈青禾", "shen@liyunian.example"),
    ("许明远", "xu@liyunian.example"),
    ("程一念", "cheng@liyunian.example"),
    ("顾清和", "gu@liyunian.example"),
    ("苏砚秋", "su@liyunian.example"),
    ("方既白", "fang@liyunian.example"),
];

const SUBJECTS: [&str; 8] = [
    "关于格律 UI 基座选型与 Windows 首发节奏的讨论纪要",
    "M1.5 复合值契约评审：text-style 与 elevation 的字段确认",
    "主题 token 传播实验：改一个 accent 之后哪些组件跟着变",
    "中文排版回归：标点避头尾、长 URL 与 emoji 回退",
    "收件箱虚拟列表一万行的滚动与键盘选择体验",
    "无障碍冒烟：UI Automation 读到的按钮、开关与列表",
    "请假申请：12 月 29 日半天（已批准）",
    "周五读书会：《设计中的设计》第三章",
];

const PREVIEWS: [&str; 8] = [
    "底座预检报告已合并。三项必须让 lead 知道：工具链、圆角裁剪、邮件正文嵌入……",
    "text-style 的 font_family 必须是角色引用；tracking 在 CSS 里写成带符号 dp……",
    "把 --color-accent-default 覆盖成 #b45309，主按钮、选中项和焦点环是否全部跟随？",
    "长 URL 在无候选断点时会中途断词；标点『，。、』不应出现在行首……",
    "uniform_list 在顶部只构造 10 行；滚到第 9000 项时渲染范围是 [9000, 9010)……",
    "Role::Button + on_click 会注册 AccessKit Click；UIA InvokePattern 能触发并回写名称……",
    "12 月 29 日下午调休半天，工作已交接给同组同事，紧急事项可电话联系……",
    "本周五 18:30 在会议室分享原研哉的设计观，欢迎带一本你喜欢的书来交换……",
];

const BODY_PARAGRAPHS: [&str; 3] = [
    "周末把底座预检与 M1.5 的结论重新过了一遍。格律的目标是只属于理与念的闭集 UI 基座，因此我们比较的不只是“能不能画出界面”，而是 token 能否管理所有设计值、中文输入与无障碍能否成立、以及跨 DPI 与截图回归是否可控。下面是几条需要大家一起确认的判断。",
    "第一，底座只是 rendering base，不是设计系统本身。主题数据、原语、组件和陈列室都归格律；窗口、GPU、文字排版、输入法与无障碍树交给底座，但要在适配层把边界钉死。第二，圆角裁剪和邮件正文是两个真实短板：前者需要约定子内容自担圆角或自建遮罩，后者要尽早做 WebView2 叠加或离屏渲染的原型，不能等业务页面开工再爆。",
    "第三，中文排版目前看是稳的：标点避头尾、长 URL 断行、emoji 回退都在回归样例里。需要继续盯的是输入内核——选区、剪贴板与 IME 是底座能力，但撤销/重做、历史分组、粘贴规则和可注入时钟都得我们自己写。",
];

fn mail_sender(ix: usize) -> (&'static str, &'static str) {
    SENDERS[ix % SENDERS.len()]
}
fn mail_subject(ix: usize) -> &'static str {
    SUBJECTS[ix % SUBJECTS.len()]
}
fn mail_preview(ix: usize) -> &'static str {
    PREVIEWS[ix % PREVIEWS.len()]
}
fn mail_unread(ix: usize) -> bool {
    ix % 5 == 0 || ix == 2
}
fn mail_time(ix: usize) -> String {
    if ix == 0 {
        "今天 09:42".to_string()
    } else if ix == 1 {
        "今天 08:15".to_string()
    } else {
        format!("{}月{}日", 3 + ix % 9, 1 + ix % 27)
    }
}

/// 把主题排版权与颜色应用到元素 builder。
fn styled_text<S: Styled>(s: S, theme: &ArenaTheme, role: Token<TextStyle>, color: Hsla) -> S {
    with_text(s, &theme.text(role), color)
}

fn transparent() -> Hsla {
    gpui::transparent_black()
}

/// 由主题产出的输入框样式（颜色/字体/尺寸全部来自 token）。
pub fn input_style_for(theme: &ArenaTheme) -> InputStyle {
    let attrs = theme.text(TYPE_BODY);
    InputStyle {
        bg: theme.color(BG_SURFACE),
        border: theme.color(BORDER_DEFAULT),
        ring: theme.color(FOCUS_RING),
        text: theme.color(TEXT_PRIMARY),
        placeholder: theme.color(TEXT_MUTED),
        selection: theme
            .color(SELECTION_BACKGROUND)
            .opacity(theme.number(OPACITY_3)),
        caret: theme.color(ACCENT_DEFAULT),
        caret_width: theme.dp(BORDER_2),
        underline: theme.dp(BORDER_1),
        height: theme.dp(CONTROL_LG),
        padding_x: theme.dp(SPACE_4),
        padding_y: theme.dp(SPACE_2),
        radius: theme.dp(RADIUS_3),
        font: attrs.font,
        font_size: attrs.size,
        line_height: attrs.line_height,
        weight: attrs.weight,
    }
}

/// 按钮语义变体；每个变体的 bg/hover/active/fg/border 都取语义 token。
#[derive(Clone, Copy)]
pub enum ButtonKind {
    /// 主操作：accent.default → hover → pressed。
    Primary,
    /// 次操作：bg.surface + border.subtle。
    Secondary,
    /// 危险操作：danger.default → hover → pressed。
    Danger,
    /// 幽灵按钮：透明底 + 状态层。
    Ghost,
}

/// 主题化按钮：focus_visible 用 focus.ring，hover/active 用状态 token。
fn button(
    theme: &ArenaTheme,
    id: impl Into<gpui::ElementId>,
    label: impl Into<SharedString>,
    kind: ButtonKind,
    focus: &FocusHandle,
    on_click: impl Fn(&ClickEvent, &mut Window, &mut App) + 'static,
) -> Stateful<Div> {
    let (bg, hover, pressed, fg, border) = match kind {
        ButtonKind::Primary => (
            theme.color(ACCENT_DEFAULT),
            theme.color(ACCENT_HOVER),
            theme.color(ACCENT_PRESSED),
            theme.color(TEXT_ONACCENT),
            theme.color(ACCENT_DEFAULT),
        ),
        ButtonKind::Secondary => (
            theme.color(BG_SURFACE),
            theme.color(BG_SUBTLE),
            theme.color(STATE_PRESSED),
            theme.color(TEXT_PRIMARY),
            theme.color(BORDER_SUBTLE),
        ),
        ButtonKind::Danger => (
            theme.color(DANGER_DEFAULT),
            theme.color(DANGER_HOVER),
            theme.color(DANGER_PRESSED),
            theme.color(DANGER_ON),
            theme.color(DANGER_DEFAULT),
        ),
        ButtonKind::Ghost => (
            transparent(),
            theme.color(STATE_HOVER),
            theme.color(STATE_PRESSED),
            theme.color(TEXT_SECONDARY),
            transparent(),
        ),
    };
    let ring = theme.color(FOCUS_RING);
    let attrs = theme.text(TYPE_LABEL);
    let label: SharedString = label.into();
    let el = div()
        .id(id)
        .h(theme.dp(CONTROL_MD))
        .px(theme.dp(SPACE_4))
        .rounded(theme.dp(RADIUS_3))
        .border_1()
        .border_color(border)
        .bg(bg)
        .flex()
        .items_center()
        .justify_center()
        .gap(theme.dp(SPACE_2))
        .cursor_pointer()
        .track_focus(focus)
        .focus_visible(move |s| s.border_color(ring))
        .hover(move |s| s.bg(hover))
        .active(move |s| s.bg(pressed))
        .role(Role::Button)
        .aria_label(label.clone())
        .on_click(on_click);
    with_text(el, &attrs, fg).child(label)
}

/// 命令面板里的命令。
#[derive(Clone, Copy)]
enum Command {
    Profile(Profile),
    Scale(f32),
    OpenDeleteModal,
    FocusCapture,
    FocusInbox,
    CloseOverlay,
}

fn commands() -> Vec<Command> {
    let mut list = Vec::new();
    for profile in Profile::ALL {
        list.push(Command::Profile(profile));
    }
    for scale in [1.0_f32, 1.25, 1.5, 2.0] {
        list.push(Command::Scale(scale));
    }
    list.push(Command::OpenDeleteModal);
    list.push(Command::FocusCapture);
    list.push(Command::FocusInbox);
    list.push(Command::CloseOverlay);
    list
}

impl Command {
    fn label(self) -> String {
        match self {
            Command::Profile(profile) => format!("切换主题：{}", profile.label()),
            Command::Scale(scale) => format!("界面缩放：{}%", (scale * 100.0).round() as i32),
            Command::OpenDeleteModal => "打开删除确认对话框".to_string(),
            Command::FocusCapture => "聚焦快速捕获输入".to_string(),
            Command::FocusInbox => "聚焦收件箱列表".to_string(),
            Command::CloseOverlay => "关闭命令面板".to_string(),
        }
    }

    fn shortcut(self) -> &'static str {
        match self {
            Command::Profile(_) => "主题",
            Command::Scale(_) => "缩放",
            Command::OpenDeleteModal => "模态",
            Command::FocusCapture => "焦点",
            Command::FocusInbox => "焦点",
            Command::CloseOverlay => "Esc",
        }
    }
}

/// 擂台页面视图。
pub struct ArenaView {
    theme: ArenaTheme,
    ui_scale: f32,
    override_css: Option<&'static str>,
    root_focus: FocusHandle,
    inbox_focus: FocusHandle,
    reply_focus: FocusHandle,
    forward_focus: FocusHandle,
    delete_focus: FocusHandle,
    palette_focus: FocusHandle,
    save_focus: FocusHandle,
    clear_focus: FocusHandle,
    profile_focus: [FocusHandle; 4],
    modal_cancel_focus: FocusHandle,
    modal_confirm_focus: FocusHandle,
    capture_input: Entity<TextInput>,
    scroll_handle: UniformListScrollHandle,
    selected: usize,
    palette_open: bool,
    palette_selected: usize,
    modal_open: bool,
    modal_return_focus: Option<FocusHandle>,
    toast: Option<(u64, SharedString)>,
    toast_seq: u64,
    thoughts: VecDeque<(String, String)>,
    /// benchmark 用：uniform_list processor 构造过的行数累计。
    pub rows_built: usize,
    /// 进程起点到第一次 on_next_frame 回调的毫秒数（启动测量用）。
    first_frame_ms: Option<f64>,
}

impl ArenaView {
    /// 创建页面：加载主题、注册焦点句柄、创建输入框并把初始焦点放到收件箱列表。
    pub fn new(config: ArenaConfig, window: &mut Window, cx: &mut Context<Self>) -> Self {
        let theme = ArenaTheme::load(config.profile, config.ui_scale, config.override_css)
            .unwrap_or_else(|error| panic!("arena 主题准备失败: {error}"));
        let style = input_style_for(&theme);
        let theme_for_thread = theme.clone();
        let redraw = cx.weak_entity();
        let capture_input = cx.new(|cx| TextInput::new(cx, style, "记下一个念头…"));
        let _ = (theme_for_thread, redraw);
        let root_focus = cx.focus_handle().tab_index(0).tab_stop(false);
        let inbox_focus = cx.focus_handle().tab_index(1).tab_stop(true);
        let capture_focus = capture_input.read(cx).handle().clone();
        let _ = capture_focus;
        let reply_focus = cx.focus_handle().tab_index(2).tab_stop(true);
        let forward_focus = cx.focus_handle().tab_index(3).tab_stop(true);
        let delete_focus = cx.focus_handle().tab_index(4).tab_stop(true);
        let palette_focus = cx.focus_handle().tab_index(5).tab_stop(true);
        let save_focus = cx.focus_handle().tab_index(6).tab_stop(true);
        let clear_focus = cx.focus_handle().tab_index(7).tab_stop(true);
        let profile_focus = [
            cx.focus_handle().tab_index(8).tab_stop(true),
            cx.focus_handle().tab_index(9).tab_stop(true),
            cx.focus_handle().tab_index(10).tab_stop(true),
            cx.focus_handle().tab_index(11).tab_stop(true),
        ];
        let modal_cancel_focus = cx.focus_handle().tab_index(12).tab_stop(true);
        let modal_confirm_focus = cx.focus_handle().tab_index(13).tab_stop(true);
        let (palette_open, palette_selected, modal_open, modal_return_focus, toast) =
            match config.initial_overlay {
                InitialOverlay::None => (false, 0, false, None, None),
                InitialOverlay::Palette => (true, 0, false, None, None),
                InitialOverlay::Modal => (false, 0, true, Some(delete_focus.clone()), None),
                InitialOverlay::Toast => (
                    false,
                    0,
                    false,
                    None,
                    Some((0, SharedString::from("已记下念头"))),
                ),
            };
        if modal_open {
            let cancel = modal_cancel_focus.clone();
            window.focus(&cancel, cx);
        } else {
            let inbox_focus_for_window = inbox_focus.clone();
            window.focus(&inbox_focus_for_window, cx);
        }
        // 第一帧呈现前回调：记录从进程起点到首帧可用的耗时。
        cx.on_next_frame(window, |this, _window, _cx| {
            if this.first_frame_ms.is_none() {
                this.first_frame_ms = elapsed_since_start();
            }
        });
        Self {
            theme,
            ui_scale: config.ui_scale,
            override_css: config.override_css,
            root_focus,
            inbox_focus,
            reply_focus,
            forward_focus,
            delete_focus,
            palette_focus,
            save_focus,
            clear_focus,
            profile_focus,
            modal_cancel_focus,
            modal_confirm_focus,
            capture_input,
            scroll_handle: UniformListScrollHandle::new(),
            selected: 0,
            palette_open,
            palette_selected,
            modal_open,
            modal_return_focus,
            toast,
            toast_seq: 0,
            thoughts: VecDeque::new(),
            rows_built: 0,
            first_frame_ms: None,
        }
    }

    /// 只读访问当前主题（bench/截图核对用）。
    pub fn theme(&self) -> &ArenaTheme {
        &self.theme
    }

    /// 当前选中的邮件下标。
    pub fn selected(&self) -> usize {
        self.selected
    }

    /// 快速捕获输入框的焦点句柄。
    pub fn capture_focus(&self, cx: &App) -> FocusHandle {
        self.capture_input.read(cx).handle().clone()
    }

    /// 收件箱列表的焦点句柄。
    pub fn inbox_focus(&self) -> &FocusHandle {
        &self.inbox_focus
    }

    /// 进程起点到首帧回调的毫秒数（若已经发生）。
    pub fn first_frame_ms(&self) -> Option<f64> {
        self.first_frame_ms
    }

    /// 快速捕获输入框当前文本（benchmark 验证按键确实进入 TextInput 用）。
    pub fn capture_text(&self, cx: &App) -> String {
        self.capture_input.read(cx).content().to_string()
    }

    /// 已构造的虚拟列表行数（benchmark 用）。
    pub fn row_build_count(&self) -> usize {
        self.rows_built
    }

    /// 清零行构造计数。
    pub fn reset_rows_built(&mut self) {
        self.rows_built = 0;
    }

    /// 跳到指定邮件并清零行构造计数（benchmark 用）。
    pub fn jump_to(&mut self, ix: usize) {
        self.selected = ix.min(INBOX_TOTAL - 1);
        self.scroll_handle
            .scroll_to_item(self.selected, ScrollStrategy::Top);
        self.rows_built = 0;
    }

    fn reload_theme(&mut self, profile: Profile, ui_scale: f32, cx: &mut Context<Self>) {
        match ArenaTheme::load(profile, ui_scale, self.override_css) {
            Ok(theme) => {
                let style = input_style_for(&theme);
                self.theme = theme;
                self.ui_scale = ui_scale;
                self.capture_input
                    .update(cx, |input, cx| input.set_style(style, cx));
                log_event(&format!(
                    "profile_changed:{} scale:{}",
                    profile.key(),
                    ui_scale
                ));
                cx.notify();
            }
            Err(error) => {
                log_event(&format!("theme_load_failed: {error}"));
            }
        }
    }

    fn set_profile(&mut self, profile: Profile, _window: &mut Window, cx: &mut Context<Self>) {
        if profile != self.theme.profile {
            let scale = self.ui_scale;
            self.reload_theme(profile, scale, cx);
            self.show_toast(format!("主题：{}", profile.label()), cx);
        }
    }

    fn set_scale(&mut self, scale: f32, _window: &mut Window, cx: &mut Context<Self>) {
        let profile = self.theme.profile;
        self.reload_theme(profile, scale, cx);
        self.show_toast(format!("界面缩放：{}%", (scale * 100.0).round() as i32), cx);
    }

    fn show_toast(&mut self, text: impl Into<SharedString>, cx: &mut Context<Self>) {
        self.toast_seq += 1;
        let seq = self.toast_seq;
        self.toast = Some((seq, text.into()));
        cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TOAST_DWELL).await;
            this.update(cx, |this, cx| {
                if this
                    .toast
                    .as_ref()
                    .is_some_and(|(current, _)| *current == seq)
                {
                    this.toast = None;
                    cx.notify();
                }
            })
            .ok();
        })
        .detach();
        cx.notify();
    }

    fn select_mail(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if ix >= INBOX_TOTAL {
            return;
        }
        self.selected = ix;
        self.scroll_handle
            .scroll_to_item(ix, ScrollStrategy::Center);
        window.focus(&self.inbox_focus, cx);
        log_event(&format!("mail_selected:{ix}"));
        cx.notify();
    }

    fn move_selection(&mut self, delta: isize, cx: &mut Context<Self>) {
        if self.palette_open {
            let count = commands().len();
            let current = self.palette_selected as isize;
            self.palette_selected = (current + delta).clamp(0, count as isize - 1) as usize;
            cx.notify();
            return;
        }
        if self.modal_open {
            return;
        }
        let next = (self.selected as isize + delta).clamp(0, INBOX_TOTAL as isize - 1) as usize;
        if next != self.selected {
            self.selected = next;
            self.scroll_handle
                .scroll_to_item(next, ScrollStrategy::Center);
            log_event(&format!("mail_selected:{next}"));
            cx.notify();
        }
    }

    fn open_palette(&mut self, cx: &mut Context<Self>) {
        if self.modal_open || self.palette_open {
            return;
        }
        self.palette_open = true;
        self.palette_selected = 0;
        log_event("palette_opened");
        cx.notify();
    }

    fn close_palette(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette_open {
            self.palette_open = false;
            log_event("palette_closed");
            window.focus(&self.inbox_focus, cx);
            cx.notify();
        }
    }

    fn open_modal(
        &mut self,
        return_focus: Option<FocusHandle>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        self.palette_open = false;
        self.modal_open = true;
        self.modal_return_focus = return_focus;
        window.focus(&self.modal_cancel_focus, cx);
        log_event("modal_opened");
        cx.notify();
    }

    fn close_modal(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open {
            self.modal_open = false;
            let focus = self
                .modal_return_focus
                .take()
                .unwrap_or_else(|| self.inbox_focus.clone());
            window.focus(&focus, cx);
            log_event("modal_closed");
            cx.notify();
        }
    }

    fn confirm_delete(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let subject = mail_subject(self.selected);
        log_event(&format!("delete_confirmed:{}", self.selected));
        self.modal_open = false;
        let focus = self
            .modal_return_focus
            .take()
            .unwrap_or_else(|| self.inbox_focus.clone());
        window.focus(&focus, cx);
        self.show_toast(format!("已移入已删除：{subject}（原型不真正改数据）"), cx);
    }

    fn save_thought(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let content = self.capture_input.read(cx).content().trim().to_string();
        if content.is_empty() {
            self.show_toast("先写点什么再记下", cx);
            return;
        }
        self.thoughts
            .push_front((content.clone(), "刚刚".to_string()));
        while self.thoughts.len() > CAPTURE_MAX {
            self.thoughts.pop_back();
        }
        self.capture_input
            .update(cx, |input, cx| input.clear(window, cx));
        log_event(&format!("thought_saved:{}", content.replace('\n', " ")));
        self.show_toast("已记下念头", cx);
        cx.notify();
    }

    fn clear_capture(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.capture_input
            .update(cx, |input, cx| input.clear(window, cx));
        let focus = self.capture_focus(cx);
        window.focus(&focus, cx);
        cx.notify();
    }

    fn execute_command(&mut self, command: Command, window: &mut Window, cx: &mut Context<Self>) {
        log_event(&format!("command_executed:{}", command.label()));
        match command {
            Command::Profile(profile) => {
                self.palette_open = false;
                window.focus(&self.inbox_focus, cx);
                self.set_profile(profile, window, cx);
            }
            Command::Scale(scale) => {
                self.palette_open = false;
                window.focus(&self.inbox_focus, cx);
                self.set_scale(scale, window, cx);
            }
            Command::OpenDeleteModal => {
                let return_focus = self.delete_focus.clone();
                self.open_modal(Some(return_focus), window, cx);
            }
            Command::FocusCapture => {
                self.palette_open = false;
                let focus = self.capture_focus(cx);
                window.focus(&focus, cx);
                cx.notify();
            }
            Command::FocusInbox => {
                self.palette_open = false;
                window.focus(&self.inbox_focus, cx);
                cx.notify();
            }
            Command::CloseOverlay => {
                self.close_palette(window, cx);
            }
        }
    }

    fn run_palette_index(&mut self, ix: usize, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(command) = commands().get(ix).copied() {
            self.execute_command(command, window, cx);
        }
    }

    // ---- 键盘动作 ----

    fn on_toggle_palette(
        &mut self,
        _: &TogglePalette,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if self.palette_open {
            self.close_palette(window, cx);
        } else {
            self.open_palette(cx);
        }
    }

    fn on_close_overlay(&mut self, _: &CloseOverlay, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open {
            self.close_modal(window, cx);
        } else if self.palette_open {
            self.close_palette(window, cx);
        }
    }

    fn on_select_prev(&mut self, _: &SelectPrev, _window: &mut Window, cx: &mut Context<Self>) {
        self.move_selection(-1, cx);
    }

    fn on_select_next(&mut self, _: &SelectNext, _window: &mut Window, cx: &mut Context<Self>) {
        self.move_selection(1, cx);
    }

    fn on_activate(&mut self, _: &Activate, window: &mut Window, cx: &mut Context<Self>) {
        if self.palette_open {
            let ix = self.palette_selected;
            self.run_palette_index(ix, window, cx);
        } else if self.modal_open {
            // 破坏性操作默认落在“取消”，Enter 不直接确认删除。
            self.close_modal(window, cx);
        } else {
            let capture_focused = self.capture_input.read(cx).handle().is_focused(window);
            if capture_focused {
                self.save_thought(window, cx);
            }
        }
    }

    fn on_save_thought(&mut self, _: &SaveThought, window: &mut Window, cx: &mut Context<Self>) {
        if !self.modal_open && !self.palette_open {
            self.save_thought(window, cx);
        }
    }

    fn on_next_focus(&mut self, _: &NextFocus, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open {
            let target = if self.modal_cancel_focus.is_focused(window) {
                self.modal_confirm_focus.clone()
            } else {
                self.modal_cancel_focus.clone()
            };
            window.focus(&target, cx);
        } else if !self.palette_open {
            window.focus_next(cx);
        }
    }

    fn on_quit(&mut self, _: &Quit, _window: &mut Window, cx: &mut Context<Self>) {
        log_event("quit_requested");
        cx.quit();
    }

    fn on_prev_focus(&mut self, _: &PrevFocus, window: &mut Window, cx: &mut Context<Self>) {
        if self.modal_open {
            let target = if self.modal_confirm_focus.is_focused(window) {
                self.modal_cancel_focus.clone()
            } else {
                self.modal_confirm_focus.clone()
            };
            window.focus(&target, cx);
        } else if !self.palette_open {
            window.focus_prev(cx);
        }
    }

    // ---- 渲染：收件箱 ----

    fn mail_row(&self, ix: usize, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let selected = ix == self.selected;
        let (name, _email) = mail_sender(ix);
        let unread = mail_unread(ix);
        let subject = mail_subject(ix);
        let preview = mail_preview(ix);
        let time = mail_time(ix);
        let accent = theme.color(match ix % 3 {
            0 => ACCENT_DEFAULT,
            1 => INFO_DEFAULT,
            _ => SUCCESS_DEFAULT,
        });
        let on_accent = theme.color(ACCENT_ONACCENT);
        let primary = theme.color(TEXT_PRIMARY);
        let secondary = theme.color(TEXT_SECONDARY);
        let muted = theme.color(TEXT_MUTED);
        let selected_bg = theme.color(STATE_SELECTED);
        let hover_bg = theme.color(STATE_HOVER);
        let sender_color = if unread { primary } else { secondary };
        let attrs_caption = theme.text(TYPE_CAPTION);
        let attrs_subject = theme.text(if unread { TYPE_BODYSTRONG } else { TYPE_BODY });
        let row_height = theme.dp(CONTROL_LG).as_f32() + theme.dp(SPACE_5).as_f32();
        let avatar_size = theme.dp(CONTROL_MD);
        let initial: String = name.chars().take(1).collect();
        let aria = SharedString::from(format!(
            "第 {} 封，发件人 {}，主题 {}",
            ix + 1,
            name,
            subject
        ));

        div()
            .id(("mail", ix))
            .role(Role::ListItem)
            .aria_label(aria)
            .aria_selected(selected)
            .aria_position_in_set(ix + 1)
            .aria_size_of_set(INBOX_TOTAL)
            .h(px(row_height))
            .w_full()
            .px(theme.dp(SPACE_4))
            .py(theme.dp(SPACE_3))
            .flex()
            .items_center()
            .gap(theme.dp(SPACE_3))
            .bg(if selected { selected_bg } else { transparent() })
            .hover(move |s| s.bg(if selected { selected_bg } else { hover_bg }))
            .cursor_pointer()
            .on_click(
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.select_mail(ix, window, cx)
                }),
            )
            .child(
                with_text(
                    div()
                        .size(avatar_size)
                        .flex()
                        .items_center()
                        .justify_center()
                        .rounded(theme.dp(RADIUS_FULL))
                        .bg(accent),
                    &theme.text(TYPE_CAPTION),
                    on_accent,
                )
                .child(initial),
            )
            .child(
                div()
                    .flex_1()
                    .min_w(px(0.0))
                    .flex()
                    .flex_col()
                    .gap(theme.dp(SPACE_1))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .gap(theme.dp(SPACE_2))
                            .child(styled_text(div(), theme, TYPE_LABEL, sender_color).child(name))
                            .child(
                                with_text(
                                    div().flex_1().min_w(px(0.0)).overflow_hidden(),
                                    &attrs_caption,
                                    muted,
                                )
                                .whitespace_nowrap()
                                .text_ellipsis()
                                .child(time),
                            ),
                    )
                    .child(
                        with_text(div().w_full(), &attrs_subject, primary)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(if unread {
                                format!("● {subject}")
                            } else {
                                subject.to_string()
                            }),
                    )
                    .child(
                        styled_text(div().w_full(), theme, TYPE_CAPTION, muted)
                            .overflow_hidden()
                            .whitespace_nowrap()
                            .text_ellipsis()
                            .child(preview.to_string()),
                    ),
            )
    }

    /// 四个 profile 的切换按钮（真实 token 主题切换入口）。
    fn profile_tabs(&self, cx: &mut Context<Self>) -> Vec<AnyElement> {
        let mut tabs = Vec::new();
        for (ix, profile) in Profile::ALL.into_iter().enumerate() {
            let current = profile == self.theme.profile;
            let focus = self.profile_focus[ix].clone();
            let kind = if current {
                ButtonKind::Primary
            } else {
                ButtonKind::Secondary
            };
            let btn = button(
                &self.theme,
                ("profile-tab", ix),
                profile.label(),
                kind,
                &focus,
                cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.set_profile(profile, window, cx)
                }),
            );
            tabs.push(btn.into_any_element());
        }
        tabs
    }

    fn inbox_pane(&self, narrow: bool, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let sidebar_units = if narrow { 2.5 } else { 3.0 };
        let sidebar_width = theme.dp(SPACE_10).as_f32() * sidebar_units;
        let ring = theme.color(FOCUS_RING);
        let list = uniform_list(
            "inbox-list",
            INBOX_TOTAL,
            cx.processor(|this: &mut ArenaView, range: Range<usize>, _window, _cx| {
                this.rows_built += range.len();
                range
                    .map(|ix| this.mail_row(ix, _cx).into_any_element())
                    .collect::<Vec<_>>()
            }),
        )
        .track_scroll(&self.scroll_handle)
        .w_full()
        .h_full();

        div()
            .w(px(sidebar_width))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.color(BG_SURFACE))
            .border_r_1()
            .border_color(theme.color(BORDER_SUBTLE))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme.dp(SPACE_3))
                    .p(theme.dp(SPACE_5))
                    .child(
                        div()
                            .flex()
                            .items_center()
                            .justify_between()
                            .child(
                                styled_text(div(), theme, TYPE_TITLE, theme.color(TEXT_PRIMARY))
                                    .child("理与念 · 格律"),
                            )
                            .child(
                                styled_text(div(), theme, TYPE_CAPTION, theme.color(TEXT_MUTED))
                                    .child("M3 擂台"),
                            ),
                    )
                    .child(
                        div().flex().items_center().gap(theme.dp(SPACE_2)).child(
                            styled_text(div(), theme, TYPE_CAPTION, theme.color(TEXT_SECONDARY))
                                .child("统一收件箱 · 10,000 封"),
                        ),
                    )
                    .child(
                        div()
                            .flex()
                            .flex_wrap()
                            .items_center()
                            .gap(theme.dp(SPACE_2))
                            .children(self.profile_tabs(cx)),
                    ),
            )
            .child(
                div()
                    .id("inbox-list")
                    .role(Role::List)
                    .aria_label("收件箱邮件列表，共 10000 封")
                    .flex_1()
                    .min_h(px(0.0))
                    .w_full()
                    .border_t_1()
                    .border_b_1()
                    .border_color(theme.color(BORDER_SUBTLE))
                    .track_focus(&self.inbox_focus)
                    .focus_visible(move |s| s.border_color(ring))
                    .child(list),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_between()
                    .px(theme.dp(SPACE_5))
                    .py(theme.dp(SPACE_3))
                    .child(
                        styled_text(div(), theme, TYPE_CAPTION, theme.color(TEXT_MUTED))
                            .child("uniform_list · 虚拟列表"),
                    )
                    .child(
                        styled_text(div(), theme, TYPE_CAPTION, theme.color(TEXT_SECONDARY))
                            .child(format!("选中第 {} 封", self.selected + 1)),
                    ),
            )
    }

    // ---- 渲染：阅读器 ----

    fn reader_toolbar(&self, layout: LayoutMode, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let (name, _) = mail_sender(self.selected);
        let mut row = div()
            .flex()
            .items_center()
            .gap(theme.dp(SPACE_3))
            .px(theme.dp(SPACE_5))
            .py(theme.dp(SPACE_3))
            .border_b_1()
            .border_color(theme.color(BORDER_SUBTLE))
            .bg(theme.color(BG_CANVAS))
            .child(styled_text(div(), theme, TYPE_TITLE, theme.color(TEXT_PRIMARY)).child("阅读"))
            .child(
                styled_text(div(), theme, TYPE_CAPTION, theme.color(TEXT_MUTED))
                    .max_w(px(theme.dp(SPACE_10).as_f32() * 3.0))
                    .overflow_hidden()
                    .whitespace_nowrap()
                    .text_ellipsis()
                    .child(format!("第 {} 封 · {}", self.selected + 1, name)),
            )
            .child(div().flex_1());
        if layout != LayoutMode::One {
            row = row.child(button(
                theme,
                "reply-btn",
                "回复",
                ButtonKind::Secondary,
                &self.reply_focus,
                cx.listener(|_this, _: &ClickEvent, _window, cx| {
                    log_event("reply_clicked");
                    let _ = cx;
                }),
            ));
            row = row.child(button(
                theme,
                "forward-btn",
                "转发",
                ButtonKind::Secondary,
                &self.forward_focus,
                cx.listener(|_this, _: &ClickEvent, _window, cx| {
                    log_event("forward_clicked");
                    let _ = cx;
                }),
            ));
        }
        row = row.child(button(
            theme,
            "delete-btn",
            "删除…",
            ButtonKind::Danger,
            &self.delete_focus,
            cx.listener(|this, _: &ClickEvent, window, cx| {
                let return_focus = this.delete_focus.clone();
                this.open_modal(Some(return_focus), window, cx);
            }),
        ));
        row = row.child(button(
            theme,
            "palette-btn",
            "命令面板",
            ButtonKind::Secondary,
            &self.palette_focus,
            cx.listener(|this, _: &ClickEvent, window, cx| {
                if this.palette_open {
                    this.close_palette(window, cx);
                } else {
                    this.open_palette(cx);
                }
            }),
        ));
        row
    }

    fn email_card(&self, cx: &mut Context<Self>) -> Stateful<Div> {
        let theme = &self.theme;
        let (name, email) = mail_sender(self.selected);
        let subject = mail_subject(self.selected);
        let time = mail_time(self.selected);
        let elev = theme.elevation(ELEVATION_RAISED);
        let border = elev.border.unwrap_or_else(|| theme.color(BORDER_SUBTLE));
        let primary = theme.color(TEXT_PRIMARY);
        let secondary = theme.color(TEXT_SECONDARY);
        let muted = theme.color(TEXT_MUTED);
        let accent = theme.color(ACCENT_DEFAULT);
        let attrs_body = theme.text(TYPE_BODY);
        // 主题只有 font.ui / font.mono 被 type.* 引用；font.emoji 是独立字体角色，这里显式用它渲染一行，
        // 作为“emoji 优先路由”与 Noto Color Emoji（CBDT）实际呈现的观察样例。
        let attrs_emoji = TextAttrs {
            font: theme.font(FONT_EMOJI),
            ..attrs_body.clone()
        };
        let _ = cx;

        let mut card = div()
            .id("mail-card")
            .role(Role::Group)
            .aria_label("邮件正文")
            .w_full()
            .flex()
            .flex_col()
            .gap(theme.dp(SPACE_4))
            .bg(elev.surface)
            .border_1()
            .border_color(border)
            .rounded(theme.dp(RADIUS_5))
            .shadow(elev.shadows)
            .p(theme.dp(SPACE_6))
            .child(styled_text(div(), theme, TYPE_HEADING, primary).child(subject))
            .child(
                div()
                    .flex()
                    .items_center()
                    .flex_wrap()
                    .gap(theme.dp(SPACE_3))
                    .child(
                        styled_text(div(), theme, TYPE_LABEL, secondary)
                            .child(format!("{} <{}>", name, email)),
                    )
                    .child(styled_text(div(), theme, TYPE_CAPTION, muted).child(time))
                    .child(
                        styled_text(div(), theme, TYPE_CAPTION, secondary)
                            .px(theme.dp(SPACE_3))
                            .py(theme.dp(SPACE_1))
                            .rounded(theme.dp(RADIUS_FULL))
                            .bg(theme.color(BG_SUBTLE))
                            .child("收件箱"),
                    )
                    .child(
                        styled_text(div(), theme, TYPE_CAPTION, secondary)
                            .px(theme.dp(SPACE_3))
                            .py(theme.dp(SPACE_1))
                            .rounded(theme.dp(RADIUS_FULL))
                            .bg(theme.color(BG_SUBTLE))
                            .child("重要"),
                    ),
            )
            .child(
                div()
                    .w_full()
                    .h(theme.dp(BORDER_1))
                    .bg(theme.color(BORDER_SUBTLE)),
            );
        card = card
            .child(styled_text(div().w_full(), theme, TYPE_BODY, secondary).child("各位好："))
            // Emoji 夹具放在正文前部，保证 100% 截图可见；用于观察 FontStack 回退与 CBDT 彩色字形的实际表现。
            .child(
                styled_text(div().w_full(), theme, TYPE_BODY, primary)
                    .child("Emoji 夹具：❤️ ⚠️ ☀️ 1️⃣ 🇨🇳 👍🏽 👨‍👩‍👧‍👦 🧑‍💻 ⭐ ✅ ❌ ｜ 纯文字：✓ ❤"),
            )
            // font.emoji 角色行：与上一行同一批 emoji，但主字体是 Noto Color Emoji（CBDT/CBLC）。
            .child(
                with_text(div().w_full(), &attrs_emoji, primary)
                    .child("Emoji 角色（font.emoji 链）：❤️ ⚠️ ☀️ 1️⃣ 🇨🇳 👍🏽 🧑‍💻 ⭐ ✅ ❌ 🚩"),
            );
        for paragraph in BODY_PARAGRAPHS {
            card = card.child(with_text(div().w_full(), &attrs_body, primary).child(paragraph));
        }
        card = card
            .child(styled_text(div(), theme, TYPE_TITLE, primary).child("一、底座预检的三条硬结论"))
            .child(
                styled_text(div(), theme, TYPE_BODY, secondary)
                    .child("• 工具链：GPUI 0.3.0 的 gpui-macros 需要 Rust 1.101.0；仓库根仍固定 1.99.0，是否抬版本等底座拍板。"),
            )
            .child(
                styled_text(div(), theme, TYPE_BODY, secondary)
                    .child("• 圆角裁剪：GPUI 的 ContentMask 只有矩形；圆角容器里的子内容需要自担圆角或自建遮罩。"),
            )
            .child(
                styled_text(div(), theme, TYPE_BODY, secondary)
                    .child("• 邮件正文：Windows 上 D3D11 渲染器忽略 NativeViews，原生视图嵌入不成立；需要 WebView2 叠加或离屏渲染。"),
            )
            .child(
                div()
                    .w_full()
                    .border_l_3()
                    .border_color(accent)
                    .pl(theme.dp(SPACE_4))
                    .py(theme.dp(SPACE_2))
                    .child(
                        styled_text(div().w_full(), theme, TYPE_BODY, secondary).child(
                            "不能等到业务页面开工才第一次验证底座能力：IME、无障碍、圆角阴影与长列表，都要在最前面用真实主题跑通。",
                        ),
                    ),
            )
            .child(
                with_text(
                    div()
                        .w_full()
                        .bg(theme.color(BG_SUBTLE))
                        .rounded(theme.dp(RADIUS_3))
                        .p(theme.dp(SPACE_4))
                        .flex()
                        .flex_col()
                        .gap(theme.dp(SPACE_2))
                        .child("cargo run -q --bin arena -- --mode shot --profile light --scale 1.0")
                        .child("https://example.com/very/long/path/that/keeps/going/and/going/without/a/break"),
                    &theme.text(TYPE_CODE),
                    primary,
                ),
            )
            .child(
                styled_text(div().w_full(), theme, TYPE_BODY, primary).child(
                    "状态：已读 ✅ · 优先级：高 🚩 · Emoji 跟随 FontStack 回退。混排：Hello, 理与念! 中文与 English 交替出现，标点：，。！？；：「引号」（全角括号）。",
                ),
            )
;
        card
    }

    fn reader_pane(&self, layout: LayoutMode, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let mut reader = div()
            .flex_1()
            .min_w(px(0.0))
            .h_full()
            .flex()
            .flex_col()
            .bg(theme.color(BG_CANVAS));
        if layout != LayoutMode::Three {
            reader = reader.child(self.compact_capture_bar(cx));
        }
        // 单栏（One）没有侧栏，主题切换标签是固定在左下角的浮条；给滚动内容留出底部空间，
        // 让最后几行正文能滚到浮条上方，不被盖住。
        let bottom_pad = if layout == LayoutMode::One {
            theme.dp(SPACE_10)
        } else {
            theme.dp(SPACE_6)
        };
        reader = reader.child(self.reader_toolbar(layout, cx)).child(
            div()
                .id("reader-scroll")
                .overflow_y_scroll()
                .flex_1()
                .min_h(px(0.0))
                .w_full()
                .child(
                    div()
                        .p(theme.dp(SPACE_6))
                        .pb(bottom_pad)
                        .child(self.email_card(cx)),
                ),
        );
        reader
    }

    // ---- 渲染：快速捕获 ----

    fn capture_controls(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let capture_value = SharedString::from(self.capture_input.read(cx).content().to_string());
        let value_for_label = capture_value.clone();
        div()
            .flex()
            .flex_col()
            .gap(theme.dp(SPACE_3))
            .child(
                div()
                    .id("capture-field")
                    .role(Role::TextInput)
                    .aria_label("快速捕获输入")
                    .aria_placeholder("记下一个念头…")
                    .aria_value(value_for_label)
                    .child(self.capture_input.clone()),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .gap(theme.dp(SPACE_3))
                    .child(button(
                        theme,
                        "save-thought-btn",
                        "记下念头",
                        ButtonKind::Primary,
                        &self.save_focus,
                        cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.save_thought(window, cx)
                        }),
                    ))
                    .child(button(
                        theme,
                        "clear-thought-btn",
                        "清空",
                        ButtonKind::Ghost,
                        &self.clear_focus,
                        cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.clear_capture(window, cx)
                        }),
                    )),
            )
    }

    fn compact_capture_bar(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let capture_value = SharedString::from(self.capture_input.read(cx).content().to_string());
        div()
            .w_full()
            .flex()
            .items_center()
            .gap(theme.dp(SPACE_3))
            .px(theme.dp(SPACE_5))
            .py(theme.dp(SPACE_3))
            .border_b_1()
            .border_color(theme.color(BORDER_SUBTLE))
            .bg(theme.color(BG_SURFACE))
            .child(
                div()
                    .id("compact-capture-field")
                    .role(Role::TextInput)
                    .aria_label("快速捕获输入")
                    .aria_placeholder("记下一个念头…")
                    .aria_value(capture_value)
                    .flex_1()
                    .min_w(px(0.0))
                    .child(self.capture_input.clone()),
            )
            .child(button(
                theme,
                "compact-save-thought-btn",
                "记下念头",
                ButtonKind::Primary,
                &self.save_focus,
                cx.listener(|this, _: &ClickEvent, window, cx| this.save_thought(window, cx)),
            ))
    }

    fn capture_pane(&self, cx: &mut Context<Self>) -> Div {
        let theme = &self.theme;
        let capture_width = theme.dp(SPACE_10).as_f32() * 3.5;
        let mut pane = div()
            .w(px(capture_width))
            .h_full()
            .flex()
            .flex_col()
            .gap(theme.dp(SPACE_4))
            .p(theme.dp(SPACE_5))
            .bg(theme.color(BG_SURFACE))
            .border_l_1()
            .border_color(theme.color(BORDER_SUBTLE))
            .child(
                div()
                    .flex()
                    .flex_col()
                    .gap(theme.dp(SPACE_1))
                    .child(
                        styled_text(div(), theme, TYPE_TITLE, theme.color(TEXT_PRIMARY))
                            .child("快速捕获"),
                    )
                    .child(
                        styled_text(div(), theme, TYPE_CAPTION, theme.color(TEXT_MUTED))
                            .child("记下念头，稍后整理"),
                    ),
            )
            .child(self.capture_controls(cx))
            .child(
                div().flex().flex_col().gap(theme.dp(SPACE_2)).child(
                    styled_text(div(), theme, TYPE_LABEL, theme.color(TEXT_SECONDARY))
                        .child("最近记下的念头"),
                ),
            );
        if self.thoughts.is_empty() {
            pane = pane.child(
                styled_text(div(), theme, TYPE_CAPTION, theme.color(TEXT_MUTED))
                    .child("还没有念头。输入内容后点「记下念头」或按 Ctrl+Enter。"),
            );
        } else {
            for (text, time) in self.thoughts.iter() {
                pane = pane.child(
                    div()
                        .w_full()
                        .flex()
                        .flex_col()
                        .gap(theme.dp(SPACE_1))
                        .px(theme.dp(SPACE_3))
                        .py(theme.dp(SPACE_2))
                        .rounded(theme.dp(RADIUS_3))
                        .bg(theme.color(BG_SUBTLE))
                        .child(
                            styled_text(
                                div().w_full(),
                                theme,
                                TYPE_BODY,
                                theme.color(TEXT_PRIMARY),
                            )
                            .child(text.clone()),
                        )
                        .child(
                            styled_text(div(), theme, TYPE_CAPTION, theme.color(TEXT_MUTED))
                                .child(time.clone()),
                        ),
                );
            }
        }
        // 四个 elevation 等级的小卡片：同一画面上展示 flat / raised / overlay / modal 的阴影配方。
        pane = pane.child(
            div().flex().flex_col().gap(theme.dp(SPACE_2)).child(
                styled_text(div(), theme, TYPE_LABEL, theme.color(TEXT_SECONDARY))
                    .child("抬升等级（elevation.*）"),
            ),
        );
        for (label, token) in [
            ("flat", ELEVATION_FLAT),
            ("raised", ELEVATION_RAISED),
            ("overlay", ELEVATION_OVERLAY),
            ("modal", ELEVATION_MODAL),
        ] {
            let elev = theme.elevation(token);
            let mut tile = div()
                .w_full()
                .h(px(
                    theme.dp(CONTROL_LG).as_f32() + theme.dp(SPACE_2).as_f32()
                ))
                .px(theme.dp(SPACE_4))
                .flex()
                .items_center()
                .justify_between()
                .rounded(theme.dp(RADIUS_4))
                .bg(elev.surface)
                .shadow(elev.shadows)
                .child(
                    styled_text(div(), theme, TYPE_LABEL, theme.color(TEXT_PRIMARY)).child(label),
                );
            if let Some(border) = elev.border {
                tile = tile.border_1().border_color(border);
            }
            pane = pane.child(tile);
        }
        pane = pane.child(
            div()
                .flex_1()
                .min_h(px(0.0))
                .flex()
                .flex_col()
                .justify_end()
                .child(
                    styled_text(div().w_full(), theme, TYPE_CAPTION, theme.color(TEXT_MUTED)).child(format!(
                        "profile={} · ui_scale={} · 快捷键：Ctrl+K 命令面板 · Ctrl+Enter 记下念头 · Tab 移动焦点",
                        theme.profile.key(),
                        theme.ui_scale
                    )),
                ),
        );
        pane
    }

    // ---- 渲染：浮层（命令面板 / 模态 / Toast） ----

    fn palette_overlay(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let viewport = window.viewport_size();
        let vw = viewport.width.as_f32();
        let elev = theme.elevation(ELEVATION_OVERLAY);
        let border = elev.border.unwrap_or_else(|| theme.color(BORDER_SUBTLE));
        let commands = commands();
        let selected = self.palette_selected.min(commands.len().saturating_sub(1));
        let attrs_label = theme.text(TYPE_LABEL);
        let attrs_caption = theme.text(TYPE_CAPTION);
        let primary = theme.color(TEXT_PRIMARY);
        let muted = theme.color(TEXT_MUTED);
        let on_accent = theme.color(ACCENT_ONACCENT);
        let accent_bg = theme.color(ACCENT_DEFAULT);
        let accent_hover = theme.color(ACCENT_HOVER);
        let hover_bg = theme.color(STATE_HOVER);
        let mut items: Vec<AnyElement> = Vec::new();
        for (ix, command) in commands.iter().enumerate() {
            let label = command.label();
            let shortcut = command.shortcut();
            let is_selected = ix == selected;
            let (bg, fg) = if is_selected {
                (accent_bg, on_accent)
            } else {
                (transparent(), primary)
            };
            let hover = if is_selected { accent_hover } else { hover_bg };
            let row = div()
                .id(("palette-cmd", ix))
                .role(Role::Button)
                .aria_label(SharedString::from(label.clone()))
                .h(theme.dp(CONTROL_MD))
                .px(theme.dp(SPACE_3))
                .rounded(theme.dp(RADIUS_2))
                .bg(bg)
                .hover(move |s| s.bg(hover))
                .flex()
                .items_center()
                .justify_between()
                .cursor_pointer()
                .on_click(cx.listener(move |this, _: &ClickEvent, window, cx| {
                    this.run_palette_index(ix, window, cx)
                }))
                .child(with_text(div(), &attrs_label, fg).child(label))
                .child(
                    with_text(div(), &attrs_caption, if is_selected { fg } else { muted })
                        .child(shortcut),
                );
            items.push(row.into_any_element());
        }
        let palette = div()
            .id("palette")
            .role(Role::Dialog)
            .aria_label("命令面板")
            .w(theme.logical(560.0))
            .flex()
            .flex_col()
            .gap(theme.dp(SPACE_2))
            .p(theme.dp(SPACE_3))
            .bg(elev.surface)
            .border_1()
            .border_color(border)
            .rounded(theme.dp(RADIUS_5))
            .shadow(elev.shadows)
            .child(
                with_text(
                    div().px(theme.dp(SPACE_3)).py(theme.dp(SPACE_2)),
                    &attrs_caption,
                    muted,
                )
                .child("命令面板 · ↑↓ 选择 · Enter 执行 · Esc 关闭"),
            )
            .children(items);
        deferred(
            anchored()
                .anchor(Anchor::TopCenter)
                .position(point(px(vw / 2.0), theme.dp(SPACE_9)))
                .snap_to_window_with_margin(theme.dp(SPACE_4))
                .child(palette),
        )
        .with_priority(theme.number(LAYER_POPOVER) as usize)
    }

    fn modal_overlay(&self, window: &Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = &self.theme;
        let viewport = window.viewport_size();
        let vw = viewport.width.as_f32();
        let vh = viewport.height.as_f32();
        let elev = theme.elevation(ELEVATION_MODAL);
        let border = elev.border.unwrap_or_else(|| theme.color(BORDER_SUBTLE));
        let subject = mail_subject(self.selected);
        let modal_h = theme.logical(250.0).as_f32();
        let top = ((vh - modal_h) / 2.0).max(theme.dp(SPACE_5).as_f32());
        let card = div()
            .id("delete-modal")
            .role(Role::Dialog)
            .aria_label("删除确认对话框")
            .w(theme.logical(440.0))
            .flex()
            .flex_col()
            .gap(theme.dp(SPACE_4))
            .p(theme.dp(SPACE_6))
            .bg(elev.surface)
            .border_1()
            .border_color(border)
            .rounded(theme.dp(RADIUS_5))
            .shadow(elev.shadows)
            .child(
                styled_text(div(), theme, TYPE_TITLE, theme.color(TEXT_PRIMARY))
                    .child("删除这封邮件？"),
            )
            .child(
                styled_text(
                    div().w_full(),
                    theme,
                    TYPE_BODY,
                    theme.color(TEXT_SECONDARY),
                )
                .child(format!(
                    "将把「{}」移入已删除。原型不会真正修改一万行数据，只记录事件并弹出 Toast。",
                    subject
                )),
            )
            .child(
                div()
                    .flex()
                    .items_center()
                    .justify_end()
                    .gap(theme.dp(SPACE_3))
                    .child(button(
                        theme,
                        "modal-cancel-btn",
                        "取消",
                        ButtonKind::Secondary,
                        &self.modal_cancel_focus,
                        cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.close_modal(window, cx)
                        }),
                    ))
                    .child(button(
                        theme,
                        "modal-confirm-btn",
                        "确认删除",
                        ButtonKind::Danger,
                        &self.modal_confirm_focus,
                        cx.listener(|this, _: &ClickEvent, window, cx| {
                            this.confirm_delete(window, cx)
                        }),
                    )),
            );
        deferred(
            anchored()
                .anchor(Anchor::TopCenter)
                .position(point(px(vw / 2.0), px(top)))
                .snap_to_window_with_margin(theme.dp(SPACE_5))
                .child(card),
        )
        .with_priority(theme.number(LAYER_MODAL) as usize)
    }

    fn toast_overlay(&self, window: &Window) -> impl IntoElement {
        let theme = &self.theme;
        let viewport = window.viewport_size();
        let vw = viewport.width.as_f32();
        let vh = viewport.height.as_f32();
        let elev = theme.elevation(ELEVATION_OVERLAY);
        let border = elev.border.unwrap_or_else(|| theme.color(BORDER_SUBTLE));
        let text = self
            .toast
            .as_ref()
            .map(|(_, text)| text.clone())
            .unwrap_or_default();
        let dot = theme.dp(SPACE_3);
        let toast = div()
            .id("toast")
            .role(Role::Alert)
            .aria_label(text.clone())
            .flex()
            .items_center()
            .gap(theme.dp(SPACE_3))
            .px(theme.dp(SPACE_4))
            .py(theme.dp(SPACE_3))
            .bg(elev.surface)
            .border_1()
            .border_color(border)
            .rounded(theme.dp(RADIUS_4))
            .shadow(elev.shadows)
            .child(
                div()
                    .size(dot)
                    .rounded(theme.dp(RADIUS_FULL))
                    .bg(theme.color(SUCCESS_DEFAULT)),
            )
            .child(styled_text(div(), theme, TYPE_BODY, theme.color(TEXT_PRIMARY)).child(text));
        deferred(
            anchored()
                .anchor(Anchor::BottomRight)
                .position(point(px(vw), px(vh)))
                .snap_to_window_with_margin(theme.dp(SPACE_4))
                .child(toast),
        )
        .with_priority(theme.number(LAYER_TOAST) as usize)
    }
}

impl Render for ArenaView {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let theme = self.theme.clone();
        let viewport = window.viewport_size();
        let vw = viewport.width.as_f32();
        let vh = viewport.height.as_f32();
        let content_dp = vw / theme.ui_scale.max(0.01);
        let expanded = theme.length_dp(BREAKPOINT_EXPANDED);
        let compact = theme.length_dp(BREAKPOINT_COMPACT);
        let layout = if content_dp >= expanded {
            LayoutMode::Three
        } else if content_dp >= compact {
            LayoutMode::Two
        } else {
            LayoutMode::One
        };
        let ring = theme.color(FOCUS_RING);

        let mut root = div()
            .id("arena-root")
            .key_context("Arena")
            .track_focus(&self.root_focus)
            .size_full()
            .w(px(vw))
            .h(px(vh))
            .flex()
            .overflow_hidden()
            .bg(theme.color(BG_CANVAS))
            .font(theme.text(TYPE_BODY).font)
            .text_size(theme.text(TYPE_BODY).size)
            .line_height(theme.text(TYPE_BODY).line_height)
            .text_color(theme.color(TEXT_PRIMARY))
            .role(Role::Application)
            .aria_label("格律 M3 擂台：GPUI 模拟页面")
            .on_action(cx.listener(Self::on_toggle_palette))
            .on_action(cx.listener(Self::on_close_overlay))
            .on_action(cx.listener(Self::on_select_prev))
            .on_action(cx.listener(Self::on_select_next))
            .on_action(cx.listener(Self::on_activate))
            .on_action(cx.listener(Self::on_save_thought))
            .on_action(cx.listener(Self::on_next_focus))
            .on_action(cx.listener(Self::on_prev_focus))
            .on_action(cx.listener(Self::on_quit));

        if layout != LayoutMode::One {
            root = root.child(self.inbox_pane(layout == LayoutMode::Two, cx));
        }
        root = root.child(self.reader_pane(layout, cx));
        if layout == LayoutMode::Three {
            root = root.child(self.capture_pane(cx));
        }

        // 三栏/两栏时主题切换标签在侧栏顶部；单栏（One）没有侧栏，用窗口左下浮条保留切换入口。
        if layout == LayoutMode::One {
            let tabbar = div()
                .id("theme-tabbar")
                .flex()
                .flex_wrap()
                .items_center()
                .gap(theme.dp(SPACE_2))
                .p(theme.dp(SPACE_2))
                .rounded(theme.dp(RADIUS_5))
                .bg(theme.color(BG_OVERLAY))
                .border_1()
                .border_color(theme.color(BORDER_SUBTLE))
                .shadow(theme.elevation(ELEVATION_OVERLAY).shadows)
                .children(self.profile_tabs(cx));
            root = root.child(
                deferred(
                    anchored()
                        .anchor(Anchor::BottomLeft)
                        .position(point(
                            px(theme.dp(SPACE_4).as_f32()),
                            px(vh - theme.dp(SPACE_4).as_f32()),
                        ))
                        .snap_to_window_with_margin(theme.dp(SPACE_4))
                        .child(tabbar),
                )
                .with_priority(theme.number(LAYER_POPOVER) as usize),
            );
        }

        if self.palette_open || self.modal_open {
            let scrim = theme.color(BG_SCRIM);
            root = root.child(
                div()
                    .id("scrim")
                    .absolute()
                    .left(px(0.0))
                    .top(px(0.0))
                    .size_full()
                    .bg(scrim)
                    .occlude()
                    .on_mouse_down(
                        MouseButton::Left,
                        cx.listener(|this, _: &MouseDownEvent, window, cx| {
                            if this.palette_open && !this.modal_open {
                                this.close_palette(window, cx);
                            }
                        }),
                    ),
            );
        }
        if self.palette_open {
            root = root.child(self.palette_overlay(window, cx));
        }
        if self.modal_open {
            root = root.child(self.modal_overlay(window, cx));
        }
        if self.toast.is_some() {
            root = root.child(self.toast_overlay(window));
        }
        let _ = ring;
        root
    }
}
