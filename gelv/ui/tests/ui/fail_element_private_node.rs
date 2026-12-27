//! 页面不能访问或匹配 `Element` 的私有节点：字段、crate 内访问方法与节点协议都不可见。
use gelv_ui::Element;

fn main() {
    let element: Element<()> = Element::diagnostic("x");
    let _ = &element.node;
    let _ = element.node();
    let Element { node: _ } = element;
}
