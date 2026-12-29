//! 运行时核心的公开会话入口、帧步进、访问器与挂载校验。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 检查根元素是否属于当前已接入挂载的节点类别（`Box`/`Text`/`Image` 根、布局原语、交互原语、
/// `ScrollArea`、`VirtualList`、浮层节点与 `TextInput`）；未知类别报可读错误。
///
/// 用探针叶工厂与探针 hook 试降一次（`Pressable` 按默认/父层状态的公共快照求值内容、`ScrollArea` 递归
/// 验证内容）：能降成 Box 即说明类别已挂载；未知类别返回含节点 kind 的可读错误，
/// 不静默跳过、不画空白界面。
pub(crate) fn check_mountable<M: Clone + 'static>(element: &Element<M>) -> Result<(), UiError> {
    // 文本输入的双绑定是挂载期诊断：在开窗前/替换旧树前用纯扫描报同一文案（不在失败路径上改绑定）。
    crate::text_input_runtime::check_mount_bindings(element)?;
    if element.as_box().is_some() || element.as_text().is_some() || element.as_image().is_some() {
        return Ok(());
    }
    let factory: TextLeafFactory =
        Arc::new(|_text: crate::typography::Text| -> Result<Arc<dyn crate::box_model::LeafMeasure>, UiError> {
            Ok(Arc::new(ProbeLeaf))
        });
    let mut hook = MountCheckHook {
        factory: Arc::clone(&factory),
    };
    match layout::lower_element_with_hook(element, Some(&factory), &mut hook) {
        Ok(_) => Ok(()),
        Err(error) => Err(UiError::new(format!(
            "运行时尚未接入元素节点类别 `{}`：当前可挂载 Box、Text、Image 根、布局原语（HStack/VStack/Grid/Spacer/Adaptive/SplitPane）、交互原语（Pressable/FocusScope/语义包装）、ScrollArea、VirtualList、浮层节点（Popup/Modal/Tooltip/ToastHost）与文本输入（TextInput）；{}",
            element.node().kind(),
            error.message()
        ))),
    }
}

/// 挂载前检查用 hook：接管语义包装、`FocusScope` 与 `Pressable`（默认/父层状态求值内容）并递归 lowering。
pub(super) struct MountCheckHook {
    factory: TextLeafFactory,
}

impl<M: Clone + 'static> LowerHook<M> for MountCheckHook {
    fn lower(
        &mut self,
        element: &Element<M>,
        box_path: &[usize],
        access: &[LowerStep],
    ) -> Result<Option<GelvBox>, UiError> {
        let any = element.node().as_any();
        let factory = Arc::clone(&self.factory);
        if any.downcast_ref::<ImageNode<M>>().is_some() {
            // 图像叶的可挂载性只判类别；盒子解析（SizeRule/固有尺寸/缓存元数据）在真正 layout_frame 的
            // lowering 里进行并以可读 UiError 结束宿主（与根图像首帧 resolve_box 失败同一时机）。
            return Ok(Some(GelvBox::new()));
        }
        if let Some(wrapper) = any.downcast_ref::<SemanticWrapperNode<M>>() {
            let lowered =
                layout::lower_element_at(wrapper.inner(), Some(&factory), box_path, access, self)?;
            return Ok(Some(lowered));
        }
        if let Some(scope) = any.downcast_ref::<FocusScopeNode<M>>() {
            let mut child_access = access.to_vec();
            child_access.push(LowerStep::Content);
            let lowered = layout::lower_element_at(
                scope.content(),
                Some(&factory),
                box_path,
                &child_access,
                self,
            )?;
            return Ok(Some(lowered));
        }
        if let Some(pressable) = any.downcast_ref::<PressableNode<M>>() {
            let resting = state_layer::InteractionState::new();
            let state = pressable.target_state(&resting);
            let content = pressable.evaluate(&state);
            let mut child_access = access.to_vec();
            child_access.push(LowerStep::Content);
            let lowered =
                layout::lower_element_at(&content, Some(&factory), box_path, &child_access, self)?;
            return Ok(Some(lowered));
        }
        if let Some(ops) = element.node().as_virtual_list() {
            // 虚拟列表：只判类别可挂载（同 `ScrollArea` 占位盒规则，不构建项、不调用 item 闭包、不排布）。
            return Ok(Some(
                GelvBox::new()
                    .width(ops.width())
                    .height(ops.height())
                    .clip(true),
            ));
        }
        if let Some(node) = element.as_scroll() {
            // 滚动区域：与运行时 lowering 同一占位盒/内容递归路径（探针只验证可挂载，不排布）。
            let content = match node.content() {
                Some(content) => {
                    let mut child_box_path = box_path.to_vec();
                    child_box_path.push(0);
                    let mut child_access = access.to_vec();
                    child_access.push(LowerStep::Child(0));
                    let lowered = layout::lower_element_at(
                        content,
                        Some(&factory),
                        &child_box_path,
                        &child_access,
                        self,
                    )?;
                    Some(lowered)
                }
                None => None,
            };
            return Ok(Some(scroll_placeholder(node, content)));
        }
        // 浮层节点：Popup/Tooltip 降为其触发者；Modal/ToastHost 为零尺寸出流占位。
        if let Some(node) = any.downcast_ref::<PopupNode<M>>() {
            let mut child_access = access.to_vec();
            child_access.push(LowerStep::Content);
            let lowered = layout::lower_element_at(
                node.trigger(),
                Some(&factory),
                box_path,
                &child_access,
                self,
            )?;
            return Ok(Some(lowered));
        }
        if let Some(node) = any.downcast_ref::<TooltipNode<M>>() {
            let mut child_access = access.to_vec();
            child_access.push(LowerStep::Content);
            let lowered = layout::lower_element_at(
                node.trigger(),
                Some(&factory),
                box_path,
                &child_access,
                self,
            )?;
            return Ok(Some(lowered));
        }
        if any.downcast_ref::<ModalNode<M>>().is_some()
            || any.downcast_ref::<ToastHostNode<M>>().is_some()
        {
            return Ok(Some(overlay_placeholder_box()));
        }
        if any.downcast_ref::<TextInputNode<M>>().is_some() {
            // 文本输入按「宽 Fill、高 Hug、叶测量为当前显示文本」的 Box 挂载；探针只判类别能否 lower。
            let mut block = GelvBox::new();
            block.width = Some(SizeRule::fill(FillWeight::ONE));
            block.height = Some(SizeRule::Hug);
            block.content = Some(Arc::new(ProbeLeaf));
            return Ok(Some(block));
        }
        Ok(None)
    }
}

