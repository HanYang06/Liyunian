#![allow(
    clippy::doc_markdown,
    clippy::too_many_lines,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]
//! release 性能基线测量入口（示例二进制，`gelv-ui` test-support）。
//!
//! 用法（在仓库根执行，release 构建；见 `gelv/ui/scripts/perf-baseline.ps1`）：
//!   cargo build --release -p gelv-ui --example perf_baseline --locked
//!   target/release/examples/perf_baseline --mode startup
//!   target/release/examples/perf_baseline --mode startup_view
//!   target/release/examples/perf_baseline --mode switch
//!   target/release/examples/perf_baseline --mode input
//!   target/release/examples/perf_baseline --mode typing
//!   target/release/examples/perf_baseline --mode scroll
//!   target/release/examples/perf_baseline --mode pages
//!   target/release/examples/perf_baseline --mode overlay
//!   target/release/examples/perf_baseline --mode reflow
//!   target/release/examples/perf_baseline --mode hold --scenario idle|heavy|list10k|body --seconds 8
//!
//! 每个 mode 在独立进程里打开一个真实窗口并输出一行 JSON；内存由外部脚本采样工作集/私有内存
//! （见 scripts/perf-baseline.ps1）。场景覆盖 engineering-foundation §5 的必测项：冷启动到首个可交互帧
//! （`startup`：渲染探针首帧；`startup_view`：真实视图首帧稳定）、主题/缩放切换（`switch`）、输入延迟与
//! 帧节拍（`input`）、文本输入（`typing`：输入探针延迟 + 长文档文本状态替换）、10,000 项滚动列表（`scroll`：
//! 滚动延迟/帧时间/动画帧/空闲帧 + 虚拟列表模型的 realized 不随总项数增长）、页面切换（`pages`）、
//! 浮层开关（`overlay`）、可变高度大列表重排（`reflow`，多个目标视口）、空闲与重负载内存（`hold`）。
//!
//! 口径：启动到首帧是进程 main 入口（解析参数之前）到首次 `on_next_frame` 回调；`startup_view` 是到首帧
//! 稳定（运行时空闲）；输入/滚动/切换延迟是真实输入或消息派发到下一帧回调；帧时间是连续刷新时的相邻
//! 帧回调间隔；空闲帧数是空闲等待期间（不主动刷新）渲染的帧数。数据生成为固定种子的确定性序列。
//! 本示例只使用 `gelv-ui` 公开 API（`gelv_ui::testing::{run_view_perf, measure_view_reflow, ...}`），
//! 场景是纯 `gelv_ui` 原语组合（不依赖 `gelv_components`）；10,000 项列表用 `VirtualList`（固定行高 28dp、overscan 4，
//! 只实现可见±overscan 行；键 = 索引 u32），可变高度重排用 300 个可变长度中文 Text 行。

use std::sync::Arc;
use std::time::{Duration, Instant};

use gelv_theme::ThemeProfile;
use gelv_ui::box_model::FillWeight;
use gelv_ui::geometry::{Point, Size};
use gelv_ui::motion::ReducedMotion;
use gelv_ui::semantics::Role;
use gelv_ui::testing::{self, InputScript, InputStep, RenderCase, ViewPerfStep, ViewSession};
use gelv_ui::{
    Box, Clock, CrossAxis, Element, Frame, HStack, InteractionState, MainAxis, ManualClock,
    MessageSender, OverlayAlign, OverlayPlacement, OverlaySide, Popup, Pressable, ScrollArea,
    ScrollState, SizeRule, Text, TextInput, TextInputState, TextTone, Theme, UiScale, VStack,
    VirtualItemHeight, VirtualList, VirtualListState, tokens,
};

/// 固定随机种子（数据生成只用它，保证 3 次运行与后续复测同数据）。
const SEED: u64 = 0x5EED_2026_1227;
/// 10,000 项虚拟列表的项数（`VirtualList<u32, _>`：固定行高 28dp、overscan 4、只实现可见±overscan 行）。
const LIST_ITEMS: usize = 10_000;
/// 启动页面列表的项数。
const STARTUP_ITEMS: usize = 200;
/// 长中文/邮件正文的字符数。
const BODY_CHARS: usize = 24_000;
/// 可变高度文本行列表的项数（重排测量）。
const REFLOW_ITEMS: usize = 300;
/// 重排测量的目标视口（dp）。
const REFLOW_VIEWPORTS: [(f64, f64); 4] = [
    (1600.0, 1000.0),
    (1024.0, 768.0),
    (800.0, 600.0),
    (1600.0, 1000.0),
];

fn option(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|arg| arg == name)
        .and_then(|index| args.get(index + 1))
        .cloned()
}

/// 确定性 xorshift64 生成器（固定种子；不依赖标准库随机源）。
struct Rng(u64);

impl Rng {
    fn new(seed: u64) -> Self {
        Self(seed | 1)
    }
    fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
}

/// 确定性词表（中文为主，混少量拉丁与数字）。
const WORDS: [&str; 24] = [
    "会议",
    "安排",
    "附件",
    "项目",
    "进度",
    "评审",
    "本周",
    "下周",
    "设计",
    "实现",
    "测试",
    "发布",
    "收件箱",
    "邮件",
    "发送",
    "回复",
    "提醒",
    "日程",
    "团队",
    "客户",
    "文档",
    "版本",
    "预算",
    "性能",
];

/// 确定性长中文正文：按词表拼接句子（约 `chars` 个字符，含句读与换行）。
fn long_body(chars: usize) -> String {
    let mut rng = Rng::new(SEED ^ 0xB0D1);
    let mut text = String::with_capacity(chars * 3);
    let mut pushed = 0usize;
    let mut sentence = 0usize;
    while pushed < chars {
        let count = 5 + rng.below(8);
        for _ in 0..count {
            let word = WORDS[rng.below(WORDS.len())];
            text.push_str(word);
            pushed += word.chars().count();
        }
        text.push(if sentence % 5 == 4 { '。' } else { '，' });
        pushed += 1;
        sentence += 1;
        if sentence % 4 == 0 {
            text.push('\n');
            pushed += 1;
        }
    }
    text
}

