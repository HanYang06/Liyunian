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
use std::collections::BTreeMap;
use std::rc::Rc;

use crate::box_model::{FillWeight, SizeRule};
use crate::element::{Element, ElementNode};
use crate::error::UiError;
use crate::focus::{RovingActivation, RovingAxis, RovingFocus};
use crate::geometry::Size;
use crate::interaction::FocusScope;
use crate::scroll::{ScrollRequestStatus, ScrollState, VirtualItemHeight, VirtualListState};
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
// 不是互斥状态机；拆成枚举反而增加无意义包装，故整体放行该 lint。
#[allow(clippy::struct_excessive_bools)]
struct VirtualKernel<K: Clone + Eq + 'static, M: Clone + 'static> {
    // 列表身份路径（`FocusScope` 内容槽的访问键）。
    origin: String,
    // 已同步的节点数据。
    count: usize,
    key_at: Rc<dyn Fn(usize) -> K>,
    item: Option<Rc<dyn Fn(usize) -> Element<M>>>,
    state: VirtualListState<K>,
    item_height: VirtualItemHeight,
    selected_key: Option<K>,
    overscan: usize,
    width: SizeRule,
    height: SizeRule,
    // 惰性可见标签来源（typeahead 匹配与跳过禁用项）。
    labels: Option<Rc<dyn Fn(usize) -> Option<String>>>,
    // 初始活动项是否在首帧滚入视野。
    reveal_initial_active: bool,
    // 初始活动项需要在首次布局后按实测视口最小滚入视野（`reveal_initial_active`；Hug 高度下窗口估计不等于实测）。
    pending_initial_reveal: bool,
    // 是否已由布局回填过实测视口（`finish_layout`）；首帧求值用传入视口估计，之后用实测视口。
    viewport_measured: bool,
    // 逻辑索引 → (key, 稳定 id)：同一索引同一 key 复用 id（滚动回收再回来身份路径不变）；越界清理。
    ids: BTreeMap<usize, (K, usize)>,
    // 下一个待分配 id（单调递增，不复用）。
    next_id: usize,
    // 本帧实现集合：(逻辑索引, 稳定 id) 按实现升序（= 占位盒 laid 子项下标）。
    current: Vec<(usize, usize)>,
    // 本帧实现集合里活动项/选中项的稳定 id（缓存，roving 落点与 `.selected` 用）。
    active_id: Option<usize>,
    selected_id: Option<usize>,
    // 键盘移动活动项后待下一帧把焦点落到新活动行的请求。
    pending_focus: bool,
    // 占位盒在 lowered Box 树里的子项索引路径（lowering 时设置；根级列表是空路径 `[]`，必须与「未设置」区分）。
    box_path: Option<Vec<usize>>,
}

impl<K: Clone + Eq + 'static, M: Clone + 'static> VirtualKernel<K, M> {
    // 尚未配置的内核：所有节点数据由第一次 `update` 填入。
    fn new() -> Self {
        Self {
            origin: String::new(),
            count: 0,
            key_at: Rc::new(|_| unreachable!("内核未配置")),
            item: None,
            state: VirtualListState::new(),
            item_height: VirtualItemHeight::estimated(tokens::SPACE_10),
            selected_key: None,
            overscan: VIRTUAL_LIST_DEFAULT_OVERSCAN,
            width: SizeRule::fill(FillWeight::ONE),
            height: SizeRule::fill(FillWeight::ONE),
            labels: None,
            reveal_initial_active: false,
            pending_initial_reveal: false,
            viewport_measured: false,
            ids: BTreeMap::new(),
            next_id: 0,
            current: Vec::new(),
            active_id: None,
            selected_id: None,
            pending_focus: false,
            box_path: None,
        }
    }

