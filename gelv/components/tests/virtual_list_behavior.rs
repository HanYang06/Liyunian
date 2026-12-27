//! 批 3b 虚拟列表真实窗口行为测试（`ViewSession` + 运行时惰性实现/回收）：10,000 项只实现可见±overscan
//! （item/key_at 调用次数上界）、滚轮滚动触发回收与新建、活动项键盘移动（跳过禁用行 clippy-free）/Home/End/Enter
//! 激活行自身 `on_press`、选中/禁用行像素、活动项滚出视口后仍保留实现与焦点并可激活、语义集合记录
//! （List 容器 Collection::container(total) 与实现项 Collection::item(total, index)）。
//!
//! 一个测试二进制只启动一次 GPUI 应用。
#![allow(
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::float_cmp,
    clippy::needless_pass_by_value,
    clippy::too_many_lines,
    clippy::doc_markdown
)]

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};

use gelv_components::box_model::FillWeight;
use gelv_components::{Element, ListRow, SizeRule, VirtualList, VirtualListState, tokens};
use gelv_theme::ThemeProfile;
use gelv_token::{Color, Token};
use gelv_ui::geometry::Rect;
use gelv_ui::motion::ReducedMotion;
use gelv_ui::testing::{CapturedImage, InputScript, ViewCapture, ViewSession};
use gelv_ui::{ManualClock, MessageSender, Theme, UiScale};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Open(u32),
}

/// 计数句柄（跨线程原子计数：真实窗口的渲染/求值在 GPUI 线程上进行，状态需 `Send + Sync`）。
#[derive(Clone, Default)]
struct CallCounters {
    item: Arc<AtomicUsize>,
    key: Arc<AtomicUsize>,
}

impl CallCounters {
    fn bump_item(&self) {
        let _ = self.item.fetch_add(1, Ordering::Relaxed);
    }

    fn bump_key(&self) {
        let _ = self.key.fetch_add(1, Ordering::Relaxed);
    }

    fn item_calls(&self) -> usize {
        self.item.load(Ordering::Relaxed)
    }

    fn key_calls(&self) -> usize {
        self.key.load(Ordering::Relaxed)
    }
}

#[derive(Clone)]
struct AppState {
    list: VirtualListState<u32>,
    selected: Option<u32>,
    counters: Arc<CallCounters>,
    log: Vec<String>,
}

fn update(state: &mut AppState, message: Msg, _sender: &MessageSender<Msg>) {
    match message {
        Msg::Open(index) => {
            state.selected = Some(index);
            state.log.push(format!("open:{index}"));
        }
    }
}

fn full_size() -> SizeRule {
    SizeRule::fill(FillWeight::ONE)
}

/// 视图：VirtualList 直接作根（列表身份路径 `/c`，实现项 `/c/@<id>`），行高固定 `SPACE_9`（64dp）；
/// 行 0 初始选中、行 2 禁用、其余可交互（`on_press(Msg::Open(index))`）。
fn view(state: &AppState) -> Element<Msg> {
    let list = state.list.clone();
    let selected = state.selected;
    let key_counters = Arc::clone(&state.counters);
    let item_counters = Arc::clone(&state.counters);
    VirtualList::<u32, Msg>::new(10_000, move |index| {
        key_counters.bump_key();
        index as u32
    })
    .item(move |index| {
        item_counters.bump_item();
        let row = ListRow::new(format!("邮件 {index}"))
            .description("摘要")
            .selected(selected == Some(index as u32))
            .disabled(index == 2)
            .fixed_height(tokens::SPACE_9)
            .on_press(Msg::Open(index as u32));
        row.into()
    })
    .state(list)
    .selected_key(selected)
    .overscan(4)
    .width(full_size())
    .height(full_size())
    .into()
}

fn theme() -> Theme {
    let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../themes"),
        &adapter,
    );
    Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

fn rgb(theme: &Theme, token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let channel = |value: f64| (value * 255.0).round().clamp(0.0, 255.0) as u8;
    [channel(color.r()), channel(color.g()), channel(color.b())]
}