/// 确定性可变长度行文本（2..=14 个词 → 4..=42 个字符；宽度不同折行数不同）。
fn variable_row_text(index: usize) -> String {
    let mut rng = Rng::new(SEED ^ (0xA11CE_u64.wrapping_add(index as u64 * 0x9E37_79B9)));
    let count = 2 + rng.below(13);
    let mut text = format!("{index:04} ");
    for i in 0..count {
        text.push_str(WORDS[rng.below(WORDS.len())]);
        if i + 1 < count {
            text.push(' ');
        }
    }
    text
}

fn card_scene() -> Box {
    Box::new().background(tokens::BG_CANVAS).child(
        Box::new()
            .offset(tokens::SPACE_6, tokens::SPACE_6)
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_10))
            .padding(tokens::SPACE_4)
            .background(tokens::BG_SURFACE)
            .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
            .radius(tokens::RADIUS_5)
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_8))
                    .height(SizeRule::fixed(tokens::SPACE_7))
                    .background(tokens::ACCENT_DEFAULT)
                    .radius(tokens::RADIUS_3),
            ),
    )
}

/// 重负载场景（512 个叠加 Box，颜色与偏移在 token 间轮换；首轮基线的 heavy 场景保留用于趋势对比）。
fn stress_scene(count: usize) -> Box {
    let offsets = [
        tokens::SPACE_3,
        tokens::SPACE_4,
        tokens::SPACE_5,
        tokens::SPACE_6,
        tokens::SPACE_7,
        tokens::SPACE_8,
    ];
    let backgrounds = [
        tokens::ACCENT_DEFAULT,
        tokens::INFO_DEFAULT,
        tokens::DANGER_DEFAULT,
        tokens::SUCCESS_DEFAULT,
        tokens::BG_SURFACE,
        tokens::BG_SUBTLE,
    ];
    let mut root = Box::new().background(tokens::BG_CANVAS);
    for index in 0..count {
        let offset_x = offsets[index % offsets.len()];
        let offset_y = offsets[(index / offsets.len()) % offsets.len()];
        let background = backgrounds[index % backgrounds.len()];
        root = root.child(
            Box::new()
                .offset(offset_x, offset_y)
                .width(SizeRule::fixed(tokens::SPACE_8))
                .height(SizeRule::fixed(tokens::SPACE_7))
                .padding(tokens::SPACE_2)
                .background(background)
                .radius(tokens::RADIUS_4)
                .border(tokens::BORDER_SUBTLE, tokens::BORDER_1),
        );
    }
    root
}

fn summarize(values: &[f64]) -> (f64, f64, f64, f64) {
    if values.is_empty() {
        return (0.0, 0.0, 0.0, 0.0);
    }
    let mut sorted = values.to_vec();
    sorted.sort_by(f64::total_cmp);
    let average = sorted.iter().sum::<f64>() / sorted.len() as f64;
    let pick = |p: f64| {
        let rank = ((sorted.len() as f64 - 1.0) * p).round() as usize;
        sorted[rank.min(sorted.len() - 1)]
    };
    (average, pick(0.5), pick(0.95), sorted[sorted.len() - 1])
}

fn stats_json(values: &[f64]) -> serde_json::Value {
    let (avg, p50, p95, max) = summarize(values);
    serde_json::json!({
        "avg": avg, "p50": p50, "p95": p95, "max": max, "count": values.len()
    })
}

fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// 一个带语义名称的按钮（Pressable + Frame + Text）：固定 96×48dp，`on_press` 发 `message`。
fn button<M: Clone + 'static>(label: &'static str, message: M) -> Element<M> {
    Element::from(
        Pressable::<M>::new(move |_interaction: InteractionState| {
            Element::from(
                Frame::<M>::row()
                    .justify(MainAxis::Center)
                    .align(CrossAxis::Center)
                    .width(SizeRule::fixed(tokens::SPACE_10))
                    .height(SizeRule::fixed(tokens::SPACE_8))
                    .background(tokens::ACCENT_DEFAULT)
                    .radius(tokens::RADIUS_3)
                    .child(Text::label(label).tone(TextTone::OnAccent)),
            )
        })
        .role(Role::Button)
        .name(label)
        .focus_radius(tokens::RADIUS_3)
        .on_press(message),
    )
}

/// 列表行（28dp 高 Box，交替表面色）；`items` 由调用方给出（启动页 ScrollArea 小列表用）。
fn list_rows<M: Clone + 'static>(items: usize) -> Vec<Element<M>> {
    let mut rows = Vec::with_capacity(items);
    for index in 0..items {
        let background = if index % 2 == 0 {
            tokens::BG_SURFACE
        } else {
            tokens::BG_SUBTLE
        };
        rows.push(Element::from(
            Box::new()
                .width(SizeRule::fill(FillWeight::ONE))
                .height(SizeRule::fixed(tokens::SPACE_7))
                .background(background),
        ));
    }
    rows
}

/// 纵向滚动列表（ScrollArea 填满父级剩余空间，内容 = `items` 个 28dp 行；启动页与 200 行等小列表用，非 10k 场景）。
fn list_view<M: Clone + 'static>(scroll: ScrollState, items: usize) -> Element<M> {
    let content = VStack::<M>::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .children(list_rows::<M>(items));
    ScrollArea::<M>::new(scroll)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(content)
        .into()
}

/// 虚拟列表（填满父级剩余空间）：`VirtualList<u32, M>`，`items` 项固定行高 28dp（`SPACE_7`）、overscan 4、
/// 键 = 索引（u32）；运行时只对可见±overscan 项调用 `item`/`key_at` 并挂载，滚动/回收共享
/// `VirtualListState<u32>::scroll_state()`（同一份 `ScrollState`，支持滚轮/滚动条/程序化动画）。
fn virtual_list_view<M: Clone + 'static>(state: VirtualListState<u32>, items: usize) -> Element<M> {
    VirtualList::<u32, M>::new(items, |index| u32::try_from(index).unwrap_or(u32::MAX))
        .item(move |index| {
            let background = if index % 2 == 0 {
                tokens::BG_SURFACE
            } else {
                tokens::BG_SUBTLE
            };
            Element::from(
                Box::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fixed(tokens::SPACE_7))
                    .background(background),
            )
        })
        .state(state)
        .item_height(VirtualItemHeight::fixed(tokens::SPACE_7))
        .overscan(4)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .into()
}