/// 探针叶：`check_mountable` 只判断类别能否 lower，不读取测量结果（真实测量用 `TextMeasure`）。
pub(super) struct ProbeLeaf;

impl crate::box_model::LeafMeasure for ProbeLeaf {
    fn measure(
        &self,
        _constraints: crate::box_model::Constraints,
    ) -> crate::box_model::MeasureResult {
        crate::box_model::MeasureResult {
            size: crate::geometry::Size::default(),
            baseline: 0.0,
            has_baseline: false,
            intrinsic: crate::box_model::IntrinsicSize::default(),
            overflow: crate::box_model::Overflow::default(),
        }
    }
}

/// 滚动区域的焦点目标稳定 id（按共享句柄身份；跨重建不变）。
pub(super) fn scroll_focus_id(handle: usize) -> FocusId {
    FocusId::new(format!("scroll:{handle}"))
}

/// 布局完成后由挂载元数据与最终 laid 树解析滚动区域帧与滚动条绘制数据（预序：外层在前、内层在后）。
///
/// 挂载点的 lowered 占位盒路径（含 Adaptive 方案位）经 [`translate_path`] 翻译成 laid 路径取占位盒
/// （未选中方案里的挂载点没有 laid 节点，跳过）；视口 = 占位盒 `border_box`，有效可见区域 = 占位盒
/// `effective_clip`（祖先裁剪 ∩ 自身 clip，缺省取视口）；几何由 `geometry_for_state` 从共享句柄与视口
/// 矩形算出（视口/内容已由占位盒 `ScrollViewportLayout` 在排布时写回），presence 按注入时钟/主题 token/
/// 减少动态效果计算。
/// 把内容局部坐标的滚动几何平移为窗口坐标（宿主浮层矩形 + 表面内边距）。
pub(super) fn shift_scroll_rect(rect: Rect, shift: Point) -> Rect {
    Rect::new(
        rect.origin.x + shift.x,
        rect.origin.y + shift.y,
        rect.size.width,
        rect.size.height,
    )
}

/// 平移矩形到窗口坐标（内容 laid 局部坐标 + 宿主浮层矩形 + 表面内边距）。
pub(super) fn shift_rect(rect: Rect, shift: Point) -> Rect {
    shift_scroll_rect(rect, shift)
}

/// 平移浮层内容内 SplitPane 几何到窗口坐标（窗格/分隔条/命中矩形与内联原点都平移；尺寸与约束不变，
/// 因此拖动/键盘调整用同一份 `SplitNode` 纯模型，指针窗口坐标与 `inline_origin` 同口径）。
pub(super) fn shift_split_geometry(geometry: &SplitGeometry, shift: Point) -> SplitGeometry {
    SplitGeometry {
        first: shift_rect(geometry.first, shift),
        second: shift_rect(geometry.second, shift),
        divider: shift_rect(geometry.divider, shift),
        divider_hit: shift_rect(geometry.divider_hit, shift),
        inline_origin: geometry.inline_origin
            + if geometry.direction == SplitDirection::Horizontal {
                shift.x
            } else {
                shift.y
            },
        ..*geometry
    }
}

