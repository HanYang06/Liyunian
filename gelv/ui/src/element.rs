//! 页面元素树 `Element<M>`：不透明、拥有型的视图描述值与私有节点协议。
//!
//! 设计依据：[component-runtime.md](../../../docs/design/liyunian-gelv/component-runtime.md) `2、`7
//! 与 [2026-12-27-element-runtime-contract.md](../../../docs/notes/2026-12-27/2026-12-27-element-runtime-contract.md)
//! （lead 裁定 `6.1）。本切片只提供元素树基础：`Element<M>` 的公开形状（`validate`、`diagnostic`）、
//! `From<Box>`、`From<Text>`、私有节点协议与 `UiError::new` 公开构造。布局原语、交互原语、文本输入
//! 接线、`ViewHost` 运行时与语义附着由后续任务在同一个私有节点协议上追加，不改变 `Element` 的公开形状。
//!
//! # 公开面
//!
//! - `Element<M: Clone + 'static>`：不透明、拥有型、没有生命周期参数；**实现 `Clone`：克隆共享同一份
//!   不可变节点（`Rc::clone`，廉价）**，供组件把 `Element` 槽位捕获进 `Fn` 内容闭包（悬停/按下等状态
//!   变化时会重复求值）；克隆不是深拷贝，节点树仍不可变；没有公开字段、变体或节点构造器，页面不能
//!   `match`、不能从内部节点拼出元素。
//! - [`Element::validate`]：纯函数，按前序（节点自身 → 按声明顺序的子节点）深度优先返回第一条
//!   可读诊断；不依赖窗口、主题快照或运行时。
//! - [`Element::diagnostic`]：只携带一条校验诊断、不绘制任何内容的元素；组件在作者错误时返回它。
//! - `From<Box>`：无消息子树（`Box` 保持非泛型几何原语；嵌套子盒仍是 `Box` 结构）；`From<Text>`：
//!   `typography::Text` 原语（原样保留语义角色、tone、对齐、换行、行数上限与溢出策略，供运行时与
//!   排版集成消费；本任务不在此实现 GPUI 塑形或绘制）。
//!
//! # 私有节点协议（crate 内）
//!
//! `Element<M>` 内部是 `Rc<dyn ElementNode<M>>`。后续子系统（布局 `HStack`/`VStack`/`Grid`/`Spacer`/
//! `Adaptive`、交互 `Pressable`/`FocusScope`、`TextInput`、`Scroll`、`Split`、浮层、语义附着等）
//! 在自己的文件里定义节点类型并实现 [`ElementNode`]（crate 内可见，页面看不到）：
//!
//! - `diagnostic()` 给出本节点自身的静态诊断（默认无）；`children()` 给出逻辑子元素（默认空），
//!   `validate()` 依赖它做前序深度优先遍历；
//! - `as_any()` 与 `kind()` 供 crate 内的运行时/适配层按节点类别分派与记录失败产物；
//! - 新节点用 `Element::from_node` 构造；`Box`/`Text` 的 crate 内只读访问用 `Element::as_box`/
//!   `Element::as_text`（运行时、排版集成与适配层）。
//!
//! 这些协议成员全部是 `pub(crate)`，不进入页面可见的名字；语义附着（`semantic_id`/`semantic_scope`/
//! 关系/`semantic_live`）留给后续交互/语义任务，以包装节点携带相对 id 与关系来实现（`children()`
//! 返回内部元素），不需要改变 `Element` 的公开方法集合。
//!
//! # 与相邻子系统的接口
//!
//! - `m4-layout`：在自己的文件定义布局节点并实现 `ElementNode<M>`，用 `Element::from_node` 构造；
//!   `children()` 按逻辑顺序返回子元素，静态诊断（如缺少方案/列数）在 `diagnostic()` 返回。
//! - 运行时/适配层：通过 `element.node()`/`as_box()`/`as_text()` 按类别分派；挂载、布局、绘制、焦点、
//!   语义都在后续任务里追加。本模块不依赖 GPUI、不读主题、不开窗口。
//! - 诊断与错误统一走 `UiError`（`UiError::new` 本任务起公开），不引入第二套错误枚举。
//!
//! # 诊断消息
//!
//! `Element::diagnostic` 的消息是作者提供的可读中文文本；空或纯空白消息仍算一条诊断（不会被当作
//! 无诊断静默通过），`validate()` 用可读兜底文本「元素校验失败：诊断消息为空」报告。多条诊断按前序
//! 返回第一条（节点自身的诊断先于其子元素；兄弟按声明顺序）。

