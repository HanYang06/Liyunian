//! lowering 与语义构造共用的路径、命中、裁剪、文本包装等辅助。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 元素身份路径 → 稳定字符串（根为空路径 `/`；子项 `/0`、内容下降 `/c`）。
pub(super) fn access_key(access: &[LowerStep]) -> String {
    if access.is_empty() {
        return "/".to_owned();
    }
    let mut key = String::new();
    for step in access {
        match step {
            LowerStep::Child(index) => {
                key.push('/');
                key.push_str(&index.to_string());
            }
            LowerStep::Content => key.push_str("/c"),
            LowerStep::ItemId(id) => {
                key.push_str("/@");
                key.push_str(&id.to_string());
            }
        }
    }
    key
}

/// 由元素身份路径找它所属的虚拟列表实现项：返回（列表身份路径, 项稳定 id）。按最长匹配的列表身份前缀，
/// 因此嵌套虚拟列表的内层项优先归内层列表；路径不在任何虚拟列表实现项内时返回 `None`。
pub(super) fn virtual_item_at_key<M: Clone + 'static>(
    kernels: &BTreeMap<String, Box<dyn VirtualListRuntime<M>>>,
    key: &str,
) -> Option<(String, usize)> {
    let mut best: Option<(String, usize)> = None;
    for origin in kernels.keys() {
        let Some(rest) = key.strip_prefix(origin.as_str()) else {
            continue;
        };
        let Some(rest) = rest.strip_prefix("/@") else {
            continue;
        };
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        if digits.is_empty() {
            continue;
        }
        let Ok(id) = digits.parse::<usize>() else {
            continue;
        };
        let after = &rest[digits.len()..];
        if !(after.is_empty() || after.starts_with('/')) {
            continue;
        }
        if best
            .as_ref()
            .is_none_or(|(known, _)| origin.len() > known.len())
        {
            best = Some((origin.clone(), id));
        }
    }
    best
}

/// 把元素身份路径还原成 lowered Box 子项索引路径（忽略 `/c` 内容槽与 `#divider` 后缀），并把虚拟列表项的
/// `/@<id>` 段按 `positions`（列表身份路径 → id → 占位盒 laid 子项下标）还原为占位盒子项下标。
pub(super) fn origin_box_path_with_virtual(
    origin: &str,
    positions: &BTreeMap<String, BTreeMap<usize, usize>>,
) -> Vec<usize> {
    let path = origin.strip_suffix("#divider").unwrap_or(origin);
    let mut out = Vec::new();
    let mut prefix = String::new();
    for segment in path.split('/').filter(|segment| !segment.is_empty()) {
        if let Some(id_text) = segment.strip_prefix('@') {
            if let Ok(id) = id_text.parse::<usize>()
                && let Some(position) = positions.get(&prefix).and_then(|map| map.get(&id))
            {
                out.push(*position);
            }
            prefix.push('/');
            prefix.push_str(segment);
            continue;
        }
        prefix.push('/');
        prefix.push_str(segment);
        if segment == "c" {
            continue;
        }
        if let Ok(index) = segment.parse::<usize>() {
            out.push(index);
        }
    }
    out
}

/// `Pressable` 的稳定焦点 ID。
pub(super) fn pressable_focus_id(key: &str) -> FocusId {
    FocusId::new(format!("focus:{key}"))
}

/// `Pressable` 的稳定指针目标 ID。
pub(super) fn pressable_pointer_id(key: &str) -> PointerTargetId {
    PointerTargetId::new(format!("pointer:{key}"))
}

/// 指针聚焦目标的来源：`Role::ListBox` 作用域内的活动项成员用 `Keyboard` 来源（焦点可见与容器焦点环/
/// 活动轮廓保持，指针悬停与按下不吞掉列表高亮）；其余目标照常 `Pointer`（不显示焦点环）。
pub(super) fn pointer_focus_cause<M: Clone + 'static>(
    mount: &MountState<M>,
    focus_id: &FocusId,
) -> FocusCause {
    let in_listbox = mount
        .targets
        .values()
        .filter(|entry| entry.active && &entry.focus_id == focus_id)
        .any(|entry| {
            entry.scope.as_ref().is_some_and(|scope_id| {
                mount
                    .scopes
                    .values()
                    .any(|scope| &scope.id == scope_id && scope.role == Some(Role::ListBox))
            })
        });
    if in_listbox {
        FocusCause::Keyboard
    } else {
        FocusCause::Pointer
    }
}

