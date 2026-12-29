//! 运行时语义树的组装（crate 私有、平台无关）：把 `RuntimeCore` 的挂载/布局/焦点/状态快照
//! 与已合入的 `semantics_runtime::build_semantics` 接起来，产出 `BuiltSemantics`（语义树、快照、
//! `NodeId` ↔ 元素身份路径映射）。
//!
//! # 为什么需要两遍构建
//!
//! `SemanticBuildInput` 的 `focus`/`pressable_states`/`extras`/`bounds` 都以全局语义 `NodeId` 为键，
//! 而 `NodeId` 由 `build_semantics` 遍历元素树时按「显式 `semantic_id` 或 `{role}-{n}` 自动段」
//! 分配；调用方事先不知道。这里先以「仅结构 + `hidden_origins`」构建一遍取得「元素身份路径 → `NodeId`」
//! 映射（`SemanticsRuntime::origins`），再把焦点/状态/几何换算成 `NodeId` 键的正式输入构建第二遍。
//! 两遍的隐藏输入相同，因此节点集合与 id 分配一致；结构诊断（重复 id/关系/角色兼容）在两遍都会报告。
//!
//! # 元素身份路径
//!
//! 与 `runtime::access_key` 同一编码：根 `/`，子项 `/0`、`/1`，`Pressable`/`FocusScope` 内容槽 `/c`，
//! `SplitPane` 分隔条 `/…#divider`。`SemanticFrame::node_rects` 由运行时按最终布局把每个身份路径的
//! border box（已裁剪、正面积）以 dp 填入；这里按 `UiScale` 换算物理像素 `PixelBounds`。

#![allow(dead_code)] // 运行时集成入口由 runtime.rs 调用，部分访问器留给后续文本输入/浮层接线。

use std::collections::{BTreeMap, BTreeSet};

use crate::element::Element;
use crate::error::UiError;
use crate::focus::{FocusId, FocusSnapshot, ScopeId};
use crate::geometry::Rect;
use crate::metrics::UiScale;
use crate::semantics::PixelBounds;
use crate::semantics::{NodeId, Snapshot};
use crate::semantics_runtime::{
    BoundsTable, SemanticAnnouncement, SemanticBuildInput, SemanticFocusState, SemanticNodeExtras,
    SemanticToastButton, SemanticsRuntime, build_semantics, resolve_focus_state,
};
use crate::state as state_layer;

/// 语义根 Window 的默认可访问名称（`ViewHost` 未新增公开命名 API；窗口标题属于适配层，不进入平台无关核心）。
pub(crate) const ROOT_ACCESSIBLE_NAME: &str = "格律应用";

/// 一帧语义构建输入（由 `RuntimeCore::semantic_frame` 从挂载/布局/焦点状态抽取）。
#[derive(Clone, Debug)]
pub(crate) struct SemanticFrame {
    /// 有效 UI 缩放（dp → 物理像素，与绘制/`PixelBounds::from_dp` 同口径）。
    pub(crate) ui_scale: UiScale,
    /// 按元素身份路径隐藏的子树根（未选 `Adaptive` 方案等）；与 `semantics_runtime` 的前缀规则一致。
    pub(crate) hidden_origins: BTreeSet<String>,
    /// 焦点模型快照（focused/modal/inert 的 `FocusId`/`ScopeId` 身份）。
    pub(crate) focus_snapshot: FocusSnapshot,
    /// `FocusId` → 元素身份路径（只含可映射到语义节点的 `Pressable` 焦点目标；分隔条等跳过）。
    pub(crate) focus_origins: BTreeMap<FocusId, String>,
    /// `FocusId` → 合成语义节点 id（Toast 动作/关闭按钮没有元素身份路径；焦点在它们上时直接指定节点）。
    pub(crate) focus_nodes: BTreeMap<FocusId, NodeId>,
    /// `ScopeId` → 元素身份路径（`FocusScope` 节点自身的身份路径）。
    pub(crate) scope_origins: BTreeMap<ScopeId, String>,
    /// 元素身份路径 → 状态机瞬时状态（语义 `Pressable` 按它推导 checked/selected/expanded/disabled 等）。
    pub(crate) pressable_states: BTreeMap<String, state_layer::InteractionState>,
    /// 元素身份路径 → 最终布局矩形（dp，border box 已按有效裁剪与视口裁掉；空矩形由运行时省略）。
    pub(crate) node_rects: BTreeMap<String, Rect>,
    /// 元素身份路径 → 节点级额外语义（value/help/collection/range/level；文本输入/滑块接线后填）。
    pub(crate) extras: BTreeMap<String, SemanticNodeExtras>,
    /// 根 Window 的矩形（dp，视口）；`None` 表示不写根 bounds。
    pub(crate) root_rect: Option<Rect>,
    /// 实时公告（Toast 等 live region 文本；语义树按稳定 id 生成 live Text 节点）。
    pub(crate) announcements: Vec<SemanticAnnouncement>,
    /// Toast 可交互按钮（动作/关闭；语义树生成 `Role::Button` 节点，动作经运行时 Toast 模型派发）。
    pub(crate) toast_buttons: Vec<SemanticToastButton>,
    /// 合成语义节点的直接 bounds（dp 窗口坐标；如 Toast 动作/关闭按钮——它们不在元素身份 origins 表里）。
    pub(crate) extra_bounds: BTreeMap<NodeId, Rect>,
}