/// 半透明状态层 token 以 sRGB 编码值 source-over 叠在给定底色上的期望像素（与运行时状态层同一口径）。
fn blend(theme: &Theme, under: [u8; 3], token: Token<Color>) -> [u8; 3] {
    let color = theme.snapshot().get(token);
    let alpha = color.a();
    let channel = |value: u8, over: f64| {
        (f64::from(value) * (1.0 - alpha) + over * 255.0 * alpha)
            .round()
            .clamp(0.0, 255.0) as u8
    };
    [
        channel(under[0], color.r()),
        channel(under[1], color.g()),
        channel(under[2], color.b()),
    ]
}

fn pixel(image: &CapturedImage, x: f64, y: f64) -> [u8; 3] {
    let x = x.round().max(0.0) as u32;
    let y = y.round().max(0.0) as u32;
    let value = image.pixel(x, y).expect("像素坐标落在图像内");
    [value[0], value[1], value[2]]
}

fn max_diff(left: [u8; 3], right: [u8; 3]) -> u8 {
    (0..3)
        .map(|i| left[i].abs_diff(right[i]))
        .max()
        .unwrap_or(0)
}

fn assert_pixel(image: &CapturedImage, x: f64, y: f64, expected: [u8; 3], context: &str) {
    let actual = pixel(image, x, y);
    assert!(
        max_diff(actual, expected) <= 3,
        "{context}: 实际 {actual:?} 期望 {expected:?}（差 {}）",
        max_diff(actual, expected)
    );
}

fn run(session: &mut ViewSession<AppState, Msg>, script: InputScript) {
    session.run_script(&script).expect("输入脚本应成功");
}

/// 实现项的稳定 id 与几何矩形：列表根在 `/`（FocusScope 内容槽 `/c`），实现项根路径 `/c/@<id>`。
fn item_roots(capture: &ViewCapture) -> Vec<(usize, Rect)> {
    capture
        .geometry
        .nodes()
        .iter()
        .filter_map(|node| {
            let rest = node.path.strip_prefix("/c/@")?;
            if rest.is_empty() || !rest.chars().all(|ch| ch.is_ascii_digit()) {
                return None;
            }
            Some((rest.parse().ok()?, node.border_box))
        })
        .collect()
}

/// 语义快照里的 List 容器与 ListItem 节点（按名称里的逻辑索引）。
fn list_items(capture: &ViewCapture) -> Vec<(usize, Option<gelv_ui::semantics::Collection>)> {
    let Some(snapshot) = capture.semantics.as_ref() else {
        panic!("捕获应带语义快照");
    };
    let mut items: Vec<(usize, Option<gelv_ui::semantics::Collection>)> = snapshot
        .nodes()
        .iter()
        .filter(|node| node.role == gelv_ui::semantics::Role::ListItem)
        .map(|node| {
            let name = node.name.as_deref().unwrap_or_default();
            let index: usize = name
                .trim_start_matches("邮件 ")
                .parse()
                .unwrap_or_else(|_| panic!("ListItem 名称应含逻辑索引：{name}"));
            (index, node.collection)
        })
        .collect();
    items.sort_unstable_by_key(|(index, _)| *index);
    items
}

fn list_container(capture: &ViewCapture) -> Option<gelv_ui::semantics::Collection> {
    let snapshot = capture.semantics.as_ref()?;
    snapshot
        .nodes()
        .iter()
        .find(|node| node.role == gelv_ui::semantics::Role::List)
        .and_then(|node| node.collection)
}

