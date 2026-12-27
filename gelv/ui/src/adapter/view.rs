//! 视图宿主根视图（`ViewHost` 的真实窗口侧）：每帧推进消息/重建，再把当前 `Element` 画成 GPUI 元素，
//! 并把 GPUI 键盘/指针/窗口激活动作归一化为 `focus` 模型的平台无关事件。
//!
//! 分工：平台无关的 `ViewHost`/`MessageSender`/`RuntimeCore` 在 `crate::runtime`；本文件只负责
//! 窗口创建、GPUI 事件归一化、Box/Text 两种已接入根节点的绘制与唤醒泵（`MessageSender::send` →
//! 前景任务 → `refresh_windows`）。GPUI 类型只在本文件出现，不泄漏到公共 API。
//!
//! 当前分批状态：焦点/指针目标注册与激活命令消费要等交互原语（`Pressable`/`FocusScope`）合入；
//! 在此之前键盘/指针事件仍走 `KeyDispatcher`/`PointerModel`，但没有可命中/可聚焦目标，因此只
//! 产生模型状态变化（悬停/按压/捕获/焦点）时才请求帧，隐藏的输入不会触发重绘。

use std::cell::{Cell, RefCell};
use std::collections::BTreeMap;
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use futures::channel::mpsc;
use gpui::{
    AnyElement, App, AppContext as _, Bounds, Context, CursorStyle, DispatchPhase, Div,
    ElementInputHandler, EntityInputHandler, FocusHandle, IntoElement, KeyDownEvent, KeyUpEvent,
    MouseButton, MouseDownEvent, MouseExitEvent, MouseMoveEvent, MouseUpEvent, ParentElement as _,
    Render, Styled as _, Subscription, UTF16Selection, Window, canvas, div, point, prelude::*, px,
    size,
};
use gpui_platform::application;

use crate::UiError;
use crate::contract::{RenderContext, TextScene, TextSceneItem};
use crate::focus::{
    Key, KeyEvent, KeyPhase, Modifiers as FocusModifiers, PointerButton, PointerEvent, PointerStyle,
};
use crate::geometry::{Point, Rect};
use crate::overlays::{OpenTrigger, OverlayKey, OverlayState, ToastId, ToastInfo};
use crate::overlays_wiring::{
    collect_overlay_declarations, overlay_content, parse_toast_item_key, toast_item_key,
    toast_region_key,
};
use crate::runtime::{
    FocusedTextInput, OverlayContentScene, OverlayPointerDown, RuntimeCore, TextInputPlacement,
    ToastPaintState, ViewHostParts, text_with_role,
};
use crate::runtime_semantics::ROOT_ACCESSIBLE_NAME;
use crate::scroll_wiring::scroll_line_step_dp;
use crate::semantics::ActionOutcome;
use crate::text_input::Selection;
use crate::text_input_runtime::TextInputEnv;
use crate::text_input_wiring::{ImeEvent, TextInputGeometry};
use crate::theme::Theme;
use crate::time::Clock;
use crate::typography::{FontCatalog, TextTone, TextWrap};
use std::ops::Range;

use super::a11y;
use super::app::{logical_size, render_text_scene, window_options};
use super::fonts::{self, register_packaged_fonts};
use super::icon;
use super::image::ImageStage;
use super::overlays::{
    OverlayPaintItem, OverlayPaintKind, OverlaySurface, measure_toast, measure_tooltip,
    paint_overlay_layer,
};
use super::paint;
use super::text::{RecordedShaper, RenderedTextItem, ShapeTrace, TextShaper};
use super::text_input::{self, GpuiClipboard};
use super::text_input::{ime_mark_event, ime_replace_event};

/// 运行时窗口标题（与静态场景的「格律」区分，便于测试与手工观察）。
const VIEW_WINDOW_TITLE: &str = "格律 — 页面";

/// 视图宿主根视图：一个窗口对应一个 `ViewRoot`，核心 `RuntimeCore` 由 `Rc<RefCell<…>>` 共享给
/// 测试会话读回（真实宿主运行期间只有根视图持有）。
pub(crate) struct ViewRoot<S: 'static, M: Clone + 'static> {
    core: Rc<RefCell<RuntimeCore<S, M>>>,
    theme: Theme,
    ui_scale: crate::metrics::UiScale,
    clock: Arc<dyn Clock + Send + Sync>,
    catalog: Option<Arc<FontCatalog>>,
    /// 图像根阶段（每窗口 ImageRuntime + 单个 ImageMount<M> + 纹理缓存；首次遇到 Image 根时创建）。
    image_stage: Option<ImageStage<M>>,
    focus_handle: FocusHandle,
    /// 运行时错误（渲染/重建失败）写回给宿主任务，由宿主结束窗口并返回 `Err`。
    outcome: Rc<RefCell<Option<Result<(), UiError>>>>,
    frames: Rc<Cell<u64>>,
    /// 定时帧任务代次：每次渲染递增，使旧的过渡/计时器唤醒任务失效。
    timer_generation: Rc<Cell<u64>>,
    /// 指针按下序列（每次按下递增；按下/释放沿用同一序列，供浮层防误触）。
    press_sequence: u64,
    _activation: Subscription,
}

impl<S: 'static, M: Clone + 'static> ViewRoot<S, M> {
    /// 创建根视图并聚焦它（键盘事件从根节点冒泡到监听器）。
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn new(
        core: Rc<RefCell<RuntimeCore<S, M>>>,
        theme: Theme,
        ui_scale: crate::metrics::UiScale,
        clock: Arc<dyn Clock + Send + Sync>,
        outcome: Rc<RefCell<Option<Result<(), UiError>>>>,
        frames: Rc<Cell<u64>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let focus_handle = cx.focus_handle();
        window.focus(&focus_handle, cx);
        // 语义 bounds 的 dp → 物理像素换算与绘制同一 UiScale（窗口打开时确定）。
        core.borrow_mut().set_ui_scale(ui_scale);
        // 窗口激活/失焦：失活暂停浮层计时并清指针状态（`handle_window_activation` 清 hover/pressed/capture，
        // 不产生消息；有状态变化才请求帧）；恢复后从剩余时长继续。光标样式由下一帧渲染期统一读取
        // 指针模型重算（失焦清指针后自然回到默认箭头）。
        let activation = {
            let core = Rc::clone(&core);
            let clock = Arc::clone(&clock);
            cx.observe_window_activation(window, move |_root, window, cx| {
                let active = window.is_window_active();
                let changed = core
                    .borrow_mut()
                    .handle_window_activation(active, clock.now());
                if changed {
                    cx.notify();
                }
            })
        };
        Self {
            core,
            theme,
            ui_scale,
            clock,
            catalog: None,
            image_stage: None,
            focus_handle,
            outcome,
            frames,
            timer_generation: Rc::new(Cell::new(0)),
            press_sequence: 0,
            _activation: activation,
        }
    }

    /// 把当前应用状态取出（测试会话结束时交还测试线程）。
    pub(crate) fn take_state(&mut self) -> Option<S> {
        self.core.borrow_mut().take_state()
    }