impl Default for SemanticFrame {
    /// 空帧：无隐藏、无焦点、无几何（Unit 测试与文本根最小语义树用）。
    fn default() -> Self {
        Self {
            ui_scale: UiScale::ONE,
            hidden_origins: BTreeSet::new(),
            focus_snapshot: FocusSnapshot {
                focused: None,
                focus_visible: false,
                caret_visible: false,
                modal: None,
                inert: Vec::new(),
            },
            focus_origins: BTreeMap::new(),
            focus_nodes: BTreeMap::new(),
            scope_origins: BTreeMap::new(),
            pressable_states: BTreeMap::new(),
            node_rects: BTreeMap::new(),
            extras: BTreeMap::new(),
            root_rect: None,
            announcements: Vec::new(),
            toast_buttons: Vec::new(),
            extra_bounds: BTreeMap::new(),
        }
    }
}

/// 构建完成的语义树及派生映射（`RuntimeCore` 缓存；`dirty` 时重建）。
#[derive(Clone, Debug)]
pub(crate) struct BuiltSemantics {
    runtime: SemanticsRuntime,
    snapshot: Snapshot,
    node_origins: BTreeMap<NodeId, String>,
}

impl BuiltSemantics {
    /// 语义树（动作派发用）。
    pub(crate) fn runtime(&self) -> &SemanticsRuntime {
        &self.runtime
    }

    /// 当前语义快照（读回与 AccessKit 桥输入）。
    pub(crate) fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    /// 语义节点 → 运行时元素身份路径（命令 sink 映射回挂载目标用）。
    pub(crate) fn origin_of(&self, node: &NodeId) -> Option<&str> {
        self.node_origins.get(node).map(String::as_str)
    }
}

