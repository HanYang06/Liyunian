//! 虚拟列表组件壳 `VirtualList<K, M>` 与运行时惰性实现/回收内核（`docs/notes/2026-12-26/2026-12-26-component-api-contract.md` §5.3、
//! `docs/design/liyunian-gelv/scrolling.md` §6）。
//!
//! # 公开面
//!
//! - [`VirtualList<K, M>`]：页面可见的组件构建器（逻辑项数 + 按需 `key_at`、按需 `item` 构建闭包、父层持有的
//!   [`VirtualListState<K>`]、高度配置（默认 `Estimated(tokens::SPACE_10)`）、`selected_key`、`overscan`（默认 4）与
//!   宽高规则（默认 `Fill(1)`））；`impl From<VirtualList<K, M>> for Element<M>` 产出元素树。
//! - 静态校验（[`Element::validate`]）：缺 `item` 构建器 → `VirtualList 缺少 item 构建器`；缺 `state` →
//!   `VirtualList 缺少 VirtualListState`（按 item → state 顺序报告第一条）。
//! - 重复 key 是**运行时**诊断（`key_at` 只对实现索引调用，不做 10k 项全量扫描）：在实现窗口内发现同一 key 出现在
//!   两个索引时，挂载以可读 `UiError` 结束（`VirtualList key 重复：index 3 与 index 7`；`K: Clone + Eq` 没有 `Debug`，
//!   错误文本不含 key 值，见过程记录）。
//!
//! # 运行时接线（crate 内）
//!
//! 元素树形状：`FocusScope(RovingFocus 纵向、OnConfirm、不平移环绕、不绑 Home/End) → VirtualListNode`，`FocusScope`
//! 角色 `List`（Tab 只进入列表一次，行的 Tab 停靠点由 roving 组抑制；Enter/Space 经 `RovingConfirm` 调焦点行的
//! `Pressable`，即该行自己的 `on_press`）。运行时 lowering 把本节点降成与 `ScrollArea` 同构的滚动占位盒
//! （`clip(true)` + 自定义 `ChildLayout`），子项只包含当前 [`VirtualListState::realized`] 的项（可见 ± overscan +
//! 活动/固定项）；子项按模型的前缀偏移定位并平移裁剪到占位盒可见区域。滚轮/滚动条/键盘滚动复用同一份
//! `ScrollState`（[`VirtualListState::scroll_state`]）与滚动接线（`ScrollMount`）。
//!
//! - **惰性**：每帧只对实现索引调用一次 `key_at` 与 `item` 闭包；`evaluate_live` 阶段求值实现集合并把 item 元素
//!   缓存在节点上，lowering/几何/语义/定位复用同一份缓存（同帧不重复调用 `item` 闭包）。
//! - **身份路径**：每一项在访问路径里占一段稳定数字 id（`/@<id>`，如 `/0/c/@7`），id 在滚动回收与重建之间保持
//!   不变（同一逻辑索引 + 同一 key）；`ViewGeometry`、语义节点、交互目标与焦点 id 都用同一路径。
//! - **回收**：实现窗口之外的项不再构建元素/子树/目标/语义记录；活动项/选中状态按稳定 key 保存在
//!   `VirtualListState`（活动项始终是实现集合的固定项，滚出视口也不回收）；滚回时重建。
//! - **键盘**：方向键/Home/End/PageUp/PageDown 在 `RuntimeCore::handle_key` 里先于焦点模型分派被拦截，只移动
//!   列表内部的活动项（clamp 到首尾、Page 按可见行数、`reveal_active` 最小滚入视野、不发消息），下一帧把焦点
//!   落到新活动行的 `Pressable`；Enter/Space 仍由 `FocusModel` 的 `RovingConfirm` 调用该行 `on_press`。
//! - **语义**：`List` 容器带 `Collection::container(total)`，每个实现项带 `Collection::item(total, index)`（总数始终是
//!   逻辑项数，未实现项也计入）；实现项内的 Text/Pressable 语义节点按 `/@<id>` 路径照常生成。
//!
//! # 决定与已知缺口
//!
//! - 类型放在 `gelv_ui`（[\`gelv_ui::VirtualList\`]），`gelv_components` 根重导出同一类型：元素节点协议与运行时 lowering
//!   都在 `gelv_ui` crate 私有，与 `ScrollArea`/`SplitPane` 先例一致；`gelv_components` 不定义第二套类型。
//! - 仅纵向虚拟化（v0）；水平虚拟化不在 v0。typeahead（按逻辑索引的惰性标签来源）由 `typeahead(labels)` 提供，供 Select 的 Listbox 等使用；未设置时字符键不做 typeahead。
//! - `VirtualList` 没有滚动条 builder：滚动条固定 `Auto`（滚轮/键盘/滚动条仍共用同一 `ScrollState`）。
//! - `selected_key` 解析成逻辑索引需要一次 `key_at` 扫描（只在 `selected_key` 变化时一次；不设 `selected_key` 时不发生），
//!   用于 roving 初始落点与集合语义索引；活动/选中状态都按稳定 key 记在 `VirtualListState`，不随回收丢失。
//! - 重复 key 只在两个重复项同时落入实现窗口时才能被诊断（不做全量扫描）；错误文本不含 key 值（`K` 无 `Debug`）。
//! - 项必须自身可聚焦（例如带 `on_press` 的 `ListRow` 是 `Pressable`）才能成为活动焦点落点；纯静态项不建焦点目标，
//!   列表 roving 仍把焦点停在其活动键上、语义集合索引仍正确。
//! - 每帧布局快照（项前缀顶部与偏移）在 lowering 时取；父层直接对 `ScrollState` 做程序化动画时，占位盒位置在下一帧
//!   收敛（`VirtualListState` 的按 key/index 定位与滚入不受影响，均为一次性落点）。
//! - 焦点变化的最小必要滚入由运行时统一处理（`reveal_focused_target` 覆盖普通内容目标与虚拟列表行；
//!   虚拟列表自己的活动项移动经 `reveal_active` 做最小必要滚入）；滚动条拖出窗口外的指针捕获由窗口级鼠标监听转发（§19）。