/// 平移滚动几何（视口/边框/滚动条轨道与 thumb；内容尺寸与偏移不变）。
pub(super) fn shift_scroll_geometry(geometry: &ScrollGeometry, shift: Point) -> ScrollGeometry {
    let shift_bar = |bar: Option<ScrollBarGeometry>| {
        bar.map(|bar| ScrollBarGeometry {
            track: shift_scroll_rect(bar.track, shift),
            thumb: shift_scroll_rect(bar.thumb, shift),
            ..bar
        })
    };
    ScrollGeometry {
        border_box: shift_scroll_rect(geometry.border_box, shift),
        viewport: shift_scroll_rect(geometry.viewport, shift),
        vertical_bar: shift_bar(geometry.vertical_bar),
        horizontal_bar: shift_bar(geometry.horizontal_bar),
        ..geometry.clone()
    }
}

/// 平移一个内容内 ScrollArea 帧到窗口坐标（有效可见区域 = 与内容内矩形相交后的本地可见区域平移）。
pub(super) fn shift_scroll_frame(frame: &ScrollAreaFrame, shift: Point) -> ScrollAreaFrame {
    ScrollAreaFrame::new(
        frame.state.clone(),
        shift_scroll_geometry(&frame.geometry, shift),
        frame.visibility,
    )
    .with_visible_rect(shift_scroll_rect(frame.visible_rect, shift))
    .with_box_path(frame.box_path.clone())
    .with_overlay(frame.overlay)
}

/// 内容内滚动条层：宿主已定位（Opening/Open/Closing）时平移到窗口坐标；否则本帧不绘制。
pub(super) fn content_scroll_bars(
    theme: &Theme,
    host: Option<OverlayInfo>,
    bars: &[ScrollBarLayer],
) -> Vec<ScrollBarLayer> {
    let Some(rect) = host
        .filter(|info| {
            matches!(
                info.state,
                OverlayState::Opening | OverlayState::Open | OverlayState::Closing
            )
        })
        .map(|info| info.position.rect)
    else {
        return Vec::new();
    };
    let padding = theme.snapshot().get(tokens::SPACE_4).dp();
    let shift = Point::new(rect.origin.x + padding, rect.origin.y + padding);
    bars.iter()
        .map(|bar| ScrollBarLayer {
            key: bar.key.clone(),
            clip_rect: shift_scroll_rect(bar.clip_rect, shift),
            geometry: shift_scroll_geometry(&bar.geometry, shift),
            presence: bar.presence,
        })
        .collect()
}

#[allow(clippy::too_many_arguments)]
pub(super) fn resolve_scroll_frames<M: Clone + 'static>(
    mounts: &[ScrollMount<M>],
    laid: &LaidOutBox,
    adaptives: &[AdaptiveRecord],
    tree: Option<&OverlayKey>,
    theme: &Theme,
    tokens: &TransitionTokens,
    reduced_motion: ReducedMotion,
    now: Duration,
) -> (Vec<ScrollAreaFrame>, Vec<ScrollBarLayer>) {
    let overlay = ScrollBarOverlaySpec::from_theme(theme);
    let mut frames = Vec::with_capacity(mounts.len());
    let mut bars = Vec::with_capacity(mounts.len());
    for mount in mounts {
        let Some(laid_path) = translate_path_in(&mount.box_path, adaptives, tree) else {
            continue;
        };
        let Some(node) = laid_node_at(laid, &laid_path) else {
            continue;
        };
        let viewport_rect = sanitize_viewport(node.geometry.border_box);
        let clip_rect = sanitize_viewport(node.geometry.effective_clip.unwrap_or(viewport_rect));
        let geometry = geometry_for_state(&mount.state, viewport_rect, &overlay);
        let frame = ScrollAreaFrame::new(mount.state.clone(), geometry.clone(), mount.scrollbar)
            .with_visible_rect(clip_rect)
            .with_box_path(mount.box_path.clone())
            .with_key(&mount.key)
            .with_overlay(tree.is_some());
        let presence = frame.presence(now, tokens, reduced_motion);
        frames.push(frame);
        bars.push(ScrollBarLayer {
            key: mount.key.clone(),
            clip_rect,
            geometry,
            presence,
        });
    }
    (frames, bars)
}

/// 单段身份路径拼接 helper（「父路径 + 子项序号」）。
///
/// 当前运行时的元素身份由 `LowerStep` 的 `access_key` 生成（Child/Content/ItemId）；本函数保留
/// 作为按父路径与子项序号拼接同形字符串的辅助，不再作为身份表入口。
#[allow(dead_code)] // 保留的路径拼接 helper，供测试与外部调用。
pub(crate) fn identity_path(parent: &str, index: usize) -> String {
    if parent.is_empty() {
        format!("/{index}")
    } else {
        format!("{parent}/{index}")
    }
}