/// 把运行时帧输入组装为语义树；失败返回可读中文 `UiError`（挂载期作者错误由宿主结束并返回）。
pub(crate) fn build_frame<M: Clone + 'static>(
    root: &Element<M>,
    frame: &SemanticFrame,
) -> Result<BuiltSemantics, UiError> {
    // 第一遍：结构 + 隐藏输入，取得元素身份路径 → 语义 NodeId。
    let probe_input = SemanticBuildInput {
        root_name: Some(ROOT_ACCESSIBLE_NAME.to_owned()),
        hidden_origins: frame.hidden_origins.clone(),
        ..SemanticBuildInput::default()
    };
    let probe = build_semantics(root, &probe_input)?;
    let origins = probe.origins().clone();
    // 焦点/模态/inert：FocusId/ScopeId → 身份路径 → 语义 NodeId。
    let focus: SemanticFocusState = resolve_focus_state(
        &frame.focus_snapshot,
        |id| {
            frame.focus_nodes.get(id).cloned().or_else(|| {
                frame
                    .focus_origins
                    .get(id)
                    .and_then(|origin| origins.get(origin))
                    .cloned()
            })
        },
        |scope| {
            frame
                .scope_origins
                .get(scope)
                .and_then(|origin| origins.get(origin))
                .cloned()
        },
    );
    // 状态机快照：按语义节点键填入（未分配语义节点的目标跳过）。
    let mut pressable_states = BTreeMap::new();
    for (origin, state) in &frame.pressable_states {
        if let Some(node) = origins.get(origin) {
            pressable_states.insert(node.clone(), *state);
        }
    }
    // 几何：dp border box → 物理像素 PixelBounds（空/被裁掉的节点不写 bounds）。
    let mut bounds = BoundsTable::new();
    for (origin, node) in &origins {
        let Some(rect) = frame.node_rects.get(origin).copied() else {
            continue;
        };
        if rect.size.width > 0.0 && rect.size.height > 0.0 {
            bounds.insert(node.clone(), PixelBounds::from_dp(rect, frame.ui_scale));
        }
    }
    // 合成 Window 根没有元素身份路径（根元素自身才占 `/`）：bounds 单独取视口。
    if let Some(rect) = frame.root_rect
        && rect.size.width > 0.0
        && rect.size.height > 0.0
    {
        bounds.insert(
            NodeId::new(crate::semantics_runtime::ROOT_ID),
            PixelBounds::from_dp(rect, frame.ui_scale),
        );
    }
    // 合成节点（Toast 动作/关闭按钮）的直接 bounds。
    for (node, rect) in &frame.extra_bounds {
        if rect.size.width > 0.0 && rect.size.height > 0.0 {
            bounds.insert(node.clone(), PixelBounds::from_dp(*rect, frame.ui_scale));
        }
    }
    // 节点级额外语义（value/help/collection/range/level）。
    let mut extras = BTreeMap::new();
    for (origin, extra) in &frame.extras {
        if let Some(node) = origins.get(origin) {
            extras.insert(node.clone(), extra.clone());
        }
    }
    let input = SemanticBuildInput {
        root_name: Some(ROOT_ACCESSIBLE_NAME.to_owned()),
        root_description: None,
        focus,
        bounds,
        pressable_states,
        extras,
        hidden: BTreeSet::new(),
        hidden_origins: frame.hidden_origins.clone(),
        announcements: frame.announcements.clone(),
        toast_buttons: frame.toast_buttons.clone(),
    };
    let runtime = build_semantics(root, &input)?;
    let snapshot = runtime.snapshot();
    let node_origins = runtime
        .origins()
        .iter()
        .map(|(origin, node)| (node.clone(), origin.clone()))
        .collect();
    Ok(BuiltSemantics {
        runtime,
        snapshot,
        node_origins,
    })
}

/// 把元素身份路径还原成 lowered Box 子项索引路径（忽略 `/c` 内容槽与 `#divider` 后缀）；
/// 供运行时按最终布局树查几何（`Adaptive` 选择由运行时按 Box 路径再翻译）。
pub(crate) fn origin_box_path(origin: &str) -> Vec<usize> {
    let path = origin.strip_suffix("#divider").unwrap_or(origin);
    path.split('/')
        .filter(|segment| !segment.is_empty() && *segment != "c")
        .filter_map(|segment| segment.parse::<usize>().ok())
        .collect()
}

/// 一条浮层内容声明在语义 origin 与运行时记录键之间的映射信息。
///
/// - 运行时记录键（`overlay:<key>/<相对元素路径>`）以内容根为 `/`（如 `overlay:root/3/0`）；
/// - 语义 origin（元素身份路径）以整棵元素树为根，内容根位于声明节点的内容子项下标（Modal = 0、Popup = 1，
///   如 `/3/0/0`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct OverlayOrigin {
    /// 浮层声明键文本（`root`、`root/3`、`root/3/0/0`…）。
    pub(crate) key: String,
    /// 声明节点在元素树里的身份路径（`/`、`/3`…）；Modal 的 Dialog 语义节点位于该 origin。
    pub(crate) element_path: String,
    /// 内容根在元素树里的身份路径（`element_path + "/" + content_index`；`/0` 或 `/2/1`…）。
    pub(crate) content_origin: String,
    /// 是否 Modal（`content_index = 0`）；否则 Popup（`content_index = 1`）。
    pub(crate) is_modal: bool,
}

