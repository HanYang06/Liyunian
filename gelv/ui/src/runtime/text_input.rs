//! 文本输入绑定、IME、滚动跟随、聚焦揭示与文本形状规格。

#[allow(clippy::wildcard_imports)]
use super::*;

impl<S: 'static, M: Clone + 'static> RuntimeCore<S, M> {
    /// 设置下一次指针按下的 Shift 状态（适配层在鼠标按下前调用；Shift+点击扩展文本选区）。
    pub(crate) fn set_pointer_shift(&mut self, shift: bool) {
        self.pointer_shift = shift;
    }

    /// 当前聚焦的文本输入 owner（焦点目标是文本输入时）。
    pub(super) fn focused_text_input_owner(&self) -> Option<u64> {
        let focused = self.focus.focused()?;
        self.mount
            .text_input_places
            .iter()
            .find(|place| &place.focus_id == focused)
            .map(|place| place.owner)
    }

    /// 按 owner 找当前活动文本输入。
    pub(super) fn text_input_place(&self, owner: u64) -> Option<&ActiveTextInput> {
        self.mount
            .text_input_places
            .iter()
            .find(|place| place.owner == owner)
    }

    /// 按指针目标 ID 找当前活动文本输入。
    pub(super) fn text_input_place_by_pointer(
        &self,
        target: &PointerTargetId,
    ) -> Option<&ActiveTextInput> {
        self.mount
            .text_input_places
            .iter()
            .find(|place| &place.pointer_id == target)
    }

    /// 文本输入内容区原点在窗口坐标的位置：基础树直接用布局结果；浮层内容树按宿主浮层窗口矩形 +
    /// 表面内边距 + 内容局部原点换算（宿主尚未定位时退回局部原点，不用于命中）。
    fn text_input_window_origin(&self, place: &ActiveTextInput) -> Point {
        let Some(key) = place.tree.as_ref() else {
            return place.origin;
        };
        let padding = self.theme.snapshot().get(tokens::SPACE_4).dp();
        let Some(rect) = self.overlays.host().info(key).and_then(|info| {
            matches!(
                info.state,
                OverlayState::Opening | OverlayState::Open | OverlayState::Closing
            )
            .then_some(info.position.rect)
        }) else {
            return place.origin;
        };
        Point::new(
            rect.origin.x + padding + place.origin.x,
            rect.origin.y + padding + place.origin.y,
        )
    }

    /// 窗口 dp 点换算为文本输入内容坐标（相对内容区原点；浮层内容输入用窗口坐标原点换算）。
    pub(super) fn text_input_point(&self, place: &ActiveTextInput, position: Point) -> Point {
        let origin = self.text_input_window_origin(place);
        // 内部滚动偏移：指针在可见区域的位置换算回逻辑内容坐标（屏幕上的内容原点随偏移上移）。
        Point::new(
            position.x - origin.x,
            position.y - origin.y + self.text_input_scroll_y(place.owner),
        )
    }

    /// 文本输入内部纵向滚动偏移（dp；无内部滚动/未溢出时为 0）。
    pub(super) fn text_input_scroll_y(&self, owner: u64) -> f64 {
        self.mount
            .text_input_scroll
            .get(&owner)
            .map_or(0.0, |state| state.offset().y)
    }

    /// 文本输入可见内容原点（窗口坐标）：内容区原点减去内部纵向滚动偏移；绘制文本/光标/选区与 IME 查询用。
    fn text_input_visible_origin(&self, place: &ActiveTextInput) -> Point {
        let origin = self.text_input_window_origin(place);
        Point::new(origin.x, origin.y - self.text_input_scroll_y(place.owner))
    }

