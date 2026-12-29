//! runtime 单元测试的共享夹具与按主题拆分的测试子模块。
#![allow(
    clippy::assert_is_empty,
    clippy::items_after_statements,
    clippy::struct_excessive_bools
)]

use std::any::Any;

#[allow(clippy::wildcard_imports)]
use super::*;
use crate::box_model::Box as GelvBox;
use crate::element::ElementNode;
use crate::focus::PointerButton;
use crate::focus::{FocusTarget, Key, KeyEvent, PointerHit};
use crate::geometry::Point;
use crate::geometry::Size as GeometrySize;
use crate::interaction::Pressable;
use crate::motion::ReducedMotion;
use crate::semantics::{Action, ActionOutcome, ActionRequest, ActionValue, NodeId, Role};
use crate::text_input::{TextInput, TextInputState};
use crate::text_input_wiring::{ImeEvent, MemoryClipboard};
use crate::time::SystemClock;
use crate::typography::Text;
use crate::typography::{FontCatalog, MeasureShaper, ShapeRequest, ShapeResult};
use std::cell::{Cell, RefCell};
use std::rc::Rc;

/// 驱动一帧：求值 → 布局，直到不需要再求值（至多 [`MAX_MOUNT_PASSES`] 轮）。
fn drive_frame<S: 'static, M: Clone + 'static>(core: &mut RuntimeCore<S, M>, now: Duration) {
    for _ in 0..MAX_MOUNT_PASSES {
        core.evaluate_live(now);
        let needs = core
            .layout_frame(GeometrySize::new(400.0, 300.0), None, now)
            .expect("布局帧成功");
        if !needs {
            return;
        }
    }
}

/// 铺满根槽位的实心内容盒（用于 Pressable 内容）。
fn fill_box() -> GelvBox {
    GelvBox::new()
        .width(crate::box_model::SizeRule::fill(
            crate::box_model::FillWeight::ONE,
        ))
        .height(crate::box_model::SizeRule::fill(
            crate::box_model::FillWeight::ONE,
        ))
        .background(crate::tokens::BG_SURFACE)
}

/// 固定 48×32dp 的按钮内容盒。
fn small_box() -> GelvBox {
    GelvBox::new()
        .width(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_8))
        .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_7))
        .background(crate::tokens::BG_SURFACE)
}

