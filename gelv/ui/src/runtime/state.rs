//! 运行时状态与帧场景数据类型（目标表、挂载状态、文本输入、浮层与图像记录）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 宿主在开窗之前拆分出的运行时输入（适配层私有入口用；不进入公开 API）。
pub(crate) struct ViewHostParts<S: 'static, M: Clone + 'static> {
    pub(crate) theme: Theme,
    pub(crate) state: S,
    pub(crate) view: ViewFn<S, M>,
    pub(crate) update: UpdateFn<S, M>,
    pub(crate) app_scale: f32,
    pub(crate) reduced_motion: ReducedMotion,
    pub(crate) clock: Arc<dyn Clock + Send + Sync>,
    pub(crate) initial: Element<M>,
    pub(crate) sender: MessageSender<M>,
}

/// 指针按下经浮层接线后的路由结果（适配层据此决定是否继续基础树/目标路由）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum OverlayPointerDown {
    /// 没有浮层意图/遮挡：继续基础树目标命中与 PointerModel。
    Free,
    /// 被浮层外部点击/锚点切换/遮罩策略消费（唯一关闭消息已入队）。
    Consumed,
    /// 指针落在可接收输入的浮层（弹层内容/Toast 表面）上：已处理 Toast 按钮，不路由到基础树。
    Overlay,
    /// 模态遮罩拦截后台：不路由到基础树（后台 inert）。
    Background,
}

/// 一帧内消息批处理的统计（测试读回与调试用；不进入公开 API）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct FrameStats {
    /// 本帧处理的消息总数（≤ [`MAX_MESSAGES_PER_FRAME`]）。
    pub(crate) messages: usize,
    /// 本帧处理的批数（每批结束一次 `view` + 校验 + 重建）。
    pub(crate) batches: usize,
    /// 本帧重建次数（等于批数；初始挂载不算）。
    pub(crate) rebuilds: usize,
    /// 本帧结束时仍在队列里、留到下一帧的消息数。
    pub(crate) remaining: usize,
}

/// 一帧内最多重跑「求值 → lowering → 布局 → 状态层对账」的轮数。
///
/// 新挂载目标第一次对账才发现父层属性/焦点/悬停并改变公共快照时，需要在下一次求值把新快照交给内容闭包；
/// 正常情况两轮收敛，保留 4 轮上限防止内容闭包按状态自激（页面 `view`/`update` 不参与循环）。
pub(crate) const MAX_MOUNT_PASSES: usize = 4;

/// 焦点环描边宽度（dp）：取 `border.2`；环与控件之间的间隔取 `space.1`（2dp），间隔以
/// `color.focus.ringoffset` 填充，使焦点环在相邻表面上仍清晰分离。
pub(super) const FOCUS_RING_WIDTH: Token<Length> = tokens::BORDER_2;

/// 焦点环与控件边界之间的间隔（dp）。
pub(super) const FOCUS_RING_GAP: Token<Length> = tokens::SPACE_1;

/// 双击分隔条复位的最大按下间隔（与 Windows 默认双击时间同量级；注入时钟口径）。
pub(super) const DOUBLE_CLICK_INTERVAL: Duration = Duration::from_millis(500);

/// 双击复位的最大按下位置偏移（dp）。
pub(super) const DOUBLE_CLICK_DISTANCE: f64 = 4.0;

/// 目标类别：可激活的 `Pressable` 或 `SplitPane` 分隔条。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum TargetKind {
    /// `Pressable`：内容闭包求值、激活消息、焦点目标与指针命中。
    Pressable,
    /// `SplitPane` 分隔条：可拖拽/键盘调整/双击复位的指针与焦点目标。
    SplitDivider,
}

/// `Pressable` 节点父层属性的快照（由 `target_state(&resting)` 取得）：状态层只表达短暂状态，
/// 这些持久/父层属性在每次对账时以 `Set*` 事件同步进状态机。
#[allow(clippy::struct_excessive_bools)] // 父层属性就是一组独立布尔/枚举开关，保留具名字段便于逐条对照。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct ParentAttrs {
    pub(super) disabled: bool,
    pub(super) loading: bool,
    pub(super) selected: bool,
    pub(super) invalid: bool,
    pub(super) checked: ToggleState,
    pub(super) expanded: bool,
}

impl ParentAttrs {
    /// 从「静止状态 + 父层属性」的公共快照读取父层属性。
    pub(super) fn from_snapshot(snapshot: &InteractionState) -> Self {
        Self {
            disabled: snapshot.disabled(),
            loading: snapshot.loading(),
            selected: snapshot.selected(),
            invalid: snapshot.invalid(),
            checked: snapshot.checked(),
            expanded: snapshot.expanded(),
        }
    }
}

