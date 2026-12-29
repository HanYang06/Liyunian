//! view 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 视图宿主根视图：一个窗口对应一个 `ViewRoot`，核心 `RuntimeCore` 由 `Rc<RefCell<…>>` 共享给
/// 测试会话读回（真实宿主运行期间只有根视图持有）。
pub(crate) struct ViewRoot<S: 'static, M: Clone + 'static> {
    pub(super) core: Rc<RefCell<RuntimeCore<S, M>>>,
    pub(super) theme: Theme,
    pub(super) ui_scale: crate::metrics::UiScale,
    pub(super) clock: Arc<dyn Clock + Send + Sync>,
    pub(super) catalog: Option<Arc<FontCatalog>>,
    /// 图像根阶段（每窗口 ImageRuntime + 单个 ImageMount<M> + 纹理缓存；首次遇到 Image 根时创建）。
    pub(super) image_stage: Option<ImageStage<M>>,
    pub(super) focus_handle: FocusHandle,
    /// 运行时错误（渲染/重建失败）写回给宿主任务，由宿主结束窗口并返回 `Err`。
    pub(super) outcome: Rc<RefCell<Option<Result<(), UiError>>>>,
    pub(super) frames: Rc<Cell<u64>>,
    /// 定时帧任务代次：每次渲染递增，使旧的过渡/计时器唤醒任务失效。
    pub(super) timer_generation: Rc<Cell<u64>>,
    /// 指针按下序列（每次按下递增；按下/释放沿用同一序列，供浮层防误触）。
    pub(super) press_sequence: u64,
    pub(super) _activation: Subscription,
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
    pub(super) fn render_context(&self, window: &Window) -> RenderContext<'_> {
        RenderContext::new(
            &self.theme,
            self.ui_scale,
            window.scale_factor(),
            logical_size(window.viewport_size()),
        )
    }

    /// 应用缩放（dp → 窗口逻辑像素），与 `RenderContext::app_scale` 同口径。
    pub(super) fn app_scale(&self, window: &Window) -> f64 {
        self.render_context(window).app_scale()
    }

    /// 一帧的「求值 → lowering → 布局 → 对账」循环（多轮收敛，最多 `MAX_MOUNT_PASSES` 轮）。
    ///
    /// 返回最后一次文本预排版的字体目录（无文本叶时为 None）。`input_recorded` 是当帧文本输入的塑形
    /// 留痕快照（与布局期焦点对账/环境构造共用）。失败返回可读 `UiError`（调用方结束宿主）。
    pub(super) fn run_layout_passes(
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
    pub(super) fn fail(&mut self, error: UiError, cx: &mut Context<Self>) {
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
    pub(super) fn on_key_down(
        &mut self,
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
    pub(super) fn printable_text_input_key(&self, event: &KeyDownEvent) -> bool {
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
    pub(super) fn on_key_up(
        &mut self,
        event: &KeyUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
    pub(super) fn dp_position(
        &self,
        window: &Window,
        position: gpui::Point<gpui::Pixels>,
    ) -> Point {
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
    pub(super) fn cursor_style(&self) -> CursorStyle {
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
    pub(super) fn on_mouse_exit(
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
    pub(super) fn on_mouse_down(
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
    pub(super) fn on_mouse_up(
        &mut self,
        event: &MouseUpEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
    pub(super) fn on_mouse_move(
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
    pub(super) fn on_scroll(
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