fn test_theme() -> Theme {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
    let adapter: Arc<dyn gelv_token::KvAdapter> = Arc::new(gelv_token::CssAdapter);
    let bundle = gelv_theme::ThemeBundle::from_theme_dir(dir, &adapter);
    Theme::prepare(&bundle, gelv_theme::ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

/// 用 Box 根构造一个测试核心，并返回核心与消息句柄。
fn core_with<S: 'static, M: Clone + 'static>(
    state: S,
    view: impl Fn(&S) -> Element<M> + 'static,
    update: impl FnMut(&mut S, M, &MessageSender<M>) + 'static,
) -> (RuntimeCore<S, M>, MessageSender<M>) {
    let sender = MessageSender::new();
    let initial = view(&state);
    initial.validate().expect("测试初始视图必须有效");
    check_mountable(&initial).expect("测试根必须是 Box/Text");
    let parts = ViewHostParts {
        theme: test_theme(),
        state,
        view: Box::new(view),
        update: Box::new(update),
        app_scale: 1.0,
        reduced_motion: ReducedMotion::Full,
        clock: Arc::new(SystemClock::new()),
        initial,
        sender: sender.clone(),
    };
    (RuntimeCore::new(parts), sender)
}

/// 盒根视图（不依赖状态）。
fn box_view<S>(_state: &S) -> Element<usize> {
    Element::from(GelvBox::new())
}

#[derive(Clone, Default)]
struct RovingState {
    selected: usize,
    log: Vec<usize>,
}

fn roving_core(
    activation: crate::focus::RovingActivation,
    axis: crate::focus::RovingAxis,
    role: crate::semantics::Role,
) -> (RuntimeCore<RovingState, usize>, MessageSender<usize>) {
    let record: Rc<RefCell<Vec<(usize, InteractionState)>>> = Rc::new(RefCell::new(Vec::new()));
    let record_for_view = Rc::clone(&record);
    core_with(
        RovingState::default(),
        move |state: &RovingState| -> Element<usize> {
            let make = |index: usize| -> Element<usize> {
                let record = Rc::clone(&record_for_view);
                Element::from(
                    crate::interaction::Pressable::new(move |interaction| {
                        record.borrow_mut().push((index, interaction));
                        Element::from(small_box())
                    })
                    .role(role)
                    .name(format!("item-{index}"))
                    .selected(state.selected == index)
                    .on_press(10 + index),
                )
            };
            Element::from(
                crate::interaction::FocusScope::new(
                    crate::layout::HStack::new()
                        .child(make(0))
                        .child(make(1))
                        .child(make(2)),
                )
                .roving(crate::focus::RovingFocus::new(axis, activation))
                .role(crate::semantics::Role::RadioGroup),
            )
        },
        |state, message, _| {
            state.selected = message - 10;
            state.log.push(message);
        },
    )
}

#[derive(Clone, Default)]
struct TrapState {
    modal: bool,
    log: Vec<usize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum TrapMsg {
    Open,
    Close,
    Press(usize),
}

/// 构造一个带已解码位图的来源（可选声明逻辑尺寸）。
fn image_source_for_tests(
    id: &str,
    w: u32,
    h: u32,
    logical: Option<(f64, f64)>,
) -> crate::image::ImageSource {
    let bitmap = crate::image::ImageBitmap::from_rgba8(w, h, vec![255_u8; (w * h * 4) as usize])
        .expect("合法位图");
    let source = crate::image::ImageSource::from_decoded(id, 1, bitmap, 1.0).expect("合法来源");
    match logical {
        Some((lw, lh)) => source
            .with_logical_size(GeometrySize::new(lw, lh))
            .expect("合法逻辑尺寸"),
        None => source,
    }
}

/// 把公开低层原语转成 crate 内 ImageNode（与其 Element 节点同一份数据）。
fn image_node_of(view: crate::image::ImageView<()>) -> ImageNode<()> {
    let element = Element::<()>::from(view);
    element.as_image().cloned().expect("ImageView 即 ImageNode")
}

/// 固定 20×10dp 的测试文本叶（CPU 语义测试用；真实排版走 `TextMeasure`）。
struct FixedLeaf;

impl crate::box_model::LeafMeasure for FixedLeaf {
    fn measure(
        &self,
        _constraints: crate::box_model::Constraints,
    ) -> crate::box_model::MeasureResult {
        crate::box_model::MeasureResult {
            size: GeometrySize::new(20.0, 10.0),
            baseline: 8.0,
            has_baseline: true,
            intrinsic: crate::box_model::IntrinsicSize::default(),
            overflow: crate::box_model::Overflow::default(),
        }
    }
}

/// 测试文本工厂：所有 `Text` 都量成 20×10dp。
fn fixed_text_factory() -> TextLeafFactory {
    Arc::new(
        |_text: Text| -> Result<Arc<dyn crate::box_model::LeafMeasure>, UiError> {
            Ok(Arc::new(FixedLeaf))
        },
    )
}

/// 驱动一帧（带文本工厂）并重建语义树；返回语义快照。
fn drive_semantics<S: 'static, M: Clone + 'static>(
    core: &mut RuntimeCore<S, M>,
    viewport: GeometrySize,
    now: Duration,
) -> Snapshot {
    let factory = fixed_text_factory();
    for _ in 0..MAX_MOUNT_PASSES {
        core.evaluate_live(now);
        let needs = core
            .layout_frame(viewport, Some(&factory), now)
            .expect("布局帧成功");
        if !needs {
            break;
        }
    }
    core.refresh_semantics().expect("语义树构建成功");
    core.semantics_snapshot().expect("语义快照已构建").clone()
}

/// 语义动作请求：`ActionRequest::new(node, action)`。
fn action(node: &str, kind: crate::semantics::Action) -> ActionRequest {
    ActionRequest::new(NodeId::new(node), kind)
}

#[derive(Clone)]
struct InputApp {
    input: TextInputState,
    second: Option<TextInputState>,
    read_only: bool,
    disabled: bool,
    duplicate: bool,
    /// 语义视图是否处于错误态（invalid + error_message 关系 + 错误文本节点）。
    error: bool,
    log: Vec<&'static str>,
}

impl InputApp {
    fn single(text: &str) -> Self {
        let input = TextInputState::single_line();
        input.set_text(text);
        Self {
            input,
            second: None,
            read_only: false,
            disabled: false,
            duplicate: false,
            error: false,
            log: Vec::new(),
        }
    }
}

fn input_node(input: &TextInputState, read_only: bool, disabled: bool) -> Element<&'static str> {
    TextInput::new(input.clone())
        .placeholder("输入")
        .read_only(read_only)
        .disabled(disabled)
        .on_change("change")
        .on_submit("submit")
        .on_focus("focus")
        .on_blur("blur")
        .into()
}

fn input_view(state: &InputApp) -> Element<&'static str> {
    let mut stack = crate::layout::VStack::<&'static str>::new().child(input_node(
        &state.input,
        state.read_only,
        state.disabled,
    ));
    if let Some(second) = &state.second {
        stack = stack.child(input_node(second, false, false));
    }
    if state.duplicate {
        stack = stack.child(input_node(&state.input, state.read_only, state.disabled));
    }
    stack.into()
}