/// 交互目标在运行时身份表里的条目：稳定 ID、状态层、最近一次求值出的内容与挂载元数据。
pub(super) struct TargetEntry<M: Clone + 'static> {
    pub(super) key: String,
    pub(super) access: Vec<LowerStep>,
    pub(super) kind: TargetKind,
    pub(super) focus_id: FocusId,
    pub(super) pointer_id: PointerTargetId,
    pub(super) layer: StateLayer,
    /// `Pressable` 最近一次求值的内容子树（`Element` 不可 Clone，由本条目拥有）。
    pub(super) content: Option<Element<M>>,
    /// 最近一次求值使用的公共状态快照（与 `evaluate` 输入一致）。
    pub(super) snapshot: InteractionState,
    /// 内容求值时的页面代次（页面重建后必须重新求值）。
    pub(super) generation: u64,
    pub(super) parent: ParentAttrs,
    pub(super) parent_focus: Option<FocusId>,
    pub(super) scope: Option<ScopeId>,
    pub(super) split_key: Option<String>,
    pub(super) attrs: SemanticAttrs,
    pub(super) semantics: Option<InteractiveSemantics>,
    /// 本帧是否已挂载（来自选中的 Adaptive 方案且 lowered 节点在布局树中存在）。
    pub(super) active: bool,
    /// lowering 时记录的 Box 子项索引路径（含 Adaptive 方案位）。
    pub(super) box_path: Vec<usize>,
    /// 经 Adaptive 选择改写后的 laid 路径（仅活动目标有值）。
    pub(super) laid_path: Option<Vec<usize>>,
    /// 内容根 `Box` 的背景 token（状态层叠画表面类型来源）与圆角 token（焦点环回退圆角）。
    pub(super) background: Option<Token<Color>>,
    pub(super) radius: Option<Token<Length>>,
    pub(super) focus_radius: Option<Token<Length>>,
    pub(super) focusable: bool,
    pub(super) role: FocusRole,
    pub(super) name: String,
    pub(super) description: Option<String>,
    /// 已应用过 WindowBlur 的标记（窗口失焦期间不重复下发）。
    pub(super) blurred_applied: bool,
    /// 所属 laid 树：None 为基础树；Some(key) 为该浮层声明的内容 laid 树（身份键前缀 overlay:<key>）。
    pub(super) tree: Option<OverlayKey>,
    /// 本帧 lowering 顺序号（交互目标与文本输入共用计数器；浮层初始焦点按它取内容内首个可聚焦项）。
    pub(super) order: u64,
}

/// `Adaptive` 节点记录：lowered 路径、方案存在位，以及布局后求出的选中方案位置与 laid 路径。
#[derive(Clone, Debug)]
pub(super) struct AdaptiveRecord {
    /// 所属 laid 树（None 基础树；Some(key) 浮层内容树）。
    pub(super) tree: Option<OverlayKey>,
    pub(super) box_path: Vec<usize>,
    /// 元素身份路径（未选方案按其子路径 `origin/{position}` 隐藏语义子树）。
    pub(super) origin: String,
    pub(super) present: [bool; 3],
    pub(super) selected_position: Option<usize>,
    pub(super) laid_path: Option<Vec<usize>>,
}

/// lowering 时收集的 `SplitPane` 候选（布局后再求几何并激活）。
pub(super) struct SplitCandidate {
    pub(super) access: Vec<LowerStep>,
    pub(super) box_path: Vec<usize>,
    /// 元素身份键（基础树 = 访问路径；浮层内容 = `overlay:<key>/` 前缀 + 内容内访问路径）。
    pub(super) split_key: String,
    pub(super) divider_name: String,
    pub(super) draggable: bool,
    pub(super) parent_scope: Option<ScopeId>,
    pub(super) parent_focus: Option<FocusId>,
    /// 所属 laid 树（None 基础树；Some(key) 浮层内容树）。
    pub(super) tree: Option<OverlayKey>,
}

/// 已布局的活动 `SplitPane` 运行记录（分隔条命中优先于窗格内容；拖拽/键盘/复位都基于这份几何）。
#[derive(Clone)]
pub(super) struct SplitRuntime {
    pub(super) key: String,
    pub(super) target_key: String,
    pub(super) access: Vec<LowerStep>,
    pub(super) geometry: SplitGeometry,
    /// 分隔条命中矩形（窗口坐标；浮层内容内由内容局部裁剪矩形按宿主矩形 + 内边距平移）。
    pub(super) divider_hit: Rect,
    /// 分隔条命中矩形的内容 laid 树局部坐标（浮层内容焦点环绘制用；基础树与 `divider_hit` 相同）。
    pub(super) local_divider_hit: Rect,
    pub(super) draggable: bool,
    /// 所属 laid 树（None 基础树；Some(key) 浮层内容树）。
    pub(super) tree: Option<OverlayKey>,
}

/// 进行中的分隔条拖拽：捕获由 `PointerModel` 持有，这里记录抓取偏移与目标身份。
#[derive(Clone)]
pub(super) struct SplitDrag {
    pub(super) split_key: String,
    pub(super) pointer_id: PointerTargetId,
    pub(super) access: Vec<LowerStep>,
    pub(super) grab_offset: f64,
    /// 所属 laid 树（`with_split_in` 按它选内容根；基础树为 None）。
    pub(super) tree: Option<OverlayKey>,
}