impl<S: 'static, M: Clone + 'static> RuntimeCore<S, M> {
    /// 由宿主拆分出的输入建立运行时核心（`initial` 已在开窗前校验并检查可挂载）。
    pub(crate) fn new(parts: ViewHostParts<S, M>) -> Self {
        let theme = parts.theme.clone();
        let clock = Arc::clone(&parts.clock);
        let scroll_tokens = TransitionTokens::from_theme(&theme);
        let overlays = OverlayWiring::new(&theme, Arc::clone(&clock), parts.reduced_motion);
        Self {
            state: Some(parts.state),
            view: parts.view,
            update: parts.update,
            sender: parts.sender,
            current: Some(parts.initial),
            theme,
            clock,
            focus: FocusModel::new(),
            keys: KeyDispatcher::new(),
            pointer: PointerModel::new(),
            reduced_motion: parts.reduced_motion,
            views: 1,
            updates: 0,
            frames: 0,
            mount: MountState::new(),
            scene: None,
            live_texts: Vec::new(),
            image_intrinsics: HashMap::new(),
            image_failures: BTreeSet::new(),
            image_items: Vec::new(),
            live_text_keys: Vec::new(),
            ui_scale: UiScale::ONE,
            viewport_dp: Size::default(),
            semantics: None,
            semantics_dirty: true,
            page_generation: 1,
            window_blurred: false,
            motion_active: false,
            pending_resize: BTreeMap::new(),
            deferred_commands: Vec::new(),
            key_pressed: None,
            scroll: ScrollRuntime::new(),
            scroll_mounts: Vec::new(),
            scroll_frames: Vec::new(),
            scroll_bars: Vec::new(),
            scroll_targets: Vec::new(),
            last_focus_reveal: None,
            scroll_tokens,
            scroll_drag: None,
            overlays,
            overlay_anchors: BTreeMap::new(),
            pointer_shift: false,
            overlay_trigger_focus: BTreeMap::new(),
            toast_focus_targets: Vec::new(),
            toast_hover: None,
            toast_pressed: None,
            toast_layers: BTreeMap::new(),
            overlay_announcements: Vec::new(),
            semantic_announcements: Vec::new(),
            pending_expand: None,
            virtual_typeahead: TypeaheadBuffer::default(),
            open_overlays_snapshot: BTreeSet::new(),
        }
    }

    /// 消息句柄克隆（测试与异步回投用）。
    #[allow(dead_code)] // 运行时接口：测试/适配层读回或诊断消费。
    pub(crate) fn sender(&self) -> MessageSender<M> {
        self.sender.clone()
    }

    /// 当前挂载树的根元素（`step` 之后读回，供适配层布局/绘制）。
    pub(crate) fn current(&self) -> Option<&Element<M>> {
        self.current.as_ref()
    }

    /// 当前应用状态（只读；测试读回）。
    #[allow(dead_code)] // 运行时接口：测试/适配层读回或诊断消费。
    pub(crate) fn state(&self) -> Option<&S> {
        self.state.as_ref()
    }

    /// 取出应用状态（测试会话结束时把状态交还测试线程；之后核心不再使用）。
    #[allow(dead_code)] // 运行时接口：测试/适配层读回或诊断消费。
    pub(crate) fn take_state(&mut self) -> Option<S> {
        self.state.take()
    }

    /// 减少动态效果设置。
    #[allow(dead_code)] // 运行时接口：测试/适配层读回或诊断消费。
    pub(crate) fn reduced_motion(&self) -> ReducedMotion {
        self.reduced_motion
    }

    /// 浮层接线只读访问（测试与几何读回）。
    #[allow(dead_code)]
    pub(crate) fn overlays(&self) -> &OverlayWiring<M> {
        &self.overlays
    }

    /// 浮层接线与焦点模型的联合可变访问（适配层做同步/tick/打开/关闭时用；两个字段互不重叠）。
    pub(crate) fn overlays_and_focus(&mut self) -> (&mut OverlayWiring<M>, &mut FocusModel) {
        (&mut self.overlays, &mut self.focus)
    }

    /// 取出当前根元素（一帧内适配层做浮层内容查找时需要临时移出；结束必须归还）。
    pub(crate) fn take_current(&mut self) -> Option<Element<M>> {
        self.current.take()
    }

    /// 归还当前根元素。
    pub(crate) fn restore_current(&mut self, element: Element<M>) {
        self.current = Some(element);
    }

    /// 最近一次布局记录的浮层锚点（声明键 → 窗口坐标 dp）。
    #[must_use]
    pub(crate) fn overlay_anchors(&self) -> &BTreeMap<OverlayKey, Rect> {
        &self.overlay_anchors
    }

    /// 设置有效 UI 缩放（`ViewRoot` 开窗时按系统 DPI 与应用缩放传入；变更会让语义 bounds 失效）。
    pub(crate) fn set_ui_scale(&mut self, ui_scale: UiScale) {
        if self.ui_scale != ui_scale {
            self.ui_scale = ui_scale;
            self.semantics_dirty = true;
        }
    }

