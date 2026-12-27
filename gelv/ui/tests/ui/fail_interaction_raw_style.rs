// 传裸 f32 给 Pressable::focus_radius：应报类型不符（期望 Token<Length>，找到 f32）。
use gelv_ui::{Element, Pressable};

fn main() {
    let _: Element<()> = Pressable::new(|_| Element::diagnostic("x"))
        .focus_radius(4.0)
        .into();
}
