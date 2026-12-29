//! 性能基线场景构造、模型与视图（原 `perf_baseline.rs` 机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 固定随机种子（数据生成只用它，保证 3 次运行与后续复测同数据）。
pub(crate) const SEED: u64 = 0x5EED_2026_1227;
/// 10,000 项虚拟列表的项数（`VirtualList<u32, _>`：固定行高 28dp、overscan 4、只实现可见±overscan 行）。
pub(crate) const LIST_ITEMS: usize = 10_000;
/// 启动页面列表的项数。
pub(crate) const STARTUP_ITEMS: usize = 200;
/// 长中文/邮件正文的字符数。
pub(crate) const BODY_CHARS: usize = 24_000;
/// 可变高度文本行列表的项数（重排测量）。
pub(crate) const REFLOW_ITEMS: usize = 300;
/// 重排测量的目标视口（dp）。
pub(crate) const REFLOW_VIEWPORTS: [(f64, f64); 4] = [
    (1600.0, 1000.0),
    (1024.0, 768.0),
    (800.0, 600.0),
    (1600.0, 1000.0),
];

pub(crate) fn option(args: &[String], name: &str) -> Option<String> {
    args.iter()
        .position(|arg| arg == name)
        .and_then(|index| args.get(index + 1))
        .cloned()
}

/// 确定性 xorshift64 生成器（固定种子；不依赖标准库随机源）。
pub(crate) struct Rng(u64);

impl Rng {
    pub(crate) fn new(seed: u64) -> Self {
        Self(seed | 1)
    }
    pub(crate) fn next(&mut self) -> u64 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.0 = x;
        x
    }
    pub(crate) fn below(&mut self, bound: usize) -> usize {
        (self.next() % bound as u64) as usize
    }
}

/// 确定性词表（中文为主，混少量拉丁与数字）。
pub(crate) const WORDS: [&str; 24] = [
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
pub(crate) fn long_body(chars: usize) -> String {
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
pub(crate) fn variable_row_text(index: usize) -> String {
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

pub(crate) fn card_scene() -> Box {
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
pub(crate) fn stress_scene(count: usize) -> Box {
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

pub(crate) fn summarize(values: &[f64]) -> (f64, f64, f64, f64) {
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

pub(crate) fn stats_json(values: &[f64]) -> serde_json::Value {
    let (avg, p50, p95, max) = summarize(values);
    serde_json::json!({
        "avg": avg, "p50": p50, "p95": p95, "max": max, "count": values.len()
    })
}

pub(crate) fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

/// 一个带语义名称的按钮（Pressable + Frame + Text）：固定 96×48dp，`on_press` 发 `message`。
pub(crate) fn button<M: Clone + 'static>(label: &'static str, message: M) -> Element<M> {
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
pub(crate) fn list_rows<M: Clone + 'static>(items: usize) -> Vec<Element<M>> {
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
pub(crate) fn list_view<M: Clone + 'static>(scroll: ScrollState, items: usize) -> Element<M> {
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
pub(crate) fn virtual_list_view<M: Clone + 'static>(
    state: VirtualListState<u32>,
    items: usize,
) -> Element<M> {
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
pub(crate) fn body_view<M: Clone + 'static>(scroll: ScrollState, body: String) -> Element<M> {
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
pub(crate) fn startup_page() -> Element<()> {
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
pub(crate) struct ScrollModel {
    /// 虚拟列表状态（10,000 项，键 = 索引）；其内部共享 `ScrollState` 承载滚轮与程序化动画。
    pub(crate) list: VirtualListState<u32>,
}

#[derive(Clone, Debug)]
pub(crate) enum ScrollMsg {
    /// 启动程序化滚动动画（目标 offset y=1200dp）。
    AnimatedScroll,
}

#[allow(clippy::needless_pass_by_value)] // 回调签名由更新函数契约固定（按值接收消息）；本消息无负载字段，只做分支判断。
pub(crate) fn scroll_update(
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
pub(crate) struct PagesState {
    pub(crate) page: u8,
    /// 收件箱页的虚拟列表状态（10,000 项，键 = 索引）。
    pub(crate) inbox: VirtualListState<u32>,
}

#[derive(Clone, Debug)]
pub(crate) enum PagesMsg {
    Page(u8),
}

#[allow(clippy::needless_pass_by_value)] // 回调签名由更新函数契约固定（按值接收消息）；分支只读枚举判别。
pub(crate) fn pages_update(
    state: &mut PagesState,
    message: PagesMsg,
    _sender: &MessageSender<PagesMsg>,
) {
    match message {
        PagesMsg::Page(page) => state.page = page,
    }
}

/// 页面视图：顶部 48dp 标签条（两个 96×48 按钮：收件箱在 x 12..108、撰写在 x 116..212）+ 内容
/// （页 0 = 10,000 项 `VirtualList`；页 1 = 撰写表单）。点击坐标 (60, 24) / (164, 24)。
pub(crate) fn pages_view(state: &PagesState) -> Element<PagesMsg> {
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
pub(crate) struct OverlayState {
    pub(crate) open: bool,
}

#[derive(Clone, Debug)]
pub(crate) enum OverlayMsg {
    OpenPopup(bool),
    PopupDismiss,
}

#[allow(clippy::needless_pass_by_value)] // 回调签名由更新函数契约固定（按值接收消息）；分支只读布尔/判别。
pub(crate) fn overlay_update(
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
pub(crate) fn overlay_view(state: &OverlayState) -> Element<OverlayMsg> {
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
pub(crate) struct ReflowState {
    pub(crate) rows: Arc<Vec<String>>,
}

/// 可变高度列表：ScrollArea 内纵向排列 `rows.len()` 个 Text 行（行高由文本折行决定）。
pub(crate) fn reflow_view(state: &ReflowState) -> Element<()> {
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
pub(crate) struct TypingViewState {
    pub(crate) input: TextInputState,
}

#[derive(Clone, Debug)]
pub(crate) enum TypingViewMsg {
    Change,
    Submit,
}

/// TextInput 真实视图：顶部 28dp 留空，输入行从 (12,28) 起（左 12dp 垫盒）；输入框 96×48dp 以上区域可点击聚焦。
pub(crate) fn typing_view(state: &TypingViewState) -> Element<TypingViewMsg> {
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

pub(crate) fn typing_view_update(
    _state: &mut TypingViewState,
    _message: TypingViewMsg,
    _sender: &MessageSender<TypingViewMsg>,
) {
}