    /// 设置当前视口尺寸（dp；文本根没有布局帧，由适配层提供语义根 Window 的 bounds 来源）。
    pub(crate) fn set_viewport_dp(&mut self, viewport_dp: Size) {
        if self.viewport_dp != viewport_dp {
            self.viewport_dp = viewport_dp;
            self.semantics_dirty = true;
        }
    }

    /// 适配层在浮层打开/焦点提示写入/Toast 焦点目标同步之后调用：立即把焦点/悬停变化对账进状态层，使
    /// 焦点环与状态过渡从本帧时钟开始计时（否则冻结时钟下要等下一帧才启动过渡，环会延迟可见）。
    pub(crate) fn reconcile_after_overlay(&mut self, now: Duration) {
        self.sync_toast_layers(now);
        self.sync_overlay_transitions();
        let _ = self.reconcile_layers();
    }

    /// 尚未被取走的 Toast 公告（live region：polite/assertive 按 tone；不重复播报由模型 Announce 事件保证）。
    #[allow(dead_code)] // 语义树/live region 接线消费。
    pub(crate) fn overlay_announcements(&self) -> &[ToastAnnouncement] {
        &self.overlay_announcements
    }

    /// 取走全部暂存的 Toast 公告（语义树/live region 消费一次）。
    #[allow(dead_code)] // 语义树/live region 接线消费。
    pub(crate) fn take_overlay_announcements(&mut self) -> Vec<ToastAnnouncement> {
        std::mem::take(&mut self.overlay_announcements)
    }

    /// 追加 Toast 公告（适配层每帧把接线 tick 产生的公告转入运行时暂存）。
    pub(crate) fn push_overlay_announcements(&mut self, items: Vec<ToastAnnouncement>) {
        if !items.is_empty() {
            // 公告进入语义树 live region：下一次 refresh_semantics 必须重建（即使布局/焦点未变）。
            self.semantics_dirty = true;
        }
        self.overlay_announcements.extend(items);
    }

    /// 浮层/Toast 的语义可见性与输入资格快照（按宿主有效顺序；供语义树/无障碍桥构建隐藏与 inert 状态：
    /// 被模态遮挡/非语义可见的浮层不可达；后台节点在模态打开时 inert 由宿主判断）。
    #[allow(dead_code)] // 语义树/无障碍桥接线消费。
    pub(crate) fn overlay_visibility(&self) -> Vec<OverlayVisibility> {
        let mut out = Vec::new();
        for key in self.overlays.host().effective_order() {
            if let Some(info) = self.overlays.host().info(&key) {
                out.push(OverlayVisibility {
                    key,
                    parent: info.parent.clone(),
                    modal: info.modal,
                    semantic_visible: info.semantic_visible,
                    can_receive_input: info.can_receive_input,
                    state: info.state,
                });
            }
        }
        out
    }

    /// 焦点模型只读访问（测试与后续焦点环绘制）。
    #[allow(dead_code)] // 运行时接口：测试/适配层读回或诊断消费。
    pub(crate) fn focus_model(&self) -> &FocusModel {
        &self.focus
    }

    /// 指针模型只读访问（测试读回 hover/pressed/捕获状态）。
    #[allow(dead_code)] // 运行时接口：测试/适配层读回或诊断消费。
    pub(crate) fn pointer_model(&self) -> &PointerModel {
        &self.pointer
    }

    /// 视图调用次数（初始挂载算第 1 次；每批消息后 +1）。
    #[allow(dead_code)] // 运行时接口：测试/适配层读回或诊断消费。
    pub(crate) fn views(&self) -> u64 {
        self.views
    }

    /// `update` 调用次数（每条消息一次）。
    #[allow(dead_code)] // 运行时接口：测试/适配层读回或诊断消费。
    pub(crate) fn updates(&self) -> u64 {
        self.updates
    }

    /// `step` 调用次数。
    #[allow(dead_code)] // 运行时接口：测试/适配层读回或诊断消费。
    pub(crate) fn frames(&self) -> u64 {
        self.frames
    }

    /// 进入一帧（由适配层在 `render` 开头调用）：帧内 `send` 不重复唤醒。
    pub(crate) fn begin_frame(&self) {
        self.sender.shared.begin_frame();
    }

    /// 结束一帧并返回是否仍有排队消息（适配层据此 `window.refresh()` 预约下一帧）。
    pub(crate) fn end_frame(&self) -> bool {
        self.sender.shared.end_frame()
    }

    /// 是否有待处理消息（帧调度与唤醒判断；当前测试与后续计时器调度消费）。
    #[allow(dead_code)]
    pub(crate) fn needs_frame(&self) -> bool {
        self.sender.pending() > 0
    }

    /// 本帧按 lowering 顺序收集的 `Text` 叶（适配层据此准备排版测量快照）。
    pub(crate) fn live_texts(&self) -> &[Text] {
        &self.live_texts
    }

