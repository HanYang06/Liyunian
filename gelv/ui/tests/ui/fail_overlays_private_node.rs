//! 页面不能导入或命名浮层节点类型：PopupNode/ModalNode/TooltipNode/ToastHostNode 保持 crate 私有，
//! 运行时在 crate 内通过 Element::node().as_any().downcast_ref 分派。
use gelv_ui::overlays::{ModalNode, PopupNode, ToastHostNode, TooltipNode};

fn main() {
    let _ = std::any::type_name::<PopupNode<()>>();
    let _ = std::any::type_name::<ModalNode<()>>();
    let _ = std::any::type_name::<TooltipNode<()>>();
    let _ = std::any::type_name::<ToastHostNode<()>>();
}