use std::cell::RefCell;
use std::rc::Rc;

use crate::box_model::{FillWeight, SizeRule};
use crate::element::{Element, ElementNode};
use crate::error::UiError;
use crate::focus::{RovingActivation, RovingAxis, RovingFocus};
use crate::geometry::Size;
use crate::interaction::FocusScope;
use crate::scroll::{ScrollState, VirtualItemHeight, VirtualListState};
use crate::semantics::{Collection, Role};
use crate::theme::Theme;
use crate::tokens;

/// 缺 `item` 构建器的静态诊断（精确文本，见组件契约错误表）。
pub(crate) const VIRTUAL_LIST_MISSING_ITEM: &str = "VirtualList 缺少 item 构建器";
/// 缺 `VirtualListState` 的静态诊断（精确文本，见组件契约错误表）。
pub(crate) const VIRTUAL_LIST_MISSING_STATE: &str = "VirtualList 缺少 VirtualListState";
/// 默认 overscan（可见区外额外实现的项数）。
pub(crate) const VIRTUAL_LIST_DEFAULT_OVERSCAN: usize = 4;

/// 虚拟列表组件（`component-api-contract.md` §5.3；机制在 `gelv_ui` 滚动与虚拟化子系统）。
///
/// `VirtualList::new(count, key_at)` 给出逻辑项数与按需稳定 key；`item` 给出按索引构建项元素的闭包（必填）；
/// `state` 给出父层持有的 [`VirtualListState<K>`]（必填，与列表共用同一份 `ScrollState`）；`item_height` 默认
/// `Estimated(tokens::SPACE_10)`、`overscan` 默认 4、`width`/`height` 默认 `Fill(1)`；`selected_key` 是父层业务
/// 选择（只用于 roving 初始落点与集合语义，不发消息）。
///
/// 方向键/Home/End/PageUp/PageDown 只移动列表内部的活动项（按稳定 key 记录、滚入视野、回收后保留），不发消息；
/// Enter/Space 或指针单击调用该行自己的 `on_press`。每行的 Tab 停靠点被 roving 组抑制，列表只有一个 roving
/// 焦点作用域。活动项属于组件上下文短暂状态；选中属于父层 `selected_key` 与行的 `selected`。重复 key 是运行时诊断。
pub struct VirtualList<K, M: Clone + 'static> {
    // 逻辑项总数。
    count: usize,
    // 第 index 项稳定 key 的按需来源（只对实现索引/按 key 解析时调用）。
    key_at: Rc<dyn Fn(usize) -> K>,
    // 按需构建项元素的闭包（必填；缺失是静态诊断）。
    item: Option<Rc<dyn Fn(usize) -> Element<M>>>,
    // 父层持有的虚拟列表状态句柄（必填；缺失是静态诊断）。
    state: Option<VirtualListState<K>>,
    // 高度配置（默认 Estimated(tokens::SPACE_10)）。
    item_height: VirtualItemHeight,
    // 父层业务选择（只用于 roving 初始落点与集合语义）。
    selected_key: Option<K>,
    // 视口外额外实现的项数（默认 4）。
    overscan: usize,
    // 视口宽度规则（默认 Fill(1)）。
    width: SizeRule,
    // 视口高度规则（默认 Fill(1)）。
    height: SizeRule,
    // 是否自动包一层 `FocusScope(Role::List)`（默认 true；Select 的 ListBox 自带作用域时设 false）。
    auto_scope: bool,
    // 惰性可见标签来源（typeahead 匹配与跳过禁用项）：返回 None 的索引不参与匹配/活动项（默认无）。
    labels: Option<Rc<dyn Fn(usize) -> Option<String>>>,
    // 初始活动项（无活动项时由 selected_key 解析）是否在首帧最小滚入视野（默认 false；Select 列表用）。
    reveal_initial_active: bool,
}