fn input_update(
    state: &mut InputApp,
    message: &'static str,
    _sender: &MessageSender<&'static str>,
) {
    state.log.push(message);
}

/// 带语义附着（label/description/error 关系、required/invalid）的文本输入视图：
/// 字段框架产出的语义形状（顶层作用域 `window` 下相对 id：label/input/description/error）。
fn semantic_input_view(state: &InputApp) -> Element<&'static str> {
    let mut input = TextInput::<&'static str>::new(state.input.clone())
        .required(true)
        .read_only(state.read_only)
        .disabled(state.disabled)
        .semantic_id("input")
        .labelled_by("label")
        .described_by("description")
        .on_change("change")
        .on_focus("focus")
        .on_blur("blur");
    if state.error {
        input = input.invalid(true).error_message("error");
    }
    let mut stack = crate::layout::VStack::<&'static str>::new()
        .child(Element::from(Text::label("收件人")).semantic_id("label"))
        .child(input)
        .child(Element::from(Text::caption("请填写")).semantic_id("description"));
    if state.error {
        stack = stack.child(
            Element::from(Text::caption("不能为空"))
                .semantic_id("error")
                .semantic_live(crate::semantics::Live::Polite),
        );
    }
    stack.into()
}

/// 固定规则 mock 塑形：ASCII/标点 8dp、空格 4dp、非 ASCII 16dp；行盒 20 高 / 15 基线。
struct MockShaper;

impl MeasureShaper for MockShaper {
    fn shape(&self, request: &ShapeRequest<'_>) -> ShapeResult {
        let width: f64 = request
            .text
            .chars()
            .map(|ch| match ch {
                ' ' => 4.0,
                c if c.is_ascii() => 8.0,
                _ => 16.0,
            })
            .sum();
        ShapeResult {
            width,
            height: 20.0,
            baseline: 15.0,
        }
    }
}

struct InputIo {
    catalog: Arc<FontCatalog>,
    shaper: MockShaper,
    clipboard: MemoryClipboard,
}

impl InputIo {
    fn new() -> Self {
        let catalog = FontCatalog::from_bundled_dir(
            std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"),
        )
        .expect("打包字体目录");
        Self {
            catalog: Arc::new(catalog),
            shaper: MockShaper,
            clipboard: MemoryClipboard::with_text("粘贴"),
        }
    }

    fn factory(&self, theme: &Theme) -> TextLeafFactory {
        layout::typography_text_factory(
            Arc::clone(&self.catalog),
            theme.clone(),
            Arc::new(MockShaper),
        )
    }

    fn env(&mut self) -> TextInputEnv<'_> {
        TextInputEnv {
            shaper: &self.shaper,
            catalog: self.catalog.as_ref(),
            clipboard: &mut self.clipboard,
            scroll: None,
            page_lines: 3,
        }
    }
}

/// 驱动一帧文本输入布局（求值 → 录制/工厂 → layout_frame_with 带环境），直到不再请求重排。
fn drive_input_frame<S: Clone + 'static>(
    core: &mut RuntimeCore<S, &'static str>,
    io: &mut InputIo,
    now: Duration,
) {
    for _ in 0..MAX_MOUNT_PASSES {
        core.evaluate_live(now);
        let theme = core.theme.clone();
        let factory = io.factory(&theme);
        let mut env = io.env();
        let needs = core
            .layout_frame_with(
                GeometrySize::new(400.0, 300.0),
                Some(&factory),
                now,
                Some(&mut env),
            )
            .expect("文本输入布局帧成功");
        if !needs {
            return;
        }
    }
}

/// 布局 + 处理所有入队消息（update → rebuild），直到没有待处理消息。
fn settle_input<S: Clone + 'static>(
    core: &mut RuntimeCore<S, &'static str>,
    io: &mut InputIo,
    now: Duration,
) {
    for _ in 0..8 {
        drive_input_frame(core, io, now);
        let stats = core.step(now).expect("消息批处理成功");
        if stats.messages == 0 {
            return;
        }
    }
}