    /// 用给定环境（或空宿主）执行一次文本输入操作：按槽位属性构造 `TextInputLayoutHost`/`NullTextInputHost`。
    pub(super) fn run_text_input<R>(
        &mut self,
        owner: u64,
        now: Duration,
        env: Option<&mut TextInputEnv<'_>>,
        run: impl FnOnce(&mut TextInputRuntime<M>, &mut dyn TextInputHost) -> R,
    ) -> R {
        let theme = &self.theme;
        let width = self.mount.text_input_widths.get(&owner).copied();
        let (role, tone, multiline) = self
            .mount
            .text_inputs
            .slot(owner)
            .map_or((TextRole::Body, TextTone::Primary, false), |slot| {
                (slot.text_role, slot.tone, slot.state.is_multiline())
            });
        if let Some(env) = env {
            // 多行输入的内部纵向滚动句柄交给接线层：按键/文本变化后的光标最小滚入直接用它；
            // 外部注入的 env.scroll（测试/外部容器）在没有内部句柄时回退。
            let internal_scroll = self.mount.text_input_scroll.get(&owner).cloned();
            let scroll = internal_scroll.as_ref().or(env.scroll);
            let mut host = TextInputLayoutHost {
                theme,
                catalog: env.catalog,
                shaper: env.shaper,
                available_width: width,
                role,
                tone,
                multiline,
                now,
                clipboard: env.clipboard,
                scroll,
                page_lines: env.page_lines,
                cache: None,
            };
            return run(&mut self.mount.text_inputs, &mut host);
        }
        let mut host = NullTextInputHost::new(now);
        run(&mut self.mount.text_inputs, &mut host)
    }

    /// 把一次文本输入结果转成消息入队与帧请求：on_change/on_submit（以及焦点消息已由调用方处理）按顺序入队。
    pub(super) fn dispatch_text_input_outcome(&mut self, outcome: TextInputOutcome<M>) -> bool {
        let mut changed = outcome.apply.consumed
            || outcome.apply.redraw()
            || outcome.apply.needs_relayout
            || outcome.apply.scrolled;
        for message in outcome.messages {
            self.sender.send(message);
            changed = true;
        }
        changed
    }

    /// 焦点变化后按每个活动文本输入的实际焦点状态发 on_focus/on_blur（各至多一次）并提交/取消失焦 preedit。
    ///
    /// 焦点模型是唯一来源：Tab/点击/作用域回退后调用；重建后保留的聚焦标记使 on_focus 不重复。
    pub(super) fn reconcile_text_input_focus(
        &mut self,
        now: Duration,
        mut env: Option<&mut TextInputEnv<'_>>,
    ) -> bool {
        let focused = self.focus.focused().cloned();
        let places: Vec<(FocusId, u64)> = self
            .mount
            .text_input_places
            .iter()
            .map(|place| (place.focus_id.clone(), place.owner))
            .collect();
        let mut changed = false;
        for (focus_id, owner) in places {
            let focused_now = focused.as_ref() == Some(&focus_id);
            let was = self.mount.text_inputs.is_focused(owner);
            if focused_now && !was {
                let outcome = self.mount.text_inputs.focus_in(owner);
                let _ = self.dispatch_text_input_outcome(outcome);
                changed = true;
            } else if !focused_now && was {
                let outcome =
                    self.run_text_input(owner, now, reborrow_env(&mut env), |runtime, host| {
                        runtime.focus_out(owner, host)
                    });
                let _ = self.dispatch_text_input_outcome(outcome);
                changed = true;
            }
        }
        changed
    }