/// `FocusScope` 的稳定作用域 ID。
pub(super) fn scope_id_for(key: &str) -> ScopeId {
    ScopeId::new(format!("scope:{key}"))
}

/// 分隔条目标的身份表键（与 `Pressable` 的访问路径键区分）。
pub(super) fn divider_key(split_key: &str) -> String {
    format!("{split_key}#divider")
}

/// 分隔条的稳定焦点 ID。
pub(super) fn divider_focus_id(key: &str) -> FocusId {
    FocusId::new(format!("divider:{key}"))
}

/// 分隔条的稳定指针目标 ID。
pub(super) fn divider_pointer_id(key: &str) -> PointerTargetId {
    PointerTargetId::new(format!("split:{key}"))
}

/// 文本输入的稳定焦点 ID（按缓冲区 owner：同一句柄跨重建/跨 Adaptive 方案保持同一焦点目标；新句柄不继承旧焦点）。
pub(super) fn text_input_focus_id(owner: u64) -> FocusId {
    FocusId::new(format!("input-focus:{owner}"))
}

/// 文本输入的稳定指针目标 ID。
pub(super) fn text_input_pointer_id(key: &str) -> PointerTargetId {
    PointerTargetId::new(format!("input-pointer:{key}"))
}

/// 按角色构造 `Text`（`Text::new` 私有；七个语义构造器是闭集）。
pub(crate) fn text_with_role(role: TextRole, content: &str) -> Text {
    match role {
        TextRole::Heading => Text::heading(content),
        TextRole::Title => Text::title(content),
        TextRole::Body => Text::body(content),
        TextRole::BodyStrong => Text::bodystrong(content),
        TextRole::Label => Text::label(content),
        TextRole::Caption => Text::caption(content),
        TextRole::Code => Text::code(content),
    }
}

/// 文本输入的测量/绘制文本：已提交文本为空且未组字时用占位文字（占位也为空时用单个空格取行高度量）。
pub(super) fn text_input_shown_text(
    state: &crate::text_input::TextInputState,
    placeholder: Option<&str>,
) -> String {
    let display = state.display();
    if !display.text.is_empty() {
        return display.text;
    }
    match placeholder {
        Some(text) if !text.is_empty() => text.to_owned(),
        _ => " ".to_owned(),
    }
}

/// 文本输入叶测量：把当前显示文本交给 `TextLeafFactory` 的 `TextMeasure` 测量（行高/基线/自然宽），
/// 换行策略与 `TextInputGeometry` 一致（单行 NoWrap、多行 Word）；空文本用占位文字或空格保证至少一行高。
pub(super) struct TextInputLeaf {
    pub(super) state: crate::text_input::TextInputState,
    pub(super) role: TextRole,
    pub(super) tone: TextTone,
    pub(super) multiline: bool,
    pub(super) placeholder: Option<String>,
    pub(super) factory: TextLeafFactory,
    /// 最小可见行数（仅多行且设置时非零；0 不约束高度下限）。
    pub(super) min_rows: u8,
    /// 最大可见行数（仅多行且设置时；None 不约束高度上限）。
    pub(super) max_rows: Option<u8>,
    /// 每行高度（dp；由真实主题 `type.<role>` 行高解析，0 表示不约束）。
    pub(super) line_height: f64,
}