/// 焦点作用域条目（`FocusScopeNode` 的挂载描述与模型同步状态）。
pub(super) struct ScopeEntry {
    pub(super) key: String,
    pub(super) id: ScopeId,
    pub(super) parent: Option<ScopeId>,
    pub(super) roving: Option<RovingFocus>,
    pub(super) trap: bool,
    pub(super) focus_ring: Option<Token<Length>>,
    pub(super) role: Option<Role>,
    pub(super) name: Option<String>,
    pub(super) description: Option<String>,
    pub(super) attrs: SemanticAttrs,
    pub(super) semantics: ScopeSemantics,
    pub(super) box_path: Vec<usize>,
    pub(super) active: bool,
    /// 该 trap 作用域是否已通过 `open_scope` 打开（新挂载 → 打开；消失 → 关闭归还）。
    pub(super) trap_open: bool,
    /// 所属 laid 树（None 基础树；Some(key) 浮层内容树）。
    pub(super) tree: Option<OverlayKey>,
}

/// 语义挂载记录类别：构建语义树（与后续文本输入/图像/浮层接线）所需的全部语义来源描述。
#[allow(dead_code)]
// 语义记录字段供测试与后续图像/浮层/文本输入接线读回；当前由几何映射消费 rect/key。
#[derive(Clone, Debug)]
pub(crate) enum SemanticRecordKind {
    /// `Pressable` 节点的语义描述（动作/状态/焦点角色）。
    Pressable(InteractiveSemantics),
    /// `FocusScope` 组的语义描述。
    Scope(ScopeSemantics),
    /// 仅带语义附着的元素（无交互角色）。
    Attrs,
    /// 分隔条（名称来自 `AccessibleName`）。
    Divider(String),
    /// `Text` 静态节点：`Heading` 或 `Text`，名称是文本内容（空/仅空白文本不记录）。
    Text {
        /// 语义角色（`Role::Heading` 或 `Role::Text`）。
        role: Role,
        /// 文本内容（可访问名称）。
        name: String,
    },
    /// `Image` 节点（根或布局叶）：`alt` 与装饰性声明（语义树据此决定是否建 `Role::Image` 节点）。
    Image {
        /// 信息性 alt（非空）；装饰性或无 alt 时为 `None`。
        name: Option<String>,
        /// 是否声明为装饰性（对辅助技术隐藏）。
        decorative: bool,
    },
    /// 文本输入（role/value/选区/只读/禁用/无效/SetValue 可用性；由 `text_input_runtime::semantics` 生成）。
    TextInput(TextInputSemantics),
}

/// 语义挂载记录（身份路径、类别与合并后的附着属性）。
#[allow(dead_code)] // 见 `SemanticRecordKind`。
#[derive(Clone, Debug)]
pub(crate) struct SemanticRecord {
    pub(crate) key: String,
    pub(crate) kind: SemanticRecordKind,
    pub(crate) attrs: SemanticAttrs,
    pub(crate) box_path: Vec<usize>,
    pub(crate) laid_path: Option<Vec<usize>>,
    /// 最终布局几何（dp，border box 已按有效裁剪与视口裁掉；被裁光/未布局为 `None`）。供 bounds 物理像素映射。
    pub(crate) rect: Option<Rect>,
}

/// 状态层叠画的颜色与几何（dp）：只画在目标内容根表面之后、文本之前。
#[derive(Clone, Copy, Debug)]
pub(crate) struct StateOverlay {
    pub(crate) rect: Rect,
    pub(crate) radius_dp: f64,
    pub(crate) color: Srgb,
}

/// 运行时驱动的活动指示动画种类：由 `Box`/`Frame` 的 `Activity` 声明决定。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MotionPaintKind {
    /// Spinner：盒内接圆上旋转的强调弧（静态轨道环/中心点由组件盒子绘制）。
    Spinner,
    /// Progress 不定进度：盒为轨道矩形，重绘轨道底色并滑动一段强调色（覆盖静态分段）。
    Indeterminate,
}

/// 活动指示的绘制项（dp）：布局后由运行时从 laid 树收集（基础树为窗口坐标，浮层内容为内容局部坐标），
/// 相位由注入时钟与 `ProgressLoop` token 计算；减少动态效果下相位固定为 0 的静态表达且不请求帧。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MotionPaintItem {
    pub(crate) kind: MotionPaintKind,
    /// 所在盒子的 border box（dp）。
    pub(crate) rect: Rect,
    /// 有效裁剪（dp；祖先裁剪 ∩ 自身 clip）；绘制被限制在该矩形内。
    pub(crate) clip: Option<Rect>,
    /// 盒子夹取后的圆角（dp；不定进度轨道用）。
    pub(crate) radius_dp: f64,
    /// 边框线宽（dp；Spinner 弧宽取它）。
    pub(crate) border_dp: f64,
    /// 轨道底色（不定进度重绘轨道时用；取盒子背景色）。
    pub(crate) track: Option<Srgb>,
    /// 强调色（Spinner 弧 / 不定进度段）。
    pub(crate) color: Srgb,
    /// 0..=1 的循环相位（减少动态效果下为 0）。
    pub(crate) phase: f64,
}

/// 窗口级焦点环（在基础树与文本之后、所有裁剪之外绘制）：矩形为控件 border box（dp）。
#[derive(Clone, Copy, Debug)]
pub(crate) struct FocusRingPaint {
    pub(crate) rect: Rect,
    pub(crate) radius_dp: f64,
    pub(crate) color: Srgb,
    pub(crate) width_dp: f64,
    pub(crate) gap_dp: f64,
}

