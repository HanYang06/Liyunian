//! `M: Clone + 'static` 是 `Element<M>` 的约束：非 `Clone` 的消息类型不能构造元素。
use gelv_ui::Element;

struct NotClone;

fn main() {
    let _: Element<NotClone> = Element::diagnostic("x");
}