impl<K: Clone + Eq + 'static, M: Clone + 'static> VirtualList<K, M> {
    /// 用逻辑项数与按需稳定 key 创建虚拟列表（item/state 尚未给出，静态校验会报「VirtualList 缺少 item 构建器」）。
    ///
    /// `key_at` 只对实现索引调用；同一逻辑项必须始终返回同一 key，且在整个逻辑数据里唯一（重复是运行时诊断）。
    #[must_use]
    pub fn new(count: usize, key_at: impl Fn(usize) -> K + 'static) -> Self {
        Self {
            count,
            key_at: Rc::new(key_at),
            item: None,
            state: None,
            item_height: VirtualItemHeight::estimated(tokens::SPACE_10),
            selected_key: None,
            overscan: VIRTUAL_LIST_DEFAULT_OVERSCAN,
            width: SizeRule::fill(FillWeight::ONE),
            height: SizeRule::fill(FillWeight::ONE),
            auto_scope: true,
            labels: None,
            reveal_initial_active: false,
        }
    }

    /// 按需构建项：只对实现索引调用（可见 ± overscan + 活动/固定项），返回的 `Element<M>` 通常来自 `ListRow`
    /// 等行组件（`... .into()`）。必填：缺失时静态诊断「VirtualList 缺少 item 构建器」。
    #[must_use]
    pub fn item(mut self, build: impl Fn(usize) -> Element<M> + 'static) -> Self {
        self.item = Some(Rc::new(build));
        self
    }

    /// 父层持有的虚拟列表状态句柄（必填；缺失时静态诊断「VirtualList 缺少 VirtualListState」）；列表与状态
    /// 共用同一份 `ScrollState`，滚动条/滚轮/键盘/程序化定位都作用于它。
    #[must_use]
    pub fn state(mut self, state: VirtualListState<K>) -> Self {
        self.state = Some(state);
        self
    }

