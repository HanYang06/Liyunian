//! view 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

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
            .any(|item| super::super::image::error_wants_label(&self.theme, item))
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
        let error_chrome = super::super::image::error_chrome(&render, &error_items);
        let error_icon_elements = error_chrome.icons;
        let mut error_text_elements: Vec<AnyElement> = Vec::new();
        if !error_chrome.labels.is_empty() {
            match catalog.as_ref().or(self.catalog.as_ref()) {
                Some(error_catalog) => {
                    let items: Vec<TextSceneItem> = error_chrome
                        .labels
                        .iter()
                        .map(|label| TextSceneItem {
                            text: crate::Text::caption(super::super::image::ERROR_LABEL)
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
    pub(super) fn with_text_input<R>(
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
    pub(super) fn record_shaper(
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
    pub(super) fn focused_input_geometry(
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
    pub(super) fn dispatch_ime_event(
        &mut self,
        event: ImeEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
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