    // 按节点数据更新内核并配置状态；`viewport` 为 `Some` 时按估计视口求值实现集合并返回实现项（调用方缓存）。
    fn update(
        &mut self,
        node: &VirtualListNode<K, M>,
        origin: &str,
        theme: &Theme,
        viewport: Option<Size>,
    ) -> Result<Vec<(usize, usize, Element<M>)>, UiError> {
        let Some(state) = node.state.as_ref() else {
            return Err(UiError::new(VIRTUAL_LIST_MISSING_STATE));
        };
        origin.clone_into(&mut self.origin);
        self.count = node.count;
        self.key_at = Rc::clone(&node.key_at);
        self.item = node.item.as_ref().map(Rc::clone);
        self.state = state.clone();
        self.item_height = node.item_height;
        self.selected_key.clone_from(&node.selected_key);
        self.overscan = node.overscan;
        self.width = node.width;
        self.height = node.height;
        self.labels = node.labels.as_ref().map(Rc::clone);
        self.reveal_initial_active = node.reveal_initial_active;
        // 惰性 key 源：不物化 key 列表；相同 count 只替换 key 来源/高度配置。
        self.state
            .configure_lazy(self.count, Rc::clone(&self.key_at), self.item_height, theme);
        self.state.set_overscan(self.overscan);
        // 父层选中 key（只用于 roving 初始落点与集合语义）：lazy 模式下 key 未变时是 no-op，变化时解析一次索引。
        self.state.set_selected_key(self.selected_key.clone());
        // 活动项属于组件上下文短暂状态：还没有活动项时以选中项作为 roving 初始落点（选中 key 有效时）。
        if self.state.active_index().is_none()
            && let Some(selected) = self.state.selected_index()
        {
            self.state.set_active_index(Some(selected));
            if self.reveal_initial_active {
                // 首次布局后再按实测视口滚入（`height(Hug)` 下窗口高度不是列表实际高度）。
                self.pending_initial_reveal = true;
            }
        }
        // 逻辑数据缩减后清掉越界索引的稳定 id 映射（保留仍存在索引的映射以稳定身份路径）。
        self.ids.retain(|index, _| *index < self.count);
        let Some(viewport) = viewport else {
            return Ok(Vec::new());
        };
        // 视口：先用规则估计（Fixed → token 长度；Fill/Hug → 传入视口轴；为零则沿用模型当前视口）让实现集合
        // 在 lowering 前就接近真实；布局后用占位盒实测视口在 `finish_layout` 回填并再次收敛。
        let estimate = estimate_viewport(
            node.width,
            node.height,
            theme,
            viewport,
            self.state.viewport(),
            self.viewport_measured,
        );
        if self.state.viewport() != estimate {
            self.state.set_viewport(estimate);
        }
        self.realize()
    }

    // 求值实现集合：可见 ± overscan + 固定项（活动项）；只对这些索引调用一次 key_at 与 item 闭包，重复 key 报错。
    fn realize(&mut self) -> Result<Vec<(usize, usize, Element<M>)>, UiError> {
        let Some(item) = self.item.clone() else {
            return Err(UiError::new(VIRTUAL_LIST_MISSING_ITEM));
        };
        let realized = self.state.realized();
        let mut indices: Vec<usize> = realized.range().collect();
        indices.extend(realized.fixed().iter().copied());
        indices.sort_unstable();
        indices.dedup();
        if indices.is_empty() {
            self.current.clear();
            self.active_id = None;
            self.selected_id = None;
            return Ok(Vec::new());
        }
        let mut items: Vec<(usize, usize, Element<M>)> = Vec::with_capacity(indices.len());
        let mut keys: Vec<(usize, K)> = Vec::with_capacity(indices.len());
        for index in indices {
            let key = (self.key_at)(index);
            if let Some((previous, _)) = keys.iter().find(|(_, known)| *known == key) {
                // K 只有 Clone + Eq（没有 Debug），错误文本省略 key 值；记录在决定里。
                return Err(UiError::new(format!(
                    "VirtualList key 重复：index {previous} 与 index {index}"
                )));
            }
            keys.push((index, key.clone()));
            let id = match self.ids.get(&index) {
                Some((known, id)) if *known == key => *id,
                _ => {
                    let id = self.next_id;
                    self.next_id += 1;
                    self.ids.insert(index, (key, id));
                    id
                }
            };
            let element = item(index);
            items.push((index, id, element));
        }
        self.current = items.iter().map(|(index, id, _)| (*index, *id)).collect();
        self.active_id = self
            .state
            .active_index()
            .and_then(|active| self.id_for_index(active));
        self.selected_id = self
            .state
            .selected_index()
            .and_then(|selected| self.id_for_index(selected));
        Ok(items)
    }