impl OverlayOrigin {
    /// 用浮层声明键与是否 Modal 构造映射信息。
    pub(crate) fn new(key: impl Into<String>, is_modal: bool) -> Self {
        let key = key.into();
        let rest = key.strip_prefix("root").unwrap_or(&key).to_owned();
        let element_path = if rest.is_empty() {
            "/".to_owned()
        } else {
            rest
        };
        // Modal 内容在浮层节点 children()[0]，Popup 内容在 children()[1]。
        let content_index = usize::from(!is_modal);
        let content_origin = if element_path == "/" {
            format!("/{content_index}")
        } else {
            format!("{element_path}/{content_index}")
        };
        Self {
            key,
            element_path,
            content_origin,
            is_modal,
        }
    }

    /// 用语义元素身份路径重设声明节点路径与内容 origin（声明键的树路径会为语义包装节点/按压内容槽计入额外下标，
    /// 语义 origin 以运行时 access_key/语义构建编码为准：SemanticWrapper 透明、Pressable/FocusScope/Popup 触发者 `/c`、
    /// Popup 内容 `/1`、Modal 内容 `/0`）。
    #[must_use]
    pub(crate) fn with_element_path(mut self, element_path: impl Into<String>) -> Self {
        let element_path = element_path.into();
        let content_index = usize::from(!self.is_modal);
        self.content_origin = if element_path == "/" {
            format!("/{content_index}")
        } else {
            format!("{element_path}/{content_index}")
        };
        self.element_path = element_path;
        self
    }

    /// 运行时记录键（`overlay:<key>/<相对元素路径>`）→ 元素身份路径（语义 origin）；不属本浮层返回 None。
    pub(crate) fn origin_for_runtime_key(&self, key: &str) -> Option<String> {
        let prefix = format!("overlay:{}/", self.key);
        if key == prefix {
            return Some(self.content_origin.clone());
        }
        let rest = key.strip_prefix(&prefix)?;
        if rest.is_empty() {
            Some(self.content_origin.clone())
        } else {
            Some(format!("{}/{rest}", self.content_origin))
        }
    }

    /// 语义 origin → 运行时记录键；不属本浮层内容返回 None。
    pub(crate) fn runtime_key_for_origin(&self, origin: &str) -> Option<String> {
        if origin == self.content_origin {
            return Some(format!("overlay:{}/", self.key));
        }
        let rest = origin.strip_prefix(&self.content_origin)?;
        if !rest.starts_with('/') {
            return None;
        }
        Some(format!("overlay:{}{rest}", self.key))
    }
}

/// 运行时记录键 → 语义 origin（基础树键原样返回；浮层内容键取最长匹配的声明键；未知 overlay 键返回 None）。
pub(crate) fn semantic_origin_for_runtime_key(keys: &[OverlayOrigin], key: &str) -> Option<String> {
    if !key.starts_with("overlay:") {
        return Some(key.to_owned());
    }
    keys.iter()
        .filter(|entry| key.starts_with(&format!("overlay:{}/", entry.key)))
        .max_by_key(|entry| entry.key.len())
        .and_then(|entry| entry.origin_for_runtime_key(key))
}

/// 语义 origin → 运行时记录键（基础树原样返回；浮层内容 origin 取最长匹配的内容前缀；未知 overlay origin 返回 None）。
pub(crate) fn runtime_key_for_semantic_origin(
    keys: &[OverlayOrigin],
    origin: &str,
) -> Option<String> {
    if origin.starts_with("overlay:") {
        return None;
    }
    keys.iter()
        .filter(|entry| {
            origin == entry.content_origin
                || origin.starts_with(&format!("{}/", entry.content_origin))
        })
        .max_by_key(|entry| entry.content_origin.len())
        .and_then(|entry| entry.runtime_key_for_origin(origin))
        .or_else(|| Some(origin.to_owned()))
}