/// 按下并释放指针（左键）于给定窗口 dp 点。
fn click_input<S: Clone + 'static>(
    core: &mut RuntimeCore<S, &'static str>,
    io: &mut InputIo,
    position: Point,
    now: Duration,
) {
    let hit = core.pointer_hit_at(position);
    let mut env = io.env();
    core.handle_pointer_with(
        PointerEvent::Down {
            position,
            button: PointerButton::Primary,
            hit,
        },
        now,
        Some(&mut env),
    );
    let hit = core.pointer_hit_at(position);
    let mut env = io.env();
    core.handle_pointer_with(
        PointerEvent::Up {
            position,
            button: PointerButton::Primary,
            hit,
        },
        now,
        Some(&mut env),
    );
}

/// 虚拟列表 CPU 测试行：`Pressable`（role ListItem、名称 `行 N`）包裹一个宽 Fill、高 `tokens::SPACE_10`
/// 的盒（行高 = 默认估计高度 96dp，估计与实测一致时首轮即收敛）。
fn virtual_row(index: usize) -> Element<usize> {
    crate::interaction::Pressable::new(move |_| {
        Element::from(
            GelvBox::new()
                .width(crate::box_model::SizeRule::fill(
                    crate::box_model::FillWeight::ONE,
                ))
                .height(crate::box_model::SizeRule::fixed(crate::tokens::SPACE_10)),
        )
    })
    .role(Role::ListItem)
    .name(format!("行 {index}"))
    .on_press(index)
    .into()
}

/// 10,000 项虚拟列表视图（按需 key = 索引；item 闭包对每个实现索引调用一次，计数用于惰性断言）。
fn virtual_list_view(
    state: &crate::scroll::VirtualListState<u32>,
    calls: &Rc<Cell<usize>>,
    key_calls: &Rc<Cell<usize>>,
    selected: Option<u32>,
) -> Element<usize> {
    let item_calls = Rc::clone(calls);
    let key_counter = Rc::clone(key_calls);
    crate::virtual_list::VirtualList::<u32, usize>::new(10_000, move |index| {
        key_counter.set(key_counter.get() + 1);
        index as u32
    })
    .item(move |index| {
        item_calls.set(item_calls.get() + 1);
        virtual_row(index)
    })
    .state(state.clone())
    .selected_key(selected)
    .into()
}

/// 驱动一帧（`evaluate_live` + `layout_frame` 直到收敛）；返回是否跑了多轮。与适配层顺序一致：先写视口。
fn drive_virtual<S: 'static, M: Clone + 'static>(
    core: &mut RuntimeCore<S, M>,
    viewport: GeometrySize,
    now: Duration,
) -> bool {
    let factory = fixed_text_factory();
    let mut rounds = 0;
    for _ in 0..MAX_MOUNT_PASSES {
        core.set_viewport_dp(viewport);
        core.evaluate_live(now);
        rounds += 1;
        let needs = core
            .layout_frame(viewport, Some(&factory), now)
            .expect("布局帧成功");
        if !needs {
            break;
        }
    }
    rounds > 1
}

/// 当前焦点所在的交互目标键（身份路径；测试读回用）。
fn focused_target_key<S: 'static, M: Clone + 'static>(core: &RuntimeCore<S, M>) -> Option<String> {
    let focused = core.focus_model().focused()?;
    core.mount
        .targets
        .values()
        .find(|entry| entry.active && entry.focus_id == *focused)
        .map(|entry| entry.key.clone())
}

/// 当前几何索引里的元素身份路径集合。
fn geometry_paths<S: 'static, M: Clone + 'static>(core: &RuntimeCore<S, M>) -> Vec<String> {
    core.frame_geometry_clone()
        .map_or_else(Vec::new, |(_, nodes)| {
            nodes.into_iter().map(|node| node.path).collect()
        })
}

/// 几何路径是否是某个实现项的根（`/c/@<id>`，不含项内更深的内容槽/子项）。
fn is_item_root(path: &str) -> bool {
    path.strip_prefix("/c/@")
        .is_some_and(|rest| !rest.is_empty() && rest.chars().all(|ch| ch.is_ascii_digit()))
}

mod core;
mod focus_pointer;
mod overlays;
mod semantics;
mod text_input;
mod text_input_scroll;
mod virtual_list;