    // 本帧实现集合里某逻辑索引的稳定 id。
    fn id_for_index(&self, index: usize) -> Option<usize> {
        self.current
            .iter()
            .find(|(current, _)| *current == index)
            .map(|(_, id)| *id)
    }

    // 本帧实现集合里某稳定 id 的逻辑索引。
    fn index_for_id(&self, id: usize) -> Option<usize> {
        self.current
            .iter()
            .find(|(_, current)| *current == id)
            .map(|(index, _)| *index)
    }
}

impl<K: Clone + Eq + 'static, M: Clone + 'static> VirtualListRuntime<M> for VirtualKernel<K, M> {
    fn as_any_mut(&mut self) -> &mut dyn std::any::Any {
        self
    }

    fn scope_origin(&self) -> String {
        if self.origin == "/c" {
            return "/".to_owned();
        }
        match self.origin.strip_suffix("/c") {
            Some(scope) if !scope.is_empty() => scope.to_owned(),
            _ => self.origin.clone(),
        }
    }

    fn item_count(&self) -> usize {
        self.count
    }

    fn active_index(&self) -> Option<usize> {
        self.state.active_index()
    }

    fn active_id(&self) -> Option<usize> {
        self.active_id
    }

    fn has_labels(&self) -> bool {
        self.labels.is_some()
    }

    fn label_at(&self, index: usize) -> Option<String> {
        self.labels.as_ref().and_then(|labels| labels(index))
    }

    fn typeahead_match(&self, buffer: &str, current_index: Option<usize>) -> Option<usize> {
        let labels = self.labels.as_ref()?;
        let mut indices = Vec::new();
        let mut texts: Vec<String> = Vec::new();
        for index in 0..self.count {
            if let Some(text) = labels(index) {
                indices.push(index);
                texts.push(text);
            }
        }
        let refs: Vec<&str> = texts.iter().map(String::as_str).collect();
        let current_position = current_index
            .and_then(|active| indices.iter().position(|candidate| *candidate == active));
        crate::focus::typeahead_match_labels(&refs, current_position, buffer)
            .map(|position| indices[position])
    }

    fn is_active_or_selected_id(&self, id: usize) -> bool {
        self.active_id == Some(id) || self.selected_id == Some(id)
    }

    fn set_active_from_id(&mut self, id: usize) -> bool {
        let Some(index) = self.index_for_id(id) else {
            return false;
        };
        self.set_active_index(index)
    }

    fn set_active_index(&mut self, index: usize) -> bool {
        if self.count == 0 || index >= self.count {
            return false;
        }
        if self.state.active_index() == Some(index) {
            return false;
        }
        self.state.set_active_index(Some(index));
        self.active_id = self.id_for_index(index);
        true
    }

    fn reveal_active(&mut self) {
        let _ = self.state.reveal_active();
    }

    fn request_focus(&mut self) {
        self.pending_focus = true;
    }

    fn take_pending_focus(&mut self) -> Option<usize> {
        if !self.pending_focus {
            return None;
        }
        self.pending_focus = false;
        self.active_id
    }

    fn visible_rows(&self) -> usize {
        let visible = self.state.visible_range();
        visible.end.saturating_sub(visible.start).max(1)
    }

    fn layout_snapshot(&self) -> (Vec<f64>, f64, f64) {
        let tops = self
            .current
            .iter()
            .map(|(index, _)| self.state.item_top(*index).unwrap_or(0.0))
            .collect();
        (tops, self.state.offset().y, self.state.total_height())
    }