#[cfg(test)]
mod tests {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    #[test]
    fn origin_box_path_drops_content_slots_and_divider_suffix() {
        assert_eq!(origin_box_path("/"), Vec::<usize>::new());
        assert_eq!(origin_box_path("/0/1"), vec![0, 1]);
        assert_eq!(origin_box_path("/c/2"), vec![2]);
        assert_eq!(origin_box_path("/1/c/0"), vec![1, 0]);
        assert_eq!(origin_box_path("/1#divider"), vec![1]);
    }

    #[test]
    fn overlay_origin_maps_runtime_keys_and_semantic_origins_with_nested_longest_match() {
        let keys = vec![
            OverlayOrigin::new("root/3", false),     // Popup：内容下标 1
            OverlayOrigin::new("root/5", true),      // Modal：内容下标 0
            OverlayOrigin::new("root/5/0/0", false), // Modal 内容里的嵌套 Popup
        ];
        assert_eq!(keys[0].element_path, "/3");
        assert_eq!(keys[0].content_origin, "/3/1");
        assert_eq!(keys[1].content_origin, "/5/0");
        assert_eq!(keys[2].content_origin, "/5/0/0/1");
        assert_eq!(
            semantic_origin_for_runtime_key(&keys, "overlay:root/3/").as_deref(),
            Some("/3/1"),
            "内容根记录键以 `/` 结尾"
        );
        assert_eq!(
            semantic_origin_for_runtime_key(&keys, "overlay:root/3/0/c/1").as_deref(),
            Some("/3/1/0/c/1")
        );
        assert_eq!(
            semantic_origin_for_runtime_key(&keys, "overlay:root/5/").as_deref(),
            Some("/5/0")
        );
        assert_eq!(
            semantic_origin_for_runtime_key(&keys, "overlay:root/5/0/0/").as_deref(),
            Some("/5/0/0/1"),
            "嵌套浮层内容键取最长声明键匹配（否则会落到父内容路径）"
        );
        assert_eq!(
            semantic_origin_for_runtime_key(&keys, "/2/0").as_deref(),
            Some("/2/0"),
            "基础树键原样返回"
        );
        assert_eq!(
            semantic_origin_for_runtime_key(&keys, "overlay:root/9/0"),
            None,
            "未知浮层键不映射"
        );
        assert_eq!(
            runtime_key_for_semantic_origin(&keys, "/3/1/0").as_deref(),
            Some("overlay:root/3/0")
        );
        assert_eq!(
            runtime_key_for_semantic_origin(&keys, "/5/0/0/1/2").as_deref(),
            Some("overlay:root/5/0/0/2")
        );
        assert_eq!(
            runtime_key_for_semantic_origin(&keys, "/2/0").as_deref(),
            Some("/2/0"),
            "基础树 origin 原样返回"
        );
        assert_eq!(
            runtime_key_for_semantic_origin(&keys, "overlay:root/3/0"),
            None
        );
    }

    #[test]
    fn toast_button_focus_nodes_mark_synthetic_nodes_focused() {
        let root: Element<()> = crate::typography::Text::body("背景").into();
        let focus_id = FocusId::new("toast-action:7");
        let frame = SemanticFrame {
            focus_snapshot: FocusSnapshot {
                focused: Some(focus_id.clone()),
                focus_visible: false,
                caret_visible: false,
                modal: None,
                inert: Vec::new(),
            },
            focus_nodes: BTreeMap::from([(focus_id, NodeId::new("window/toast-action-7"))]),
            toast_buttons: vec![SemanticToastButton {
                id: 7,
                action: true,
                name: "撤销".to_owned(),
            }],
            ..SemanticFrame::default()
        };
        let built = build_frame(&root, &frame).expect("语义树");
        let snapshot = built.snapshot();
        assert_eq!(
            snapshot.focus().map(NodeId::as_str),
            Some("window/toast-action-7"),
            "合成 Toast 按钮可承载语义焦点"
        );
        let button = snapshot
            .node("window/toast-action-7")
            .expect("Toast 动作按钮");
        assert_eq!(button.role, crate::semantics::Role::Button);
        assert!(
            button.states.focused,
            "焦点在 Toast 动作按钮上时报告 focused"
        );
        let close = snapshot.node("window/toast-close-7");
        assert!(close.is_none(), "未提供的按钮不进入语义树");
    }
}