    /// 最近一次布局帧的挂载结果（适配层绘制与 `ViewGeometry` 读回）。
    pub(crate) fn frame(&self) -> Option<&FrameScene> {
        self.scene.as_ref()
    }

    /// 当前布局树的克隆（兼容保留；测试扩展 `ViewGeometry` 现使用 `frame_geometry_clone`）。
    #[allow(dead_code)]
    pub(crate) fn frame_laid_clone(&self) -> Option<LaidOutBox> {
        self.scene.as_ref().map(|scene| scene.laid.clone())
    }

    /// 根不是布局节点（Image 独立根）时清掉上一帧的布局场景、文本叶、图像叶与语义挂载记录。
    ///
    /// Image 根不参与 `layout_frame` 的 lowering/交互挂载（与 Text 根一样单独走适配层绘制路径），
    /// 上一帧（例如从 Box 根切换过来时）的 `FrameScene`、文本叶、图像叶与语义记录不能沿用到这一帧。
    pub(crate) fn clear_frame(&mut self) {
        self.scene = None;
        self.motion_active = false;
        self.live_texts.clear();
        self.image_items.clear();
        self.live_text_keys.clear();
        self.mount.semantic_records.clear();
        self.semantics_dirty = true;
        self.mount.icons.clear();
        self.mount.icon_semantic_records.clear();
    }

    /// 当前帧的布局树与元素几何索引克隆（测试扩展 `ViewGeometry` 读回用；同一帧原子快照）。
    pub(crate) fn frame_geometry_clone(&self) -> Option<(LaidOutBox, Vec<GeometryNode>)> {
        self.scene
            .as_ref()
            .map(|scene| (scene.laid.clone(), scene.geometry.clone()))
    }

    /// 每窗口图像阶段报告的来源固有逻辑尺寸（来源 → 逻辑 dp 尺寸）；由适配层在轮询后写入。
    pub(crate) fn set_image_intrinsics(&mut self, intrinsics: HashMap<ImageIntrinsicKey, Size>) {
        self.image_intrinsics = intrinsics;
    }

    /// 每窗口图像阶段报告的 Error 状态图像项（元素身份路径；根图像为 `/`）；由适配层在轮询后写入。
    /// 集合变化时使语义树失效，使失败图像的语义节点带上可读描述「无法加载图片」。
    pub(crate) fn set_image_failures(&mut self, failures: BTreeSet<String>) {
        if self.image_failures != failures {
            self.image_failures = failures;
            self.mark_semantics_dirty();
        }
    }

    /// 最近一次布局帧收集的布局内图像叶（按 lowering 顺序；Adaptive 只含选中方案内的叶）。
    pub(crate) fn image_items(&self) -> &[FrameImageItem<M>] {
        &self.image_items
    }

    /// 下一个截止时间：所有活动状态层过渡运行器 `next_deadline`、滚动区域（滚动条淡出、程序化动画结束、
    /// `on_scroll` 时间窗口）与浮层接线（浮层过渡/Tooltip 延迟/Toast 计时）截止时间的较早者（绝对时刻/注入
    /// 时钟 `Duration` 口径）；没有待办时为 `None`。
    ///
    /// 存在连续动画时（Spinner/不定进度活动指示、状态层权重过渡、浮层过渡、程序化滚动动画）把下一帧压在
    /// `ANIMATION_FRAME_INTERVAL` 内（只预约未来时刻）；纯计时器/等待类截止时间（Toast 超时、Tooltip 延迟、
    /// 滚动条淡出）不触发中间帧，空闲时不返回任何截止时间。
    pub(crate) fn next_deadline(&self, now: Duration) -> Option<Duration> {
        let layers = self
            .mount
            .targets
            .values()
            .filter_map(|entry| entry.layer.next_deadline())
            .chain(
                self.toast_layers
                    .values()
                    .filter_map(StateLayer::next_deadline),
            )
            .min();
        let scroll = self.scroll.next_deadline(
            &self.scroll_frames,
            now,
            &self.scroll_tokens,
            self.reduced_motion,
            None,
        );
        let overlays = self.overlays.next_deadline();
        let layers_scroll = match (layers, scroll) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let raw = match (layers_scroll, overlays) {
            (Some(a), Some(b)) => Some(a.min(b)),
            (a, b) => a.or(b),
        };
        let animating = self.motion_active
            || self
                .mount
                .targets
                .values()
                .any(|entry| !entry.layer.is_idle())
            || self.toast_layers.values().any(|layer| !layer.is_idle())
            || self.overlays.has_running_transitions()
            || self
                .scroll_frames
                .iter()
                .any(|frame| frame.state.is_animating());
        if !animating {
            return raw;
        }
        // 只预约未来时刻：已到/过期的原始截止时间由当前帧或推进时钟的一侧负责，若用它压住动画帧会让活动
        // 指示/过渡停止调度；连续动画在活动期间始终返回 `now + ANIMATION_FRAME_INTERVAL` 或更早的未来截止。
        let frame = now.saturating_add(ANIMATION_FRAME_INTERVAL);
        Some(match raw {
            Some(deadline) if deadline > now => deadline.min(frame),
            _ => frame,
        })
    }