    /// 当前渲染上下文（由窗口逻辑视口、系统 DPI 与有效 UiScale 构造）。
    fn render_context(&self, window: &Window) -> RenderContext<'_> {
        RenderContext::new(
            &self.theme,
            self.ui_scale,
            window.scale_factor(),
            logical_size(window.viewport_size()),
        )
    }

    /// 应用缩放（dp → 窗口逻辑像素），与 `RenderContext::app_scale` 同口径。
    fn app_scale(&self, window: &Window) -> f64 {
        self.render_context(window).app_scale()
    }

    /// 一帧的「求值 → lowering → 布局 → 对账」循环（多轮收敛，最多 `MAX_MOUNT_PASSES` 轮）。
    ///
    /// 返回最后一次文本预排版的字体目录（无文本叶时为 None）。`input_recorded` 是当帧文本输入的塑形
    /// 留痕快照（与布局期焦点对账/环境构造共用）。失败返回可读 `UiError`（调用方结束宿主）。
    fn run_layout_passes(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        now: Duration,
        viewport_dp: crate::geometry::Size,
        input_recorded: Option<&(RecordedShaper, Arc<FontCatalog>)>,
    ) -> Result<Option<Arc<FontCatalog>>, UiError> {
        let mut catalog: Option<Arc<FontCatalog>> = None;
        for _pass in 0..crate::runtime::MAX_MOUNT_PASSES {
            self.core.borrow_mut().evaluate_live(now);
            // 塑形留痕覆盖真实 Text 叶与文本输入的显示文本（TextInputLeaf 的测量/几何共用同一快照）。
            let mut texts: Vec<crate::typography::Text> = self.core.borrow().live_texts().to_vec();
            texts.extend(
                self.core
                    .borrow()
                    .text_input_shape_specs()
                    .into_iter()
                    .map(|(text, _)| text),
            );
            let pass_catalog = if texts.is_empty() {
                None
            } else {
                Some(self.ensure_catalog()?)
            };
            let factory: Option<crate::layout::TextLeafFactory> = match &pass_catalog {
                Some(pass_catalog) => {
                    Some(self.build_text_factory(window, &texts, pass_catalog)?)
                }
                None => None,
            };
            let layout = match (input_recorded, pass_catalog.as_deref()) {
                (Some((recorded, _)), Some(input_catalog)) => {
                    let mut clipboard = GpuiClipboard::new(&*cx);
                    let mut env = TextInputEnv {
                        shaper: recorded,
                        catalog: input_catalog,
                        clipboard: &mut clipboard,
                        scroll: None,
                        page_lines: 3,
                    };
                    self.core.borrow_mut().layout_frame_with(
                        viewport_dp,
                        factory.as_ref(),
                        now,
                        Some(&mut env),
                    )
                }
                _ => self.core.borrow_mut().layout_frame_with(
                    viewport_dp,
                    factory.as_ref(),
                    now,
                    None,
                ),
            };
            let needs_reeval = layout?;
            catalog = pass_catalog;
            if !needs_reeval {
                break;
            }
        }
        Ok(catalog)
    }

    /// 运行时失败：写回宿主结果并结束事件循环。
    fn fail(&mut self, error: UiError, cx: &mut Context<Self>) {
        // 帧处理中途失败也要结束帧标记（否则后续 `send` 不再唤醒）。
        let _ = self.core.borrow().end_frame();
        *self.outcome.borrow_mut() = Some(Err(error));
        cx.quit();
    }
    /// 按键按下：可打印字符交给 GPUI 文本输入路径（WM_CHAR / `dispatch_keystroke` 的字符回退 → `EntityInputHandler`），
    /// 其它键归一化为 `focus::KeyEvent` 交给运行时（焦点/键盘/文本编辑命令分发；文本编辑键经 `KeyCommand::TextInput`）。
    ///
    /// 文本编辑键（Enter/退格/方向键/主修饰组合等）由运行时消费后调用 `cx.stop_propagation()`：阻止
    /// `dispatch_keystroke` 的字符回退再次把控制字符（如 Enter 的 `\n`）送进输入处理器。
    fn on_key_down(&mut self, event: &KeyDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        if self.printable_text_input_key(event) {
            return;
        }
        if let Some(key) = map_key(&event.keystroke) {
            let now = self.clock.now();
            let key_event = KeyEvent {
                key,
                modifiers: map_modifiers(event.keystroke.modifiers),
                phase: KeyPhase::Press,
                repeat: event.is_held,
            };
            let changed = self.with_text_input(window, cx, |core, env| {
                core.handle_key_with(key_event, now, env)
            });
            if changed {
                cx.notify();
            }
            cx.stop_propagation();
        }
    }

    /// 可打印字符键（无 Ctrl/平台键/Alt）：焦点文本输入可编辑时由 GPUI 文本输入路径插入字符（不经编辑命令，避免重复）。
    fn printable_text_input_key(&self, event: &KeyDownEvent) -> bool {
        let modifiers = event.keystroke.modifiers;
        if modifiers.control || modifiers.platform || modifiers.alt {
            return false;
        }
        let key = event.keystroke.key.as_str();
        let is_character = key == "space"
            || (key.chars().count() == 1 && key.chars().next().is_some_and(|ch| !ch.is_control()));
        if !is_character {
            return false;
        }
        self.core
            .borrow()
            .focused_text_input()
            .is_some_and(|input| !input.disabled && !input.read_only)
    }

    /// 按键释放：交给运行时（Space 在释放时激活、焦点环来源等规则在模型里；文本输入的释放不产生编辑）。
    fn on_key_up(&mut self, event: &KeyUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        if let Some(key) = map_key(&event.keystroke) {
            let now = self.clock.now();
            let key_event = KeyEvent {
                key,
                modifiers: map_modifiers(event.keystroke.modifiers),
                phase: KeyPhase::Release,
                repeat: false,
            };
            let changed = self.with_text_input(window, cx, |core, env| {
                core.handle_key_with(key_event, now, env)
            });
            if changed {
                cx.notify();
            }
        }
    }

    /// 指针位置从窗口逻辑像素换算回 dp（与 Box 绘制/命中同一坐标体系）。
    fn dp_position(&self, window: &Window, position: gpui::Point<gpui::Pixels>) -> Point {
        let scale = self.app_scale(window).max(f64::EPSILON);
        Point::new(
            f64::from(position.x.as_f32()) / scale,
            f64::from(position.y.as_f32()) / scale,
        )
    }

    /// 当前应设置的整窗系统光标样式（渲染期读取运行时指针模型）。
    ///
    /// 滚动条拖动中强制 `Drag`；否则取 `PointerModel::pointer_style()`。映射见 [`cursor_style_for`]：
    /// Clickable → PointingHand；TextInput → IBeam；Drag（拖拽事务/滚动条拖动）→ ClosedHand；
    /// Disabled 与 Default → Arrow（禁用目标不接收指针并回到默认箭头，不显示不可用光标：
    /// 契约只区分默认/可点击/文本/拖动/禁用五种角色，禁用不是系统级“禁止”语义）。
    /// GPUI 的 `Window::set_window_cursor_style` 只能在绘制期调用，因此由 `render` 末尾的 canvas
    /// 绘制回调设置（事件处理里只更新指针模型并请求帧，不在事件回调里直接设光标）。
    fn cursor_style(&self) -> CursorStyle {
        let core = self.core.borrow();
        let style = if core.scroll_drag_active() {
            PointerStyle::Drag
        } else {
            core.pointer_model().pointer_style()
        };
        cursor_style_for(style)
    }

    /// 指针离开窗口（`MouseExitEvent`）：清 hover（`PointerEvent::Leave`）并清理浮层悬停/滚动条/Toast 悬停与
    /// 拖动；指针捕获在 `Leave` 下保持（`WindowBlur` 才取消事务），拖动出窗仍可在释放时结算。
    fn on_mouse_exit(
        &mut self,
        _event: &MouseExitEvent,
        _window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let changed = self.core.borrow_mut().handle_pointer_leave();
        if changed {
            cx.notify();
        }
    }

    /// 指针按下（左键）：先经浮层接线路由（外部点击/锚点切换/遮罩消费、Toast 按钮、浮层内容、模态遮挡），
    /// 只有未被浮层消费/遮挡时才继续滚动条/基础树目标命中与 `PointerModel`；文本输入目标同时聚焦并定位光标
    /// （Shift+点击扩展选区）。
    fn on_mouse_down(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let position = self.dp_position(window, event.position);
        self.press_sequence = self.press_sequence.wrapping_add(1);
        let now = self.clock.now();
        let shift = event.modifiers.shift;
        let press_sequence = self.press_sequence;
        let control = {
            let mut core = self.core.borrow_mut();
            core.handle_overlay_pointer_down(position, press_sequence, now)
        };
        let changed = match control {
            OverlayPointerDown::Free => {
                // 滚动条优先于内容：命中滚动条即消费指针（thumb → 开始拖动；轨道 → 按页；锁定 → Ignored）。
                if self.core.borrow_mut().scroll_pointer_down(position, now) {
                    cx.notify();
                    return;
                }
                let hit = self.core.borrow().pointer_hit_at(position);
                self.with_text_input(window, cx, |core, env| {
                    core.set_pointer_shift(shift);
                    core.handle_pointer_with(
                        PointerEvent::Down {
                            position,
                            button: PointerButton::Primary,
                            hit,
                        },
                        now,
                        env,
                    )
                })
            }
            OverlayPointerDown::Overlay => {
                // 浮层内容里的滚动条优先于内容命中（thumb 拖动/轨道按页与基础树同一滚动运行时：
                // 内容滚动帧已按宿主矩形换算为窗口坐标并排在基础树之后）。
                if self.core.borrow_mut().scroll_pointer_down(position, now) {
                    cx.notify();
                    return;
                }
                // 指针落在可接收输入的浮层（弹层内容/Toast 表面）：交给 PointerModel
                // 按指针命中（浮层内容内的交互目标与文本输入由 pointer_hit_at 在内容 laid 树内求得）；
                // 带文本输入环境以支持内容内文本输入的指针点选/拖动选区（与基础树同一路径）。
                let hit = self.core.borrow().pointer_hit_at(position);
                self.with_text_input(window, cx, |core, env| {
                    core.set_pointer_shift(shift);
                    core.handle_pointer_with(
                        PointerEvent::Down {
                            position,
                            button: PointerButton::Primary,
                            hit,
                        },
                        now,
                        env,
                    )
                })
            }
            OverlayPointerDown::Consumed | OverlayPointerDown::Background => true,
        };
        if changed {
            cx.notify();
        }
    }

    /// 指针释放（左键）：在目标内释放时由 `PointerModel` 产生 `Activate`；文本输入结束拖动选区。
    fn on_mouse_up(&mut self, event: &MouseUpEvent, window: &mut Window, cx: &mut Context<Self>) {
        let position = self.dp_position(window, event.position);
        let now = self.clock.now();
        let toast_pressed = self
            .core
            .borrow_mut()
            .handle_overlay_pointer_up(Some(position), now);
        let changed = toast_pressed
            | if self.core.borrow().scroll_drag_active() {
                // 正在拖动滚动条 thumb：结束拖动（释放指针捕获）；否则交 `PointerModel`（内容目标）。
                self.core.borrow_mut().scroll_pointer_up(now)
            } else {
                let hit = self.core.borrow().pointer_hit_at(position);
                self.with_text_input(window, cx, |core, env| {
                    core.handle_pointer_with(
                        PointerEvent::Up {
                            position,
                            button: PointerButton::Primary,
                            hit,
                        },
                        now,
                        env,
                    )
                })
            };
        if changed {
            cx.notify();
        }
    }

    /// 指针移动：更新浮层悬停输入（Tooltip 悬停、Toast 悬停暂停计时）与基础 hover 目标，
    /// 以及文本输入拖动选区；有变化才请求帧。
    fn on_mouse_move(
        &mut self,
        event: &MouseMoveEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let position = self.dp_position(window, event.position);
        let now = self.clock.now();
        let overlay_changed = self
            .core
            .borrow_mut()
            .handle_overlay_pointer_move(Some(position), now);
        // 拖动滚动条 thumb：继续按指针位置映射偏移（离开轨道/仍按几何夹到两端）；否则悬停显隐 +
        // 内容命中移动（有变化才请求帧）；文本输入拖动选区按内容坐标扩展。
        let changed = if self.core.borrow().scroll_drag_active() {
            let moved = self.core.borrow_mut().scroll_pointer_move(position, now);
            overlay_changed || moved
        } else {
            let hovered = self.core.borrow_mut().scroll_hover(position, now);
            let hit = self.core.borrow().pointer_hit_at(position);
            let pointer = self.with_text_input(window, cx, |core, env| {
                core.handle_pointer_with(PointerEvent::Move { position, hit }, now, env)
            });
            overlay_changed || hovered || pointer
        };
        if changed {
            cx.notify();
        }
    }

    /// 滚轮事件：GPUI 的增量是逻辑像素（`Pixels` = dp × 应用缩放；`Lines` 按正文字体行高换算），
    /// 指针位置换算回 dp 后交 `runtime_scroll`：按指针下滚动链（最内层先、边界传外层、轴独立、
    /// 不反弹）逐层消费；有偏移变化才请求帧。方向约定：+y 向下滚（查看更下方内容）。
    fn on_scroll(
        &mut self,
        event: &gpui::ScrollEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let position = self.dp_position(window, event.position);
        let app_scale = self.app_scale(window);
        let logical = match event.delta {
            gpui::ScrollDelta::Pixels(delta) => {
                Point::new(f64::from(delta.x.as_f32()), f64::from(delta.y.as_f32()))
            }
            gpui::ScrollDelta::Lines(delta) => {
                let line = scroll_line_step_dp(&self.theme);
                Point::new(
                    f64::from(delta.x) * line * app_scale,
                    f64::from(delta.y) * line * app_scale,
                )
            }
        };
        let now = self.clock.now();
        let changed = self
            .core
            .borrow_mut()
            .scroll_wheel(position, logical, app_scale as f32, now);
        if changed {
            cx.notify();
        }
    }
}