/// 测试扩展 `ViewGeometry` 读回的元素几何条目（crate 内）：元素身份路径、类别与当前帧 laid 路径。
///
/// `path` 采用运行时身份路径（根 `/`；布局/Box 子项 `/0`、`/0/1`；`Pressable`/`FocusScope` 内容下降
/// `/c`；`SplitPane` 的合成视觉分隔条为 `<split-key>#divider`，与运行时身份表中分隔条的键一致）。
/// `laid_path` 是经 Adaptive 选中方案改写后的 laid 子树索引路径；捕获层用它取 `LaidOutBox` 的最终几何。
#[derive(Clone, Debug)]
pub(crate) struct GeometryNode {
    pub(crate) path: String,
    pub(crate) kind: GeometryNodeKind,
    pub(crate) laid_path: Vec<usize>,
}

/// `ViewGeometry` 读回的节点类别（捕获层映射到公开 `testing::ViewNodeKind`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum GeometryNodeKind {
    /// Box 与布局/交互原语（语义包装透明，归入被包装元素）。
    Box,
    /// `Text` 原语叶（排版测量出的盒、基线与裁剪）。
    Text,
    /// `SplitPane` 的合成视觉分隔条（非元素子项）。
    Divider,
    /// `ImageView` 图像叶（lowering 后的图像盒；`ViewNodeKind::Image`）。
    Image,
    /// `IconGlyph` 图标字形节点（lowering 后的图标盒；`ViewNodeKind::Icon`）。
    Icon,
    /// `ScrollArea` 滚动区域占位盒（`ViewNodeKind::Scroll`；内容子树按 laid 子项 0 继续）。
    Scroll,
}

/// 一个低层图标元素的绘制项（platform 无关）：图标、最终布局盒（dp）、解析后的 tone 颜色与有效裁剪。
#[derive(Clone, Debug)]
pub(crate) struct IconPaintItem {
    /// 元素身份路径键（基础树元素路径或浮层内容叶的 overlay:<key>/... 前缀键；绘制不消费，几何读回用）。
    pub(crate) key: String,
    /// 图标标识（闭集）。
    pub(crate) icon: Icon,
    /// 图标槽布局盒（dp；即 `IconGlyph` 占位盒的最终 border box，布局后取）。
    pub(crate) rect: Rect,
    /// 从主题 `TextTone` → `color.text.*` 解析出的 sRGB（与文字同一口径）。
    pub(crate) color: Srgb,
    /// 祖先裁剪（dp）；绘制时按此矩形裁剪（`None` 不裁剪）。
    pub(crate) clip: Option<Rect>,
}

/// 信息性图标（`accessible_name` 设置）的语义记录：角色固定 `Role::Image`、名称来自可访问名称。
/// 与 `SemanticRecord` 分列表保存，避免与语义树构建（runtime-uia）正在写的主记录结构交叉；
/// 语义树构建器应把每条记录作为不可聚焦、无动作的 Image 节点（名称、附着属性、相对 id/路径）并入语义树。
#[allow(dead_code)] // 语义树构建消费。
#[derive(Clone, Debug)]
pub(crate) struct IconSemanticRecord {
    /// 元素身份路径键（与 `access_key` 同规则；语义相对 id/作用域前缀由构建器处理）。
    pub(crate) key: String,
    /// 语义角色：固定 `Role::Image`。
    pub(crate) role: Role,
    /// 可访问名称（`IconGlyph::accessible_name`；不从图标登记名推断）。
    pub(crate) name: String,
    /// 合并后的语义附着属性（外层 `Element::semantic_id`/关系等）。
    pub(crate) attrs: SemanticAttrs,
    /// lowering 的 Box 子项路径。
    pub(crate) box_path: Vec<usize>,
    /// 布局后的 laid 路径（供构建器按最终几何建节点）。
    pub(crate) laid_path: Option<Vec<usize>>,
    /// 图标槽最终 border box（dp；语义 bounds 的几何来源）。
    pub(crate) rect: Rect,
}

/// 每帧 lowering 捕获的低层图标元素记录（布局前；布局后解析为绘制项与语义记录）。
#[derive(Clone, Debug)]
pub(super) struct IconRecord {
    pub(super) key: String,
    pub(super) icon: Icon,
    pub(super) tone: TextTone,
    pub(super) decorative: bool,
    pub(super) name: Option<String>,
    pub(super) attrs: SemanticAttrs,
    pub(super) box_path: Vec<usize>,
}

/// 文本输入 lowering 收集记录（每帧收集；布局后按 Adaptive 选择过滤为活动节点）。
pub(super) struct InputSighting<M: Clone + 'static> {
    pub(super) key: String,
    pub(super) box_path: Vec<usize>,
    pub(super) parent_focus: Option<FocusId>,
    pub(super) scope: Option<ScopeId>,
    pub(super) sighting: TextInputSighting<M>,
    /// lowering 顺序号（与 Pressable 目标共用；浮层初始焦点按它取首个可聚焦项）。
    pub(super) order: u64,
}