    fn finish_layout(&mut self, viewport: Size, heights: &[(usize, f64)]) -> bool {
        self.viewport_measured = true;
        let old_total = self.state.total_height();
        let old_offset = self.state.offset();
        let old_viewport = self.state.viewport();
        let old_pending =
            self.state.scroll_request_status() == ScrollRequestStatus::PendingCorrection;
        if old_viewport != viewport {
            self.state.set_viewport(viewport);
        }
        for (id, height) in heights {
            let Some(index) = self.index_for_id(*id) else {
                continue;
            };
            let _ = self.state.report_item_height_at(index, *height);
        }
        if self.pending_initial_reveal {
            self.pending_initial_reveal = false;
            let _ = self.state.reveal_active();
        }
        let new_total = self.state.total_height();
        let new_offset = self.state.offset();
        let new_pending =
            self.state.scroll_request_status() == ScrollRequestStatus::PendingCorrection;
        let total_changed = (new_total - old_total).abs() > 0.01;
        let offset_changed = (new_offset.x - old_offset.x).abs() > 0.01
            || (new_offset.y - old_offset.y).abs() > 0.01;
        let viewport_changed = viewport != old_viewport;
        // 待修正请求在这一轮完成（PendingCorrection → 其它）时再跑一轮，让新落点下的实现集合与布局稳定；
        // 仍待修正（目标项这一轮还没实测到）不强制再跑，避免无变化时的空转循环。
        let pending_finished = old_pending && !new_pending;
        total_changed || offset_changed || viewport_changed || pending_finished
    }

    fn collection_extras(&self) -> Vec<(String, Collection)> {
        let semantics = self.state.semantics();
        let total = semantics.total;
        let mut extras = Vec::with_capacity(self.current.len() + 1);
        extras.push((self.scope_origin(), Collection::container(total)));
        for (index, id) in &self.current {
            if *index < total {
                extras.push((
                    format!("{}/@{}", self.origin, id),
                    Collection::item(total, *index),
                ));
            }
        }
        extras
    }

    fn scroll_state(&self) -> ScrollState {
        self.state.scroll_state()
    }

    fn set_box_path(&mut self, box_path: &[usize]) {
        self.box_path = Some(box_path.to_vec());
    }

    fn box_path(&self) -> Option<Vec<usize>> {
        self.box_path.clone()
    }

    fn current_ids(&self) -> Vec<usize> {
        self.current.iter().map(|(_, id)| *id).collect()
    }

    fn id_for_index(&self, index: usize) -> Option<usize> {
        self.current
            .iter()
            .find(|(current, _)| *current == index)
            .map(|(_, id)| *id)
    }
}

/// 按视口规则估计视口尺寸（dp）：`Fixed(token)` 用主题长度；`Fill`/`Hug` 用传入视口对应轴；非正时沿用模型
/// 当前视口（布局后用占位盒实测尺寸回填并收敛）。
///
/// `Fill` 在已有实测视口（`measured_viewport`）后按实测值估计：列表槽位由父布局决定，不等于整窗视口；
/// 若每次求值都用整窗视口覆盖实测槽位，布局回填会每轮判定视口变化并请求重排，收敛在
/// `MAX_MOUNT_PASSES` 上限内结束时最后一轮 lowering 的实现集合（语义/几何）会与回填后的真实实现集合不一致。
fn estimate_viewport(
    width: SizeRule,
    height: SizeRule,
    theme: &Theme,
    viewport: Size,
    current: Size,
    measured_viewport: bool,
) -> Size {
    let axis = |rule: SizeRule, available: f64, fallback: f64| -> f64 {
        let value = match rule {
            SizeRule::Fixed(token) => theme.snapshot().get(token).dp(),
            // Fill：父布局已实测过槽位就用实测视口（首帧尚未布局时用传入视口作估计）；避免与回填互相覆盖。
            SizeRule::Fill(_) => {
                if measured_viewport {
                    fallback
                } else {
                    available
                }
            }
            // Hug：实测视口回填后按当前视口估计（避免每帧在窗口高度与实测高度之间来回抖动）；首帧沿用窗口高度。
            SizeRule::Hug => {
                if fallback.is_finite() && fallback > 0.0 {
                    fallback
                } else {
                    available
                }
            }
        };
        let value = if value.is_finite() && value > 0.0 {
            value
        } else {
            fallback
        };
        if value.is_finite() && value > 0.0 {
            value
        } else {
            0.0
        }
    };
    Size::new(
        axis(width, viewport.width, current.width),
        axis(height, viewport.height, current.height),
    )
}