impl<S: 'static, M: Clone + 'static> Render for ViewRoot<S, M> {
    #[allow(clippy::too_many_lines)]
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let mut root: gpui::Stateful<Div> = div().id("gelv-runtime-root").relative().size_full();
        self.frames.set(self.frames.get() + 1);
        // 每次渲染递增定时任务代次：旧的过渡/截止时间唤醒任务随之失效。
        let timer_generation = self.timer_generation.get().wrapping_add(1);
        self.timer_generation.set(timer_generation);
        // 进入一帧：帧内消息投递不重复唤醒（本帧结束时按剩余队列决定是否预约下一帧）。
        self.core.borrow().begin_frame();
        // 上一帧末记下的 on_resize 延迟消息在本帧开头入队，由这一步的批处理消费（每帧每个分隔条至多一条）。
        self.core.borrow_mut().flush_outgoing();
        // 1) 每帧先推进消息（多批重建在这一次 render 里完成，布局/绘制仍只做一次）。
        let now = self.clock.now();
        let stepped = self.core.borrow_mut().step(now);
        if let Err(error) = stepped {
            self.fail(error, cx);
            return root;
        }
        // 1.5) 图像根（独立节点，身份路径 "/"）：挂载/对账/轮询先于绘制；来源/选项变化在本帧同步，
        // 回调消息入队后由下一帧 step 处理并触发 update/view 重建。图像根与 Text 根一样不参与
        // 布局 lowering/交互挂载：先清掉上一帧可能残留的 FrameScene、文本叶与语义记录（布局根路径不变）。
        let image_root: Option<crate::image::ImageNode<M>> = self
            .core
            .borrow()
            .current()
            .and_then(|element| element.as_image().cloned());
        if image_root.is_some() {
            self.core.borrow_mut().clear_frame();
        }
        let viewport_dp = self.render_context(window).viewport_dp();
        if let Err(error) = self.sync_image_root(image_root.as_ref(), viewport_dp) {
            self.fail(error, cx);
            return root;
        }
        // 文本根没有布局帧；把视口写入核心供语义根 Window bounds 使用（非文本根在 layout_frame 里更新）。
        self.core.borrow_mut().set_viewport_dp(viewport_dp);
        // Text 根单独走文本项路径（不做交互 lowering）；其余（布局/交互根）走「求值 → lowering → 布局 → 对账」循环；
        // Image 根走独立的图像阶段（见 1.5）。
        let text_root: Option<crate::typography::Text> = {
            let core = self.core.borrow();
            core.current()
                .and_then(|element| element.as_text().cloned())
        };
        let mut catalog: Option<Arc<FontCatalog>> = None;
        // 文本输入的当帧塑形留痕快照（布局期焦点对账与环境构造共用；无输入时不必录制）。
        let input_specs = self.core.borrow().text_input_shape_specs();
        let input_recorded = if input_specs.is_empty() {
            None
        } else {
            match self.ensure_catalog() {
                Ok(input_catalog) => Some((
                    self.record_shaper(window, &input_catalog, &input_specs),
                    input_catalog,
                )),
                Err(_) => None,
            }
        };
        if text_root.is_none() && image_root.is_none() {
            match self.run_layout_passes(window, cx, now, viewport_dp, input_recorded.as_ref()) {
                Ok(pass_catalog) => catalog = pass_catalog,
                Err(error) => {
                    self.fail(error, cx);
                    return root;
                }
            }
        } else if text_root.is_some() {
            if let Err(error) = self.ensure_catalog() {
                self.fail(error, cx);
                return root;
            }
            catalog = self.catalog.clone();
        }
        // 浮层声明/内容需要字体目录（即使基础树没有文本叶）：有浮层声明时同样准备 catalog。
        let has_overlay_decls = {
            let core = self.core.borrow();
            core.current()
                .is_some_and(|element| !collect_overlay_declarations(element).is_empty())
        };
        if has_overlay_decls && catalog.is_none() {
            match self.ensure_catalog() {
                Ok(built) => catalog = Some(built),
                Err(error) => {
                    self.fail(error, cx);
                    return root;
                }
            }
        }
        // 1.6) 浮层宿主同步与打开：声明同步/tick/测量定位/complete_open/Toast 镜像先于基础树绘制与图像
        // 对账，使本帧新定位的宿主的内容图像/滚动帧/焦点状态在同一次 render 的后续布局轮中即可挂载。
        let mut overlay_opened = false;
        if has_overlay_decls && let Some(catalog_ref) = catalog.as_ref() {
            let anchors = self.core.borrow().overlay_anchors().clone();
            let root_element = self.core.borrow_mut().take_current();
            if let Some(root_element) = root_element {
                let synced = sync_overlay_host_for_frame(
                    &self.core,
                    &self.theme,
                    self.ui_scale,
                    window,
                    &root_element,
                    catalog_ref,
                    &anchors,
                    now,
                );
                self.core.borrow_mut().restore_current(root_element);
                match synced {
                    Ok(opened) => overlay_opened = opened,
                    Err(error) => {
                        self.fail(error, cx);
                        return root;
                    }
                }
            }
            // 本帧打开了浮层（宿主由未定位变为 Opening/Open）：再跑一轮「求值 → lowering → 布局 → 对账」，
            // 让运行时以宿主已定位的状态产出内容图像窗口坐标项、内容滚动帧/滚动条与内容焦点状态。
            if overlay_opened && text_root.is_none() && image_root.is_none() {
                match self.run_layout_passes(window, cx, now, viewport_dp, input_recorded.as_ref())
                {
                    Ok(pass_catalog) => {
                        if pass_catalog.is_some() {
                            catalog = pass_catalog;
                        }
                    }
                    Err(error) => {
                        self.fail(error, cx);
                        return root;
                    }
                }
            }
        }
        // 1.7) 布局内图像叶（Box/布局根）：按运行时最终帧收集的图像项（基础树 + 已定位浮层内容）与图像
        // 阶段对账并轮询；Text 根清空布局图像叶；Image 根由 1.5 的 show_root 对账（键集合不含 root 时
        // 卸载根项，见 `sync_layout_images`/`show_layout`）。
        if image_root.is_none() {
            let layout_images = if text_root.is_none() {
                self.core.borrow().image_items().to_vec()
            } else {
                Vec::new()
            };
            if let Err(error) = self.sync_layout_images(&layout_images) {
                self.fail(error, cx);
                return root;
            }
        }
        // 1.8) 错误占位 chrome：Error 状态图像项画 `error` 图标（danger.default）与空间允许时的
        // “无法加载图片”短文案（caption / text.primary；盒子尺寸与相邻布局不变）。短文案需要字体目录：
        // 仅在确有足够大的 Error 盒时惰性准备（与文本根/浮层同一 `ensure_catalog`）。
        // Error 占位 chrome 只画基础树图像项；浮层内容图像项的 Error chrome 在其浮层内容层序里绘制。
        let error_items: Vec<_> = match self.image_stage.as_ref() {
            Some(stage) => stage
                .error_items()
                .into_iter()
                .filter(|item| !item.key.starts_with("overlay:"))
                .collect(),
            None => Vec::new(),
        };
        if error_items
            .iter()
            .any(|item| super::image::error_wants_label(&self.theme, item))
        {
            match self.ensure_catalog() {
                Ok(built) => {
                    if catalog.is_none() {
                        catalog = Some(built);
                    }
                }
                Err(error) => {
                    self.fail(error, cx);
                    return root;
                }
            }
        }
        // 直接按字段构造渲染上下文（不借用整个 self，便于同时可变借用 image_stage 绘制）。
        let render = RenderContext::new(
            &self.theme,
            self.ui_scale,
            window.scale_factor(),
            logical_size(window.viewport_size()),
        );
        let mut text_elements: Vec<AnyElement> = Vec::new();
        let mut image_elements: Vec<AnyElement> = Vec::new();
        let mut scroll_bar_elements: Vec<AnyElement> = Vec::new();
        let mut paint_failure: Option<UiError> = None;
        let mut selection_groups: Vec<paint::OverlayBandGroup> = Vec::new();
        let mut caret_groups: Vec<paint::OverlayBandGroup> = Vec::new();
        if let Some(text) = text_root {
            // 文本根：作为一个文本项从窗口原点按可用宽度排版。
            let item = TextSceneItem {
                text,
                origin: Point::new(0.0, 0.0),
                max_width: Some(render.viewport_dp().width),
                clip: None,
            };
            let scene = TextScene { items: vec![item] };
            match catalog.as_ref() {
                Some(catalog) => {
                    match render_text_scene(window, &render, &self.theme, catalog, &scene) {
                        Ok((elements, _reports)) => text_elements = elements,
                        Err(error) => paint_failure = Some(error),
                    }
                }
                None => paint_failure = Some(UiError::new("排版字体目录尚未准备好")),
            }
        } else if image_root.is_some() {
            // 图像根绘制（纹理/占位/fit/圆角，根场景无祖先裁剪）；根以画布色为底（Box/布局根自带背景；
            // Text 根维持窗口默认底）。绘制失败经 paint_failure 转为运行时错误。
            root = root.bg(paint::to_hsla(render.color(crate::tokens::BG_CANVAS)));
            if let Some(stage) = self.image_stage.as_mut() {
                // 基础层只画基础树图像叶；浮层内容里的图像叶（overlay: 前缀键）在各浮层层序里绘制。
                match stage.paint_filtered(&render, |key| !key.starts_with("overlay:")) {
                    Ok(elements) => image_elements = elements,
                    Err(error) => paint_failure = Some(error),
                }
            }
        } else {
            let core = self.core.borrow();
            let scene = core.frame();
            if let Some(scene) = scene {
                // 基础层：Box 背景/边框/圆角/裁剪/阴影；其上状态层叠画与文本输入选区背景；再其上是文本；
                // 文本之上是文本输入光标/组字下划线；焦点环最后在窗口级层。
                root = root.child(paint::paint_scene(&scene.laid, &render));
                root = root.children(paint::paint_state_overlays(&scene.overlays, &render));
                // 活动指示叠加层（Spinner 弧/不定进度段）：在状态层之后、图标与文本之前绘制；相位来自运行时。
                root = root.children(paint::paint_motion_items(&scene.motion_items, &render));
                // 低层图标（IconGlyph）：在基础场景与状态层之后、文本之前矢量重画；尊重祖先裁剪。
                root = root.children(icon::paint_icon_items(&scene.icon_items, &render));
                let input_placements: Vec<TextInputPlacement> = scene.text_inputs.clone();
                let input_start = scene.text_items.len();
                let mut items = scene.text_items.clone();
                for placement in &input_placements {
                    items.push(text_input_scene_item(placement));
                }
                if !items.is_empty() {
                    match catalog.as_ref() {
                        Some(catalog) => {
                            let text_scene = TextScene { items };
                            match render_text_scene(
                                window,
                                &render,
                                &self.theme,
                                catalog,
                                &text_scene,
                            ) {
                                Ok((elements, reports)) => {
                                    text_elements = elements;
                                    // 文本输入几何：用与排版同一份塑形留痕快照建立 TextInputGeometry，逐输入算
                                    // 光标/选区/组字下划线的物理像素色带（选区在文本之下，光标/下划线在文本之上）。
                                    for (placement, report) in input_placements
                                        .iter()
                                        .zip(reports.iter().skip(input_start))
                                    {
                                        let (selection, above) = text_input_bands(
                                            placement,
                                            report,
                                            &self.theme,
                                            &render,
                                        );
                                        let clip_px = render.physical_rect(placement.clip);
                                        let clip = text_input::PaintRect {
                                            x: f64::from(clip_px.x),
                                            y: f64::from(clip_px.y),
                                            width: f64::from(clip_px.width),
                                            height: f64::from(clip_px.height),
                                        };
                                        if !selection.is_empty() {
                                            selection_groups.push(paint::OverlayBandGroup {
                                                clip,
                                                bands: selection,
                                            });
                                        }
                                        if !above.is_empty() {
                                            caret_groups.push(paint::OverlayBandGroup {
                                                clip,
                                                bands: above,
                                            });
                                        }
                                    }
                                }
                                Err(error) => paint_failure = Some(error),
                            }
                        }
                        None => paint_failure = Some(UiError::new("排版字体目录尚未准备好")),
                    }
                }
                root = root.children(paint::paint_bands(&selection_groups, &render));
                root = root.children(paint::paint_focus_ring(scene.focus_ring.as_ref(), &render));
                // 滚动条 overlay：内容本体随主 laid 树绘制（裁剪在占位盒内），滚动条层追加在文本项之后。
                let style = crate::adapter::scroll::ScrollBarStyle::from_theme(&self.theme);
                scroll_bar_elements = crate::adapter::scroll::paint_scroll_bar_layers(
                    &render,
                    &scene.scroll_bars,
                    style,
                );
            }
            // 布局内图像叶：在基础场景/文本之后按 lowering 顺序绘制（纹理/占位/fit/圆角；祖先有效裁剪
            // 继承自 laid 几何）；图像不参与命中/焦点，焦点环已在上面绘制。
            if let Some(stage) = self.image_stage.as_mut() {
                match stage.paint(&render) {
                    Ok(elements) => image_elements = elements,
                    Err(error) => paint_failure = Some(error),
                }
            }
        }
        // Error 占位 chrome（图标元素 + 可选短文案）：在图像元素之后追加；短文案排版失败转为运行时错误。
        let error_chrome = super::image::error_chrome(&render, &error_items);
        let error_icon_elements = error_chrome.icons;
        let mut error_text_elements: Vec<AnyElement> = Vec::new();
        if !error_chrome.labels.is_empty() {
            match catalog.as_ref().or(self.catalog.as_ref()) {
                Some(error_catalog) => {
                    let items: Vec<TextSceneItem> = error_chrome
                        .labels
                        .iter()
                        .map(|label| TextSceneItem {
                            text: crate::Text::caption(super::image::ERROR_LABEL)
                                .tone(crate::TextTone::Primary)
                                .align(crate::TextAlign::Center),
                            origin: label.origin,
                            max_width: Some(label.max_width),
                            clip: label.clip,
                        })
                        .collect();
                    let scene = TextScene { items };
                    match render_text_scene(window, &render, &self.theme, error_catalog, &scene) {
                        Ok((elements, _reports)) => error_text_elements = elements,
                        Err(error) => paint_failure = Some(error),
                    }
                }
                None => paint_failure = Some(UiError::new("排版字体目录尚未准备好")),
            }
        }
        if let Some(error) = paint_failure {
            self.fail(error, cx);
            return root;
        }
        // 滚动 `on_scroll` 通知（每区域帧末至多一条）：消息在 `end_frame()` 之后发送以触发唤醒。
        let scroll_messages = self.core.borrow_mut().take_scroll_messages(now);
        for element in text_elements {
            root = root.child(element);
        }
        root = root.children(paint::paint_bands(&caret_groups, &render));
        for element in image_elements {
            root = root.child(element);
        }
        for element in error_icon_elements {
            root = root.child(element);
        }
        for element in error_text_elements {
            root = root.child(element);
        }
        for element in scroll_bar_elements {
            root = root.child(element);
        }
        // 浮层宿主层：按宿主有效顺序组装并绘制（scrim/表面/内容/文本），绘制在基础场景/文本/焦点环之后
        // （窗口级绝对定位，不被普通祖先裁剪）。宿主同步/打开已在 1.6 完成，这里只消费最终帧场景。
        if has_overlay_decls && let Some(catalog) = catalog.as_ref() {
            let root_element = self.core.borrow_mut().take_current();
            if let Some(root_element) = root_element {
                let result = paint_overlay_elements_for_frame(
                    &self.core,
                    &self.theme,
                    window,
                    &render,
                    &root_element,
                    catalog,
                    self.image_stage.as_mut(),
                );
                self.core.borrow_mut().restore_current(root_element);
                match result {
                    Ok(elements) => {
                        for element in elements {
                            root = root.child(element);
                        }
                    }
                    Err(error) => {
                        self.fail(error, cx);
                        return root;
                    }
                }
            }
        }
        // 语义树：在浮层宿主同步/公告消费之后重建（本帧浮层可见性、宿主矩形与 live 公告都已是最终值）；
        // 语义作者错误与其它挂载期诊断一样结束宿主并返回。
        let refreshed = self.core.borrow_mut().refresh_semantics();
        if let Err(error) = refreshed {
            self.fail(error, cx);
            return root;
        }
        let semantics = self.core.borrow().semantics_snapshot().cloned();
        // 无障碍根：GPUI 根容器承担语义树根 Window（角色 + 名称），合成节点由 `a11y_synthetic_children`
        // 在 GPUI 构建 a11y 树时推入；语义快照每帧从运行时缓存取（仅语义变化才重建）。
        if let Some(snapshot) = semantics.as_ref() {
            let root_name = snapshot
                .root()
                .and_then(|id| snapshot.node(id.as_str()))
                .and_then(|node| node.name.clone())
                .unwrap_or_else(|| ROOT_ACCESSIBLE_NAME.to_owned());
            let snapshot_for_children = snapshot.clone();
            root = root
                .role(gpui::accesskit::Role::Window)
                .aria_label(root_name)
                .a11y_synthetic_children(move |builder| {
                    a11y::push_synthetic_children(builder, &snapshot_for_children);
                });
        }
        // 动作监听：GPUI 每帧 `a11y.begin_frame` 清空监听表，因此每帧（且仅在 a11y 激活时）重新注册；
        // 回调在 UI 线程经 `dispatch_semantic_action` 走与指针/键盘相同的命令入口，然后请求下一帧。
        if window.is_a11y_active()
            && let Some(snapshot) = semantics.as_ref()
        {
            let action_core = Rc::clone(&self.core);
            let action_clock = Arc::clone(&self.clock);
            a11y::register_action_listeners(window, snapshot, move |request, window, _app| {
                let now = action_clock.now();
                let outcome = action_core
                    .borrow_mut()
                    .dispatch_semantic_action(&request, now);
                if outcome == ActionOutcome::Handled {
                    window.refresh();
                }
            });
        }
        // 活动过渡的早截止时间驱动的定时帧（注入时钟口径）；空闲不预约。
        // 只预约“未来”的截止时间：等于/早于当前注入时刻的截止时间由推进时钟的一侧（或本次已发出的
        // 刷新）负责，若在这里立即唤醒会与返回「结束当刻」的滚动条淡出截止时间形成自重绘循环。
        let deadline = self.core.borrow().next_deadline(now);
        if let Some(deadline) = deadline
            && deadline > now
        {
            self.schedule_deadline(deadline, timer_generation, cx);
        }
        // 2) 本帧预算用尽仍有消息（每帧最多 256 条）或帧内自投递留下消息：预约下一帧继续，直到队列为空。
        //    滚动 `on_scroll` 消息在 `end_frame()` 之后发送：渲染期间 `window.refresh()` 是 no-op，帧激活期
        //    内的 `send` 也不唤醒；帧结束后发送才触发唤醒泵 → 下一帧批处理消费。
        let more = self.core.borrow().end_frame();
        if more || overlay_opened {
            // 浮层本帧打开（作用域/焦点进入内容/过渡开始）时，即使没有剩余消息也预约下一帧：焦点环与
            // 目标状态层对账在下一帧 evaluate/layout 后才能反映到像素。
            if let Some(wake) = self.core.borrow().sender().frame_wake() {
                wake.request();
            } else {
                window.refresh();
            }
        }
        if !scroll_messages.is_empty() {
            let sender = self.core.borrow().sender();
            for message in scroll_messages {
                sender.send(message);
            }
        }
        // 注册 GPUI 文本输入处理器（IME/组字/直接字符/平台粘贴）：只有根视图聚焦时平台才向它派发事件，
        // 并由 ViewRoot 的 EntityInputHandler 归一化为 ImeEvent 交给运行时。
        let view = cx.entity();
        let focus_handle = self.focus_handle.clone();
        let weak = cx.weak_entity();
        // 系统光标样式在本帧绘制期设置：`set_window_cursor_style` 只允许在 paint 阶段调用（GPUI
        // `Debug` 断言），整窗生效并优先于元素级 `set_cursor_style`；事件处理只更新指针模型并请求帧。
        let cursor_style = self.cursor_style();
        root = root.child(
            canvas(
                |_, _, _| {},
                move |bounds, (), window, cx| {
                    window.handle_input(
                        &focus_handle,
                        ElementInputHandler::new(bounds, view.clone()),
                        cx,
                    );
                    window.set_window_cursor_style(cursor_style);
                    // 窗口外指针捕获：根元素的 `on_mouse_move`/`on_mouse_up` 由 GPUI 按命中盒悬停过滤，指针拖出窗口后
                    // 不再命中（而平台在按下时持有鼠标捕获，仍继续投递 move/up）。用窗口级监听在指针位于视口外时转发给
                    // 同一处理入口：滚动条 thumb 拖动继续按位置映射（夹到两端）、窗外松手结束捕获；分割条/文本输入选区
                    // 拖动与按钮按下取消同样走 `PointerModel` 的捕获路径。指针在窗口内时不重复处理（根监听已覆盖）。
                    // `Window::on_mouse_event` 只能在 paint 阶段注册（GPUI 在函数入口 debug_assert_paint；本帧绘制完
                    // 才生效、下一帧清空重注册），渲染/prepaint 阶段调用会触发断言 panic，因此随本 canvas 的绘制回调
                    // 每帧注册一次（与 handle_input/set_window_cursor_style 同一合法阶段）。
                    let move_weak = weak.clone();
                    window.on_mouse_event(move |event: &MouseMoveEvent, phase, window, app| {
                        if phase == DispatchPhase::Capture
                            && pointer_outside_window(event.position, window)
                            && let Some(view) = move_weak.upgrade()
                        {
                            view.update(app, |this, cx| this.on_mouse_move(event, window, cx));
                        }
                    });
                    let up_weak = weak.clone();
                    window.on_mouse_event(move |event: &MouseUpEvent, phase, window, app| {
                        if phase == DispatchPhase::Capture
                            && pointer_outside_window(event.position, window)
                            && let Some(view) = up_weak.upgrade()
                        {
                            view.update(app, |this, cx| this.on_mouse_up(event, window, cx));
                        }
                    });
                },
            )
            .absolute()
            .size_full(),
        );
        root.track_focus(&self.focus_handle)
            .on_key_down(cx.listener(Self::on_key_down))
            .on_key_up(cx.listener(Self::on_key_up))
            .on_mouse_down(MouseButton::Left, cx.listener(Self::on_mouse_down))
            .on_mouse_up(MouseButton::Left, cx.listener(Self::on_mouse_up))
            .on_mouse_move(cx.listener(Self::on_mouse_move))
            .on_mouse_exit(cx.listener(Self::on_mouse_exit))
            .on_scroll(cx.listener(Self::on_scroll))
    }
}