use std::any::Any;
use std::rc::Rc;

use crate::box_model::Box;
use crate::error::UiError;
use crate::typography::Text;

/// 空诊断消息的兜底文本：空字符串也是一条诊断，但不能让错误不可读。
const EMPTY_DIAGNOSTIC: &str = "元素校验失败：诊断消息为空";

/// 元素节点的私有协议：由 `gelv_ui` 内部各原语子系统实现，页面不可见。
///
/// 新节点类别在自己的文件里实现本 trait，用 `Element::from_node` 构造元素，不需要修改
/// `Element<M>` 的公开 API。`Element::validate` 只依赖 `diagnostic`/`children`；运行时与适配层
/// 用 `as_any`/`kind` 按类别分派。
#[allow(dead_code)] // kind/as_any 等扩展点由后续布局/运行时/适配层任务消费；当前切片只有 validate 路径。
pub(crate) trait ElementNode<M: Clone + 'static>: 'static {
    /// 本节点自身的静态诊断；`None` 表示没有诊断。前序校验先看节点自身再看子元素。
    fn diagnostic(&self) -> Option<String> {
        None
    }

    /// 本节点的逻辑子元素（按阅读/挂载顺序）；默认没有子元素。
    fn children(&self) -> &[Element<M>] {
        &[]
    }

    /// 类型擦除：运行时/适配层通过 `downcast_ref` 按节点类别分派。
    fn as_any(&self) -> &dyn Any;

    /// 节点类别短名（失败产物与调试用，例如 `"box"`/`"text"`/`"diagnostic"`）。
    fn kind(&self) -> &'static str;

    /// 虚拟列表节点（`VirtualList<K, M>`）：返回运行时的类型擦除访问接口（`VirtualListOps` 定义在
    /// `virtual_list` 模块，crate 内）；其它节点返回 `None`。提供默认实现，不破坏既有节点类别。
    fn as_virtual_list(&self) -> Option<&dyn crate::virtual_list::VirtualListOps<M>> {
        None
    }
}

/// 页面元素树的值：不透明、拥有型、拥有消息类型 `M: Clone + 'static`。
///
/// 没有公开字段、变体或节点构造器；元素由原语（`Box`/`Text` 经 `From`，后续布局/交互/浮层等原语）
/// 与 [`Element::diagnostic`] 产生。`Element<M>` 不要求生命周期参数；实现 `Clone`（克隆共享同一份
/// 不可变节点，见下），供组件把槽位捕获进 `Fn` 内容闭包；需要跨闭包共享的其它数据由调用方用
/// `Arc`/克隆值移入回调与消息。
pub struct Element<M: Clone + 'static> {
    node: Rc<dyn ElementNode<M>>,
}

impl<M: Clone + 'static> Clone for Element<M> {
    /// 克隆共享同一份不可变节点（`Rc::clone`）：廉价，不是深拷贝；供组件把 `Element` 槽位捕获进
    /// `Fn` 内容闭包（`Pressable` 的内容闭包会随交互状态重复求值）。节点树仍不可变、页面仍不能从
    /// 节点层操作；同一节点克隆后可能出现在多处，运行时身份按 access 路径而非节点指针推导。
    fn clone(&self) -> Self {
        Self {
            node: Rc::clone(&self.node),
        }
    }
}