    /// 同步多行文本输入的内部纵向滚动（按 owner 的 `ScrollState`）：用当帧塑形环境求自然内容高度，把
    /// 「可见视口 = 输入内容盒（固定行数/AutoGrow 上限夹取后的高度）」与「内容高度 = 自然内容高度」写入
    /// `set_metrics`（纵向轴）；输入叶/外框高度由布局的行数范围决定，不随内容增长。文本或宽度变化导致
    /// 指标更新或光标移动且该输入聚焦时，用同一份几何把光标最小滚入内部视口（不居中、已可见不滚）。无塑形环境
    /// （CPU 无环境路径）时保留既有句柄与缓存，不清空也不写错值；卸载的 owner 清理其句柄与缓存。
    #[allow(clippy::too_many_lines)] // 指标测量/缓存/ScrollState 更新/光标跟随即一条内部滚动协议顺序展开。
    pub(super) fn sync_text_input_scroll(
        &mut self,
        now: Duration,
        env: Option<&mut TextInputEnv<'_>>,
    ) {
        struct ScrollInput {
            owner: u64,
            width: f64,
            viewport: f64,
            text: String,
            caret: usize,
            role: TextRole,
            tone: TextTone,
            focused: bool,
        }
        let focused = self.focus.focused().cloned();
        let mut inputs: Vec<ScrollInput> = Vec::new();
        for place in &self.mount.text_input_places {
            let Some(slot) = self.mount.text_inputs.slot(place.owner) else {
                continue;
            };
            if !slot.state.is_multiline() {
                continue;
            }
            let display = slot.state.display();
            inputs.push(ScrollInput {
                owner: place.owner,
                width: place.content_width,
                viewport: place.content.size.height,
                text: display.text,
                caret: display.caret,
                role: slot.text_role,
                tone: slot.tone,
                focused: focused.as_ref() == Some(&place.focus_id),
            });
        }
        let active: Vec<u64> = inputs.iter().map(|input| input.owner).collect();
        self.mount
            .text_input_scroll
            .retain(|owner, _| active.contains(owner));
        self.mount
            .text_input_metrics
            .retain(|owner, _| active.contains(owner));
        let Some(env) = env else {
            return;
        };
        for input in inputs {
            let cached = self.mount.text_input_metrics.get(&input.owner).cloned();
            let need_measure = cached.as_ref().is_none_or(|(text, width, _, _, _)| {
                text != &input.text || (*width - input.width).abs() > 1e-9
            });
            let measure = |env: &mut TextInputEnv<'_>, theme: &Theme| {
                let mut host = TextInputLayoutHost {
                    theme,
                    catalog: env.catalog,
                    shaper: env.shaper,
                    available_width: Some(input.width),
                    role: input.role,
                    tone: input.tone,
                    multiline: true,
                    now,
                    clipboard: env.clipboard,
                    scroll: None,
                    page_lines: env.page_lines,
                    cache: None,
                };
                let shown = if input.text.is_empty() {
                    " ".to_owned()
                } else {
                    input.text.clone()
                };
                host.geometry(&shown)
            };
            let mut geometry = if need_measure {
                match measure(&mut *env, &self.theme) {
                    Some(geometry) => {
                        let natural = geometry.layout().size.height.max(0.0);
                        self.mount.text_input_metrics.insert(
                            input.owner,
                            (
                                input.text.clone(),
                                input.width,
                                natural,
                                input.caret,
                                input.focused,
                            ),
                        );
                        Some(geometry)
                    }
                    None => None,
                }
            } else {
                None
            };
            let Some(natural) = self
                .mount
                .text_input_metrics
                .get(&input.owner)
                .map(|entry| entry.2)
            else {
                continue;
            };
            // 光标移动（文本/宽度未变时 `need_measure` 为假）或聚焦进入（焦点落到已隐藏的光标，如末尾）
            // 也要把光标位置滚入内部视口。
            let caret_changed = cached.as_ref().is_none_or(|entry| entry.3 != input.caret);
            let focus_gained = input.focused && cached.as_ref().is_none_or(|entry| !entry.4);
            if let Some(entry) = self.mount.text_input_metrics.get_mut(&input.owner) {
                entry.3 = input.caret;
                entry.4 = input.focused;
            }
            let state = self
                .mount
                .text_input_scroll
                .entry(input.owner)
                .or_insert_with(|| {
                    let state = ScrollState::new();
                    state.set_axis(crate::scroll::ScrollAxis::Vertical);
                    state
                });
            let viewport_size = Size::new(input.width.max(0.0), input.viewport.max(0.0));
            let content_size =
                Size::new(input.width.max(0.0), natural.max(input.viewport).max(0.0));
            let before_viewport = state.viewport();
            let before_content = state.content_size();
            let metrics_changed = (before_viewport.width - viewport_size.width).abs() > 1e-9
                || (before_viewport.height - viewport_size.height).abs() > 1e-9
                || (before_content.width - content_size.width).abs() > 1e-9
                || (before_content.height - content_size.height).abs() > 1e-9;
            if metrics_changed {
                state.set_metrics(viewport_size, content_size);
            }
            // 文本/宽度变化（指标更新）、光标移动、聚焦进入或视口变化且输入聚焦：把光标最小滚入内部视口。
            if input.focused
                && (metrics_changed || need_measure || caret_changed || focus_gained)
                && natural > input.viewport + 1e-9
            {
                if geometry.is_none() {
                    geometry = measure(&mut *env, &self.theme);
                }
                if let Some(geometry) = geometry.as_ref() {
                    let caret = geometry.caret(input.caret).rect();
                    let _ = state.scroll_rect_into_view(caret);
                }
            }
        }
    }

    /// 聚焦文本输入的光标最小必要滚入（外层 `ScrollArea` 链）。
    ///
    /// 用当帧塑形环境重排聚焦输入，取光标矩形（窗口坐标，按输入内容区裁剪夹取），按「文本输入盒路径位于
    /// 该滚动区域内容（`box_path + [0]`）之下」找祖先滚动链（最内层在前），经 `ScrollRuntime::reveal_rect`
    /// 对每个区域做最小必要滚动（已完全可见不滚、不居中；偏移变化记入滚动运行时以便发 `on_scroll`）。
    /// 返回是否有偏移变化：调用方据此再跑一轮布局，让内容按新偏移重排/重绘。
    ///
    /// 无塑形环境（CPU 测试不注入 `TextInputEnv`）、焦点不在文本输入、目标不在滚动区域内或光标被输入自身
    /// 裁剪（超出 `max_rows` 的内容）时不滚动并返回 false。输入内部滚动（`TextAreaHeight` 超最大行数）由
    /// [sync_text_input_scroll] 维护并按内容/宽度变化做光标跟随时更新；这里只处理外层 `ScrollArea` 的
    /// 焦点/光标滚入。
    #[allow(clippy::too_many_lines)]
    pub(super) fn reveal_focused_text_input(
        &mut self,
        now: Duration,
        env: Option<&mut TextInputEnv<'_>>,
    ) -> bool {
        if self.scroll_frames.is_empty() {
            return false;
        }
        let Some(place) = self.focus.focused().and_then(|focused| {
            self.mount
                .text_input_places
                .iter()
                .find(|place| &place.focus_id == focused)
                .cloned()
        }) else {
            return false;
        };
        // 坐标空间：基础树文本输入的 origin/clip 已是窗口坐标；浮层内容输入是内容 laid 树局部坐标，按宿主
        // 表面矩形 + 内边距换算为窗口坐标（宿主未定位/已退场不滚入）。
        let padding = self.theme.snapshot().get(tokens::SPACE_4).dp();
        let shift = match &place.tree {
            None => Point::new(0.0, 0.0),
            Some(key) => {
                let Some(host_rect) = self.overlays.host().info(key).and_then(|info| {
                    matches!(info.state, OverlayState::Opening | OverlayState::Open)
                        .then_some(info.position.rect)
                }) else {
                    return false;
                };
                Point::new(host_rect.origin.x + padding, host_rect.origin.y + padding)
            }
        };
        let Some(env) = env else {
            return false;
        };
        let Some(slot) = self.mount.text_inputs.slot(place.owner) else {
            return false;
        };
        let display = slot.state.display();
        let (role, tone, multiline) = (slot.text_role, slot.tone, slot.state.is_multiline());
        let width = self.mount.text_input_widths.get(&place.owner).copied();
        let mut host = TextInputLayoutHost {
            theme: &self.theme,
            catalog: env.catalog,
            shaper: env.shaper,
            available_width: width,
            role,
            tone,
            multiline,
            now,
            clipboard: env.clipboard,
            scroll: None,
            page_lines: env.page_lines,
            cache: None,
        };
        let Some(geometry) = host.geometry(&display.text) else {
            return false;
        };
        let caret = geometry.caret(display.caret).rect();
        // 光标矩形（窗口坐标）与输入自身可见区域（内容区 ∩ 有效裁剪）相交；被输入自身裁剪时不可见，不滚。
        let visible_origin = self.text_input_visible_origin(&place);
        let window_caret = Rect::new(
            visible_origin.x + caret.origin.x,
            visible_origin.y + caret.origin.y,
            caret.size.width.max(1.0),
            caret.size.height.max(1.0),
        );
        // 只按输入自身内容盒裁剪（判断光标是否被 `max_rows` 上限裁掉）；祖先滚动视口的裁剪不参与——
        // 滚出视口的输入正是要通过滚入重新可见的。
        let own_content = Rect::new(
            shift.x + place.origin.x,
            shift.y + place.origin.y,
            place.content_width.max(1.0),
            place.content.size.height.max(0.0),
        );
        let visible = clip_rect(window_caret, Some(own_content));
        if visible.size.width <= 0.0 || visible.size.height <= 0.0 {
            return false;
        }
        // 祖先滚动链：同一 laid 树（挂载点 `tree`）下滚动区域内容（`box_path + [0]`）是文本输入盒路径的
        // 前缀；最内层（路径最长）在前。浮层内容输入的 `box_path` 相对内容 laid 树，只匹配该浮层的滚动帧。
        let mut chain: Vec<usize> = self
            .scroll_frames
            .iter()
            .enumerate()
            .filter(|(_, frame)| {
                let handle = frame.state.handle_id();
                let Some(mount) = self
                    .scroll_mounts
                    .iter()
                    .find(|mount| mount.state.handle_id() == handle)
                else {
                    return false;
                };
                if mount.tree != place.tree {
                    return false;
                }
                let mut content = mount.box_path.clone();
                content.push(0);
                place.box_path.len() >= content.len() && place.box_path.starts_with(&content)
            })
            .map(|(index, _)| index)
            .collect();
        chain.sort_by_key(|&index| std::cmp::Reverse(self.scroll_frames[index].box_path.len()));
        if chain.is_empty() {
            return false;
        }
        self.scroll
            .reveal_rect(&self.scroll_frames, &chain, visible, now)
    }

    /// 归一化 IME 事件（组字/提交/取消/失焦）→ 聚焦文本输入的 `apply_ime`（焦点不在文本输入时忽略）。
    ///
    /// 由适配层 `ViewRoot` 的 `EntityInputHandler` 调用；preedit 不写已提交文本，提交一次 on_change。
    pub(crate) fn handle_ime(
        &mut self,
        event: ImeEvent,
        now: Duration,
        env: &mut TextInputEnv<'_>,
    ) -> bool {
        let Some(owner) = self.focused_text_input_owner() else {
            return false;
        };
        let outcome = self.run_text_input(owner, now, Some(env), |runtime, host| {
            runtime.handle_ime(owner, event, host)
        });
        self.dispatch_text_input_outcome(outcome)
    }

    /// 语义 SetValue 动作的运行时入口：按文本输入的身份路径（lowering key）写入值并走 on_change 规则。
    ///
    /// 只读/禁用时拒绝（未消费、不发消息）；相同文本不改变（不发消息）。语义层派发（UIA SetValue）与
    /// 单元测试共用这一入口（`RuntimeCommandSink::SetValueText`）。
    pub(crate) fn set_text_input_value(
        &mut self,
        key: &str,
        value: &str,
        now: Duration,
        mut env: Option<&mut TextInputEnv<'_>>,
    ) -> bool {
        let Some(owner) = self
            .mount
            .text_input_places
            .iter()
            .find(|place| place.key == key)
            .map(|place| place.owner)
        else {
            return false;
        };
        let outcome = self.run_text_input(owner, now, reborrow_env(&mut env), |runtime, host| {
            runtime.handle_set_value(owner, value, host)
        });
        self.dispatch_text_input_outcome(outcome)
    }

    /// 当前活动文本输入的排版/塑形输入（显示文本/占位文字 + 可选可用宽度），适配层据此录制当帧 `RecordedShaper` 快照。
    ///
    /// 同时覆盖「已提交文本/组字显示文本」与「占位文字」两套簇（空文本/切换模式后占位文字首次出现也需要度量）；
    /// 元素树扫描覆盖新挂载/新句柄，`text_input_places` 覆盖 Pressable 内容里的输入并带布局后的内容宽度。
    pub(crate) fn text_input_shape_specs(&self) -> Vec<(Text, Option<f64>)> {
        /// 追加一个输入当前可能显示的两套文本（显示文本与占位文字）。
        fn push_spec(
            specs: &mut Vec<(Text, Option<f64>)>,
            role: TextRole,
            tone: TextTone,
            multiline: bool,
            state: &crate::text_input::TextInputState,
            placeholder: Option<&str>,
            width: Option<f64>,
        ) {
            let wrap = if multiline {
                TextWrap::Word
            } else {
                TextWrap::NoWrap
            };
            let shown = text_input_shown_text(state, placeholder);
            specs.push((text_with_role(role, &shown).tone(tone).wrap(wrap), width));
            if let Some(placeholder) = placeholder.filter(|text| !text.is_empty())
                && shown != placeholder
            {
                specs.push((
                    text_with_role(role, placeholder).tone(tone).wrap(wrap),
                    width,
                ));
            }
        }
        let mut specs = Vec::new();
        if let Some(current) = self.current.as_ref() {
            for sighting in crate::text_input_runtime::scan_mounted_text_inputs(current) {
                push_spec(
                    &mut specs,
                    sighting.text_role,
                    sighting.tone,
                    sighting.state.is_multiline(),
                    &sighting.state,
                    sighting.placeholder.as_deref(),
                    None,
                );
            }
        }
        for place in &self.mount.text_input_places {
            let Some(slot) = self.mount.text_inputs.slot(place.owner) else {
                continue;
            };
            push_spec(
                &mut specs,
                slot.text_role,
                slot.tone,
                slot.state.is_multiline(),
                &slot.state,
                slot.placeholder.as_deref(),
                Some(place.content_width),
            );
        }
        specs
    }

    /// 当前聚焦文本输入的实时快照（IME 查询/候选框定位；显示文本含 preedit）。
    pub(crate) fn focused_text_input(&self) -> Option<FocusedTextInput> {
        let owner = self.focused_text_input_owner()?;
        let place = self.text_input_place(owner)?;
        let slot = self.mount.text_inputs.slot(owner)?;
        let display = slot.state.display();
        let selection = display
            .selection
            .unwrap_or_else(|| crate::text_input::Selection::new(display.caret, display.caret));
        Some(FocusedTextInput {
            display,
            selection,
            read_only: slot.attributes.read_only,
            disabled: slot.attributes.disabled,
            multiline: slot.state.is_multiline(),
            role: slot.text_role,
            tone: slot.tone,
            origin: self.text_input_visible_origin(place),
            content_width: place.content_width,
        })
    }

    /// 解析本帧活动的文本输入：按 Adaptive 选择过滤 lowering 收集的 sightings（基础树 + 浮层内容树），
    /// 同步句柄绑定/owner 与控制器，并取内容区几何与裁剪（命中/焦点/场景/事件路由共用）。
    ///
    /// 基础树输入的 origin/clip 是窗口坐标；浮层内容输入的 origin/clip 是内容 laid 树局部坐标，
    /// 窗口坐标在 [`Self::text_input_window_origin`] 查询时按宿主浮层矩形 + 表面内边距换算。
    #[allow(clippy::type_complexity)]
    pub(super) fn resolve_text_inputs(
        &mut self,
        laid: &LaidOutBox,
        overlay_builds: &mut [OverlayContentBuild<M>],
    ) -> Result<(), UiError> {
        struct ActiveInput<M: Clone + 'static> {
            record: InputSighting<M>,
            tree: Option<OverlayKey>,
            laid_path: Vec<usize>,
            origin: Point,
            content_width: f64,
            content: Rect,
            clip: Rect,
        }
        let records = std::mem::take(&mut self.mount.input_sightings);
        let mut active: Vec<ActiveInput<M>> = Vec::new();
        for record in records {
            let Some(laid_path) = translate_path(&record.box_path, &self.mount.adaptives) else {
                continue;
            };
            let Some(node) = laid_node_at(laid, &laid_path) else {
                continue;
            };
            let content = node.geometry.content_box;
            let clip = clip_rect(content, node.geometry.effective_clip);
            active.push(ActiveInput {
                record,
                tree: None,
                laid_path,
                origin: content.origin,
                content_width: content.size.width,
                content,
                clip,
            });
        }
        for build in overlay_builds.iter_mut() {
            let key = build.key.clone();
            for input in std::mem::take(&mut build.inputs) {
                active.push(ActiveInput {
                    record: input.record,
                    tree: Some(key.clone()),
                    laid_path: input.laid_path,
                    origin: input.origin,
                    content_width: input.content_width,
                    content: input.content,
                    clip: input.clip,
                });
            }
        }
        let sightings: Vec<TextInputSighting<M>> = active
            .iter()
            .map(|input| input.record.sighting.clone())
            .collect();
        self.mount.text_inputs.sync(sightings)?;
        let mut places = Vec::with_capacity(active.len());
        for (input, slot) in active
            .into_iter()
            .zip(self.mount.text_inputs.slots().iter())
        {
            let key = input.record.key.clone();
            let focus_id = text_input_focus_id(slot.owner);
            let pointer_id = text_input_pointer_id(&key);
            places.push(ActiveTextInput {
                key,
                box_path: input.record.box_path.clone(),
                laid_path: input.laid_path,
                owner: slot.owner,
                focus_id,
                pointer_id,
                disabled: slot.attributes.disabled,
                parent_focus: input.record.parent_focus.clone(),
                scope: input.record.scope.clone(),
                tree: input.tree,
                order: input.record.order,
                origin: input.origin,
                content_width: input.content_width,
                content: input.content,
                clip: input.clip,
            });
        }
        self.mount.text_input_widths = places
            .iter()
            .map(|place| (place.owner, place.content_width))
            .collect();
        self.mount.text_input_places = places;
        Ok(())
    }
}