impl LeafMeasure for TextInputLeaf {
    fn measure(&self, constraints: Constraints) -> MeasureResult {
        let shown = text_input_shown_text(&self.state, self.placeholder.as_deref());
        let wrap = if self.multiline {
            TextWrap::Word
        } else {
            TextWrap::NoWrap
        };
        let shaped = text_with_role(self.role, &shown).tone(self.tone).wrap(wrap);
        match (self.factory)(shaped) {
            Ok(inner) => {
                let mut measured = inner.measure(constraints);
                // 行数范围（TextAreaHeight）：至少 min_rows 行高（空文本也预留），至多 max_rows 行高
                // （超出部分由内容盒裁剪；外层字段框不随内容增长）。
                if self.line_height > 0.0 {
                    let min_height = f64::from(self.min_rows) * self.line_height;
                    let max_height = self.max_rows.map(|rows| f64::from(rows) * self.line_height);
                    if measured.size.height < min_height {
                        measured.size.height = min_height;
                    }
                    if let Some(max_height) = max_height
                        && measured.size.height > max_height
                    {
                        measured.size.height = max_height;
                    }
                }
                measured
            }
            Err(_) => MeasureResult {
                size: Size::default(),
                baseline: 0.0,
                has_baseline: false,
                intrinsic: IntrinsicSize::default(),
                overflow: Overflow::default(),
            },
        }
    }
}

/// 复用借用的文本输入环境：把 `&mut Option<&mut TextInputEnv>` 临时借成一次调用的 `Option<&mut TextInputEnv>`。
pub(super) fn reborrow_env<'a, 'c>(
    env: &'a mut Option<&mut TextInputEnv<'c>>,
) -> Option<&'a mut TextInputEnv<'c>> {
    env.as_mut().map(|inner| &mut **inner)
}

/// Toast 动作按钮的稳定焦点 ID（追加在窗口焦点顺序末尾；`toast_action_focus_id`/`toast_close_focus_id` 成对）。
pub(super) fn toast_action_focus_id(id: ToastId) -> FocusId {
    FocusId::new(format!("toast-action:{}", id.value()))
}

/// Toast 关闭按钮的稳定焦点 ID。
pub(super) fn toast_close_focus_id(id: ToastId) -> FocusId {
    FocusId::new(format!("toast-close:{}", id.value()))
}

/// 解析 Toast 按钮焦点 ID：返回 (Toast 身份, 是否动作按钮)。
pub(super) fn parse_toast_focus_id(focus_id: &FocusId) -> Option<(ToastId, bool)> {
    let text = focus_id.as_str();
    if let Some(rest) = text.strip_prefix("toast-action:") {
        return rest
            .parse::<u64>()
            .ok()
            .map(|value| (ToastId::new(value), true));
    }
    if let Some(rest) = text.strip_prefix("toast-close:") {
        return rest
            .parse::<u64>()
            .ok()
            .map(|value| (ToastId::new(value), false));
    }
    None
}

/// 解析语义树里的 Toast 按钮节点 id（`window/toast-action-{id}` / `window/toast-close-{id}`）；
/// 返回 (Toast 身份, 是否动作按钮)。
pub(super) fn parse_toast_semantic_node(node: &NodeId) -> Option<(ToastId, bool)> {
    let text = node.as_str();
    if let Some(rest) = text.strip_prefix("window/toast-action-") {
        return rest
            .parse::<u64>()
            .ok()
            .map(|value| (ToastId::new(value), true));
    }
    if let Some(rest) = text.strip_prefix("window/toast-close-") {
        return rest
            .parse::<u64>()
            .ok()
            .map(|value| (ToastId::new(value), false));
    }
    None
}

/// 浮层/Toast 的语义可见性与输入资格快照（供语义树/无障碍桥构建隐藏与 inert 状态）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OverlayVisibility {
    pub(crate) key: OverlayKey,
    pub(crate) parent: Option<OverlayKey>,
    pub(crate) modal: bool,
    pub(crate) semantic_visible: bool,
    pub(crate) can_receive_input: bool,
    pub(crate) state: OverlayState,
}

/// 一条 Toast 动作/关闭按钮的绘制状态（hover/pressed 来自运行时指针跟踪；focused/focus_visible 来自焦点模型）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
#[allow(clippy::struct_excessive_bools)] // hovered/pressed/focused/focus_visible 是独立可同时成立的按钮绘制状态。
pub(crate) struct ToastButtonState {
    pub(crate) hovered: bool,
    pub(crate) pressed: bool,
    pub(crate) focused: bool,
    pub(crate) focus_visible: bool,
    /// 运行时状态层推进后的 hover/pressed 权重（0..=1；hover/pressed 过渡的插值结果，适配层按它着色，
    /// 因而过渡期间不是二值跳变）。
    pub(crate) weights: state_layer::StateWeights,
}