/// 长中文/邮件正文视图：ScrollArea 内含标题 + 一段长中文正文（按视口宽度折行）。
fn body_view<M: Clone + 'static>(scroll: ScrollState, body: String) -> Element<M> {
    let content = Frame::<M>::column()
        .width(SizeRule::fill(FillWeight::ONE))
        .padding(tokens::SPACE_5)
        .gap(tokens::SPACE_3)
        .background(tokens::BG_CANVAS)
        .child(Text::title("邮件正文"))
        .child(Text::body(body));
    ScrollArea::<M>::new(scroll)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(content)
        .into()
}

/// 启动页面：收件箱标题 + 两个按钮 + 200 行列表（真实视图首帧稳定/空闲内存/空闲帧用）。
fn startup_page() -> Element<()> {
    let header = Frame::<()>::row()
        .gap(tokens::SPACE_3)
        .align(CrossAxis::Center)
        .child(Text::title("收件箱"))
        .child(button::<()>("刷新", ()))
        .child(button::<()>("撰写", ()));
    Frame::<()>::column()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .padding(tokens::SPACE_4)
        .gap(tokens::SPACE_3)
        .background(tokens::BG_CANVAS)
        .child(header)
        .child(list_view::<()>(ScrollState::new(), STARTUP_ITEMS))
        .into()
}

// ---- 滚动场景 ----

#[derive(Clone)]
struct ScrollModel {
    /// 虚拟列表状态（10,000 项，键 = 索引）；其内部共享 `ScrollState` 承载滚轮与程序化动画。
    list: VirtualListState<u32>,
}

#[derive(Clone, Debug)]
enum ScrollMsg {
    /// 启动程序化滚动动画（目标 offset y=1200dp）。
    AnimatedScroll,
}

#[allow(clippy::needless_pass_by_value)] // 回调签名由更新函数契约固定（按值接收消息）；本消息无负载字段，只做分支判断。
fn scroll_update(
    state: &mut ScrollModel,
    message: ScrollMsg,
    _sender: &MessageSender<ScrollMsg>,
    theme: &Theme,
    clock: &ManualClock,
) {
    match message {
        ScrollMsg::AnimatedScroll => {
            let tokens = gelv_ui::motion::TransitionTokens::from_theme(theme);
            let scroll = state.list.scroll_state();
            let _ = scroll.scroll_to_animated(
                Point::new(0.0, 1200.0),
                &tokens,
                ReducedMotion::Full,
                clock.now(),
            );
        }
    }
}

// ---- 页面切换场景 ----

#[derive(Clone)]
struct PagesState {
    page: u8,
    /// 收件箱页的虚拟列表状态（10,000 项，键 = 索引）。
    inbox: VirtualListState<u32>,
}

#[derive(Clone, Debug)]
enum PagesMsg {
    Page(u8),
}

#[allow(clippy::needless_pass_by_value)] // 回调签名由更新函数契约固定（按值接收消息）；分支只读枚举判别。
fn pages_update(state: &mut PagesState, message: PagesMsg, _sender: &MessageSender<PagesMsg>) {
    match message {
        PagesMsg::Page(page) => state.page = page,
    }
}

/// 页面视图：顶部 48dp 标签条（两个 96×48 按钮：收件箱在 x 12..108、撰写在 x 116..212）+ 内容
/// （页 0 = 10,000 项 `VirtualList`；页 1 = 撰写表单）。点击坐标 (60, 24) / (164, 24)。
fn pages_view(state: &PagesState) -> Element<PagesMsg> {
    let header = Frame::<PagesMsg>::row()
        .gap(tokens::SPACE_2)
        .align(CrossAxis::Center)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fixed(tokens::SPACE_8))
        .padding_x(tokens::SPACE_3)
        .background(tokens::BG_SURFACE)
        .child(button::<PagesMsg>("收件箱", PagesMsg::Page(0)))
        .child(button::<PagesMsg>("撰写", PagesMsg::Page(1)));
    let body: Element<PagesMsg> = if state.page == 0 {
        virtual_list_view::<PagesMsg>(state.inbox.clone(), LIST_ITEMS)
    } else {
        Frame::<PagesMsg>::column()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .padding(tokens::SPACE_5)
            .gap(tokens::SPACE_3)
            .background(tokens::BG_CANVAS)
            .child(Text::title("撰写邮件"))
            .child(Text::body("收件人：team@example.com"))
            .child(Text::body("主题：M5 性能基线复测"))
            .child(Text::body(long_body(1200)))
            .into()
    };
    Frame::<PagesMsg>::column()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(tokens::BG_CANVAS)
        .child(header)
        .child(body)
        .into()
}

// ---- 浮层开关场景 ----

#[derive(Clone)]
struct OverlayState {
    open: bool,
}

#[derive(Clone, Debug)]
enum OverlayMsg {
    OpenPopup(bool),
    PopupDismiss,
}

#[allow(clippy::needless_pass_by_value)] // 回调签名由更新函数契约固定（按值接收消息）；分支只读布尔/判别。
fn overlay_update(
    state: &mut OverlayState,
    message: OverlayMsg,
    _sender: &MessageSender<OverlayMsg>,
) {
    match message {
        OverlayMsg::OpenPopup(open) => state.open = open,
        OverlayMsg::PopupDismiss => state.open = false,
    }
}

/// 浮层视图：根 HStack（背景 + 16dp 前导垫 + Popup）；Popup 触发者 64×32 在 (16,0)（点击 (32,16) 打开），
/// 内容 96×64 危险色、Bottom/Start；点击外部 (800,500) 关闭。
fn overlay_view(state: &OverlayState) -> Element<OverlayMsg> {
    let background = Box::new()
        .out_of_flow(tokens::SPACE_0, tokens::SPACE_0)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .background(tokens::BG_CANVAS);
    let spacer = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_5))
        .height(SizeRule::fixed(tokens::SPACE_7));
    let trigger = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_9))
        .height(SizeRule::fixed(tokens::SPACE_7))
        .background(tokens::ACCENT_DEFAULT);
    let content = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_9))
        .background(tokens::DANGER_DEFAULT);
    let popup = Popup::<OverlayMsg>::new(trigger)
        .open(state.open)
        .content(content)
        .placement(OverlayPlacement::new(
            OverlaySide::Bottom,
            OverlayAlign::Start,
        ))
        .dismiss_on_outside_press(true)
        .on_open_change(OverlayMsg::OpenPopup)
        .on_dismiss(|_reason| OverlayMsg::PopupDismiss);
    Element::from(
        HStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(background)
            .child(spacer)
            .child(popup),
    )
}