    /// 推进所有状态层的过渡权重到 `now`（静止状态层无操作）。
    pub(crate) fn tick_layers(&mut self, now: Duration) {
        for entry in self.mount.targets.values_mut() {
            entry.layer.tick(now);
        }
        for layer in self.toast_layers.values_mut() {
            layer.tick(now);
        }
    }

    /// 求值阶段：推进过渡、对账状态层、按需重新求值 `Pressable` 内容闭包，并按 lowering 顺序收集文本叶。
    ///
    /// 只调用组件内容闭包，不调用页面 `view`/`update`；公共状态快照或页面代次未变的 `Pressable` 复用
    /// 已缓存的内容子树。
    pub(crate) fn evaluate_live(&mut self, now: Duration) {
        self.tick_layers(now);
        // 没有 ToastHost（宿主卸载）时清掉按钮状态层与指针候选，避免残留过渡继续预约帧。
        if self.overlays.toast_model().is_none() {
            self.toast_layers.clear();
            self.toast_hover = None;
            self.toast_pressed = None;
        }
        self.reconcile_layers();
        self.live_texts.clear();
        self.live_text_keys.clear();
        self.mount.virtual_error = None;
        // 组合框关闭态 Up/Down 的待展开步进：浮层已打开且焦点在列表里时，在求值实现集合之前移动活动项，
        // 让本轮 `eval_walk` 按新活动项实现/布局（下一帧 `sync_virtual_focus` 把焦点落到新活动项）。
        self.apply_pending_expand();
        let viewport_dp = self.viewport_dp;
        let Self {
            current,
            mount,
            theme,
            clock,
            reduced_motion,
            page_generation,
            live_texts,
            live_text_keys,
            ..
        } = self;
        if let Some(current) = current.as_ref() {
            // 1) 基础树：按基础 lowering 顺序收集文本并求值 Pressable 内容闭包（浮层内容跳过）。
            let mut access = Vec::new();
            eval_walk(
                current,
                "",
                &mut access,
                mount,
                theme,
                clock,
                *reduced_motion,
                *page_generation,
                live_texts,
                live_text_keys,
                viewport_dp,
            );
            // 2) 顶层浮层内容（Popup/Modal）：与 layout_frame 的浮层内容 lowering 同一顺序、身份前缀
            //    overlay:<key>，其文本追加在基础树文本之后（布局时按同一顺序切片）。
            for key in overlay_content_keys(current) {
                let Some(content) = crate::overlays_wiring::overlay_content(current, &key) else {
                    continue;
                };
                let prefix = format!("overlay:{}", key.as_str());
                let mut access = Vec::new();
                eval_walk(
                    content,
                    &prefix,
                    &mut access,
                    mount,
                    theme,
                    clock,
                    *reduced_motion,
                    *page_generation,
                    live_texts,
                    live_text_keys,
                    viewport_dp,
                );
            }
        }
    }

    /// 把各目标状态层与焦点/指针模型、父层属性对账（只下发差异事件；返回是否有状态变化）。
    ///
    /// 事件顺序：父层属性 → hover/pressed → 焦点/焦点可见性；窗口失焦期间只下发一次 `WindowBlur`，
    /// 不再补发 hover/焦点事件（逻辑焦点保留在 `FocusModel`，回到窗口后由下一次输入恢复）。
    pub(super) fn reconcile_layers(&mut self) -> bool {
        let focused = self.focus.focused().cloned();
        let focus_visible = self.focus.focus_visible();
        let hovered = self.pointer.hovered().cloned();
        let pressed = self.pointer.pressed().cloned();
        let blurred = self.window_blurred;
        let mut changed = false;
        for entry in self.mount.targets.values_mut() {
            if !entry.active {
                continue;
            }
            let parent = entry.parent;
            for event in [
                InteractionEvent::SetDisabled(parent.disabled),
                InteractionEvent::SetLoading(parent.loading),
                InteractionEvent::SetSelected(parent.selected),
                InteractionEvent::SetInvalid(parent.invalid),
            ] {
                if entry.layer.apply(event).changed {
                    changed = true;
                }
            }
            if blurred {
                if !entry.blurred_applied {
                    if entry.layer.apply(InteractionEvent::WindowBlur).changed {
                        changed = true;
                    }
                    entry.blurred_applied = true;
                }
                continue;
            }
            entry.blurred_applied = false;
            let hovered_now = hovered.as_ref() == Some(&entry.pointer_id);
            let pressed_now = pressed.as_ref() == Some(&entry.pointer_id)
                || self.key_pressed.as_ref() == Some(&entry.focus_id);
            for event in [
                if hovered_now {
                    InteractionEvent::PointerEnter
                } else {
                    InteractionEvent::PointerLeave
                },
                if pressed_now {
                    InteractionEvent::PointerPress
                } else {
                    InteractionEvent::PointerRelease
                },
            ] {
                if entry.layer.apply(event).changed {
                    changed = true;
                }
            }
            let focused_now = focused.as_ref() == Some(&entry.focus_id);
            if focused_now {
                let source = if focus_visible {
                    FocusSource::Keyboard
                } else {
                    FocusSource::Pointer
                };
                if entry
                    .layer
                    .apply(InteractionEvent::FocusGained(source))
                    .changed
                {
                    changed = true;
                }
                if focus_visible && entry.layer.apply(InteractionEvent::KeyInput).changed {
                    changed = true;
                }
            } else if entry.layer.apply(InteractionEvent::FocusLost).changed {
                changed = true;
            }
        }
        changed
    }