/// 一条 Toast 的动作/关闭按钮绘制状态（无对应按钮为 None）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct ToastPaintState {
    pub(crate) action: Option<ToastButtonState>,
    pub(crate) close: Option<ToastButtonState>,
}

/// 在身份表里取或新建目标条目（新建条目时创建状态层并套用父层属性）。
#[allow(clippy::too_many_arguments)]
pub(super) fn ensure_entry<'a, M: Clone + 'static>(
    mount: &'a mut MountState<M>,
    key: &str,
    access: &[LowerStep],
    kind: TargetKind,
    parent: ParentAttrs,
    theme: &Theme,
    clock: &Arc<dyn Clock + Send + Sync>,
    reduced_motion: ReducedMotion,
) -> &'a mut TargetEntry<M> {
    let order = mount.next_lower_order();
    if !mount.targets.contains_key(key) {
        let (focus_id, pointer_id) = match kind {
            TargetKind::Pressable => (pressable_focus_id(key), pressable_pointer_id(key)),
            TargetKind::SplitDivider => (divider_focus_id(key), divider_pointer_id(key)),
        };
        let entry = TargetEntry {
            key: key.to_owned(),
            access: access.to_vec(),
            kind,
            focus_id,
            pointer_id,
            layer: StateLayer::new(theme, Arc::clone(clock), reduced_motion),
            content: None,
            snapshot: InteractionState::default(),
            generation: 0,
            parent,
            parent_focus: None,
            scope: None,
            split_key: None,
            attrs: SemanticAttrs::default(),
            semantics: None,
            active: false,
            box_path: Vec::new(),
            laid_path: None,
            background: None,
            radius: None,
            focus_radius: None,
            focusable: false,
            role: FocusRole::Other,
            name: String::new(),
            description: None,
            blurred_applied: false,
            tree: None,
            order: 0,
        };
        mount.targets.insert(key.to_owned(), entry);
    }
    let entry = mount.targets.get_mut(key).expect("目标刚刚插入");
    entry.order = order;
    entry.parent = parent;
    // 父层属性立即同步进状态机（禁用会清短暂状态、加载清 pressed）；重复设置不产生变化。
    for event in [
        InteractionEvent::SetDisabled(parent.disabled),
        InteractionEvent::SetLoading(parent.loading),
        InteractionEvent::SetSelected(parent.selected),
        InteractionEvent::SetInvalid(parent.invalid),
    ] {
        let _ = entry.layer.apply(event);
    }
    entry
}

/// 自适应方案存在位：读取 `AdaptiveNode` 的三个方案是否已设置。
pub(super) fn adaptive_present<M: Clone + 'static>(node: &AdaptiveNode<M>) -> [bool; 3] {
    [
        node.has_plan(layout::SizeClass::Compact),
        node.has_plan(layout::SizeClass::Medium),
        node.has_plan(layout::SizeClass::Expanded),
    ]
}

/// 把 lowering 时的 Box 路径（含 Adaptive 方案位）翻译为 laid 路径：
/// `Adaptive` 在 laid 树里只有选中方案一个子项（下标 0），未选方案的目标返回 `None`（不注册/不命中）。
pub(super) fn translate_path(path: &[usize], adaptives: &[AdaptiveRecord]) -> Option<Vec<usize>> {
    translate_path_in(path, adaptives, None)
}

/// 浮层内容 laid 树内的 Adaptive 路径翻译（只匹配 tree == Some(key) 的记录）。
pub(super) fn translate_path_overlay(
    path: &[usize],
    adaptives: &[AdaptiveRecord],
    tree: &OverlayKey,
) -> Option<Vec<usize>> {
    translate_path_in(path, adaptives, Some(tree))
}