/// 本帧活动的文本输入：稳定 id、布局几何与裁剪（供命中、焦点、场景与事件路由）。
#[derive(Clone)]
pub(super) struct ActiveTextInput {
    pub(super) key: String,
    pub(super) box_path: Vec<usize>,
    pub(super) laid_path: Vec<usize>,
    pub(super) owner: u64,
    pub(super) focus_id: FocusId,
    pub(super) pointer_id: PointerTargetId,
    pub(super) disabled: bool,
    pub(super) parent_focus: Option<FocusId>,
    pub(super) scope: Option<ScopeId>,
    /// 所属 laid 树：None 基础树；Some(key) 浮层内容 laid 树（此时 origin/clip 是内容 laid 树局部坐标，
    /// 窗口坐标在查询时按宿主矩形 + 表面内边距换算）。
    pub(super) tree: Option<OverlayKey>,
    /// lowering 顺序号（与 Pressable 目标共用；浮层初始焦点按它取首个可聚焦项）。
    pub(super) order: u64,
    pub(super) origin: Point,
    pub(super) content_width: f64,
    /// 输入自身的最终内容盒（窗口坐标，已投影布局；不含祖先裁剪）：焦点滚入按它判断光标是否被输入自身裁剪。
    pub(super) content: Rect,
    pub(super) clip: Rect,
}

/// 一帧的文本输入场景项（dp；适配层按它排版文本并叠画光标/选区/组字下划线）。
#[derive(Clone)]
#[allow(clippy::struct_excessive_bools)] // focused/disabled/multiline 是独立可同时成立的场景属性。
pub(crate) struct TextInputPlacement {
    /// 内容区原点（窗口 dp）。
    pub(crate) origin: Point,
    /// 内容区宽度（dp；文本换行与几何的可用宽度）。
    pub(crate) content_width: f64,
    /// 文本/叠加层的裁剪矩形（内容区 ∩ 有效裁剪，窗口 dp）。
    pub(crate) clip: Rect,
    /// 文本排版角色。
    pub(crate) role: TextRole,
    /// 文本语义 tone（占位符改用禁用色 tone，由适配层决定）。
    pub(crate) tone: TextTone,
    /// 是否多行（换行策略与段落保留）。
    pub(crate) multiline: bool,
    /// 占位文字。
    pub(crate) placeholder: Option<String>,
    /// 显示快照（含 preedit 替换、显示光标与显示选区）。
    pub(crate) display: TextInputDisplay,
    /// 已提交文本是否为空（与 `display` 共同决定占位符是否显示）。
    pub(crate) committed_empty: bool,
    /// 当前是否聚焦（光标可见性来源）。
    pub(crate) focused: bool,
    /// 是否禁用（禁用不画光标、不接事件）。
    pub(crate) disabled: bool,
}

/// 当前聚焦文本输入的实时快照（IME 适配层查询与候选框定位用；显示文本含 preedit）。
pub(crate) struct FocusedTextInput {
    /// 显示快照。
    pub(crate) display: TextInputDisplay,
    /// 已提交文本的选区（组字时以显示光标折叠表示）。
    pub(crate) selection: crate::text_input::Selection,
    /// 只读（IME 不接受组字）。
    pub(crate) read_only: bool,
    /// 禁用。
    pub(crate) disabled: bool,
    /// 是否多行。
    pub(crate) multiline: bool,
    /// 排版角色。
    pub(crate) role: TextRole,
    /// 语义 tone。
    pub(crate) tone: TextTone,
    /// 内容区原点（窗口 dp）。
    pub(crate) origin: Point,
    /// 内容区宽度（dp）。
    pub(crate) content_width: f64,
}

/// 浮层内容里的一条文本输入解析结果（布局后、resolve_text_inputs 前）：sighting、相对内容 laid 树的路径
/// 与内容局部几何（origin/clip 相对内容原点）。
pub(super) struct OverlayInputRecord<M: Clone + 'static> {
    pub(super) record: InputSighting<M>,
    pub(super) laid_path: Vec<usize>,
    pub(super) origin: Point,
    pub(super) content_width: f64,
    /// 内容局部的内容盒（输入自身最终盒的高度供焦点滚入判定；浮层内容输入不参与基础树滚入）。
    pub(super) content: Rect,
    pub(super) clip: Rect,
}

/// 浮层内容里的一条图像叶（内容 laid 树局部坐标）：身份键带 overlay 前缀；适配层/运行时按宿主浮层
/// 矩形 + 表面内边距换算成窗口坐标后交给 ImageStage 解码/绘制。
pub(super) struct OverlayContentImage<M: Clone + 'static> {
    pub(super) key: String,
    pub(super) node: ImageNode<M>,
    pub(super) rect: Rect,
    pub(super) clip: Option<Rect>,
}

/// 浮层内容布局结果：内容构建中间项、总尺寸（含表面内边距）、嵌套浮层的局部锚点（声明键 → (父浮层键,
/// 父浮层内容局部坐标矩形)）与内容内信息性图标语义记录（几何为内容局部坐标）。
pub(super) struct OverlayContentLayout<M: Clone + 'static> {
    pub(super) builds: Vec<OverlayContentBuild<M>>,
    pub(super) sizes: BTreeMap<OverlayKey, Size>,
    pub(super) nested_anchors: BTreeMap<OverlayKey, (OverlayKey, Rect)>,
    pub(super) icon_semantics: Vec<IconSemanticRecord>,
    /// 浮层内容里的虚拟列表布局后是否需要再跑一轮「求值 → 布局」（视口/高度/待修正请求变化）。
    pub(super) virtual_reeval: bool,
}