    /// 项高度配置（默认 `Estimated(tokens::SPACE_10)`）：`Fixed(token)` 固定高度、`Estimated(token)` 先按估计
    /// 布局、实际测量经运行时回填后修正一次（模型 `report_item_height`），`Fixed` 模式忽略回填。
    #[must_use]
    pub fn item_height(mut self, height: VirtualItemHeight) -> Self {
        self.item_height = height;
        self
    }

    /// 父层业务选择（行自身的 `selected` 由父层传入）：只用于 roving 初始落点（无活动项时以选中项为活动项）
    /// 与集合语义索引；不改变活动项、不发消息。
    #[must_use]
    pub fn selected_key(mut self, selected: Option<K>) -> Self {
        self.selected_key = selected;
        self
    }

    /// 视口外额外实现的项数（默认 4）。
    #[must_use]
    pub fn overscan(mut self, overscan: usize) -> Self {
        self.overscan = overscan;
        self
    }

    /// 视口宽度规则（默认 `Fill(1)`）。
    #[must_use]
    pub fn width(mut self, rule: SizeRule) -> Self {
        self.width = rule;
        self
    }

    /// 视口高度规则（默认 `Fill(1)`）。
    #[must_use]
    pub fn height(mut self, rule: SizeRule) -> Self {
        self.height = rule;
        self
    }

    /// 是否自动包一层 `FocusScope`（`Role::List` 的 roving 组；默认 true）。`false` 时直接产出虚拟列表节点，
    /// 由调用方自带 `FocusScope`（如 Select 的 ListBox：`Role::ListBox` + 名称 + 容器焦点环）。
    #[must_use]
    pub fn auto_scope(mut self, auto_scope: bool) -> Self {
        self.auto_scope = auto_scope;
        self
    }

    /// 惰性可见标签来源：按逻辑索引返回完整可见标签（`None` 表示该索引禁用/不参与匹配）。设置后字符键在
    /// 列表项聚焦时按可见标签前缀匹配移动活动项（1 秒缓冲、环绕、同字符循环），方向键/Home/End 跨全量逻辑项
    /// 跳过 `None` 项；未设置时不做 typeahead（行内 typeahead 仍由调用方组件负责）。
    #[must_use]
    pub fn typeahead(mut self, labels: impl Fn(usize) -> Option<String> + 'static) -> Self {
        self.labels = Some(Rc::new(labels));
        self
    }

    /// 初始活动项（无活动项时以 `selected_key` 为初始活动项）在首帧最小滚入视野（默认 false）。
    /// 用于打开前先把选中项滚到可见处（Select 展开列表）。
    #[must_use]
    pub fn reveal_initial_active(mut self, reveal: bool) -> Self {
        self.reveal_initial_active = reveal;
        self
    }

    /// crate 内：是否缺 item 构建器（诊断顺序 item → state）。
    fn missing_item(&self) -> bool {
        self.item.is_none()
    }

    /// crate 内：是否缺 VirtualListState。
    fn missing_state(&self) -> bool {
        self.state.is_none()
    }
}

impl<K: Clone + Eq + 'static, M: Clone + 'static> From<VirtualList<K, M>> for Element<M> {
    /// 转成元素树：`FocusScope(RovingFocus 纵向 OnConfirm 不环绕、角色 List) → VirtualListNode`；缺 item/state 时
    /// 返回只携带该诊断的元素（静态校验按 item → state 顺序报告第一条）。
    fn from(list: VirtualList<K, M>) -> Self {
        if list.missing_item() {
            return Element::diagnostic(VIRTUAL_LIST_MISSING_ITEM);
        }
        if list.missing_state() {
            return Element::diagnostic(VIRTUAL_LIST_MISSING_STATE);
        }
        let node = VirtualListNode {
            count: list.count,
            key_at: Rc::clone(&list.key_at),
            item: list.item.as_ref().map(Rc::clone),
            state: list.state.clone(),
            item_height: list.item_height,
            selected_key: list.selected_key,
            overscan: list.overscan,
            width: list.width,
            height: list.height,
            labels: list.labels.as_ref().map(Rc::clone),
            reveal_initial_active: list.reveal_initial_active,
            cache: RefCell::new(Vec::new()),
        };
        let content = Element::from_node(node);
        if !list.auto_scope {
            return content;
        }
        // 列表只有一个 roving 焦点作用域（角色 List）：Tab 进入时落在选中/活动行，行与行内可交互子元素的
        // Tab 停靠点由 roving 组统一抑制；方向键/Home/End/PageUp/PageDown 由运行时在焦点模型分派前拦截并
        // 移动虚拟活动项（可跨越只实现的窗口），Enter/Space 经 RovingConfirm 调该行 Pressable 的激活。
        // roving 的 wrap/home_end 关闭，避免模型在实现窗口边界自行移动/环绕被回收的项。
        FocusScope::new(content)
            .roving(
                RovingFocus::new(RovingAxis::Vertical, RovingActivation::OnConfirm)
                    .wrap(false)
                    .home_end(false),
            )
            .role(Role::List)
            .into()
    }
}