impl<M: Clone + 'static> Element<M> {
    /// 静态校验整棵视图树：按前序（节点自身 → 按声明顺序的子节点）深度优先返回第一条可读诊断；
    /// 没有诊断时返回 `Ok(())`。
    ///
    /// 纯函数：不依赖窗口、主题快照或运行时，可在测试与 M5 编译样例中直接调用。`Box` 子树与
    /// `Text` 不产生诊断；诊断节点自身就是一条诊断。
    ///
    /// # Errors
    ///
    /// 遇到第一条诊断时返回 [`UiError`]；消息为空或纯空白时使用可读兜底文本
    /// 「元素校验失败：诊断消息为空」（仍算一条诊断，不会静默通过）。
    pub fn validate(&self) -> Result<(), UiError> {
        self.validate_node()
    }

    /// 只携带一条校验诊断、不绘制任何内容的元素；组件在作者错误时返回它。
    #[must_use]
    pub fn diagnostic(message: impl Into<String>) -> Self {
        Self::from_node(DiagnosticNode {
            message: message.into(),
        })
    }

    /// 前序深度优先校验：本节点诊断 → 按声明顺序递归子元素。
    fn validate_node(&self) -> Result<(), UiError> {
        if let Some(message) = self.node.diagnostic() {
            let readable = if message.trim().is_empty() {
                EMPTY_DIAGNOSTIC.to_owned()
            } else {
                message
            };
            return Err(UiError::new(readable));
        }
        for child in self.node.children() {
            child.validate_node()?;
        }
        Ok(())
    }

    /// crate 内：用任意实现 [`ElementNode`] 的节点构造元素（供后续布局/交互/滚动/浮层/语义等
    /// 子系统在自己的文件里增加节点类别）。
    pub(crate) fn from_node<N>(node: N) -> Self
    where
        N: ElementNode<M>,
    {
        Self {
            node: Rc::new(node),
        }
    }

    /// crate 内：节点协议对象（运行时/适配层用 `as_any`/`kind` 按类别分派）。
    #[allow(dead_code)] // 运行时/适配层随后续任务使用；当前切片只有 validate 路径。
    pub(crate) fn node(&self) -> &dyn ElementNode<M> {
        self.node.as_ref()
    }

    /// crate 内：只读访问 `Box` 节点（非 `Box` 元素返回 `None`）。
    #[allow(dead_code)] // 布局/运行时/适配层随后续任务使用。
    pub(crate) fn as_box(&self) -> Option<&Box> {
        self.node
            .as_any()
            .downcast_ref::<BoxNode>()
            .map(|node| &node.root)
    }

    /// crate 内：只读访问 `Text` 节点（非 `Text` 元素返回 `None`）；保留角色、tone、对齐、换行、
    /// 行数上限与溢出策略等全部信息供排版集成消费。
    #[allow(dead_code)] // 排版集成/运行时随后续任务使用。
    pub(crate) fn as_text(&self) -> Option<&Text> {
        self.node
            .as_any()
            .downcast_ref::<TextNode>()
            .map(|node| &node.text)
    }
}

/// `Box` 原语的无消息子树节点；`Box` 自己的子盒仍由 `Box` 协议持有，不参与元素级诊断。
struct BoxNode {
    root: Box,
}

impl<M: Clone + 'static> ElementNode<M> for BoxNode {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "box"
    }
}

/// `Text` 原语节点：原样持有 `typography::Text`，不在此塑形、断行或绘制。
struct TextNode {
    text: Text,
}

impl<M: Clone + 'static> ElementNode<M> for TextNode {
    /// 静态诊断：`Text::max_lines(0)` 是非法值（契约错误表：`Text 的 max_lines 必须 ≥ 1`）。
    fn diagnostic(&self) -> Option<String> {
        (self.text.raw_max_lines() == Some(0)).then(|| "Text 的 max_lines 必须 ≥ 1".to_owned())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "text"
    }
}

/// 诊断节点：只携带一条作者诊断，不绘制、不挂载；`validate` 返回它。
struct DiagnosticNode {
    message: String,
}

impl<M: Clone + 'static> ElementNode<M> for DiagnosticNode {
    fn diagnostic(&self) -> Option<String> {
        Some(self.message.clone())
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn kind(&self) -> &'static str {
        "diagnostic"
    }
}

impl<M: Clone + 'static> From<Box> for Element<M> {
    /// 把 `Box` 原语作为无消息子树嵌入元素树：不产生消息、不产生静态诊断，供后续布局/绘制消费。
    fn from(root: Box) -> Self {
        Self::from_node(BoxNode { root })
    }
}

impl<M: Clone + 'static> From<Text> for Element<M> {
    /// 把 `Text` 原语作为文本节点嵌入元素树：保留 `Text` 的全部语义信息，后续由排版集成消费。
    fn from(text: Text) -> Self {
        Self::from_node(TextNode { text })
    }
}

#[cfg(test)]
mod tests {
    #[allow(clippy::wildcard_imports)]
    use super::*;
    use crate::typography::{TextAlign, TextOverflow, TextTone};