#[test]
fn virtual_list_realizes_lazily_recycles_and_roves_over_real_window() {
    let host_theme = theme();
    let surface = rgb(&host_theme, tokens::BG_SURFACE);
    let row_selected = blend(&host_theme, surface, tokens::STATE_SELECTED);
    let row_disabled = blend(&host_theme, surface, tokens::STATE_DISABLED);
    let clock = Arc::new(ManualClock::new());
    let list = VirtualListState::<u32>::new();
    let counters = Arc::new(CallCounters::default());
    let state = AppState {
        list: list.clone(),
        selected: Some(0),
        counters: Arc::clone(&counters),
        log: Vec::new(),
    };
    let mut session = ViewSession::new(
        host_theme.clone(),
        UiScale::ONE,
        ReducedMotion::Reduced,
        Arc::clone(&clock),
        state,
        view,
        update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧");

    // ===== 1) 首帧惰性实现：10,000 项只调用 O(可见 + overscan) 次 item/key_at。 =====
    let item_before = counters.item_calls();
    let key_before = counters.key_calls();
    // `capture` 只读当前帧；用一次指针悬停（右下角行内）触发一次真实渲染帧，统计这一帧的 item/key_at 调用量。
    run(&mut session, InputScript::new().hover(1270.0, 790.0));
    let initial = session.capture().expect("初始捕获");
    let frame_item_calls = counters.item_calls() - item_before;
    let frame_key_calls = counters.key_calls() - key_before;
    assert!(
        frame_item_calls > 0 && frame_item_calls <= 120,
        "10,000 项首帧只实现可见±overscan：一帧 item 调用 {frame_item_calls}（上限 120）"
    );
    assert!(
        frame_key_calls <= 160,
        "key_at 只对实现索引调用（一帧 {frame_key_calls}，且 selected_key 未变不再解析）"
    );
    assert_eq!(list.item_count(), 10_000);
    let realized = list.realized();
    assert_eq!(realized.range().start, 0, "首帧从顶部开始实现");
    let row_height: f64 = 64.0;
    let visible_rows = ((800.0_f64 / row_height).ceil() as usize).min(10_000);
    assert!(
        realized.range().end >= visible_rows && realized.range().end <= visible_rows + 8,
        "实现窗口 = 可见行（{visible_rows}）± overscan 4：{:?}",
        realized.range()
    );
    let semantics_snapshot = list.semantics();
    assert_eq!(
        semantics_snapshot.active_index,
        Some(0),
        "selected_key=0 作为 roving 初始落点（活动项）"
    );
    assert_eq!(
        semantics_snapshot.selected_index,
        Some(0),
        "selected_key 解析为集合索引"
    );
    assert!(
        realized.range().contains(&0) && realized.fixed().is_empty(),
        "初始活动项 0 在可见窗口内（无需固定项）：{realized:?}"
    );
    let roots = item_roots(&initial);
    let root_ids: Vec<usize> = roots.iter().map(|(id, _)| *id).collect();
    assert_eq!(
        roots.len(),
        realized.range().len(),
        "几何只含实现项且按实现序号给出稳定 id：{root_ids:?}"
    );
    for index in 0..realized.range().len() {
        assert!(
            root_ids.contains(&index),
            "初始稳定 id 递增分配（index {index}）：{root_ids:?}"
        );
    }
    // 几何矩形按前缀偏移定位：行 index 顶部 = index × 64dp（行高 = SPACE_9 = 64dp，视口 800dp）。
    eprintln!(
        "DEBUG offset={:?} realized={:?} roots={:?}",
        list.offset(),
        list.realized(),
        roots
    );
    for (id, rect) in roots.iter().take(3) {
        assert!(
            (rect.origin.y - (*id as f64) * row_height).abs() < 0.01,
            "实现项 {id} 按前缀偏移定位：y={} 期望 {}",
            rect.origin.y,
            (*id as f64) * row_height
        );
        assert!(
            (rect.size.height - row_height).abs() < 0.01,
            "行高 64dp（id {id}）"
        );
    }
    // 语义集合：List 容器 total=10,000；实现项 Collection::item(total, index)。
    assert_eq!(
        list_container(&initial),
        Some(gelv_ui::semantics::Collection::container(10_000)),
        "List 容器集合信息（未实现项照常计数）"
    );
    let semantic_items = list_items(&initial);
    assert_eq!(
        semantic_items.len(),
        realized.range().len(),
        "只实现窗口内的 ListItem 进入语义树：{:?}",
        semantic_items
            .iter()
            .map(|(index, _)| *index)
            .collect::<Vec<_>>()
    );
    for (index, collection) in &semantic_items {
        assert_eq!(
            *collection,
            Some(gelv_ui::semantics::Collection::item(10_000, *index)),
            "实现项 {index} 的 Collection 索引是逻辑索引"
        );
    }
    // 选中/禁用行像素：行 0 选中（bg.surface + state.selected）、行 1 普通表面、行 2 禁用（state.disabled）。
    let row_rect = |capture: &ViewCapture, id: usize| -> Rect {
        item_roots(capture)
            .into_iter()
            .find(|(root_id, _)| *root_id == id)
            .map_or_else(|| panic!("缺少实现项 {id} 的几何"), |(_, rect)| rect)
    };
    let r0 = row_rect(&initial, 0);
    assert_pixel(
        &initial.image,
        r0.origin.x + r0.size.width - 24.0,
        r0.origin.y + r0.size.height * 0.25,
        row_selected,
        "选中行（行 0）状态层",
    );
    let r1 = row_rect(&initial, 1);
    assert_pixel(
        &initial.image,
        r1.origin.x + r1.size.width - 24.0,
        r1.origin.y + r1.size.height * 0.25,
        surface,
        "普通行（行 1）基础表面",
    );
    let r2 = row_rect(&initial, 2);
    assert_pixel(
        &initial.image,
        r2.origin.x + r2.size.width - 24.0,
        r2.origin.y + r2.size.height * 0.25,
        row_disabled,
        "禁用行（行 2）状态层",
    );

    // ===== 2) 键盘 roving：Tab 落点 = selected 行 0；↓ 到 1；再 ↓ 跳过禁用行 2 到 3；↑ 跳过 2 回 1。 =====
    run(&mut session, InputScript::new().key("tab"));
    let _ = session.capture().expect("Tab 后捕获");
    assert_eq!(
        list.active_key(),
        Some(0),
        "Tab 进入列表落在选中行（roving 初始落点）"
    );
    run(&mut session, InputScript::new().key("down"));
    let _ = session.capture().expect("↓ 后捕获");
    assert_eq!(list.active_key(), Some(1), "↓ 移动活动项到行 1（不发消息）");
    run(&mut session, InputScript::new().key("down"));
    let _ = session.capture().expect("再 ↓ 后捕获");
    assert_eq!(list.active_key(), Some(3), "↓ 跳过禁用的行 2 落到行 3");
    run(&mut session, InputScript::new().key("up"));
    let _ = session.capture().expect("↑ 后捕获");
    assert_eq!(list.active_key(), Some(1), "↑ 跳过禁用的行 2 回到行 1");
    assert!(
        session.state().log.is_empty(),
        "方向键只移动活动项，不发消息：{:?}",
        session.state().log
    );

    // ===== 3) End → 末项 9999：最少滚动到末尾并实现末行；Enter 调行自身 on_press。 =====
    run(&mut session, InputScript::new().key("end"));
    let end_capture = session.capture().expect("End 后捕获");
    assert_eq!(list.active_key(), Some(9999), "End 到末项");
    let end_realized = list.realized();
    assert_eq!(end_realized.range().end, 10_000, "窗口贴底");
    assert!(
        end_realized.range().start > 9_000,
        "End 只实现末尾附近窗口：{:?}",
        end_realized.range()
    );
    assert!(
        list_items(&end_capture)
            .iter()
            .any(|(index, _)| *index == 9999),
        "活动末项被实现并进入语义树"
    );
    let end_roots = item_roots(&end_capture);
    assert_eq!(
        end_roots.len(),
        end_realized.range().len(),
        "几何项数 = 实现窗口大小（{:?}）",
        end_realized.range()
    );
    run(&mut session, InputScript::new().key("enter"));
    let entered = session.capture().expect("Enter 后捕获");
    assert_eq!(
        session.state().log,
        vec!["open:9999".to_owned()],
        "Enter 调行自身 on_press（不是列表级事件）"
    );
    assert_eq!(
        list.selected_key(),
        Some(9999),
        "update 后父层把选中 key 改为最后打开的行"
    );
    assert!(
        list_items(&entered).iter().any(|(index, _)| *index == 9999),
        "选中/活动行保持实现"
    );

    // ===== 4) 滚轮滚动：旧实现项回收、新项实现（item 闭包再次调用、新稳定 id），每帧调用量仍 O(窗口)。 =====
    let calls_before_wheel = counters.item_calls();
    let keys_before_wheel = counters.key_calls();
    let offset_before_wheel = list.offset().y;
    run(
        &mut session,
        InputScript::new().scroll(640.0, 400.0, -60_000.0),
    );
    let wheeled = session.capture().expect("滚轮后捕获");
    let offset_after_wheel = list.offset();
    assert!(
        offset_after_wheel.y < offset_before_wheel - 20_000.0 && offset_after_wheel.y > 0.0,
        "滚轮向上滚动离开底部：{} → {}",
        offset_before_wheel,
        offset_after_wheel.y
    );
    let wheel_realized = list.realized();
    assert!(
        wheel_realized.range().start > 0 && wheel_realized.range().end < 10_000,
        "滚轮后实现窗口落在中段：{:?}",
        wheel_realized.range()
    );
    let item_delta = counters.item_calls() - calls_before_wheel;
    let key_delta = counters.key_calls() - keys_before_wheel;
    assert!(
        item_delta > 0 && item_delta <= 240,
        "滚轮一帧只实现新窗口：item 调用增量 {item_delta}（上限 240）"
    );
    assert!(
        key_delta <= 20_000,
        "滚轮帧的 key_at 只有实现项/一次锚点 key（若父层 selected_key 变化最多有一次 O(n) 解析，不在滚动路径重复）：增量 {key_delta}"
    );
    let wheel_roots = item_roots(&wheeled);
    let wheel_ids: Vec<usize> = wheel_roots.iter().map(|(id, _)| *id).collect();
    assert!(
        wheel_realized.fixed().contains(&9999),
        "活动项（9999）即使滚出可见区也作为固定项实现：{:?}",
        wheel_realized.fixed()
    );
    assert_eq!(
        wheel_roots.len(),
        wheel_realized.range().len() + wheel_realized.fixed().len(),
        "几何项数 = 实现窗口 + 固定项（{:?} fixed {:?}）",
        wheel_realized.range(),
        wheel_realized.fixed()
    );
    // 滚出窗口的旧 id 不再出现在几何中（被回收）。
    // 初始的普通项（行 1、行 3 等，行 0 已不是活动项）被回收：不再出现在几何里。
    for old_id in [1usize, 3, 4, 5] {
        assert!(
            !wheel_ids.contains(&old_id),
            "滚出实现窗口的项 {old_id} 被回收（几何 id：{wheel_ids:?}）"
        );
    }
    assert!(
        list_items(&wheeled).iter().any(|(index, _)| *index == 9999),
        "活动项 9999 滚出可见区后仍保留实现与语义节点"
    );
    // 滚出后焦点仍在活动项 9999：Enter 仍激活末行自身 on_press。
    run(&mut session, InputScript::new().key("enter"));
    let _ = session.capture().expect("滚出后 Enter 捕获");
    assert_eq!(
        session.state().log,
        vec!["open:9999".to_owned(), "open:9999".to_owned()],
        "活动项滚出视口后焦点不丢，Enter 仍激活行自身 on_press"
    );
    // Home 回到首项：滚回顶部重建原窗口（稳定 id 复用），活动项变为行 0。
    run(&mut session, InputScript::new().key("home"));
    let home_capture = session.capture().expect("Home 后捕获");
    assert_eq!(list.active_key(), Some(0), "Home 回首项");
    let home_realized = list.realized();
    assert_eq!(home_realized.range().start, 0, "Home 滚回顶部窗口");
    let home_roots = item_roots(&home_capture);
    assert!(
        home_roots.iter().any(|(id, _)| *id == 0),
        "滚回顶部后复用原稳定 id 0：{:?}",
        home_roots.iter().map(|(id, _)| *id).collect::<Vec<_>>()
    );
    assert!(
        list_items(&home_capture)
            .iter()
            .any(|(index, _)| *index == 0),
        "首项被实现并进入语义树"
    );
}