/// 浮层内容布局中间结果（目标已解析；状态层/焦点环在 reconcile_layers 之后按最新权重构建）。
pub(super) struct OverlayContentBuild<M: Clone + 'static> {
    pub(super) key: OverlayKey,
    pub(super) laid: LaidOutBox,
    pub(super) targets: Vec<String>,
    pub(super) text_items: Vec<TextSceneItem>,
    pub(super) hit_targets: HashMap<Vec<usize>, PointerTargetId>,
    pub(super) inner_size: Size,
    /// 内容里的图像叶（内容局部坐标；宿主位置已知时另生成窗口坐标的 Stage 项）。
    pub(super) images: Vec<OverlayContentImage<M>>,
    /// 内容里解析好的图标绘制项（内容局部坐标）。
    pub(super) icons: Vec<IconPaintItem>,
    /// 内容里解析好的文本输入（resolve_text_inputs 消费后成为活动挂载）。
    pub(super) inputs: Vec<OverlayInputRecord<M>>,
    /// 内容元素几何（身份路径 → 内容局部 border box）。
    pub(super) geometry: Vec<(String, Rect)>,
    /// 内容里 ScrollArea 的本地帧/滚动条（内容 laid 树局部坐标）与对应挂载（布局帧按宿主已定位时换算
    /// 为窗口坐标并入全局滚动帧/挂载表；未定位时本帧不挂载）。
    pub(super) scroll_frames: Vec<ScrollAreaFrame>,
    pub(super) scroll_bars_local: Vec<ScrollBarLayer>,
    pub(super) scroll_mounts: Vec<ScrollMount<M>>,
    /// 内容内 SplitPane 的运行记录（几何已按宿主矩形 + 内边距平移为窗口坐标；`local_divider_hit` 为内容
    /// 局部命中矩形供焦点环绘制）。
    pub(super) splits: Vec<SplitRuntime>,
}

/// 单个浮层内容（Popup/Modal）的 laid 场景：内容树原点为内容原点 (0,0)，绘制时按浮层内矩形平移。
#[derive(Clone)]
pub(crate) struct OverlayContentScene {
    pub(crate) laid: LaidOutBox,
    pub(crate) overlays: Vec<StateOverlay>,
    pub(crate) focus_ring: Option<FocusRingPaint>,
    pub(crate) text_items: Vec<TextSceneItem>,
    /// 内容 laid 路径 → 交互目标（该浮层内容树里活动的 Pressable 与文本输入）。
    pub(crate) hit_targets: HashMap<Vec<usize>, PointerTargetId>,
    /// 内容里的图标绘制项（内容 laid 树局部坐标，随内容内边距平移后绘制）。
    pub(crate) icons: Vec<IconPaintItem>,
    /// 内容内图像叶的身份键（ImageStage 按精确键集合在浮层层序里绘制；盒/裁剪由 Stage 持有）。
    pub(crate) image_keys: Vec<String>,
    /// 内容里的文本输入场景项（origin/clip 为内容 laid 树局部坐标；适配层按浮层内矩形平移）。
    pub(crate) text_inputs: Vec<TextInputPlacement>,
    /// 内容元素几何读回（元素树身份路径 → 内容 laid 树局部 border box；适配层捕获时按宿主矩形 +
    /// 表面内边距换算为窗口坐标并入 ViewGeometry::overlays，供 gallery/验收读取内容内元素几何）。
    pub(crate) geometry: Vec<(String, Rect)>,
    /// 内容内 ScrollArea 的滚动条绘制层（窗口坐标；宿主已定位时在内容层序里绘制）。
    pub(crate) scroll_bars: Vec<ScrollBarLayer>,
    /// 内容内的活动指示绘制项（内容 laid 树局部坐标；随内容内边距平移后绘制）。
    pub(crate) motion_items: Vec<MotionPaintItem>,
    /// 内容尺寸（不含表面内边距；适配层可用于内层绘制区域校验/测试读回）。
    #[allow(dead_code)]
    pub(crate) inner_size: Size,
}