    /// 测试用的“未来节点”：带子元素与可选诊断，证明其它文件可以定义节点类别并参与前序校验与
    /// 下转型分派（本切片不把它作为公开节点）。
    struct TestGroup<M: Clone + 'static> {
        children: Vec<Element<M>>,
        message: Option<String>,
    }

    impl<M: Clone + 'static> ElementNode<M> for TestGroup<M> {
        fn diagnostic(&self) -> Option<String> {
            self.message.clone()
        }

        fn children(&self) -> &[Element<M>] {
            &self.children
        }

        fn as_any(&self) -> &dyn Any {
            self
        }

        fn kind(&self) -> &'static str {
            "test-group"
        }
    }

    /// 用测试分组节点包一组子元素。
    fn group<M: Clone + 'static>(children: Vec<Element<M>>, message: Option<&str>) -> Element<M> {
        Element::from_node(TestGroup {
            children,
            message: message.map(str::to_owned),
        })
    }

    #[test]
    fn box_and_text_nodes_keep_payloads_and_report_kind() {
        let boxed: Element<()> = Box::new()
            .background(crate::tokens::BG_SURFACE)
            .child(Box::new().child(Box::new().background(crate::tokens::BG_CANVAS)))
            .into();
        assert_eq!(boxed.node().kind(), "box");
        assert!(boxed.as_box().is_some());
        assert!(boxed.as_text().is_none());
        assert!(boxed.node().children().is_empty());
        assert!(boxed.validate().is_ok());

        let text = Text::body("正文 · 长中文测试")
            .tone(TextTone::Secondary)
            .align(TextAlign::Center)
            .max_lines(2)
            .overflow(TextOverflow::Ellipsis);
        let element: Element<()> = text.clone().into();
        assert_eq!(element.node().kind(), "text");
        assert_eq!(element.as_text(), Some(&text));
        assert!(element.as_box().is_none());
        assert!(element.node().children().is_empty());
        assert!(element.validate().is_ok());
    }

    #[test]
    fn custom_nodes_extend_protocol_for_traversal_and_downcast() {
        let parent: Element<()> = group(
            vec![
                Element::<()>::from(Text::body("正常文本")),
                Element::<()>::diagnostic("子元素诊断"),
            ],
            None,
        );
        assert_eq!(parent.node().kind(), "test-group");
        assert!(
            parent
                .node()
                .as_any()
                .downcast_ref::<TestGroup<()>>()
                .is_some()
        );
        assert_eq!(parent.node().children().len(), 2);
        let error = parent.validate().expect_err("子元素诊断应由前序校验返回");
        assert_eq!(error.message(), "子元素诊断");
    }

    #[test]
    fn dfs_prefers_node_diagnostic_then_children_in_declared_order() {
        // 节点自身的诊断先于其子元素。
        let parent: Element<()> = group(
            vec![Element::<()>::diagnostic("子诊断")],
            Some("父节点诊断"),
        );
        assert_eq!(
            parent.validate().expect_err("父节点诊断").message(),
            "父节点诊断"
        );

        // 深度优先：先完整走完第一个子树，再轮到兄弟。
        let nested: Element<()> = group(
            vec![
                group(
                    vec![
                        Element::<()>::from(Box::new()),
                        group(vec![Element::<()>::diagnostic("深层诊断")], None),
                    ],
                    None,
                ),
                Element::<()>::diagnostic("兄弟后诊断"),
            ],
            None,
        );
        assert_eq!(
            nested.validate().expect_err("深层诊断").message(),
            "深层诊断"
        );

        // 兄弟按声明顺序取第一条。
        let siblings: Element<()> = group(
            vec![
                Element::<()>::diagnostic("第一条"),
                Element::<()>::diagnostic("第二条"),
            ],
            None,
        );
        assert_eq!(siblings.validate().expect_err("第一条").message(), "第一条");
    }

    #[test]
    fn empty_diagnostic_message_still_fails_with_readable_fallback() {
        let element: Element<()> = Element::diagnostic("   ");
        let error = element.validate().expect_err("空白消息仍是一条诊断");
        assert_eq!(error.message(), EMPTY_DIAGNOSTIC);
        assert!(error.message().contains("诊断消息为空"));
    }
}