/// 运行时 lowering 用的占位盒子项布局（[`crate::box_model::ChildLayout`]）：按 lowering 时的前缀顶部与偏移快照
/// 把每个实现项（占位盒的子项，按实现升序）平移到窗口坐标并裁到占位盒有效可见区域。
///
/// `measure` 报空（占位盒尺寸只由自己的宽/高规则决定）；`arrange` 对每个子项按滚动内容约束（纵向无界、
/// 宽度 = 视口）排布，再按 `content_box.origin + (0, top − offset_y)` 平移并裁剪。快照是纯值（`Send + Sync`），
/// 不把 `!Send` 的 `VirtualListState` 带进布局树；布局后由运行时回填实测高度并可能再跑一轮收敛。
pub(crate) struct VirtualListLayout {
    // 每个实现项（laid 子项下标）在内容坐标里的纵向顶部（dp）。
    tops: Vec<f64>,
    // lowering 时的纵向滚动偏移快照（dp）。
    offset_y: f64,
    // lowering 时的内容总高度快照（dp；`height(Hug)` 测量按它取内容高度并夹到可用高度）。
    total_height: f64,
}

impl VirtualListLayout {
    /// 由实现项顶部快照与纵向偏移构造（lowering 时由内核 `layout_snapshot` 提供）。
    #[must_use]
    pub(crate) fn new(tops: Vec<f64>, offset_y: f64, total_height: f64) -> Self {
        Self {
            tops,
            offset_y,
            total_height,
        }
    }
}

impl crate::box_model::ChildLayout for VirtualListLayout {
    fn measure(
        &self,
        _children: &[crate::box_model::Box],
        content: crate::box_model::Constraints,
        _ctx: &crate::contract::LayoutContext<'_>,
    ) -> crate::box_model::ChildMeasure {
        // 高度规则为 Hug 时用内容总高度（可见 ± overscan 的估计/固定高度之和，由模型维护）作为内容尺寸，
        // 夹到可用/最大高度，使弹层列表能按内容高度收缩而不总是占满安全区；宽度不在这里参与 Hug 固有宽度。
        let total = if self.total_height.is_finite() {
            self.total_height.max(0.0)
        } else {
            0.0
        };
        let max = content.max_height.min(content.available_height);
        let height = if max.is_finite() {
            total.min(max.max(0.0))
        } else {
            total
        };
        crate::box_model::ChildMeasure {
            size: Size::new(0.0, height.max(0.0)),
            ..crate::box_model::ChildMeasure::default()
        }
    }

    fn arrange(
        &self,
        children: &[crate::box_model::Box],
        content_box: crate::geometry::Rect,
        inherited_clip: Option<crate::geometry::Rect>,
        ctx: &crate::contract::LayoutContext<'_>,
    ) -> Vec<crate::box_model::LaidOutBox> {
        let viewport = Size::new(
            content_box.size.width.max(0.0),
            content_box.size.height.max(0.0),
        );
        let mut laid_children = Vec::with_capacity(children.len());
        for (position, child) in children.iter().enumerate() {
            // 与 ScrollArea 内容同一路径：纵向无界、宽度 = 视口，内容从 (0,0) 起自然尺寸。
            let mut laid = crate::scroll_wiring::layout_box_content(
                child,
                ctx.theme(),
                crate::scroll::ScrollAxis::Vertical,
                viewport,
            );
            let top = self.tops.get(position).copied().unwrap_or(0.0);
            let delta = crate::geometry::Point::new(
                content_box.origin.x,
                content_box.origin.y + top - self.offset_y,
            );
            crate::runtime_scroll::translate_and_clip_laid(&mut laid, delta, inherited_clip);
            laid_children.push(laid);
        }
        laid_children
    }
}