/// 元素节点：`kind = "virtual_list"`，没有逻辑子元素（实现项不进入 `children()`，由运行时按 `realized()` 缓存）。
pub(crate) struct VirtualListNode<K, M: Clone + 'static> {
    // 逻辑项总数。
    count: usize,
    // 按需稳定 key 来源。
    key_at: Rc<dyn Fn(usize) -> K>,
    // 按需项构建闭包（静态校验保证存在）。
    item: Option<Rc<dyn Fn(usize) -> Element<M>>>,
    // 父层持有的列表状态（静态校验保证存在）。
    state: Option<VirtualListState<K>>,
    // 高度配置。
    item_height: VirtualItemHeight,
    // 父层选择 key。
    selected_key: Option<K>,
    // 视口外额外实现项数。
    overscan: usize,
    // 视口宽高规则。
    width: SizeRule,
    height: SizeRule,
    // 惰性可见标签来源（typeahead 匹配与跳过禁用项）。
    labels: Option<Rc<dyn Fn(usize) -> Option<String>>>,
    // 初始活动项是否在首帧滚入视野。
    reveal_initial_active: bool,
    // 本帧实现项缓存（index, 稳定 id, 元素），由运行时 evaluate_live 填充、lowering/几何/语义/定位复用。
    cache: RefCell<Vec<(usize, usize, Element<M>)>>,
}

impl<K: Clone + Eq + 'static, M: Clone + 'static> ElementNode<M> for VirtualListNode<K, M> {
    fn diagnostic(&self) -> Option<String> {
        if self.item.is_none() {
            return Some(VIRTUAL_LIST_MISSING_ITEM.to_owned());
        }
        if self.state.is_none() {
            return Some(VIRTUAL_LIST_MISSING_STATE.to_owned());
        }
        None
    }

    // 逻辑子元素为空：实现项是运行时产物，不参与页面元素树的静态校验/遍历。
    fn children(&self) -> &[Element<M>] {
        &[]
    }

    fn as_any(&self) -> &dyn std::any::Any {
        self
    }

    fn kind(&self) -> &'static str {
        "virtual_list"
    }

    fn as_virtual_list(&self) -> Option<&dyn VirtualListOps<M>> {
        Some(self)
    }
}