/// 按 laid 树过滤的路径翻译：tree 为 None 只见基础树记录，Some(key) 只见该浮层内容树的记录。
pub(super) fn translate_path_in(
    path: &[usize],
    adaptives: &[AdaptiveRecord],
    tree: Option<&OverlayKey>,
) -> Option<Vec<usize>> {
    let mut out = Vec::with_capacity(path.len());
    let mut index = 0_usize;
    while index < path.len() {
        if let Some(record) = adaptives.iter().find(|record| {
            record.tree.as_ref() == tree
                && record.box_path.len() == index
                && path[..index] == record.box_path[..]
        }) {
            let selected = record.selected_position?;
            if path[index] != selected {
                return None;
            }
            out.push(0);
            index += 1;
            continue;
        }
        out.push(path[index]);
        index += 1;
    }
    Some(out)
}

/// 按 laid 子项索引路径取排布后的盒子。
pub(super) fn laid_node_at<'a>(mut node: &'a LaidOutBox, path: &[usize]) -> Option<&'a LaidOutBox> {
    for &index in path {
        node = node.children.get(index)?;
    }
    Some(node)
}

/// 与 `LaidOutBox::hit_test` 同一判定（逆序深入子项、再比自身 `hit_rect`），同时记录命中节点路径。
pub(super) fn hit_path(node: &LaidOutBox, point: Point) -> Option<Vec<usize>> {
    fn walk(node: &LaidOutBox, point: Point, path: &mut Vec<usize>) -> bool {
        for (index, child) in node.children.iter().enumerate().rev() {
            path.push(index);
            if walk(child, point, path) {
                return true;
            }
            path.pop();
        }
        node.geometry.hit_rect.contains(point)
    }
    let mut path = Vec::new();
    if walk(node, point, &mut path) {
        Some(path)
    } else {
        None
    }
}

/// 收集 lowered Box 树里所有带内容（文本叶）的节点路径（先序，与文本收集顺序一致）。
pub(super) fn collect_content_paths(
    node: &GelvBox,
    path: &mut Vec<usize>,
    out: &mut Vec<Vec<usize>>,
) {
    if node.content.is_some() {
        out.push(path.clone());
    }
    for (index, child) in node.children.iter().enumerate() {
        path.push(index);
        collect_content_paths(child, path, out);
        path.pop();
    }
}

/// 浮层声明键（`root` 或 `root/0/1`）→ 元素树身份路径（`/` 或 `/0/1`；与 runtime_semantics 的 origin
/// 编码一致：浮层键已按元素树子项下标构造，嵌套内容子项下标含 Popup=1/Modal=0）。
pub(super) fn overlay_element_path(key: &OverlayKey) -> String {
    let text = key.as_str();
    let rest = text.strip_prefix("root").unwrap_or(text);
    if rest.is_empty() {
        "/".to_owned()
    } else {
        rest.to_owned()
    }
}

/// 矩形与可选裁剪矩形的交集；结果可能为空（由调用方跳过）。
pub(super) fn clip_rect(rect: Rect, clip: Option<Rect>) -> Rect {
    let Some(clip) = clip else {
        return rect;
    };
    let left = rect.origin.x.max(clip.origin.x);
    let top = rect.origin.y.max(clip.origin.y);
    let right = (rect.origin.x + rect.size.width).min(clip.origin.x + clip.size.width);
    let bottom = (rect.origin.y + rect.size.height).min(clip.origin.y + clip.size.height);
    Rect::new(left, top, (right - left).max(0.0), (bottom - top).max(0.0))
}

/// 语义节点可见矩形：`raw` 先按节点有效裁剪、再按视口裁剪；被裁光或非正面积返回 `None`
/// （语义运行时对不写 bounds 的节点仍保留语义节点，只有 hidden/inert 才从语义树排除）。
pub(super) fn semantic_visible_rect(raw: Rect, clip: Option<Rect>, viewport: Size) -> Option<Rect> {
    let clipped = clip_rect(raw, clip);
    let viewport_rect = Rect::new(0.0, 0.0, viewport.width, viewport.height);
    let visible = clip_rect(clipped, Some(viewport_rect));
    (visible.size.width > 0.0 && visible.size.height > 0.0).then_some(visible)
}