/// 一帧的挂载结果：布局树、状态层/焦点环叠画、文本项与命中映射（platform 无关，适配层只读它绘制）。
pub(crate) struct FrameScene {
    pub(crate) laid: LaidOutBox,
    pub(crate) overlays: Vec<StateOverlay>,
    pub(crate) focus_ring: Option<FocusRingPaint>,
    /// 低层图标元素绘制项（在基础场景与状态层之后、文本之前绘制；尊重祖先裁剪）。
    pub(crate) icon_items: Vec<IconPaintItem>,
    /// 活动指示绘制项（基础场景窗口坐标；在状态层之后、图标与文本之前绘制；尊重有效裁剪）。
    pub(crate) motion_items: Vec<MotionPaintItem>,
    pub(crate) text_items: Vec<TextSceneItem>,
    /// 按元素身份路径排列的几何索引（`ViewGeometry` 读回；只含当前帧挂载/选中的节点）。
    pub(crate) geometry: Vec<GeometryNode>,
    /// 本帧活动的文本输入（按 lowering 顺序；文本排版与光标/选区叠加由适配层绘制）。
    pub(crate) text_inputs: Vec<TextInputPlacement>,
    /// laid 路径 → 交互目标（只含活动的 `Pressable`；分隔条按 `divider_hit` 优先命中）。
    pub(super) hit_targets: HashMap<Vec<usize>, PointerTargetId>,
    pub(super) splits: Vec<SplitRuntime>,
    /// 滚动条 overlay 绘制数据（预序：外层在前、内层在后；适配层追加在文本项之后绘制）。
    pub(crate) scroll_bars: Vec<ScrollBarLayer>,
    /// 浮层内容 laid 场景（按声明键；运行时在同一挂载管线里 lowering/布局，适配层据此绘制与命中）。
    pub(crate) overlay_contents: BTreeMap<OverlayKey, OverlayContentScene>,
    /// 浮层内容总尺寸（内容 + 表面内边距；position_for 的测定尺寸）。
    pub(crate) overlay_content_sizes: BTreeMap<OverlayKey, Size>,
    /// 嵌套在浮层内容里的浮层触发者局部锚点：嵌套声明键 → (父浮层键, 父内容局部坐标矩形)。
    /// 适配层按父浮层在宿主里的窗口矩形 + 表面内边距把它换算成窗口坐标后并入 sync_declarations 的锚点表。
    pub(crate) overlay_nested_anchors: BTreeMap<OverlayKey, (OverlayKey, Rect)>,
}

/// 布局内图像叶的每帧场景项：身份路径、节点快照（来源/适合/圆角/回调/alt/装饰）与布局确定的盒子。
///
/// 由 `layout_frame` 在 lowering → 布局后按最终 laid 路径收集（Adaptive 只保留选中方案内的图像叶），
/// 适配层据此用每窗口 `ImageStage` 对账、轮询并绘制；图像不参与命中/焦点/状态层（不可聚焦、
/// 不接收指针），但作为 `SemanticRecordKind::Image` 进入 `semantic_records`（alt/装饰性供
/// 语义树构建消费：信息性 → `Role::Image` + alt 名称，装饰性隐藏）。
#[derive(Clone)]
pub(crate) struct FrameImageItem<M: Clone + 'static> {
    /// 元素身份路径（`access_key`，如 `/0/c`）。
    pub(crate) key: String,
    /// 节点快照（含 on_load/on_error 回调消息、alt 与 decorative）。
    pub(crate) node: ImageNode<M>,
    /// 布局确定的 border box（dp）。
    pub(crate) border_box: Rect,
    /// 祖先/自身有效裁剪（dp）；None 不裁剪。
    pub(crate) clip: Option<Rect>,
}

/// lowering 收集的一条图像叶记录（布局前）：身份路径、节点快照与 lowered Box 路径。
pub(super) struct ImageLeafRecord<M: Clone + 'static> {
    pub(super) key: String,
    pub(super) node: ImageNode<M>,
    pub(super) box_path: Vec<usize>,
}

