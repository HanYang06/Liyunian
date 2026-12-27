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
    BoundsTable, SemanticBuildInput, SemanticFocusState, SemanticNodeExtras, SemanticsRuntime,
    build_semantics, resolve_focus_state,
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
            scope_origins: BTreeMap::new(),
            pressable_states: BTreeMap::new(),
            node_rects: BTreeMap::new(),
            extras: BTreeMap::new(),
            root_rect: None,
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
            frame
                .focus_origins
                .get(id)
                .and_then(|origin| origins.get(origin))
                .cloned()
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn origin_box_path_drops_content_slots_and_divider_suffix() {
        assert_eq!(origin_box_path("/"), Vec::<usize>::new());
        assert_eq!(origin_box_path("/0/1"), vec![0, 1]);
        assert_eq!(origin_box_path("/c/2"), vec![2]);
        assert_eq!(origin_box_path("/1/c/0"), vec![1, 0]);
        assert_eq!(origin_box_path("/1#divider"), vec![1]);
    }
}