/// 浮层声明树路径（`collect_overlay_declarations` 的 `root/...` 编码：每个 `children()` 下标都计入，包括语义包装）
/// → 语义元素身份路径（`runtime::access_key`/语义构建同编码：`SemanticWrapper` 透明、`Pressable`/`FocusScope` 内容 `/c`、
/// `Popup`/`Tooltip` 触发者 `/c` 而内容 `/1`、`Modal` 内容 `/0`、其余容器按子项下标）。运行时浮层记录键用声明键，
/// 语义 origin/隐藏 origin 用语义路径；`overlay_origins` 用本映射对齐两者（否则含字段 `semantic_scope` 包装的
/// `Select` 等浮层的内容 origin 会与语义节点 origin 错位，闭合/遮挡时内容不会被隐藏、几何也取不到）。
pub(super) fn semantic_overlay_paths<M: Clone + 'static>(
    root: &Element<M>,
) -> BTreeMap<String, String> {
    fn content_slot(path: &str) -> String {
        if path == "/" {
            "/c".to_owned()
        } else {
            format!("{path}/c")
        }
    }
    fn child_path(path: &str, index: usize) -> String {
        if path == "/" {
            format!("/{index}")
        } else {
            format!("{path}/{index}")
        }
    }
    fn walk<M: Clone + 'static>(
        element: &Element<M>,
        decl_path: &str,
        sem_path: &str,
        out: &mut BTreeMap<String, String>,
    ) {
        out.insert(decl_path.to_owned(), sem_path.to_owned());
        let kind = element.node().kind();
        for (index, child) in element.node().children().iter().enumerate() {
            let child_decl = format!("{decl_path}/{index}");
            let child_sem = match kind {
                // 语义包装节点透明（不消耗路径段）。
                "semantic" => sem_path.to_owned(),
                // 激活/焦点作用域的内容槽是 `/c`（语义 walk 对 Pressable 原子内容不建节点，但嵌套声明仍映射）。
                "pressable" | "focus_scope" => content_slot(sem_path),
                // Popup/Tooltip 触发者占 `/c` 槽位，Popup 内容为子项 `/1`；Modal 内容为子项 `/0`。
                "popup" | "tooltip" => {
                    if index == 0 {
                        content_slot(sem_path)
                    } else {
                        child_path(sem_path, index)
                    }
                }
                _ => child_path(sem_path, index),
            };
            walk(child, &child_decl, &child_sem, out);
        }
    }
    let mut out = BTreeMap::new();
    walk(root, "root", "/", &mut out);
    out
}

/// 按元素身份路径（`/3/0`…）取元素树节点（根为 `/`）；路径无效返回 None。
pub(super) fn element_at_path<'a, M: Clone + 'static>(
    root: &'a Element<M>,
    path: &str,
) -> Option<&'a Element<M>> {
    let mut element = root;
    for segment in path.split('/').filter(|segment| !segment.is_empty()) {
        let index: usize = segment.parse().ok()?;
        element = element.node().children().get(index)?;
    }
    Some(element)
}

/// 指针在分割轴上的绝对内联坐标（水平取 x、垂直取 y）。
pub(super) fn inline_coord(direction: crate::layout::SplitDirection, point: Point) -> f64 {
    match direction {
        crate::layout::SplitDirection::Horizontal => point.x,
        crate::layout::SplitDirection::Vertical => point.y,
    }
}

/// 分隔条视觉矩形的内联起点（拖动抓取偏移与 apply_drag 的坐标基准）。
pub(super) fn divider_inline_start(direction: crate::layout::SplitDirection, divider: Rect) -> f64 {
    match direction {
        crate::layout::SplitDirection::Horizontal => divider.origin.x,
        crate::layout::SplitDirection::Vertical => divider.origin.y,
    }
}

/// 两点的平方距离（双击判定的距离阈值用）。
pub(super) fn distance_squared(a: Point, b: Point) -> f64 {
    let dx = a.x - b.x;
    let dy = a.y - b.y;
    dx * dx + dy * dy
}