/// 交互挂载的持久状态（跨帧/跨重建按身份保留）：目标状态层、作用域、Adaptive/Split 记录与语义记录。
pub(super) struct MountState<M: Clone + 'static> {
    pub(super) targets: BTreeMap<String, TargetEntry<M>>,
    pub(super) scopes: BTreeMap<String, ScopeEntry>,
    pub(super) adaptives: Vec<AdaptiveRecord>,
    pub(super) split_candidates: Vec<SplitCandidate>,
    /// 本轮 lowering 收集的图像叶记录（布局后翻译为 `FrameImageItem`）。
    pub(super) images: Vec<ImageLeafRecord<M>>,
    pub(super) seen_targets: Vec<String>,
    pub(super) seen_scopes: Vec<String>,
    /// 每帧 lowering 重新收集的「身份路径 → 合并语义属性」。
    pub(super) semantics: BTreeMap<String, SemanticAttrs>,
    /// 每帧 lowering 重新收集的「身份路径 → lowered Box 路径」（语义附着容器几何）。
    pub(super) semantic_paths: BTreeMap<String, Vec<usize>>,
    /// 上帧挂载后导出的语义记录（供语义树构建与单元测试读回）。
    pub(super) semantic_records: Vec<SemanticRecord>,
    /// 本帧 lowering 捕获的低层图标元素（每轮 begin_pass 清空，布局后解析为绘制项）。
    pub(super) icons: Vec<IconRecord>,
    /// 信息性图标语义记录（独立于 `semantic_records`；装饰性图标不在此列）。
    pub(super) icon_semantic_records: Vec<IconSemanticRecord>,
    /// 布局/挂载诊断（例如 SplitPane 最小和溢出）；出现时同样以 `UiError` 结束宿主，不静默。
    pub(super) diagnostics: Vec<String>,
    pub(super) split_drag: Option<SplitDrag>,
    pub(super) last_divider_press: Option<(String, Duration, Point)>,
    /// 本轮 lowering 收集的滚动挂载元数据（预序；布局后由运行时取走并解析成帧/滚动条数据）。
    pub(super) scroll_mounts: Vec<ScrollMount<M>>,
    /// 文本输入运行时（句柄绑定、owner、控制器与焦点标记；跨帧/跨重建保留）。
    pub(super) text_inputs: TextInputRuntime<M>,
    /// 每帧 lowering 收集的文本输入 sightings（布局后解析为活动节点）。
    pub(super) input_sightings: Vec<InputSighting<M>>,
    /// 本轮 lowering 的交互顺序计数器（Pressable 目标与 TextInput 共用；begin_pass 归零）。
    lower_order: u64,
    /// 本帧活动的文本输入（已解析 laid 路径/几何；命中/焦点/场景/事件路由共用）。
    pub(super) text_input_places: Vec<ActiveTextInput>,
    /// 已注册到焦点模型的文本输入焦点目标（卸载时移除）。
    pub(super) text_input_focus_ids: Vec<FocusId>,
    /// 每个文本输入 owner 的当前内容宽度（事件处理时构造几何宿主用）。
    pub(super) text_input_widths: BTreeMap<u64, f64>,
    /// 多行文本输入的内部纵向滚动句柄（按 owner；内容超过可见行上限/固定行数时承载内部滚动）。
    pub(super) text_input_scroll: BTreeMap<u64, ScrollState>,
    /// 多行文本输入内部滚动自然内容高度缓存：owner → (显示文本, 内容宽度, 自然高度 dp, 上次观察到的
    /// 光标偏移, 上一次是否聚焦)。光标偏移与聚焦状态单独记录是为了让纯光标移动（Ctrl+End、方向键、
    /// 点击定位等文本/宽度不变的情况）与聚焦进入（焦点落到末尾等已隐藏光标）也触发内部滚入。
    pub(super) text_input_metrics: BTreeMap<u64, (String, f64, f64, usize, bool)>,
    /// 正在拖拽选区的文本输入 owner（按下时设置；释放/取消清除）。
    pub(super) text_input_drag: Option<u64>,
    /// 虚拟列表内核表（按列表身份路径键控；跨帧保留活动/选中 key 与稳定 id 映射，帧内由 evaluate_live 求值、
    /// lowering/几何/语义/定位复用节点上的实现项缓存）。
    pub(super) virtual_lists: BTreeMap<String, Box<dyn VirtualListRuntime<M>>>,
    /// 虚拟列表身份路径 →（逻辑项稳定 id → 占位盒 laid 子项下标）：语义记录把 `/@id` 还原为 Box 路径用。
    pub(super) virtual_positions: BTreeMap<String, BTreeMap<usize, usize>>,
    /// 本轮 lowering 见到的虚拟列表身份路径（清理已卸载内核）。
    pub(super) seen_virtual: Vec<String>,
    /// evaluate_live 求值虚拟列表时的运行时诊断（例如重复 key），由下一轮 layout_frame 以 `UiError` 结束宿主。
    pub(super) virtual_error: Option<String>,
}

impl<M: Clone + 'static> MountState<M> {
    /// 新建空挂载状态。
    pub(super) fn new() -> Self {
        Self {
            targets: BTreeMap::new(),
            scopes: BTreeMap::new(),
            adaptives: Vec::new(),
            split_candidates: Vec::new(),
            images: Vec::new(),
            seen_targets: Vec::new(),
            seen_scopes: Vec::new(),
            semantics: BTreeMap::new(),
            semantic_paths: BTreeMap::new(),
            semantic_records: Vec::new(),
            icons: Vec::new(),
            icon_semantic_records: Vec::new(),
            diagnostics: Vec::new(),
            split_drag: None,
            last_divider_press: None,
            scroll_mounts: Vec::new(),
            text_inputs: TextInputRuntime::new(),
            input_sightings: Vec::new(),
            lower_order: 0,
            text_input_places: Vec::new(),
            text_input_focus_ids: Vec::new(),
            text_input_widths: BTreeMap::new(),
            text_input_scroll: BTreeMap::new(),
            text_input_metrics: BTreeMap::new(),
            text_input_drag: None,
            virtual_lists: BTreeMap::new(),
            virtual_positions: BTreeMap::new(),
            seen_virtual: Vec::new(),
            virtual_error: None,
        }
    }

    /// 新一轮「求值 → lowering → 布局」开始：清掉逐帧的候选与活动标记（身份表与状态层保留）。
    pub(super) fn begin_pass(&mut self) {
        for entry in self.targets.values_mut() {
            entry.active = false;
            entry.laid_path = None;
        }
        for scope in self.scopes.values_mut() {
            scope.active = false;
        }
        self.adaptives.clear();
        self.split_candidates.clear();
        self.images.clear();
        self.seen_targets.clear();
        self.seen_scopes.clear();
        self.semantics.clear();
        self.scroll_mounts.clear();
        self.semantic_paths.clear();
        self.icons.clear();
        self.icon_semantic_records.clear();
        self.input_sightings.clear();
        self.seen_virtual.clear();
        self.virtual_positions.clear();

        self.lower_order = 0;
    }

    /// 取下一个 lowering 顺序号（每帧从 0 递增；交互目标与文本输入共用同一计数器）。
    pub(super) fn next_lower_order(&mut self) -> u64 {
        let order = self.lower_order;
        self.lower_order = self.lower_order.wrapping_add(1);
        order
    }
}