    /// 清理本帧尚未入队的 `on_resize` 消息并投递（每帧每个分隔条至多一条，下一帧开头调用）。
    pub(crate) fn flush_outgoing(&mut self) {
        let messages: Vec<M> = std::mem::take(&mut self.pending_resize)
            .into_values()
            .collect();
        for message in messages {
            self.sender.send(message);
        }
    }

    /// 一帧的消息处理：按 FIFO 批处理——每批最多取到本帧剩余预算，逐条 `update`，批结束调用一次
    /// `view` + `validate` + 重建；批内（含 `update` 自投递）新入队的消息进入下一批，同帧继续直到
    /// 预算用尽或队列为空；`view` 校验/可挂载检查失败时返回 `Err`（旧树不再使用，宿主结束）。
    ///
    /// 布局与绘制不在这里做：适配层在一次 `render` 中调用本方法后，对最终 `current()` 只做一次
    /// 布局与绘制（同一帧多批只出一次画面）。
    #[allow(clippy::similar_names)] // `state` 与 `stats` 在同一段批处理里出现，名字接近但语义不同。
    pub(crate) fn step(&mut self, _now: Duration) -> Result<FrameStats, UiError> {
        self.frames += 1;
        let mut stats = FrameStats::default();
        loop {
            let budget = MAX_MESSAGES_PER_FRAME - stats.messages;
            if budget == 0 {
                break;
            }
            let batch = self.sender.shared.take_batch(budget);
            if batch.is_empty() {
                break;
            }
            stats.messages += batch.len();
            for message in batch {
                self.updates += 1;
                let state = self
                    .state
                    .as_mut()
                    .expect("运行时核心的状态在宿主结束前始终存在");
                let sender = self.sender.clone();
                (self.update)(state, message, &sender);
            }
            self.rebuild()?;
            stats.batches += 1;
            stats.rebuilds += 1;
        }
        stats.remaining = self.sender.pending();
        Ok(stats)
    }

    /// 重建一棵视图：`view(&S)` → `validate()` → 可挂载检查 → 替换当前根元素。
    ///
    /// 校验是挂载的事务边界：失败时不替换当前树并把 `Err` 交给宿主（宿主结束并返回错误）；
    /// 旧树的回调不会在新树里继续生效（新树是全新的 `Element`，适配层不缓存旧节点回调）。
    pub(super) fn rebuild(&mut self) -> Result<(), UiError> {
        let element = {
            let state = self
                .state
                .as_ref()
                .expect("运行时核心的状态在宿主结束前始终存在");
            (self.view)(state)
        };
        self.views += 1;
        element.validate()?;
        check_mountable(&element)?;
        self.current = Some(element);
        self.page_generation = self.page_generation.wrapping_add(1);
        self.semantics_dirty = true;
        Ok(())
    }

    /// 键盘事件入口（归一化后的平台无关按键）：经 `KeyDispatcher` 分发到焦点/键盘模型，再消费
    /// `KeyCommand`：`Activate`/`RovingSelect`/`RovingConfirm` 走同一激活入口（`PressableNode::activate`
    /// →消息入队）；文本输入/滚动/浮层关闭/快捷键命令各自消费，未消费的命令记录到未消费命令表（诊断读回）。
    ///
    /// 焦点在分隔条上时，方向键/Home/End 由运行时映射为 `SplitNode::apply_key` 并发送 `on_resize`。
    /// 返回是否需要新的一帧（焦点变化、命令消费、分隔条调整或状态层变化）。
    #[allow(clippy::too_many_lines)]
    // 键盘分发/命令消费（滚动/浮层/键盘与语义 dirty）与 Esc 三层兜底按固定顺序展开，显式顺序是正确性的一部分。
    #[allow(dead_code)] // 平台无关的键盘入口（无环境）；真实窗口走 handle_key_with，测试走本包装。
    pub(crate) fn handle_key(&mut self, event: KeyEvent, now: Duration) -> bool {
        self.handle_key_with(event, now, None)
    }
}