/// 文本叶的换行上界记录槽：`LeafMeasure::measure` 收到的换行宽度（与 `TextMeasure::wrap_width` 同一函数）。
///
/// 外层 `Option` 表示该 Text 叶是否被测量过（未选中 `Adaptive` 方案的文本不被测量）；内层
/// `Option<f64>` 是换行上界（`None` 表示无界/自然宽）。绘制重排复用这里记录的上界，使
/// 「测量用来折行的宽度」与「绘制用来折行的宽度」是同一个数：单行自然宽盒不会因为把盒宽
/// 当作上界而多折一行，窄盒折行、省略号与 `max_lines` 的截断位置也与测量一致。
#[derive(Clone, Copy, Default)]
pub(super) struct TextWrapObservation {
    /// 是否被测量过（未选中 `Adaptive` 方案的文本不被测量）。
    measured: bool,
    /// 换行上界（`None` 表示无界/自然宽）。
    pub(super) max_width: Option<f64>,
}

#[derive(Clone, Default)]
pub(super) struct TextWrapSlot(Arc<Mutex<TextWrapObservation>>);

impl TextWrapSlot {
    /// 记录最近一次测量的换行上界（`layout` 的最后一次测量对应最终排布使用的几何）。
    fn record(&self, width: Option<f64>) {
        if let Ok(mut guard) = self.0.lock() {
            *guard = TextWrapObservation {
                measured: true,
                max_width: width,
            };
        }
    }

    /// 已记录的上界；从未测量过返回 `None`。
    pub(super) fn recorded(&self) -> Option<TextWrapObservation> {
        self.0
            .lock()
            .ok()
            .and_then(|guard| guard.measured.then_some(*guard))
    }
}

/// 包装 `TextLeafFactory`：为每个 Text 叶分配记录槽并包装 `LeafMeasure`，测量时记录换行上界后转发。
/// 槽按调用顺序（= lowering 的文本叶顺序）保存，绘制阶段按同一顺序取回。
pub(super) struct TextWrapRecorder {
    inner: Option<TextLeafFactory>,
    slots: Arc<Mutex<Vec<TextWrapSlot>>>,
}

impl TextWrapRecorder {
    /// 包装给定工厂（`None` 时保持「无文本工厂」语义：含 Text 的 lowering 仍会报可读错误）。
    pub(super) fn new(inner: Option<TextLeafFactory>) -> Self {
        Self {
            inner,
            slots: Arc::new(Mutex::new(Vec::new())),
        }
    }

    /// 生成包装后的工厂；每次调用分配一个新槽并返回包装叶测量。
    pub(super) fn factory(&self) -> Option<TextLeafFactory> {
        let inner = self.inner.clone()?;
        let slots = Arc::clone(&self.slots);
        Some(Arc::new(
            move |text: Text| -> Result<Arc<dyn LeafMeasure>, UiError> {
                let slot = TextWrapSlot::default();
                if let Ok(mut guard) = slots.lock() {
                    guard.push(slot.clone());
                }
                let leaf = inner(text)?;
                Ok(Arc::new(WrapRecordingLeaf { inner: leaf, slot }) as Arc<dyn LeafMeasure>)
            },
        ))
    }

    /// 当前已分配槽的快照（Arcs 共享；布局后读取槽内已记录的换行上界）。
    pub(super) fn snapshot(&self) -> Vec<TextWrapSlot> {
        match self.slots.lock() {
            Ok(guard) => guard.clone(),
            Err(_) => Vec::new(),
        }
    }
}

/// 记录换行上界后把测量转发给真实 `TextMeasure` 的叶测量包装。
pub(super) struct WrapRecordingLeaf {
    inner: Arc<dyn LeafMeasure>,
    slot: TextWrapSlot,
}

impl LeafMeasure for WrapRecordingLeaf {
    fn measure(&self, constraints: Constraints) -> MeasureResult {
        self.slot
            .record(crate::typography::TextMeasure::wrap_width(constraints));
        self.inner.measure(constraints)
    }
}
