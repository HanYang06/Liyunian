// Text 只接受语义 tone / align / wrap / max_lines / overflow；
// 裸字号、裸族名、裸颜色与裸字重都必须不能编译（方法不存在）。
use gelv_ui::Text;

fn main() {
    let _ = Text::body("正文").font_size(14.0);
    let _ = Text::body("正文").font_family("Inter");
    let _ = Text::body("正文").text_color("#ff0000");
    let _ = Text::body("正文").font_weight(600);
}