// ---- 重排场景 ----

#[derive(Clone)]
struct ReflowState {
    rows: Arc<Vec<String>>,
}

/// 可变高度列表：ScrollArea 内纵向排列 `rows.len()` 个 Text 行（行高由文本折行决定）。
fn reflow_view(state: &ReflowState) -> Element<()> {
    let mut content = VStack::<()>::new().width(SizeRule::fill(FillWeight::ONE));
    for row in state.rows.iter() {
        content = content.child(Text::body(row.clone()));
    }
    ScrollArea::<()>::new(ScrollState::new())
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .child(content)
        .into()
}

// ---- 真实视图文本输入场景 ----

#[derive(Clone)]
struct TypingViewState {
    input: TextInputState,
}

#[derive(Clone, Debug)]
enum TypingViewMsg {
    Change,
    Submit,
}

/// TextInput 真实视图：顶部 28dp 留空，输入行从 (12,28) 起（左 12dp 垫盒）；输入框 96×48dp 以上区域可点击聚焦。
fn typing_view(state: &TypingViewState) -> Element<TypingViewMsg> {
    let input: TextInput<TypingViewMsg> = TextInput::new(state.input.clone())
        .name("输入内容")
        .placeholder("输入")
        .on_change(TypingViewMsg::Change)
        .on_submit(TypingViewMsg::Submit);
    let row = HStack::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_4))
                .height(SizeRule::fixed(tokens::SPACE_6)),
        )
        .child(input);
    Element::from(
        VStack::new()
            .width(SizeRule::fill(FillWeight::ONE))
            .height(SizeRule::fill(FillWeight::ONE))
            .child(
                Box::new()
                    .width(SizeRule::fill(FillWeight::ONE))
                    .height(SizeRule::fixed(tokens::SPACE_7)),
            )
            .child(row),
    )
}

fn typing_view_update(
    _state: &mut TypingViewState,
    _message: TypingViewMsg,
    _sender: &MessageSender<TypingViewMsg>,
) {
}