/// 运行时与虚拟列表节点之间的 crate 内协议（类型擦除了逻辑 key `K`，让挂载表能按统一类型保存内核）。
///
/// 节点负责创建/更新内核（内核是泛型 `K` 的具体类型）、读写本帧实现项缓存与宽高规则；`K` 不出现在 trait
/// 方法签名里，因此 trait 对 `K` 不可见表可用。
pub(crate) trait VirtualListOps<M: Clone + 'static> {
    /// 新建一个尚未配置的内核（实现类型为 `VirtualKernel<K, M>`）。
    fn new_kernel(&self) -> Box<dyn VirtualListRuntime<M>>;
    /// 同步节点数据到内核并**求值**实现集合：配置状态/高度/overscan/选中 key、按估计视口求实现索引、只对实现
    /// 索引调用一次 `key_at` 与 `item` 闭包，并把实现项写入本节点缓存；返回时内部缓存已是本帧结果。
    fn update_kernel(
        &self,
        kernel: &mut dyn VirtualListRuntime<M>,
        origin: &str,
        theme: &Theme,
        viewport: Size,
    ) -> Result<(), UiError>;
    /// 同步节点数据到内核并配置状态，但**不**求值实现集合（lowering 复用 `evaluate_live` 求值并缓存的项，
    /// 同帧不重复调用 `item` 闭包）。
    fn configure_kernel(
        &self,
        kernel: &mut dyn VirtualListRuntime<M>,
        origin: &str,
        theme: &Theme,
    ) -> Result<(), UiError>;
    /// 本帧实现项缓存（index, 稳定 id, 元素；按实现序号 = 占位盒 laid 子项下标升序）。
    fn cached_items(&self) -> Vec<(usize, usize, Element<M>)>;
    /// 本帧实现项缓存数量。
    fn cached_item_count(&self) -> usize;
    /// 逻辑项总数（用于 lowering 时判断缓存为空是否正常）。
    fn item_count(&self) -> usize;
    /// 视口宽度规则（占位盒用）。
    fn width(&self) -> SizeRule;
    /// 视口高度规则（占位盒用）。
    fn height(&self) -> SizeRule;
}

impl<K: Clone + Eq + 'static, M: Clone + 'static> VirtualListOps<M> for VirtualListNode<K, M> {
    fn new_kernel(&self) -> Box<dyn VirtualListRuntime<M>> {
        Box::new(VirtualKernel::<K, M>::new())
    }

    fn update_kernel(
        &self,
        kernel: &mut dyn VirtualListRuntime<M>,
        origin: &str,
        theme: &Theme,
        viewport: Size,
    ) -> Result<(), UiError> {
        let Some(kernel) = kernel.as_any_mut().downcast_mut::<VirtualKernel<K, M>>() else {
            return Err(UiError::new("VirtualList 运行时内部错误：内核类型不匹配"));
        };
        let items = kernel.update(self, origin, theme, Some(viewport))?;
        self.cache.replace(items);
        Ok(())
    }

    fn configure_kernel(
        &self,
        kernel: &mut dyn VirtualListRuntime<M>,
        origin: &str,
        theme: &Theme,
    ) -> Result<(), UiError> {
        let Some(kernel) = kernel.as_any_mut().downcast_mut::<VirtualKernel<K, M>>() else {
            return Err(UiError::new("VirtualList 运行时内部错误：内核类型不匹配"));
        };
        kernel.update(self, origin, theme, None)?;
        Ok(())
    }

    fn cached_items(&self) -> Vec<(usize, usize, Element<M>)> {
        self.cache.borrow().clone()
    }

    fn cached_item_count(&self) -> usize {
        self.cache.borrow().len()
    }

    fn item_count(&self) -> usize {
        self.count
    }

    fn width(&self) -> SizeRule {
        self.width
    }

    fn height(&self) -> SizeRule {
        self.height
    }
}

