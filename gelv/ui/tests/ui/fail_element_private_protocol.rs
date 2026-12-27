//! 私有节点协议（`ElementNode`）与具体节点类型（`TextNode` 等）不得从页面可见路径导入。
use gelv_ui::element::{ElementNode, TextNode};

fn main() {
    let _ = std::mem::size_of::<TextNode>();
    let _: Option<&dyn ElementNode<()>> = None;
}