fn main() -> Result<(), std::boxed::Box<dyn std::error::Error>> {
    let process_start = Instant::now();
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mode = option(&args, "--mode").unwrap_or_else(|| "startup".to_string());
    let ui_scale = UiScale::new(1.0)?;
    let theme = testing::repository_theme(ThemeProfile::Light)?;
    match mode.as_str() {
        "startup" => {
            let pre_session_ms = process_start.elapsed().as_secs_f64() * 1000.0;
            let session = testing::render_cases(vec![RenderCase {
                name: "startup".to_string(),
                theme,
                ui_scale,
                scene: card_scene(),
            }])?;
            let process_to_first_frame_ms = pre_session_ms + session.first_frame_ms;
            println!(
                "{}",
                serde_json::json!({
                    "mode": "startup",
                    "process_to_first_frame_ms": process_to_first_frame_ms,
                    "session_first_frame_ms": session.first_frame_ms,
                    "pre_session_ms": pre_session_ms,
                    "system_scale": session.system_scale,
                    "viewport_logical": [session.viewport_logical.width, session.viewport_logical.height],
                    "ui_scale": 1.0,
                    "profile": "light",
                    "scene": "card-box"
                })
            );
        }
        "startup_view" => {
            let pre_session_ms = process_start.elapsed().as_secs_f64() * 1000.0;
            let clock = Arc::new(ManualClock::new());
            let started = Instant::now();
            let session = ViewSession::new(
                theme,
                ui_scale,
                ReducedMotion::Full,
                clock,
                (),
                |_state: &()| startup_page(),
                |_state: &mut (), _message: (), _sender: &MessageSender<()>| {},
            )?;
            let view_ready_ms = started.elapsed().as_secs_f64() * 1000.0;
            let process_to_ready_ms = pre_session_ms + view_ready_ms;
            drop(session);
            println!(
                "{}",
                serde_json::json!({
                    "mode": "startup_view",
                    "process_to_ready_ms": process_to_ready_ms,
                    "view_ready_ms": view_ready_ms,
                    "pre_session_ms": pre_session_ms,
                    "system_scale": null,
                    "viewport_logical": [1280.0, 800.0],
                    "ui_scale": 1.0,
                    "profile": "light",
                    "scene": "inbox-200",
                    "items": STARTUP_ITEMS
                })
            );
        }
        "switch" => {
            let mut cases = Vec::new();
            let mut themes = std::collections::BTreeMap::new();
            for profile in ThemeProfile::ALL {
                themes.insert(profile, testing::repository_theme(profile)?);
            }
            let plan = [
                ("light", 1.0_f32),
                ("dark", 1.0),
                ("light-high", 1.0),
                ("dark-high", 1.0),
                ("light", 1.25),
                ("light", 1.5),
                ("light", 2.0),
            ];
            for (profile_name, scale) in plan {
                let profile = ThemeProfile::from_name(profile_name).expect("已知 profile");
                cases.push(RenderCase {
                    name: format!("{profile_name}-{:.0}", scale * 100.0),
                    theme: themes[&profile].clone(),
                    ui_scale: UiScale::new(scale)?,
                    scene: card_scene(),
                });
            }
            let session = testing::render_cases(cases)?;
            let switches: Vec<serde_json::Value> = session
                .cases
                .iter()
                .map(|case| serde_json::json!({ "name": case.name, "switch_ms": case.switch_ms }))
                .collect();
            println!(
                "{}",
                serde_json::json!({
                    "mode": "switch",
                    "first_frame_ms": session.first_frame_ms,
                    "system_scale": session.system_scale,
                    "cases": switches
                })
            );
        }
        "input" => {
            let mut script = InputScript::new();
            for _ in 0..10 {
                script = script.key("a");
            }
            for _ in 0..5 {
                script = script.click(24.0, 32.0);
            }
            for _ in 0..5 {
                script = script.scroll(48.0, 56.0, -40.0);
            }
            let report = testing::run_input_script(theme, ui_scale, &script)?;
            let latencies: Vec<f64> = report.steps.iter().map(|step| step.latency_ms).collect();
            let (avg, p50, p95, max) = summarize(&latencies);
            let (frame_avg, frame_p50, frame_p95, frame_max) =
                summarize(&report.frame_intervals_ms);
            println!(
                "{}",
                serde_json::json!({
                    "mode": "input",
                    "first_frame_ms": report.first_frame_ms,
                    "system_scale": report.system_scale,
                    "steps": report.steps.len(),
                    "handled_steps": report.steps.iter().filter(|step| step.handled).count(),
                    "latency_ms": { "avg": avg, "p50": p50, "p95": p95, "max": max },
                    "frame_intervals_ms": { "avg": frame_avg, "p50": frame_p50, "p95": frame_p95, "max": frame_max, "count": report.frame_intervals_ms.len() }
                })
            );
        }
        "typing" => {
            // 1) 输入探针：20 次按键 + 4 次 IME 提交（真实输入路径派发→下一帧回调延迟；当前运行时
            //    TextInput 节点尚未接线，IME 步骤为显式 no-op，只保留真实帧刷新）。
            let mut script = InputScript::new();
            for _ in 0..20 {
                script = script.key("a");
            }
            for _ in 0..4 {
                script = script.ime_commit("中文输入测试");
            }
            let report = testing::run_input_script(theme, ui_scale, &script)?;
            let key_latencies: Vec<f64> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("key:"))
                .map(|step| step.latency_ms)
                .collect();
            let ime_latencies: Vec<f64> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("ime_"))
                .map(|step| step.latency_ms)
                .collect();
            // 2) 长中文文档的文本状态替换：`TextInputState::replace_text_with_history` 全量替换 24,000 字正文。
            let body = long_body(BODY_CHARS);
            let state = TextInputState::multiline();
            state.set_text(&body);
            let mut replace_ms = Vec::new();
            for index in 0..8 {
                let replacement = format!("{body} 追加{index}");
                let start = Instant::now();
                state.replace_text_with_history(&replacement);
                replace_ms.push(start.elapsed().as_secs_f64() * 1000.0);
            }
            let doc_chars = body.chars().count();
            println!(
                "{}",
                serde_json::json!({
                    "mode": "typing",
                    "first_frame_ms": report.first_frame_ms,
                    "system_scale": report.system_scale,
                    "keys": key_latencies.len(),
                    "ime_steps": ime_latencies.len(),
                    "key_latency_ms": stats_json(&key_latencies),
                    "ime_latency_ms": stats_json(&ime_latencies),
                    "frame_intervals_ms": stats_json(&report.frame_intervals_ms),
                    "replace_doc_ms": stats_json(&replace_ms),
                    "doc_chars": doc_chars
                })
            );
        }
        "typing_view" => {
            // 真实视图文本输入：点击聚焦 TextInput 后经真实键路径逐键键入（`a`×20 + `b`×5，长文档再删 4 次），
            // 每键测「派发→下一帧」延迟与触发帧数；`--doc empty|long` 选择空输入或 2,000 字中文正文起始。
            let doc = option(&args, "--doc").unwrap_or_else(|| "empty".to_string());
            let input = TextInputState::multiline();
            let initial_chars = if doc == "long" {
                let body = long_body(2000);
                let chars = body.chars().count();
                input.set_text(&body);
                chars
            } else {
                0usize
            };
            let state = TypingViewState { input };
            let clock = Arc::new(ManualClock::new());
            let mut steps: Vec<ViewPerfStep<TypingViewMsg>> =
                vec![ViewPerfStep::Input(InputStep::Click { x: 400.0, y: 40.0 })];
            for _ in 0..20 {
                steps.push(ViewPerfStep::Input(InputStep::Key("a")));
            }
            for _ in 0..5 {
                steps.push(ViewPerfStep::Input(InputStep::Key("b")));
            }
            if doc == "long" {
                for _ in 0..4 {
                    steps.push(ViewPerfStep::Input(InputStep::Key("backspace")));
                }
            }
            steps.push(ViewPerfStep::Frames(20));
            steps.push(ViewPerfStep::IdleMs(300));
            steps.push(ViewPerfStep::IdleMs(800));
            let expected_keys = if doc == "long" { 29usize } else { 25usize };
            let report = testing::run_view_perf(
                theme,
                ui_scale,
                ReducedMotion::Full,
                clock,
                state,
                typing_view,
                typing_view_update,
                &steps,
            )?;
            let click_ms = report
                .steps
                .iter()
                .find(|step| step.description.starts_with("click@"))
                .map_or(0.0, |step| step.latency_ms);
            let key_steps: Vec<&testing::ViewPerfStepReport> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("key:"))
                .collect();
            let key_latencies: Vec<f64> = key_steps.iter().map(|step| step.latency_ms).collect();
            let handled_keys = key_steps.iter().filter(|step| step.handled).count();
            let key_frames: u32 = key_steps.iter().map(|step| step.frames).sum();
            let idle_steps: Vec<u32> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("idle:"))
                .map(|step| step.frames)
                .collect();
            let idle_warmup_frames: u32 = idle_steps.iter().step_by(2).sum();
            let idle_steady_frames: u32 = idle_steps.iter().skip(1).step_by(2).sum();
            println!(
                "{}",
                serde_json::json!({
                    "mode": "typing_view",
                    "doc": doc,
                    "initial_chars": initial_chars,
                    "expected_keys": expected_keys,
                    "handled_keys": handled_keys,
                    "key_frames": key_frames,
                    "first_frame_ms": report.first_frame_ms,
                    "ready_ms": report.ready_ms,
                    "system_scale": report.system_scale,
                    "viewport_logical": [report.viewport_logical.width, report.viewport_logical.height],
                    "click_focus_ms": click_ms,
                    "key_latency_ms": stats_json(&key_latencies),
                    "frame_intervals_ms": stats_json(&report.frame_intervals_ms),
                    "idle_warmup_frames": idle_warmup_frames,
                    "idle_steady_frames": idle_steady_frames,
                    "steps_note": "click@(400,40) 聚焦 TextInput + 20×key:a + 5×key:b (+ 长文档 4×key:backspace) + frames:20 + idle:300ms + idle:800ms；每键真实 GPUI 文本输入路径（EntityInputHandler）→ on_change 消息 → 重建帧",
                    "steps": report.steps.iter().map(|step| serde_json::json!({ "description": step.description, "latency_ms": round2(step.latency_ms), "handled": step.handled, "frames": step.frames })).collect::<Vec<_>>()
                })
            );
        }
        "scroll" => {
            // 虚拟列表模型（纯 CPU，与组件同样固定行高 28dp/overscan 4）：同一视口下 total 10,000 与 total 200 的
            // realized 数量应相同（不随总项数增长）。
            let model: VirtualListState<u32> = VirtualListState::new();
            model.set_item_height(VirtualItemHeight::fixed(tokens::SPACE_7), &theme);
            model.set_viewport(Size::new(1280.0, 600.0));
            model.set_overscan(4);
            model.set_keys_unchecked(0..LIST_ITEMS as u32)?;
            let realized_big = model.realized().range().len();
            model.set_keys_unchecked(0..200_u32)?;
            let realized_small = model.realized().range().len();
            let theme_for_update = theme.clone();
            let clock = Arc::new(ManualClock::new());
            let clock_for_update = Arc::clone(&clock);
            let state = ScrollModel {
                list: VirtualListState::new(),
            };
            let mut steps: Vec<ViewPerfStep<ScrollMsg>> = Vec::new();
            for _ in 0..12 {
                steps.push(ViewPerfStep::Input(InputStep::Scroll {
                    x: 400.0,
                    y: 400.0,
                    dy: 600.0,
                }));
            }
            steps.push(ViewPerfStep::Frames(30));
            steps.push(ViewPerfStep::IdleMs(300));
            steps.push(ViewPerfStep::IdleMs(800));
            steps.push(ViewPerfStep::Send(ScrollMsg::AnimatedScroll));
            for _ in 0..8 {
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(16)));
            }
            steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(2000)));
            steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(2000)));
            for _ in 0..4 {
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(16)));
            }
            steps.push(ViewPerfStep::IdleMs(300));
            steps.push(ViewPerfStep::IdleMs(800));
            let report = testing::run_view_perf(
                theme.clone(),
                ui_scale,
                ReducedMotion::Full,
                clock,
                state,
                |state: &ScrollModel| {
                    virtual_list_view::<ScrollMsg>(state.list.clone(), LIST_ITEMS)
                },
                move |state: &mut ScrollModel,
                      message: ScrollMsg,
                      sender: &MessageSender<ScrollMsg>| {
                    scroll_update(state, message, sender, &theme_for_update, &clock_for_update);
                },
                &steps,
            )?;
            let scroll_latencies: Vec<f64> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("scroll@"))
                .map(|step| step.latency_ms)
                .collect();
            let idle_steps: Vec<u32> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("idle:"))
                .map(|step| step.frames)
                .collect();
            let idle_warmup_frames: u32 = idle_steps.iter().step_by(2).sum();
            let idle_steady_frames: u32 = idle_steps.iter().skip(1).step_by(2).sum();
            let advance_steps: Vec<&testing::ViewPerfStepReport> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("advance_clock:"))
                .collect();
            // 前 8 个 advance（16ms）应处于动画活动期，后 4 个（动画结束并再推进 2×2000ms 之后）应不请求帧。
            let active_frames: u32 = advance_steps.iter().take(8).map(|step| step.frames).sum();
            let active_steps_with_frames = advance_steps
                .iter()
                .take(8)
                .filter(|step| step.frames > 0)
                .count();
            let after_done_frames: u32 = advance_steps
                .iter()
                .skip(advance_steps.len().saturating_sub(4))
                .map(|step| step.frames)
                .sum();
            let after_done_steps_with_frames = advance_steps
                .iter()
                .skip(advance_steps.len().saturating_sub(4))
                .filter(|step| step.frames > 0)
                .count();
            println!(
                "{}",
                serde_json::json!({
                    "mode": "scroll",
                    "widget": "VirtualList<u32, _>",
                    "items": LIST_ITEMS,
                    "row_height_dp": 28.0,
                    "content_height_dp": LIST_ITEMS as f64 * 28.0,
                    "first_frame_ms": report.first_frame_ms,
                    "ready_ms": report.ready_ms,
                    "system_scale": report.system_scale,
                    "viewport_logical": [report.viewport_logical.width, report.viewport_logical.height],
                    "scroll_latency_ms": stats_json(&scroll_latencies),
                    "frame_intervals_ms": stats_json(&report.frame_intervals_ms),
                    "idle_warmup_frames": idle_warmup_frames,
                    "idle_steady_frames": idle_steady_frames,
                    "animation": {
                        "active_steps_with_frames": active_steps_with_frames,
                        "active_frames": active_frames,
                        "after_done_steps": 4,
                        "after_done_steps_with_frames": after_done_steps_with_frames,
                        "after_done_frames": after_done_frames
                    },
                    "virtual_list_model": {
                        "total_items": LIST_ITEMS,
                        "realized": realized_big,
                        "small_total": 200,
                        "small_realized": realized_small,
                        "bounded_independent_of_total": realized_big == realized_small
                    },
                    "steps_note": "12×scroll(600dp) + frames:30 + idle:300ms + idle:800ms + send(animated scroll) + 8×advance(16ms) + 2×advance(2000ms) + 4×advance(16ms) + idle:300ms + idle:800ms",
                    "steps": report.steps.iter().map(|step| serde_json::json!({ "description": step.description, "latency_ms": round2(step.latency_ms), "handled": step.handled, "frames": step.frames })).collect::<Vec<_>>()
                })
            );
        }
        "pages" => {
            let clock = Arc::new(ManualClock::new());
            let state = PagesState {
                page: 0,
                inbox: VirtualListState::new(),
            };
            // 页面切换重复 4 轮（每轮 撰写→收件箱）+ 末尾各一次 = 每方向 5 次点击样本；再测两页各 20 帧帧时间。
            let mut steps = vec![ViewPerfStep::Frames(20)];
            for _ in 0..4 {
                steps.push(ViewPerfStep::Input(InputStep::Click { x: 164.0, y: 24.0 }));
                steps.push(ViewPerfStep::Input(InputStep::Click { x: 60.0, y: 24.0 }));
            }
            steps.push(ViewPerfStep::Frames(20));
            steps.push(ViewPerfStep::Input(InputStep::Click { x: 164.0, y: 24.0 }));
            steps.push(ViewPerfStep::Frames(20));
            steps.push(ViewPerfStep::Input(InputStep::Click { x: 60.0, y: 24.0 }));
            steps.push(ViewPerfStep::IdleMs(300));
            steps.push(ViewPerfStep::IdleMs(800));
            let report = testing::run_view_perf(
                theme,
                ui_scale,
                ReducedMotion::Full,
                clock,
                state,
                pages_view,
                pages_update,
                &steps,
            )?;
            let clicks: Vec<&testing::ViewPerfStepReport> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("click@"))
                .collect();
            let to_compose: Vec<f64> = clicks
                .iter()
                .step_by(2)
                .map(|step| step.latency_ms)
                .collect();
            let to_inbox: Vec<f64> = clicks
                .iter()
                .skip(1)
                .step_by(2)
                .map(|step| step.latency_ms)
                .collect();
            let frames_steps: Vec<&testing::ViewPerfStepReport> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("frames:"))
                .collect();
            let frame_avg = |step: &testing::ViewPerfStepReport| step.latency_ms / 19.0;
            let inbox_frame_ms = match (frames_steps.first(), frames_steps.get(1)) {
                (Some(first), Some(second)) => f64::midpoint(frame_avg(first), frame_avg(second)),
                _ => 0.0,
            };
            let compose_frame_ms = frames_steps.get(2).map_or(0.0, |step| frame_avg(step));
            let idle_steps: Vec<u32> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("idle:"))
                .map(|step| step.frames)
                .collect();
            let idle_warmup_frames: u32 = idle_steps.iter().step_by(2).sum();
            let idle_steady_frames: u32 = idle_steps.iter().skip(1).step_by(2).sum();
            println!(
                "{}",
                serde_json::json!({
                    "mode": "pages",
                    "inbox_widget": "VirtualList<u32, _>",
                    "first_frame_ms": report.first_frame_ms,
                    "ready_ms": report.ready_ms,
                    "system_scale": report.system_scale,
                    "viewport_logical": [report.viewport_logical.width, report.viewport_logical.height],
                    "clicks_per_direction": 5,
                    "switch_latency_ms": { "to_compose": stats_json(&to_compose), "to_inbox": stats_json(&to_inbox) },
                    "frame_time_ms": { "inbox_10k": inbox_frame_ms, "compose": compose_frame_ms },
                    "frame_intervals_ms": stats_json(&report.frame_intervals_ms),
                    "idle_warmup_frames": idle_warmup_frames,
                    "idle_steady_frames": idle_steady_frames,
                    "steps_note": "frames:20(收件箱 10k VirtualList) + 4 轮[click 撰写@(164,24) → click 收件箱@(60,24)] + frames:20(收件箱) + click 撰写 + frames:20(撰写) + click 收件箱 + idle:300ms + idle:800ms；每方向 5 次点击样本",
                    "steps": report.steps.iter().map(|step| serde_json::json!({ "description": step.description, "latency_ms": round2(step.latency_ms), "handled": step.handled, "frames": step.frames })).collect::<Vec<_>>()
                })
            );
        }
        "overlay" => {
            let clock = Arc::new(ManualClock::new());
            let state = OverlayState { open: false };
            // 打开/关闭重复 4 轮（每轮 触发者 click → advance 16ms×2 + 500ms → 外部 click → advance 16ms×2 + 500ms），
            // 每方向 4 次样本；最后再测 20 帧帧时间与两段空闲。
            let mut steps: Vec<ViewPerfStep<OverlayMsg>> = vec![ViewPerfStep::Frames(20)];
            for _ in 0..4 {
                steps.push(ViewPerfStep::Input(InputStep::Click { x: 32.0, y: 16.0 }));
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(16)));
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(16)));
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(500)));
                steps.push(ViewPerfStep::Input(InputStep::Click { x: 800.0, y: 500.0 }));
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(16)));
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(16)));
                steps.push(ViewPerfStep::AdvanceClock(Duration::from_millis(500)));
            }
            steps.push(ViewPerfStep::Frames(20));
            steps.push(ViewPerfStep::IdleMs(300));
            steps.push(ViewPerfStep::IdleMs(800));
            let report = testing::run_view_perf(
                theme,
                ui_scale,
                ReducedMotion::Full,
                clock,
                state,
                overlay_view,
                overlay_update,
                &steps,
            )?;
            let clicks: Vec<&testing::ViewPerfStepReport> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("click@"))
                .collect();
            let open_latencies: Vec<f64> = clicks
                .iter()
                .step_by(2)
                .map(|step| step.latency_ms)
                .collect();
            let close_latencies: Vec<f64> = clicks
                .iter()
                .skip(1)
                .step_by(2)
                .map(|step| step.latency_ms)
                .collect();
            let idle_steps: Vec<u32> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("idle:"))
                .map(|step| step.frames)
                .collect();
            let idle_warmup_frames: u32 = idle_steps.iter().step_by(2).sum();
            let idle_steady_frames: u32 = idle_steps.iter().skip(1).step_by(2).sum();
            let advance_frames: Vec<u32> = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("advance_clock:"))
                .map(|step| step.frames)
                .collect();
            let advance_handled: usize = report
                .steps
                .iter()
                .filter(|step| step.description.starts_with("advance_clock:") && step.handled)
                .count();
            println!(
                "{}",
                serde_json::json!({
                    "mode": "overlay",
                    "first_frame_ms": report.first_frame_ms,
                    "ready_ms": report.ready_ms,
                    "system_scale": report.system_scale,
                    "viewport_logical": [report.viewport_logical.width, report.viewport_logical.height],
                    "rounds": 4,
                    "open_ms": stats_json(&open_latencies),
                    "close_ms": stats_json(&close_latencies),
                    "frame_intervals_ms": stats_json(&report.frame_intervals_ms),
                    "advance_steps": advance_frames.len(),
                    "advance_handled_steps": advance_handled,
                    "advance_frames": advance_frames,
                    "idle_warmup_frames": idle_warmup_frames,
                    "idle_steady_frames": idle_steady_frames,
                    "steps_note": "frames:20 + 4 轮[click 触发者@(32,16) 打开 → advance 16ms×2 + 500ms → click 外部@(800,500) 关闭 → advance 16ms×2 + 500ms] + frames:20 + idle:300ms + idle:800ms；每方向 4 次样本",
                    "steps": report.steps.iter().map(|step| serde_json::json!({ "description": step.description, "latency_ms": round2(step.latency_ms), "handled": step.handled, "frames": step.frames })).collect::<Vec<_>>()
                })
            );
        }
        "reflow" => {
            let mut rng_rows = Vec::with_capacity(REFLOW_ITEMS);
            for index in 0..REFLOW_ITEMS {
                rng_rows.push(variable_row_text(index));
            }
            let state = ReflowState {
                rows: Arc::new(rng_rows),
            };
            let viewports: Vec<Size> = REFLOW_VIEWPORTS
                .iter()
                .map(|&(width, height)| Size::new(width, height))
                .collect();
            let clock = Arc::new(ManualClock::new());
            let report = testing::measure_view_reflow(
                theme,
                ui_scale,
                ReducedMotion::Full,
                clock,
                state,
                reflow_view,
                |_state: &mut ReflowState, _message: (), _sender: &MessageSender<()>| {},
                &viewports,
            )?;
            let times: Vec<f64> = report.cases.iter().map(|case| case.layout_ms).collect();
            let (avg, p50, p95, max) = summarize(&times);
            let cases: Vec<serde_json::Value> = report
                .cases
                .iter()
                .map(|case| {
                    serde_json::json!({
                        "viewport": [case.viewport.width, case.viewport.height],
                        "layout_ms": round2(case.layout_ms)
                    })
                })
                .collect();
            println!(
                "{}",
                serde_json::json!({
                    "mode": "reflow",
                    "items": REFLOW_ITEMS,
                    "variable_height": true,
                    "first_frame_ms": report.first_frame_ms,
                    "ready_ms": report.ready_ms,
                    "system_scale": report.system_scale,
                    "viewport_logical": [report.viewport_logical.width, report.viewport_logical.height],
                    "layout_ms": { "avg": avg, "p50": p50, "p95": p95, "max": max },
                    "cases": cases,
                    "note": "每个目标视口做一次完整重排（求值/文本预排版/布局/场景重建，不绘制），之后刷新恢复真实窗口视口"
                })
            );
        }
        "hold" => {
            let scenario = option(&args, "--scenario").unwrap_or_else(|| "idle".to_string());
            let seconds: u64 = option(&args, "--seconds")
                .and_then(|value| value.parse().ok())
                .unwrap_or(8);
            match scenario.as_str() {
                "heavy" => {
                    let report =
                        testing::run_hold(theme, ui_scale, stress_scene(512), true, seconds)?;
                    println!(
                        "{}",
                        serde_json::json!({
                            "mode": "hold",
                            "scenario": scenario,
                            "seconds": seconds,
                            "first_frame_ms": report.first_frame_ms,
                            "frames": report.frames,
                            "system_scale": report.system_scale,
                            "boxes": 512
                        })
                    );
                }
                "idle" | "list10k" | "body" => {
                    let started = Instant::now();
                    let clock = Arc::new(ManualClock::new());
                    let (body_len, items) = match scenario.as_str() {
                        "list10k" => (0usize, LIST_ITEMS),
                        "body" => (BODY_CHARS, 0usize),
                        _ => (0usize, STARTUP_ITEMS),
                    };
                    let mut session = match scenario.as_str() {
                        "list10k" => {
                            let list = VirtualListState::new();
                            ViewSession::new(
                                theme,
                                ui_scale,
                                ReducedMotion::Full,
                                clock,
                                (),
                                move |_state: &()| {
                                    virtual_list_view::<()>(list.clone(), LIST_ITEMS)
                                },
                                |_state: &mut (), _message: (), _sender: &MessageSender<()>| {},
                            )?
                        }
                        "body" => {
                            let body = long_body(BODY_CHARS);
                            ViewSession::new(
                                theme,
                                ui_scale,
                                ReducedMotion::Full,
                                clock,
                                (),
                                move |_state: &()| {
                                    body_view::<()>(ScrollState::new(), body.clone())
                                },
                                |_state: &mut (), _message: (), _sender: &MessageSender<()>| {},
                            )?
                        }
                        _ => ViewSession::new(
                            theme,
                            ui_scale,
                            ReducedMotion::Full,
                            clock,
                            (),
                            |_state: &()| startup_page(),
                            |_state: &mut (), _message: (), _sender: &MessageSender<()>| {},
                        )?,
                    };
                    let first_frame_ms = started.elapsed().as_secs_f64() * 1000.0;
                    // 空闲帧硬约束：先真实等待 500ms 让首帧后的窗口激活/一次性收尾帧发生（warmup），
                    // 再在稳态空闲窗口内真实等待 `seconds` 秒（不主动刷新）：期间渲染帧数应为 0。
                    let warmup = session.run_script(&InputScript::new())?;
                    std::thread::sleep(Duration::from_millis(500));
                    let before = session.run_script(&InputScript::new())?;
                    std::thread::sleep(Duration::from_secs(seconds));
                    let after = session.run_script(&InputScript::new())?;
                    let idle_warmup_frames = before.frames - warmup.frames;
                    let idle_frames = after.frames - before.frames;
                    let total_frames = after.frames;
                    drop(session);
                    println!(
                        "{}",
                        serde_json::json!({
                            "mode": "hold",
                            "scenario": scenario,
                            "seconds": seconds,
                            "first_frame_ms": first_frame_ms,
                            "list_widget": if scenario == "list10k" { "VirtualList" } else if scenario == "body" { "ScrollArea+Text" } else { "ScrollArea" },
                            "frames": total_frames,
                            "idle_warmup_frames": idle_warmup_frames,
                            "idle_frames": idle_frames,
                            "system_scale": null,
                            "items": items,
                            "body_chars": body_len
                        })
                    );
                }
                other => {
                    eprintln!("未知 hold 场景: {other}（可用 idle / heavy / list10k / body）");
                    std::process::exit(2);
                }
            }
        }
        other => {
            eprintln!(
                "未知 mode: {other}（可用 startup / startup_view / switch / input / typing / scroll / pages / overlay / reflow / hold）"
            );
            std::process::exit(2);
        }
    }
    Ok(())
}