/// 运行时保存的虚拟列表内核（按列表身份路径键控，跨帧保留活动/选中 key、稳定 id 分配与实现项映射）。
///
/// 泛型 `K` 只活在本类型内部；运行时通过 [`VirtualListRuntime`] 的类型擦除接口使用它（查询活动/选中 id、
/// 键盘移动活动索引、布局后回填高度、集合语义），不接触 `K`。
pub(crate) trait VirtualListRuntime<M: Clone + 'static> {
    /// 类型擦除可变向下转型（`VirtualListOps` 实现里还原成具体 `VirtualKernel<K, M>`）。
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any;
    /// 列表语义容器（`List` 节点，即 `FocusScope` 自身）的身份路径：`origin` 去掉末尾 `/c`。
    fn scope_origin(&self) -> String;
    /// 逻辑项总数。
    fn item_count(&self) -> usize;
    /// 当前活动项逻辑索引。
    fn active_index(&self) -> Option<usize>;
    /// 当前活动项在本帧实现集合里的稳定 id（未实现或没有活动项为 `None`）。
    fn active_id(&self) -> Option<usize>;
    /// 是否提供惰性可见标签来源（typeahead 与按标签跳过禁用项）。
    fn has_labels(&self) -> bool;
    /// 某逻辑索引的可见标签（未提供标签来源或该索引禁用/不参与时为 `None`）。
    fn label_at(&self, index: usize) -> Option<String>;
    /// 按完整缓冲做 typeahead 匹配：只考虑有标签的索引，返回新的逻辑索引（规则见 listbox.md §5）。
    fn typeahead_match(&self, buffer: &str, current_index: Option<usize>) -> Option<usize>;
    /// 某个稳定 id 是否是当前活动项或选中项（roving 落点与 `.selected` 标志用）。
    fn is_active_or_selected_id(&self, id: usize) -> bool;
    /// 焦点落在某个实现项上时把活动项同步到该 id 对应的逻辑索引；返回是否改变。
    fn set_active_from_id(&mut self, id: usize) -> bool;
    /// 按逻辑索引移动活动项（clamp 由调用方完成）：更新状态里的活动 key（一次 `key_at`），返回是否改变。
    fn set_active_index(&mut self, index: usize) -> bool;
    /// 把活动项以最小必要滚动（`Nearest`）滚入视野。
    fn reveal_active(&mut self);
    /// 请求下一帧把焦点落到活动行的 `Pressable`（键盘移动活动项后由运行时调用）。
    fn request_focus(&mut self);
    /// 取走并清除「待落焦点」请求，返回目标活动项的稳定 id（没有活动项时 `None`，同时清除请求）。
    fn take_pending_focus(&mut self) -> Option<usize>;
    /// 当前视口内可见的逻辑行数（PageUp/PageDown 步长；至少 1）。
    fn visible_rows(&self) -> usize;
    /// 实现项按 laid 子项下标的纵向顶部（内容坐标 dp）、当前纵向偏移与总内容高度快照：lowering 时交给占位盒布局。
    fn layout_snapshot(&self) -> (Vec<f64>, f64, f64);
    /// 布局后回填：更新实际视口（dp）、按 (稳定 id, 实测高度 dp) 回填每项高度；返回是否需要额外一轮
    /// 「求值 → lowering → 布局」（总高度/偏移/视口变化或待修正请求刚完成）。
    fn finish_layout(&mut self, viewport: Size, heights: &[(usize, f64)]) -> bool;
    /// 语义集合额外信息：`List` 容器的 `Collection::container(total)` 与每个实现项的 `Collection::item(total, index)`
    /// （按身份路径：`{scope_origin}` 与 `{origin}/@{id}`）。
    fn collection_extras(&self) -> Vec<(String, Collection)>;
    /// 共享滚动句柄（与 `VirtualListState::scroll_state()` 同一份）。
    fn scroll_state(&self) -> ScrollState;
    /// 记录占位盒在 lowered Box 树里的子项索引路径（lowering 时设置；布局后按它找占位盒 laid 节点）。
    fn set_box_path(&mut self, box_path: &[usize]);
    /// 占位盒的 lowered Box 子项索引路径（尚未 lowering 时为 `None`）。
    fn box_path(&self) -> Option<Vec<usize>>;
    /// 本帧实现项的稳定 id（按实现升序 = 占位盒 laid 子项下标）。
    fn current_ids(&self) -> Vec<usize>;
    /// 本帧实现集合里某逻辑索引的稳定 id；该索引当前未被实现时为 `None`。
    fn id_for_index(&self, index: usize) -> Option<usize>;
}

/// 具体的虚拟列表内核（`K` 在内部）。
// 虚拟列表内核的若干布尔标记（已测视口、已挂载、键盘/指针态等）分别记录独立事实，
mod runtime;

use self::runtime::VirtualKernel;

pub(crate) use self::runtime::VirtualListLayout;