impl<S: 'static, M: Clone + 'static> ViewRoot<S, M> {
    /// 构造文本输入环境并执行 `run`：录制当前所有活动输入文本的塑形留痕（`RecordedShaper`，与排版/绘制同一份
    /// GPUI Shaper 度量）并包装系统剪贴板适配。字体目录尚不可用时以空环境执行（只是没有几何/剪贴板能力）。
    fn with_text_input<R>(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
        run: impl FnOnce(&mut RuntimeCore<S, M>, Option<&mut TextInputEnv<'_>>) -> R,
    ) -> R {
        if let Ok(catalog) = self.ensure_catalog() {
            let specs = self.core.borrow().text_input_shape_specs();
            let recorded = self.record_shaper(window, &catalog, &specs);
            let mut clipboard = GpuiClipboard::new(&*cx);
            let mut env = TextInputEnv {
                shaper: &recorded,
                catalog: catalog.as_ref(),
                clipboard: &mut clipboard,
                scroll: None,
                page_lines: 3,
            };
            let mut core = self.core.borrow_mut();
            return run(&mut core, Some(&mut env));
        }
        let mut core = self.core.borrow_mut();
        run(&mut core, None)
    }

    /// 录制一组文本（`Text` + 可选可用宽度）的塑形留痕并固化纯值快照。
    fn record_shaper(
        &self,
        window: &Window,
        catalog: &Arc<FontCatalog>,
        specs: &[(crate::typography::Text, Option<f64>)],
    ) -> RecordedShaper {
        // 与 `RenderContext::app_scale` 同一 f64 口径：录制快照的簇宽度与绘制重排必须逐位一致，
        // 否则自然宽文本叶在绘制时会因舍入差越过自身宽度而把末字折到下一行。
        let app_scale = self.ui_scale.app_scale_f64(window.scale_factor());
        let trace: Rc<RefCell<Vec<ShapeTrace>>> = Rc::new(RefCell::new(Vec::new()));
        {
            let mut shaper =
                TextShaper::from_window_recording(window, app_scale, Rc::clone(&trace));
            for (text, max_width) in specs {
                let _ = text.layout(&mut shaper, catalog, &self.theme, *max_width);
            }
        }
        RecordedShaper::from_trace(&trace.borrow())
    }

    /// 当前聚焦文本输入的排版几何（IME 的 `bounds_for_range`/`character_index_for_point` 用）。
    fn focused_input_geometry(
        &mut self,
        window: &Window,
    ) -> Option<(FocusedTextInput, TextInputGeometry)> {
        let snapshot = self.core.borrow().focused_text_input()?;
        let catalog = self.ensure_catalog().ok()?;
        let text = if snapshot.display.text.is_empty() {
            " ".to_owned()
        } else {
            snapshot.display.text.clone()
        };
        let wrap = if snapshot.multiline {
            TextWrap::Word
        } else {
            TextWrap::NoWrap
        };
        let shaped = text_with_role(snapshot.role, &text)
            .tone(snapshot.tone)
            .wrap(wrap);
        let recorded =
            self.record_shaper(window, &catalog, &[(shaped, Some(snapshot.content_width))]);
        let request = crate::typography::TextLayoutRequest::new(snapshot.role, &text)
            .tone(snapshot.tone)
            .wrap(wrap)
            .max_width(snapshot.content_width);
        let geometry =
            TextInputGeometry::layout_with(&recorded, catalog.as_ref(), &self.theme, &request)
                .ok()?;
        Some((snapshot, geometry))
    }

    /// 把归一化 IME 事件交给运行时（组字/提交/取消/失焦提交）；变更时请求重绘并通知平台文本服务。
    fn dispatch_ime_event(&mut self, event: ImeEvent, window: &mut Window, cx: &mut Context<Self>) {
        let now = self.clock.now();
        let changed = self.with_text_input(window, cx, |core, env| match env {
            Some(env) => core.handle_ime(event, now, env),
            None => false,
        });
        if changed {
            window.notify_text_input_changed(&self.focus_handle);
            cx.notify();
        }
    }
}

impl<S: 'static, M: Clone + 'static> EntityInputHandler for ViewRoot<S, M> {
    /// 读取显示文本的 UTF-16 范围（平台文本服务查询；含 preedit 的显示快照）。
    fn text_for_range(
        &mut self,
        range: Range<usize>,
        adjusted_range: &mut Option<Range<usize>>,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<String> {
        let snapshot = self.core.borrow().focused_text_input()?;
        let text = snapshot.display.text;
        let start = text_input::utf16_offset_to_byte(&text, range.start);
        let end = text_input::utf16_offset_to_byte(&text, range.end);
        let (lo, hi) = if start <= end {
            (start, end)
        } else {
            (end, start)
        };
        *adjusted_range = Some(range);
        Some(text.get(lo..hi).unwrap_or("").to_owned())
    }

    /// 当前选区（UTF-16）；只读/禁用/无聚焦文本输入时返回 `None`（不接受平台文本编辑）。
    fn selected_text_range(
        &mut self,
        _ignore_disabled_input: bool,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<UTF16Selection> {
        let snapshot = self.core.borrow().focused_text_input()?;
        if snapshot.disabled || snapshot.read_only {
            return None;
        }
        let range = snapshot.selection.range();
        let reversed = snapshot.selection.focus() < snapshot.selection.anchor();
        Some(UTF16Selection {
            range: text_input::byte_to_utf16_offset(&snapshot.display.text, range.start)
                ..text_input::byte_to_utf16_offset(&snapshot.display.text, range.end),
            reversed,
        })
    }

    /// 标记文本（preedit）范围（UTF-16）；未组字返回 `None`。
    fn marked_text_range(
        &self,
        _window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Range<usize>> {
        let snapshot = self.core.borrow().focused_text_input()?;
        let composition = snapshot.display.composition?;
        let text = &snapshot.display.text;
        Some(
            text_input::byte_to_utf16_offset(text, composition.start)
                ..text_input::byte_to_utf16_offset(text, composition.end),
        )
    }

    /// 清除标记文本（取消组字）：`ImeEvent::Cancel`（无会话时无效果，不改已提交文本）。
    fn unmark_text(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.dispatch_ime_event(ImeEvent::Cancel, window, cx);
    }

    /// 平台替换/提交文本（Windows 结果串与直接键入字符经此进入）：非空为一次整体提交（`ImeEvent::Commit`），
    /// 空串取消。纯控制字符（如 Enter 的 `\r`）不当作文本插入：Enter 的提交/换行由键盘命令处理，避免重复。
    fn replace_text_in_range(
        &mut self,
        range: Option<Range<usize>>,
        text: &str,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        if text.chars().all(char::is_control) {
            return;
        }
        // 直接键入的单字符（非组字）走编辑命令的 InsertText：与键盘输入同一路径，连续键入按内核规则合并撤销组；
        // 多字符结果串（IME 提交/平台粘贴）仍按 IME 整体提交走一次事务。
        let composing = self
            .core
            .borrow()
            .focused_text_input()
            .is_some_and(|input| input.display.is_composing());
        if !composing
            && text.chars().count() == 1
            && let Some(ch) = text.chars().next()
            && !ch.is_control()
        {
            let key = if ch == ' ' {
                Key::Space
            } else {
                Key::Character(ch)
            };
            let now = self.clock.now();
            let event = KeyEvent {
                key,
                modifiers: FocusModifiers::NONE,
                phase: KeyPhase::Press,
                repeat: false,
            };
            let changed = self.with_text_input(window, cx, |core, env| {
                core.handle_key_with(event, now, env)
            });
            if changed {
                window.notify_text_input_changed(&self.focus_handle);
                cx.notify();
            }
            return;
        }
        let event = ime_replace_event(range, text);
        self.dispatch_ime_event(event, window, cx);
    }

    /// 标记文本（preedit）更新：`ImeEvent::Update`（preedit 不写已提交文本）；空串且未组字按取消清理。
    fn replace_and_mark_text_in_range(
        &mut self,
        _range: Option<Range<usize>>,
        new_text: &str,
        new_selected_range: Option<Range<usize>>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let composing = self
            .core
            .borrow()
            .focused_text_input()
            .is_some_and(|input| input.display.is_composing());
        if new_text.is_empty() && !composing {
            self.dispatch_ime_event(ImeEvent::Cancel, window, cx);
            return;
        }
        let event = ime_mark_event(new_text, new_selected_range);
        self.dispatch_ime_event(event, window, cx);
    }

    /// 文本范围（UTF-16）的窗口逻辑像素矩形（IME 候选窗定位；元点相对内容区原点换算）。
    fn bounds_for_range(
        &mut self,
        range_utf16: Range<usize>,
        _element_bounds: Bounds<gpui::Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<Bounds<gpui::Pixels>> {
        let (snapshot, geometry) = self.focused_input_geometry(window)?;
        let text = if snapshot.display.text.is_empty() {
            " ".to_owned()
        } else {
            snapshot.display.text.clone()
        };
        let start = text_input::utf16_offset_to_byte(&text, range_utf16.start);
        let end = text_input::utf16_offset_to_byte(&text, range_utf16.end);
        let caret = geometry.caret(start);
        let height = caret.height.max(1.0);
        let width = if end > start {
            let end_caret = geometry.caret(end);
            (end_caret.x - caret.x).abs().max(1.0)
        } else {
            1.0
        };
        let scale = self.app_scale(window);
        let x = (snapshot.origin.x + caret.x) * scale;
        let y = (snapshot.origin.y + caret.top) * scale;
        Some(Bounds::new(
            point(px(x as f32), px(y as f32)),
            size(px((width * scale) as f32), px((height * scale) as f32)),
        ))
    }

    /// 窗口逻辑像素点 → 显示文本的 UTF-16 字符索引（最近 grapheme 边界）。
    fn character_index_for_point(
        &mut self,
        point: gpui::Point<gpui::Pixels>,
        window: &mut Window,
        _cx: &mut Context<Self>,
    ) -> Option<usize> {
        let (snapshot, geometry) = self.focused_input_geometry(window)?;
        let scale = self.app_scale(window).max(f64::EPSILON);
        let text = if snapshot.display.text.is_empty() {
            " ".to_owned()
        } else {
            snapshot.display.text.clone()
        };
        let content = Point::new(
            f64::from(point.x.as_f32()) / scale - snapshot.origin.x,
            f64::from(point.y.as_f32()) / scale - snapshot.origin.y,
        );
        let byte = geometry.offset_at(content).min(text.len());
        Some(text_input::byte_to_utf16_offset(&text, byte))
    }

    /// 仅当聚焦文本输入可编辑时接受文本输入（只读/禁用不启用平台 IME 组字）。
    fn accepts_text_input(&self, _window: &mut Window, _cx: &mut Context<Self>) -> bool {
        self.core
            .borrow()
            .focused_text_input()
            .is_some_and(|input| !input.disabled && !input.read_only)
    }
}

/// 文本输入的一项文本场景：非空显示文本按节点 tone 画；空且未组字时画占位文字（禁用色 tone）；再空则画单个空格取行盒。
pub(crate) fn text_input_scene_item(placement: &TextInputPlacement) -> TextSceneItem {
    let composing = placement.display.is_composing();
    let placeholder = placement
        .placeholder
        .as_deref()
        .filter(|text| !text.is_empty() && placement.committed_empty);
    let (content, tone) = if !placement.display.text.is_empty() {
        (placement.display.text.clone(), placement.tone)
    } else if let Some(placeholder) = placeholder.filter(|_| !composing) {
        (placeholder.to_owned(), TextTone::Disabled)
    } else {
        (" ".to_owned(), placement.tone)
    };
    let wrap = if placement.multiline {
        TextWrap::Word
    } else {
        TextWrap::NoWrap
    };
    let text = text_with_role(placement.role, &content)
        .tone(tone)
        .wrap(wrap);
    TextSceneItem {
        text,
        origin: placement.origin,
        max_width: Some(placement.content_width),
        clip: Some(placement.clip),
    }
}

/// 由文本输入排版报告算光标/选区/组字下划线（物理像素色带）：返回（选区带，光标/组字下划线带）。
pub(crate) fn text_input_bands(
    placement: &TextInputPlacement,
    report: &RenderedTextItem,
    theme: &Theme,
    render: &RenderContext<'_>,
) -> (Vec<paint::PaintBand>, Vec<paint::PaintBand>) {
    let recorded = RecordedShaper::from_trace(&report.shaping);
    let geometry = TextInputGeometry::new(report.layout.clone(), &recorded);
    let display = &placement.display;
    let caret = geometry.caret(display.caret);
    let caret_visual = text_input::CaretVisual {
        x: caret.x,
        top: caret.top,
        height: caret.height,
        visible: placement.focused && !placement.disabled,
    };
    let bands =
        |rects: Vec<crate::text_input_wiring::SelectionRect>| -> Vec<text_input::LineBandVisual> {
            rects
                .into_iter()
                .map(|rect| text_input::LineBandVisual {
                    line: rect.line,
                    x: rect.x,
                    top: rect.top,
                    width: rect.width,
                    height: rect.height,
                })
                .collect()
        };
    let selection_bands = display.selection.map_or_else(Vec::new, |selection| {
        bands(geometry.selection_rects(selection))
    });
    let composition_bands = display
        .composition
        .as_ref()
        .map_or_else(Vec::new, |composition| {
            bands(geometry.selection_rects(Selection::new(composition.start, composition.end)))
        });
    let overlay = text_input::text_input_overlay(
        theme,
        Some(&caret_visual),
        &selection_bands,
        &composition_bands,
        (placement.origin.x, placement.origin.y),
        render.ui_scale(),
    );
    let selection = overlay
        .selection
        .iter()
        .map(|rect| paint::PaintBand {
            rect: *rect,
            color: overlay.colors.selection_background,
        })
        .collect::<Vec<_>>();
    let mut above: Vec<paint::PaintBand> = Vec::new();
    if let Some(rect) = overlay.caret {
        above.push(paint::PaintBand {
            rect,
            color: overlay.colors.caret,
        });
    }
    for rect in &overlay.composition_underline {
        above.push(paint::PaintBand {
            rect: *rect,
            color: overlay.colors.composition_underline,
        });
    }
    (selection, above)
}

impl<S: 'static, M: Clone + 'static> ViewRoot<S, M> {
    /// 按状态层过渡的最早截止时间预约一次定时唤醒：在注入时钟到达截止时间而本帧尚未刷新时请求下一帧。
    ///
    /// 任务在每次渲染后由 `timer_generation` 换代失效；注入时钟未推进时不请求帧（只按剩余时间的小步长
    /// 轮询，最多 8ms 一次），窗口关闭/根视图释放后自动退出。
    fn schedule_deadline(&self, deadline: Duration, generation: u64, cx: &mut Context<Self>) {
        let clock = Arc::clone(&self.clock);
        let weak = Rc::downgrade(&self.timer_generation);
        cx.spawn(async move |_view, cx: &mut gpui::AsyncApp| {
            while let Some(cell) = weak.upgrade() {
                if cell.get() != generation {
                    break;
                }
                let current = clock.now();
                if current >= deadline {
                    cx.update(gpui::App::refresh_windows);
                    break;
                }
                let remaining = deadline.saturating_sub(current);
                let sleep = remaining.min(Duration::from_millis(8));
                cx.background_executor().timer(sleep).await;
            }
        })
        .detach();
    }
}

impl<S: 'static, M: Clone + 'static> ViewRoot<S, M> {
    /// 图像根挂载/对账/轮询（每窗口一个 ImageRuntime + 单个 ImageMount<M>，身份路径 "/"）。
    ///
    /// 来源/选项/回调更新走 ImageStage 的 sync（相同为空操作）；视图移除时 unmount 并释放纹理。
    /// poll 把 ImageEvent::Load/Error 经 ImageMount 映射为 on_load/on_error 消息并经 MessageSender
    /// 入队（每个来源请求至多一次，由运行时保证），下一帧 step 处理并触发 update/view 重建。
    /// 解码完成由 ImageRuntime 的唤醒回调请求一帧（不忙轮询）；缓存命中挂载即 Loaded，无 Loading 帧。
    fn sync_image_root(
        &mut self,
        image: Option<&crate::image::ImageNode<M>>,
        viewport_dp: crate::geometry::Size,
    ) -> Result<(), UiError> {
        let Some(node) = image else {
            // 根不是 Image 时不在这里清空阶段：布局内图像叶由 1.6 的 `sync_layout_images` 对账，
            // 根图像项（键 `root`）在非 Image 根的下一帧对账里因键集合不含它而被 unmount。
            return Ok(());
        };
        self.ensure_image_stage()?;
        // 根图像的 `ImageView::width/height(SizeRule)` 按主题与视口换算为显式 dp（`Fixed`→长度 token
        // dp、`Fill`→视口对应 dp、`Hug`→固有尺寸/纵横比），再交由 `show_root` 的 resolve_box。
        let node = crate::image::image_root_node(node, &self.theme, viewport_dp);
        let density = self.ui_scale.effective();
        let (messages, intrinsics, failed) = {
            let stage = self.image_stage.as_mut().expect("图像阶段刚刚创建");
            stage.show_root(node, Point::new(0.0, 0.0), None, density)?;
            stage.poll();
            (
                stage.drain_messages(),
                stage.intrinsics().clone(),
                stage.failed_keys(),
            )
        };
        let failed: std::collections::BTreeSet<String> = failed
            .into_iter()
            .map(|key| if key == "root" { "/".to_owned() } else { key })
            .collect();
        self.core.borrow_mut().set_image_intrinsics(intrinsics);
        self.core.borrow_mut().set_image_failures(failed);
        // 帧内 send 不唤醒（去重）；本帧结束若队列仍有消息，render 末尾统一经唤醒泵预约下一帧，
        // step 才能处理 on_load/on_error 并触发 update/view 重建。
        let sender = self.core.borrow().sender();
        for message in messages {
            sender.send(message);
        }
        Ok(())
    }

    /// 惰性创建每窗口图像阶段并安装解码完成唤醒（根图像与布局内图像叶共用同一运行时/纹理缓存）。
    fn ensure_image_stage(&mut self) -> Result<(), UiError> {
        if self.image_stage.is_none() {
            let stage = ImageStage::<M>::new(crate::image::ImageRuntimeConfig::new())?;
            if let Some(wake) = self.core.borrow().sender().frame_wake() {
                stage.set_wake(Arc::new(move || wake.request()));
            }
            self.image_stage = Some(stage);
        }
        Ok(())
    }

    /// 布局内图像叶对账/轮询（与根图像共用一个 `ImageStage`）：按身份路径 sync/挂载/unmount；盒子与
    /// 有效裁剪直接取运行时布局结果（与布局测量一致，加载状态与像素不改变盒子）；poll 把
    /// on_load/on_error 消息经 `MessageSender` 入队，帧末由唤醒泵预约下一帧。`items` 为空时卸载全部
    /// 布局图像叶（Text 根、无图像的布局根，以及从 Image 根切换过来时的根项）。
    fn sync_layout_images(
        &mut self,
        items: &[crate::runtime::FrameImageItem<M>],
    ) -> Result<(), UiError> {
        if items.is_empty() && self.image_stage.is_none() {
            return Ok(());
        }
        self.ensure_image_stage()?;
        let density = self.ui_scale.effective();
        let (messages, intrinsics, failed) = {
            let stage = self.image_stage.as_mut().expect("图像阶段刚刚创建");
            stage.show_layout(items, density)?;
            stage.poll();
            (
                stage.drain_messages(),
                stage.intrinsics().clone(),
                stage.failed_keys(),
            )
        };
        let failed: std::collections::BTreeSet<String> = failed.into_iter().collect();
        self.core.borrow_mut().set_image_intrinsics(intrinsics);
        self.core.borrow_mut().set_image_failures(failed);
        let sender = self.core.borrow().sender();
        for message in messages {
            sender.send(message);
        }
        Ok(())
    }

    /// 惰性构建排版字体目录（纯解析 `assets/fonts/`，首次文本根时一次）。
    fn ensure_catalog(&mut self) -> Result<Arc<FontCatalog>, UiError> {
        if self.catalog.is_none() {
            let catalog = FontCatalog::from_bundled_dir(fonts::packaged_fonts_dir())
                .map_err(|error| UiError::new(format!("加载排版字体目录失败: {error}")))?;
            self.catalog = Some(Arc::new(catalog));
        }
        Ok(self
            .catalog
            .as_ref()
            .map(Arc::clone)
            .expect("字体目录刚刚构建"))
    }

    /// 为布局树里的 `Text` 叶构建 `TextLeafFactory`：先用 recording `TextShaper` 对每个文本做一次
    /// 自然排版记录全部簇/空串/省略号度量，再以 `RecordedShaper` 纯值快照驱动 `TextMeasure`。
    /// 主题/缩放/字体变化时每帧重建（快照只覆盖记录到的请求；未命中在排版时返回 `InvalidShape` 错误）。
    fn build_text_factory(
        &mut self,
        window: &Window,
        texts: &[crate::typography::Text],
        catalog: &Arc<FontCatalog>,
    ) -> Result<crate::layout::TextLeafFactory, UiError> {
        // 与 `RenderContext::app_scale` 同一 f64 口径（见 `record_shaper` 的说明）。
        let app_scale = self.ui_scale.app_scale_f64(window.scale_factor());
        let trace: Rc<RefCell<Vec<ShapeTrace>>> = Rc::new(RefCell::new(Vec::new()));
        {
            let mut shaper =
                TextShaper::from_window_recording(window, app_scale, Rc::clone(&trace));
            for text in texts {
                if let Err(error) = text.layout(&mut shaper, catalog, &self.theme, None) {
                    return Err(UiError::new(format!("文本叶预排版失败: {error}")));
                }
            }
        }
        let recorded: Arc<dyn crate::typography::MeasureShaper> =
            Arc::new(RecordedShaper::from_trace(&trace.borrow()));
        Ok(crate::layout::typography_text_factory(
            Arc::clone(catalog),
            self.theme.clone(),
            recorded,
        ))
    }

    /// （仅 `test-support`，性能基线用）在目标视口上执行一次完整布局/场景重建并返回耗时毫秒：
    /// 求值 → 文本预排版（`build_text_factory`）→ `layout_frame`（布局/场景/语义记录），与 `render` 的
    /// 布局段同口径，不绘制。调用后运行时视口停在目标视口，调用方须再刷新真实窗口恢复。
    #[cfg(feature = "test-support")]
    pub(crate) fn time_layout_reflow(
        &mut self,
        window: &Window,
        viewport_dp: crate::geometry::Size,
        now: Duration,
    ) -> Result<f64, UiError> {
        let started = std::time::Instant::now();
        for _pass in 0..crate::runtime::MAX_MOUNT_PASSES {
            self.core.borrow_mut().evaluate_live(now);
            let texts: Vec<crate::typography::Text> = self.core.borrow().live_texts().to_vec();
            let pass_catalog = if texts.is_empty() {
                None
            } else {
                Some(self.ensure_catalog()?)
            };
            let factory: Option<crate::layout::TextLeafFactory> = match &pass_catalog {
                Some(catalog) => Some(self.build_text_factory(window, &texts, catalog)?),
                None => None,
            };
            let needs = self
                .core
                .borrow_mut()
                .layout_frame(viewport_dp, factory.as_ref(), now)?;
            if !needs {
                break;
            }
        }
        Ok(started.elapsed().as_secs_f64() * 1000.0)
    }
}

/// 把 GPUI 的键名归一化为平台无关的 `focus::Key`（未识别的键返回 `None`，不进入分发）。
fn map_key(keystroke: &gpui::Keystroke) -> Option<Key> {
    let key = match keystroke.key.as_str() {
        "tab" => Key::Tab,
        "enter" => Key::Enter,
        "space" => Key::Space,
        "escape" => Key::Escape,
        "backspace" => Key::Backspace,
        "delete" => Key::Delete,
        "up" => Key::ArrowUp,
        "down" => Key::ArrowDown,
        "left" => Key::ArrowLeft,
        "right" => Key::ArrowRight,
        "home" => Key::Home,
        "end" => Key::End,
        "pageup" => Key::PageUp,
        "pagedown" => Key::PageDown,
        other => {
            let mut chars = other.chars();
            let first = chars.next()?;
            if chars.next().is_some() {
                return None;
            }
            Key::Character(first)
        }
    };
    Some(key)
}

/// 把 GPUI 修饰键归一化为 `focus::Modifiers`（主修饰键：Ctrl 或平台键；Windows-first 下即 Ctrl）。
fn map_modifiers(modifiers: gpui::Modifiers) -> FocusModifiers {
    let mut out = FocusModifiers::NONE;
    if modifiers.control || modifiers.platform {
        out = out.with_primary();
    }
    if modifiers.shift {
        out = out.with_shift();
    }
    if modifiers.alt {
        out = out.with_alt();
    }
    out
}

/// 指针逻辑位置是否在窗口视口外（窗口级鼠标监听据此补足根元素命中盒过滤掉的窗外 move/up）。
fn pointer_outside_window(position: gpui::Point<gpui::Pixels>, window: &Window) -> bool {
    let viewport = window.viewport_size();
    let x = position.x.as_f32();
    let y = position.y.as_f32();
    x < 0.0 || y < 0.0 || x > viewport.width.as_f32() || y > viewport.height.as_f32()
}

/// 视图宿主交互入口：注册打包字体、打开真实窗口、安装消息唤醒泵，运行事件循环直到窗口关闭
/// 或运行时错误。
///
/// 打开成功时 `run` 返回后由调用方关闭消息邮箱（`sender.close()`）；窗口关闭路径 outcome 为
/// `None`，返回 `Ok(())`；运行时错误在根视图里写入 outcome 并 `cx.quit()`，返回 `Err`。
pub(crate) fn run_view_window<S: 'static, M: Clone + 'static>(
    parts: ViewHostParts<S, M>,
) -> Result<(), UiError> {
    let outcome: Rc<RefCell<Option<Result<(), UiError>>>> = Rc::new(RefCell::new(None));
    let outcome_in_run = Rc::clone(&outcome);
    let sender_for_close = parts.sender.clone();
    let app_scale = parts.app_scale;
    let theme = parts.theme.clone();
    application()
        .with_quit_mode(gpui::QuitMode::LastWindowClosed)
        .run(move |cx: &mut App| {
            let outcome = Rc::clone(&outcome_in_run);
            if let Err(error) = register_packaged_fonts(cx) {
                *outcome.borrow_mut() = Some(Err(error));
                cx.quit();
                return;
            }
            // 唤醒泵：MessageSender::send（任意线程）→ futures 通道 → 前景任务 → refresh_windows。
            let (wake_tx, mut wake_rx) = mpsc::unbounded::<()>();
            parts.sender.install_wake(Arc::new(move || {
                let _ = wake_tx.unbounded_send(());
            }));
            cx.spawn(async move |cx: &mut gpui::AsyncApp| {
                while wake_rx.recv().await.is_ok() {
                    cx.update(gpui::App::refresh_windows);
                }
            })
            .detach();
            let theme_for_window = theme.clone();
            let outcome_for_open = Rc::clone(&outcome);
            let options = window_options(cx, VIEW_WINDOW_TITLE);
            let opening = cx.open_window(options, move |window, cx| {
                super::app::place_silent_window(window);
                let ui_scale =
                    crate::metrics::UiScale::from_app_scale(window.scale_factor(), app_scale)
                        .unwrap_or(crate::metrics::UiScale::ONE);
                let clock = Arc::clone(&parts.clock);
                let theme = theme_for_window.clone();
                let outcome = Rc::clone(&outcome_for_open);
                let frames = Rc::new(Cell::new(0u64));
                let core = Rc::new(RefCell::new(RuntimeCore::new(parts)));
                cx.new(|cx| {
                    ViewRoot::new(core, theme, ui_scale, clock, outcome, frames, window, cx)
                })
            });
            let outcome_for_task = Rc::clone(&outcome);
            cx.spawn(async move |cx: &mut gpui::AsyncApp| {
                if let Err(error) = opening.await {
                    *outcome_for_task.borrow_mut() =
                        Some(Err(UiError::new(format!("打开窗口失败: {error:#}"))));
                    cx.update(|cx| cx.quit());
                }
            })
            .detach();
        });
    sender_for_close.close();
    let result = outcome.borrow_mut().take();
    result.unwrap_or(Ok(()))
}

/// 浮层绘制项中由接线层/运行时拥有的数据部分。
enum OverlayPaintSource {
    /// Popup/Modal 内容（运行时 RuntimeHook 挂载管线产出的 laid 场景，按声明键取出并克隆）。
    Content(Box<OverlayContentScene>),
    /// Tooltip 纯文本。
    Tooltip(String),
    /// Toast 快照与按钮绘制状态。
    Toast(ToastInfo, ToastPaintState),
}

/// 一项待绘制的浮层（拥有数据；在 [`overlay_elements_for_frame`] 内组装成 [`OverlayPaintItem`]）。
struct OverlayPaintEntry {
    key: OverlayKey,
    rect: Rect,
    progress: f32,
    offset: Point,
    scrim: bool,
    surface: OverlaySurface,
    source: OverlayPaintSource,
}

/// 一帧的浮层宿主同步：收集声明与锚点、推进过渡/Tooltip/Toast（返回消息入队）、测量并完成打开请求、
/// 同步 Toast 区域/条目镜像与布局。返回本帧是否有浮层打开或焦点因浮层变化（调用方据此再跑一轮布局并
/// 预约下一帧）。
///
/// 对 `RuntimeCore` 的访问都在短小的 `borrow`/`borrow_mut` 内完成（测量前不持有借用）；渲染期消息经
/// 发送句柄入队，帧内不唤醒（由 `end_frame` 剩余队列或 `next_deadline` 预约下一帧）。
#[allow(clippy::too_many_arguments)]
// 帧上下文、根元素、锚点与字体目录都来自 render 局部，打包成结构体只增样板。
#[allow(clippy::too_many_lines)] // 一帧浮层宿主层的同步/tick/测量/打开/Toast 按顺序完整展开，便于审查帧管线。
fn sync_overlay_host_for_frame<S: 'static, M: Clone + 'static>(
    core: &Rc<RefCell<RuntimeCore<S, M>>>,
    theme: &Theme,
    ui_scale: crate::metrics::UiScale,
    window: &mut Window,
    root_element: &crate::element::Element<M>,
    catalog: &Arc<FontCatalog>,
    anchors: &BTreeMap<OverlayKey, Rect>,
    now: Duration,
) -> Result<bool, UiError> {
    // 独立构造渲染上下文（视口/缩放由窗口与主题给出；与后续绘制同一口径，但不借用 ViewRoot 的其它字段）。
    let render = RenderContext::new(
        theme,
        ui_scale,
        window.scale_factor(),
        logical_size(window.viewport_size()),
    );
    let declarations = collect_overlay_declarations(root_element);
    let sender = core.borrow().sender();
    let viewport = render.viewport_dp();
    // 本帧是否打开了浮层（作用域/焦点变更发生在绘制前，需要预约下一帧做状态层对账与焦点环绘制）。
    let mut opened_any = false;
    // 嵌套在浮层内容里的浮层：触发者锚点记录在父内容局部坐标里（运行时 laid 内容树），这里按父浮层在
    // 宿主里的窗口矩形 + 表面内边距换算成窗口坐标（父浮层已登记且处于 Opening/Open/Closing 时；多层嵌套
    // 由外向内迭代直到不再有新增）。基础树锚点（anchors）保持不变。
    let mut effective_anchors = anchors.clone();
    let nested_anchors = {
        let core = core.borrow();
        match core.frame() {
            Some(frame) => frame.overlay_nested_anchors.clone(),
            None => BTreeMap::new(),
        }
    };
    if !nested_anchors.is_empty() {
        let padding_dp = theme.snapshot().get(crate::tokens::SPACE_4).dp();
        for _ in 0..=nested_anchors.len() {
            let mut progressed = false;
            for (key, (parent, local)) in &nested_anchors {
                if effective_anchors.contains_key(key) {
                    continue;
                }
                let parent_rect = {
                    let core = core.borrow();
                    core.overlays().host().info(parent).and_then(|info| {
                        matches!(
                            info.state,
                            OverlayState::Opening | OverlayState::Open | OverlayState::Closing
                        )
                        .then_some(info.position.rect)
                    })
                };
                if let Some(rect) = parent_rect {
                    effective_anchors.insert(
                        key.clone(),
                        Rect::new(
                            rect.origin.x + padding_dp + local.origin.x,
                            rect.origin.y + padding_dp + local.origin.y,
                            local.size.width,
                            local.size.height,
                        ),
                    );
                    progressed = true;
                }
            }
            if !progressed {
                break;
            }
        }
    }
    // 1) 声明同步（登记/更新/移除、父层关闭连带、锚点变化回退）与每帧推进（进场/退场过渡、Closing
    //    移除、Tooltip 延迟/焦点、Toast 计时与事件）；返回的消息统一经发送句柄入队。
    let messages = {
        let mut core = core.borrow_mut();
        let (wiring, focus) = core.overlays_and_focus();
        let mut messages = wiring.sync_declarations(declarations, &effective_anchors, focus);
        messages.extend(wiring.tick(now, focus));
        messages
    };
    for message in messages {
        sender.send(message);
    }
    // 2) Toast 区域（`toast` 区域条目）每帧按当前视口同步；条目镜像在布局后同步（见步骤 4）。
    {
        let mut core = core.borrow_mut();
        let (wiring, focus) = core.overlays_and_focus();
        wiring.ensure_toast_region(viewport, focus);
    }
    // 3) 打开请求：测量自然尺寸→定位→complete_open。Tooltip 只有文本；Popup/Modal 按内容元素测量
    //    （Modal 用模态表面与安全区最大尺寸）。
    let open_keys = core.borrow().overlays().open_requests();
    for key in open_keys {
        let tooltip = core
            .borrow()
            .overlays()
            .tooltip_text(&key)
            .map(str::to_owned);
        let size = if let Some(text) = tooltip.as_deref() {
            measure_tooltip(window, &render, theme, catalog, text)?
        } else if overlay_content(root_element, &key).is_some() {
            // Popup/Modal 内容尺寸来自运行时同一挂载管线的浮层内容布局（含表面内边距；受限安全区）。
            let size = {
                let core = core.borrow();
                core.frame()
                    .and_then(|frame| frame.overlay_content_sizes.get(&key).copied())
            };
            let Some(size) = size else {
                continue;
            };
            size
        } else {
            continue;
        };
        // 焦点提示（opener = 触发者焦点目标/当前焦点；initial = 内容里首个可聚焦目标）写回接线，随后
        // complete_open → OverlayHost::show 以同一 id 打开作用域（trap/initial/opener 进 FocusModel）。
        let hint = core.borrow().overlay_focus_hint(&key);
        {
            let mut core = core.borrow_mut();
            let (wiring, _focus) = core.overlays_and_focus();
            wiring.set_focus_hint(&key, hint);
        }
        // 先求定位再释放只读借用，随后才能可变访问接线与焦点。
        let position = core.borrow().overlays().position_for(&key, size, viewport);
        if let Some(position) = position {
            let mut core = core.borrow_mut();
            let (wiring, focus) = core.overlays_and_focus();
            if wiring.complete_open(&key, position, OpenTrigger::Programmatic, focus, now) {
                opened_any = true;
            }
        }
    }
    // 4) Toast：量所有可见条的尺寸→堆叠布局（bottom-end，最新靠锚角）→镜像条目矩形到宿主并把
    //    `toast-item:<id>` 条目登记为可交互/非交互（模态时非交互）。没有可见条时也同步一次以清理残留。
    let toast_visible = {
        let core = core.borrow();
        match core.overlays().toast_model() {
            Some(model) => model.visible_ids(),
            None => Vec::new(),
        }
    };
    let mut toast_sizes: BTreeMap<ToastId, crate::geometry::Size> = BTreeMap::new();
    for id in &toast_visible {
        let info = core.borrow().overlays().toast_info(*id);
        if let Some(info) = info {
            let size = measure_toast(window, &render, theme, catalog, &info)?;
            toast_sizes.insert(*id, size);
        }
    }
    let toast_rects = core
        .borrow()
        .overlays()
        .layout_toasts(&toast_sizes, viewport);
    {
        let mut core = core.borrow_mut();
        let (wiring, focus) = core.overlays_and_focus();
        wiring.sync_toast_items(&toast_rects, focus);
    }
    // Toast 动作/关闭按钮登记为焦点目标（追加在窗口焦点顺序末尾；每条先动作后关闭），焦点在其上暂停计时。
    // 焦点目标增删可能改变当前焦点（移除聚焦的 Toast 按钮时按回退规则转移），有变化则预约下一帧。
    let focus_before = core.borrow().focus_model().focused().cloned();
    core.borrow_mut().sync_toast_focus_targets();
    let focus_after = core.borrow().focus_model().focused().cloned();
    if focus_before != focus_after {
        opened_any = true;
    }
    // 浮层打开（open_scope 移入初始焦点/焦点陷阱）与 Toast 焦点目标增删可能改变焦点：立即对账一次，
    // 让焦点状态层过渡从本帧时钟开始计时（下一帧/时钟到期即可绘制焦点环）。
    core.borrow_mut().reconcile_after_overlay(now);
    Ok(opened_any)
}

/// 一帧的浮层宿主绘制：按宿主有效顺序组装绘制项（Tooltip 文本 / Popup/Modal 内容场景 / Toast 快照与
/// 按钮状态）交给 [`paint_overlay_layer`] 绘制，并把本帧 Toast 公告转交运行时暂存。
///
/// 宿主同步/打开已由 [`sync_overlay_host_for_frame`] 完成（本帧新定位的宿主已触发补跑布局轮），这里只
/// 消费最终帧场景、图像阶段与 Toast 模型。对 `RuntimeCore` 的访问都在短小的 `borrow` 内完成。
#[allow(clippy::too_many_arguments)]
#[allow(clippy::too_many_lines)] // 绘制项组装（浮层/Tooltip/Toast）+ 绘制 + 公告转交按顺序完整展开。
fn paint_overlay_elements_for_frame<S: 'static, M: Clone + 'static>(
    core: &Rc<RefCell<RuntimeCore<S, M>>>,
    theme: &Theme,
    window: &mut Window,
    render: &RenderContext<'_>,
    root_element: &crate::element::Element<M>,
    catalog: &Arc<FontCatalog>,
    image_stage: Option<&mut ImageStage<M>>,
) -> Result<Vec<AnyElement>, UiError> {
    // 5) 按宿主有效顺序组装绘制项：非 Toast 浮层（Tooltip 文本或 Popup/Modal 内容）按条目状态绘制，
    //    Toast 条目以堆叠矩形单独画在最后（`toast` 区域与 `toast-item:*` 条目只用于输入/语义，不直接绘制）。
    let order = core.borrow().overlays().host().effective_order();
    let region = toast_region_key();
    let mut entries: Vec<OverlayPaintEntry> = Vec::new();
    for key in order {
        if key == region || parse_toast_item_key(&key).is_some() {
            continue;
        }
        let Some(info) = core.borrow().overlays().host().info(&key) else {
            continue;
        };
        if matches!(info.state, OverlayState::Closed) {
            continue;
        }
        let (progress, offset, tooltip_text) = {
            let core = core.borrow();
            let wiring = core.overlays();
            (
                wiring.overlay_progress(&key),
                wiring.overlay_offset(&key),
                wiring.tooltip_text(&key).map(str::to_owned),
            )
        };
        let (surface, scrim, source) = if let Some(text) = tooltip_text {
            (
                OverlaySurface::Overlay,
                false,
                OverlayPaintSource::Tooltip(text),
            )
        } else if overlay_content(root_element, &key).is_some() {
            let surface = if info.modal {
                OverlaySurface::Modal
            } else {
                OverlaySurface::Overlay
            };
            let scene = {
                let core_ref = core.borrow();
                core_ref
                    .frame()
                    .and_then(|frame| frame.overlay_contents.get(&key).cloned())
            };
            let Some(scene) = scene else {
                continue;
            };
            (
                surface,
                info.modal,
                OverlayPaintSource::Content(Box::new(scene)),
            )
        } else {
            continue;
        };
        entries.push(OverlayPaintEntry {
            key,
            rect: info.position.rect,
            progress,
            offset,
            scrim,
            surface,
            source,
        });
    }
    let toast_paint_ids = {
        let core = core.borrow();
        let wiring = core.overlays();
        match wiring.toast_model() {
            Some(model) => {
                let mut ids = model.visible_ids();
                ids.extend(model.closing_ids());
                ids
            }
            None => Vec::new(),
        }
    };
    for id in toast_paint_ids {
        let (info, rect, progress, offset) = {
            let core = core.borrow();
            let wiring = core.overlays();
            let Some(info) = wiring.toast_info(id) else {
                continue;
            };
            let Some(rect) = wiring.toast_rect(id) else {
                continue;
            };
            (
                info,
                rect,
                wiring.toast_progress(id),
                wiring.toast_offset(id),
            )
        };
        let state = core.borrow().toast_paint_state(&info);
        entries.push(OverlayPaintEntry {
            key: toast_item_key(id),
            rect,
            progress,
            offset,
            scrim: false,
            surface: OverlaySurface::Overlay,
            source: OverlayPaintSource::Toast(info, state),
        });
    }
    let paint_items: Vec<OverlayPaintItem<'_>> = entries
        .iter()
        .map(|entry| match &entry.source {
            OverlayPaintSource::Content(scene) => OverlayPaintItem {
                key: entry.key.clone(),
                rect: entry.rect,
                progress: entry.progress,
                offset: entry.offset,
                scrim: entry.scrim,
                surface: entry.surface,
                kind: OverlayPaintKind::Content {
                    scene: scene.as_ref(),
                },
            },
            OverlayPaintSource::Tooltip(text) => OverlayPaintItem {
                key: entry.key.clone(),
                rect: entry.rect,
                progress: entry.progress,
                offset: entry.offset,
                scrim: entry.scrim,
                surface: entry.surface,
                kind: OverlayPaintKind::Tooltip {
                    text: text.as_str(),
                },
            },
            OverlayPaintSource::Toast(info, state) => OverlayPaintItem {
                key: entry.key.clone(),
                rect: entry.rect,
                progress: entry.progress,
                offset: entry.offset,
                scrim: entry.scrim,
                surface: entry.surface,
                kind: OverlayPaintKind::Toast {
                    info: info.clone(),
                    state: *state,
                },
            },
        })
        .collect();
    let painted = paint_overlay_layer(window, render, theme, catalog, &paint_items, image_stage)?;
    // Toast 公告转入运行时暂存（供语义树/live region 消费一次；不再每帧丢弃，模型只在首次可见时 Announce）。
    let announced = {
        let mut core = core.borrow_mut();
        let (wiring, _focus) = core.overlays_and_focus();
        wiring.take_announcements()
    };
    core.borrow_mut().push_overlay_announcements(announced);
    Ok(painted)
}

/// 运行时指针角色 → GPUI 系统光标（`Default`/`Disabled` 都回到默认箭头）。
fn cursor_style_for(style: PointerStyle) -> CursorStyle {
    match style {
        PointerStyle::Clickable => CursorStyle::PointingHand,
        PointerStyle::TextInput => CursorStyle::IBeam,
        PointerStyle::Drag => CursorStyle::ClosedHand,
        PointerStyle::Default | PointerStyle::Disabled => CursorStyle::Arrow,
    }
}

#[cfg(test)]
mod cursor_tests {
    use super::{CursorStyle, PointerStyle, cursor_style_for};

    #[test]
    fn pointer_style_maps_to_system_cursor() {
        assert_eq!(cursor_style_for(PointerStyle::Default), CursorStyle::Arrow);
        assert_eq!(
            cursor_style_for(PointerStyle::Clickable),
            CursorStyle::PointingHand
        );
        assert_eq!(
            cursor_style_for(PointerStyle::TextInput),
            CursorStyle::IBeam
        );
        assert_eq!(
            cursor_style_for(PointerStyle::Drag),
            CursorStyle::ClosedHand
        );
        assert_eq!(cursor_style_for(PointerStyle::Disabled), CursorStyle::Arrow);
    }
}
