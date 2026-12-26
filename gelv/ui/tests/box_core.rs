#![allow(
    clippy::doc_markdown,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::too_many_lines,
    clippy::float_cmp
)]
//! Box 核心纯几何测试（不打开窗口）：只走公开 API。
//!
//! 覆盖：嵌套 padding/border/margin、Hug/Fill/Fixed + min/max、margin 不合并、裁剪与命中一致、
//! 基线、出流（offset 与 out_of_flow）、根盒视口语义、同输入同结果。物理像素取整与子项排列钩子
//! 的协议级测试在 `box_model.rs` 单元测试里（不依赖 GPUI 的公开协议仍可测）。

use std::sync::Arc;

use gelv_theme::ThemeProfile;
use gelv_ui::box_model::{
    Constraints, FillWeight, IntrinsicSize, LeafMeasure, Margin, MeasureResult, Overflow,
};
use gelv_ui::geometry::{Point, Rect, Size};
use gelv_ui::{Box, SizeRule, Theme, tokens};

/// 仓库真实浅色主题（不弹窗）。
fn theme() -> Theme {
    gelv_ui::testing::repository_theme(ThemeProfile::Light).expect("仓库真实主题必须能准备")
}

fn approx(actual: f64, expected: f64) -> bool {
    (actual - expected).abs() < 1e-6
}

/// 测试用叶内容：等宽按字换行文本，模拟排版层提供的测量结果。
struct WrapText {
    chars: usize,
    char_width: f64,
    line_height: f64,
    baseline: f64,
    nowrap: bool,
}

impl WrapText {
    fn new(chars: usize) -> Self {
        Self {
            chars,
            char_width: 8.0,
            line_height: 20.0,
            baseline: 15.0,
            nowrap: false,
        }
    }
}

impl LeafMeasure for WrapText {
    fn measure(&self, constraints: Constraints) -> MeasureResult {
        let natural = self.chars as f64 * self.char_width;
        let limit = constraints.max_width.min(constraints.available_width);
        let width = if self.nowrap || limit.is_infinite() {
            natural
        } else {
            natural.min(limit)
        };
        let lines = if self.nowrap || width <= 0.0 {
            1.0
        } else {
            (natural / width).ceil().max(1.0)
        };
        MeasureResult {
            size: Size::new(width, lines * self.line_height),
            baseline: self.baseline,
            has_baseline: true,
            intrinsic: IntrinsicSize {
                min_width: self.char_width,
                max_width: natural,
            },
            overflow: Overflow::default(),
        }
    }
}

#[test]
fn nested_padding_border_and_margin_geometry() {
    let theme = theme();
    let outer = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .padding(tokens::SPACE_3)
        .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
        .margin(Margin::all(tokens::SPACE_1))
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_8))
                .height(SizeRule::fixed(tokens::SPACE_7))
                .padding(tokens::SPACE_2)
                .border(tokens::BORDER_DEFAULT, tokens::BORDER_2)
                .margin(Margin::new(
                    tokens::SPACE_1,
                    tokens::SPACE_3,
                    tokens::SPACE_2,
                    tokens::SPACE_3,
                ))
                .child(
                    Box::new()
                        .width(SizeRule::fixed(tokens::SPACE_6))
                        .height(SizeRule::fixed(tokens::SPACE_5)),
                ),
        );
    let layout = Box::new()
        .margin(Margin::all(tokens::SPACE_6))
        .child(outer)
        .layout(&theme, Size::new(400.0, 300.0));
    // 根盒的 margin 不参与定位：根从 (0, 0) 起铺满视口。
    assert_eq!(
        layout.geometry.border_box,
        Rect::new(0.0, 0.0, 400.0, 300.0)
    );
    let outer = &layout.children[0];
    // outer 是流内子项：自身 margin 左上 2dp 把 border box 推到 (2, 2)。
    assert_eq!(outer.geometry.border_box, Rect::new(2.0, 2.0, 96.0, 96.0));
    // padding box 内缩边框 1dp；content box 再内缩 padding 8dp。
    assert_eq!(outer.geometry.padding_box, Rect::new(3.0, 3.0, 94.0, 94.0));
    assert_eq!(
        outer.geometry.content_box,
        Rect::new(11.0, 11.0, 78.0, 78.0)
    );
    let child = &outer.children[0];
    // 子项 border box = 父 content 原点 + 自身 margin 左上 (8, 2) = (19, 13)。
    assert_eq!(child.geometry.border_box, Rect::new(19.0, 13.0, 48.0, 32.0));
    assert_eq!(
        child.geometry.padding_box,
        Rect::new(21.0, 15.0, 44.0, 28.0)
    );
    assert_eq!(
        child.geometry.content_box,
        Rect::new(25.0, 19.0, 36.0, 20.0)
    );
    let grandchild = &child.children[0];
    assert_eq!(
        grandchild.geometry.border_box,
        Rect::new(25.0, 19.0, 24.0, 16.0)
    );
    // margin 不参与背景/裁剪/命中：out-of-box 的 margin 区不在本盒 hit_rect 内。
    assert_eq!(child.geometry.hit_rect, child.geometry.border_box);
    // margin 不改变本盒命中范围：margin 区域命中父盒。
    let hit = layout.hit_test(Point::new(15.0, 8.0)).expect("父盒命中");
    assert_eq!(hit.geometry.border_box, outer.geometry.border_box);
}

#[test]
fn hug_wraps_text_at_finite_width_and_height_tracks_lines() {
    let theme = theme();
    // 20 字 × 8dp = 160dp 自然宽；父固定 96dp、padding 8dp → 内容宽 80dp，换 2 行。
    let text = Box::new()
        .width(SizeRule::hug())
        .height(SizeRule::hug())
        .content(Arc::new(WrapText::new(20)));
    let card = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::hug())
        .padding(tokens::SPACE_3)
        .child(text);
    let layout = Box::new()
        .child(card)
        .layout(&theme, Size::new(400.0, 300.0));
    let card = &layout.children[0];
    assert!(approx(card.geometry.border_box.size.width, 96.0));
    assert!(approx(card.geometry.border_box.size.height, 56.0));
    let text = &card.children[0];
    assert!(approx(text.geometry.border_box.origin.x, 8.0));
    assert!(approx(text.geometry.border_box.size.width, 80.0));
    assert!(approx(text.geometry.border_box.size.height, 40.0));
    // 文本 Hug 在更窄的容器里继续收窄：父内容 32dp → 每行 4 字、共 5 行 100dp 高。
    let narrow = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_7))
        .height(SizeRule::hug())
        .child(
            Box::new()
                .width(SizeRule::hug())
                .height(SizeRule::hug())
                .content(Arc::new(WrapText::new(20))),
        );
    let layout = Box::new()
        .child(narrow)
        .layout(&theme, Size::new(400.0, 300.0));
    let narrow = &layout.children[0];
    assert!(approx(narrow.geometry.border_box.size.width, 32.0));
    assert!(approx(narrow.geometry.border_box.size.height, 100.0));
}

#[test]
fn fixed_fill_and_min_max_clamp_consistently() {
    let theme = theme();
    // Fixed 先取 token 值，再夹进自身 min/max。
    let clamped = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .max_width(tokens::SPACE_9)
        .height(SizeRule::fixed(tokens::SPACE_7))
        .min_height(tokens::SPACE_8);
    let m = clamped.measure(
        &theme,
        Constraints {
            min_width: 0.0,
            max_width: f64::INFINITY,
            min_height: 0.0,
            max_height: f64::INFINITY,
            available_width: 400.0,
            available_height: 400.0,
        },
    );
    assert!(approx(m.size.width, 64.0));
    assert!(approx(m.size.height, 48.0));
    assert!(approx(m.overflow.width, 0.0));
    // Fill 在显式定位模式里填满父 content box。
    let fill = Box::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::TWO));
    let parent = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .padding(tokens::SPACE_3)
        .child(fill);
    let layout = Box::new()
        .child(parent)
        .layout(&theme, Size::new(400.0, 300.0));
    let parent = &layout.children[0];
    let fill = &parent.children[0];
    assert_eq!(fill.geometry.border_box, Rect::new(8.0, 8.0, 80.0, 80.0));
    // Fill 受 min/max 夹取：父内容 80dp，子项 min 96dp → 保留最小并报告 16dp 溢出。
    let squeezed = Box::new()
        .width(SizeRule::fill(FillWeight::ONE))
        .min_width(tokens::SPACE_10)
        .height(SizeRule::fixed(tokens::SPACE_7));
    let parent = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .padding(tokens::SPACE_3)
        .child(squeezed);
    let layout = Box::new()
        .child(parent)
        .layout(&theme, Size::new(400.0, 300.0));
    let parent = &layout.children[0];
    let squeezed = &parent.children[0];
    assert!(approx(squeezed.geometry.border_box.size.width, 96.0));
    assert_eq!(squeezed.geometry.overflow.width, 16.0);
    assert!(parent.geometry.overflow.width >= 16.0 - 1e-6);
    // 约束本身放不下最小尺寸：保留最小、不静默压扁。
    let m = Box::new()
        .width(SizeRule::hug())
        .min_width(tokens::SPACE_10)
        .height(SizeRule::fixed(tokens::SPACE_5))
        .measure(
            &theme,
            Constraints {
                min_width: 0.0,
                max_width: 32.0,
                min_height: 0.0,
                max_height: 400.0,
                available_width: 32.0,
                available_height: 400.0,
            },
        );
    assert!(approx(m.size.width, 96.0));
    assert!(m.overflow.width >= 64.0 - 1e-6);
    // 权重是闭集/简单整数，不是长度。
    assert_eq!(FillWeight::new(0).value(), 1);
    assert_eq!(FillWeight::TWO.value(), 2);
    assert_eq!(FillWeight::new(7).value(), 7);
    assert_eq!(
        SizeRule::fill(FillWeight::TWO),
        SizeRule::Fill(FillWeight::TWO)
    );
    assert_eq!(SizeRule::hug(), SizeRule::Hug);
}

#[test]
fn hug_excludes_out_of_flow_and_offset_children() {
    let theme = theme();
    let parent = Box::new()
        .width(SizeRule::hug())
        .height(SizeRule::hug())
        .padding(tokens::SPACE_3)
        .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
        .child(
            Box::new()
                .offset(tokens::SPACE_6, tokens::SPACE_6)
                .width(SizeRule::fixed(tokens::SPACE_8))
                .height(SizeRule::fixed(tokens::SPACE_7)),
        )
        .child(
            Box::new()
                .out_of_flow(tokens::SPACE_6, tokens::SPACE_6)
                .width(SizeRule::fixed(tokens::SPACE_8))
                .height(SizeRule::fixed(tokens::SPACE_7)),
        )
        .child(
            Box::new()
                .margin(Margin::new(
                    tokens::SPACE_1,
                    tokens::SPACE_0,
                    tokens::SPACE_2,
                    tokens::SPACE_0,
                ))
                .width(SizeRule::fixed(tokens::SPACE_6))
                .height(SizeRule::fixed(tokens::SPACE_5)),
        );
    let layout = Box::new()
        .child(parent)
        .layout(&theme, Size::new(400.0, 300.0));
    let parent = &layout.children[0];
    // 出流子项不参与 Hug：流内子项 24×16 加自身 margin 上下 2+4，再加 padding+border 两侧 9+9。
    assert!(approx(parent.geometry.border_box.size.width, 24.0 + 18.0));
    assert!(approx(
        parent.geometry.border_box.size.height,
        16.0 + 6.0 + 18.0
    ));
    // 流内子项位置：content 原点 (9,9) + margin top 2 = (9, 11)。
    assert_eq!(
        parent.children[2].geometry.border_box.origin,
        Point::new(9.0, 11.0)
    );
    // offset 子项：相对父 content 原点 (9,9) + (24,24) = (33,33)。
    assert_eq!(
        parent.children[0].geometry.border_box.origin,
        Point::new(33.0, 33.0)
    );
    // out_of_flow 子项：相对父 padding box 原点 (1,1) + (24,24) = (25,25)。
    assert_eq!(
        parent.children[1].geometry.border_box.origin,
        Point::new(25.0, 25.0)
    );
    // 两者都是出流：不产生父盒基线。
    assert!(!parent.geometry.has_baseline);
    assert!(approx(
        parent.geometry.baseline,
        parent.geometry.border_box.bottom()
    ));
}

#[test]
fn margin_does_not_collapse_and_is_not_hittable() {
    let theme = theme();
    let parent = Box::new()
        .width(SizeRule::hug())
        .height(SizeRule::hug())
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_6))
                .height(SizeRule::fixed(tokens::SPACE_6))
                .margin(Margin::new(
                    tokens::SPACE_1,
                    tokens::SPACE_2,
                    tokens::SPACE_3,
                    tokens::SPACE_2,
                )),
        )
        .child(
            Box::new()
                .offset(tokens::SPACE_9, tokens::SPACE_0)
                .width(SizeRule::fixed(tokens::SPACE_5))
                .height(SizeRule::fixed(tokens::SPACE_5))
                .margin(Margin::new(
                    tokens::SPACE_3,
                    tokens::SPACE_0,
                    tokens::SPACE_0,
                    tokens::SPACE_0,
                )),
        );
    let layout = Box::new()
        .child(parent)
        .layout(&theme, Size::new(400.0, 300.0));
    let parent = &layout.children[0];
    // 流内子项：margin 上 2 下 8 → 高 24+10=34；左右各 4 → 宽 32。
    // offset 子项是出流：它的 margin 不计入父 Hug。
    assert!(approx(parent.geometry.border_box.size.width, 32.0));
    assert!(approx(parent.geometry.border_box.size.height, 34.0));
    let child = &parent.children[0];
    assert_eq!(child.geometry.border_box, Rect::new(4.0, 2.0, 24.0, 24.0));
    // margin 区域不命中子项：命中父盒。
    let hit = layout.hit_test(Point::new(2.0, 2.0)).expect("命中父盒");
    assert_eq!(hit.geometry.border_box, parent.geometry.border_box);
    // 子项内部命中子项。
    let hit = layout.hit_test(Point::new(10.0, 10.0)).expect("命中子项");
    assert_eq!(hit.geometry.border_box, child.geometry.border_box);
}

#[test]
fn clip_affects_draw_and_hit_with_the_same_padding_box_rectangle() {
    let theme = theme();
    let clipped = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .border(tokens::BORDER_SUBTLE, tokens::BORDER_1)
        .padding(tokens::SPACE_3)
        .clip(true)
        .child(
            Box::new()
                .offset(tokens::SPACE_3, tokens::SPACE_3)
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_7)),
        );
    let layout = Box::new()
        .child(clipped)
        .layout(&theme, Size::new(400.0, 300.0));
    let parent = &layout.children[0];
    let child = &parent.children[0];
    assert_eq!(
        parent.geometry.clip_rect,
        Some(Rect::new(1.0, 1.0, 94.0, 94.0))
    );
    assert!(approx(child.geometry.border_box.right(), 113.0));
    // 子项 hit_rect = border box ∩ 父有效裁剪（= padding box，右缘 95）。
    assert_eq!(child.geometry.hit_rect, Rect::new(17.0, 17.0, 78.0, 32.0));
    // 被裁掉的部分不可命中：落在父边框环 → 命中父盒。
    let hit = layout.hit_test(Point::new(95.5, 20.0)).expect("父盒命中");
    assert_eq!(hit.geometry.border_box, parent.geometry.border_box);
    // 裁剪区内命中子项。
    let hit = layout.hit_test(Point::new(20.0, 20.0)).expect("子项命中");
    assert_eq!(hit.geometry.border_box, child.geometry.border_box);
    // 父自己的边框环仍命中父盒（本盒 clip 只裁子项与子树）。
    let hit = layout.hit_test(Point::new(0.5, 50.0)).expect("父边框命中");
    assert_eq!(hit.geometry.border_box, parent.geometry.border_box);
    // 未开启 clip 的同形状父盒：子项溢出部分可命中。
    let unclipped = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .border(tokens::BORDER_SUBTLE, tokens::BORDER_1)
        .padding(tokens::SPACE_3)
        .child(
            Box::new()
                .offset(tokens::SPACE_3, tokens::SPACE_3)
                .width(SizeRule::fixed(tokens::SPACE_10))
                .height(SizeRule::fixed(tokens::SPACE_7)),
        );
    let layout = Box::new()
        .child(unclipped)
        .layout(&theme, Size::new(400.0, 300.0));
    let hit = layout
        .hit_test(Point::new(105.0, 20.0))
        .expect("溢出子项命中");
    assert_eq!(hit.geometry.border_box, Rect::new(17.0, 17.0, 96.0, 32.0));
}

#[test]
fn rounded_parent_does_not_shrink_hit_or_clip_rectangle() {
    let theme = theme();
    let rounded = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .radius(tokens::RADIUS_FULL)
        .clip(true)
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_7))
                .height(SizeRule::fixed(tokens::SPACE_7)),
        );
    let layout = Box::new()
        .child(rounded)
        .layout(&theme, Size::new(400.0, 300.0));
    let parent = &layout.children[0];
    let child = &parent.children[0];
    // 圆角夹到 48dp，但裁剪仍是矩形 padding box。
    assert!(approx(
        parent.geometry.clip_rect.expect("clip").size.width,
        96.0
    ));
    assert!(approx(child.geometry.hit_rect.size.width, 32.0));
    // 子方块占据圆角外的左上角：矩形 clip 不切圆角，命中子项。
    let hit = layout.hit_test(Point::new(1.0, 1.0)).expect("子项命中");
    assert_eq!(hit.geometry.border_box, child.geometry.border_box);
    // 父圆角外的右上角仍在父命中矩形内（圆角不缩小命中范围）。
    let hit = layout
        .hit_test(Point::new(95.0, 0.5))
        .expect("圆角外角仍命中父盒");
    assert_eq!(hit.geometry.border_box, parent.geometry.border_box);
}

#[test]
fn baseline_comes_from_first_child_content_or_falls_back_to_border_bottom() {
    let theme = theme();
    let leaf = || Arc::new(WrapText::new(4)) as Arc<dyn LeafMeasure>;
    let wrapper = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_10))
        .padding(tokens::SPACE_3)
        .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
        .child(
            Box::new()
                .width(SizeRule::fixed(tokens::SPACE_6))
                .height(SizeRule::fixed(tokens::SPACE_6)),
        )
        .child(
            Box::new()
                .width(SizeRule::hug())
                .height(SizeRule::hug())
                .content(leaf()),
        );
    let layout = Box::new()
        .child(wrapper)
        .layout(&theme, Size::new(400.0, 300.0));
    let wrapper = &layout.children[0];
    // 无基线子项被跳过；第二个子项在 content 原点 (9,9)，内容基线 15 → 父基线 24。
    assert!(wrapper.geometry.has_baseline);
    assert!(approx(wrapper.geometry.baseline, 24.0));
    assert!(!wrapper.children[0].geometry.has_baseline);
    assert!(approx(
        wrapper.children[0].geometry.baseline,
        wrapper.children[0].geometry.border_box.bottom()
    ));
    assert!(wrapper.children[1].geometry.has_baseline);
    assert!(approx(wrapper.children[1].geometry.baseline, 24.0));
    // 没有内容基线时退到 border box 底边。
    let plain = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_9))
        .height(SizeRule::fixed(tokens::SPACE_8));
    let layout = Box::new()
        .child(plain)
        .layout(&theme, Size::new(400.0, 300.0));
    let plain = &layout.children[0];
    assert!(!plain.geometry.has_baseline);
    assert!(approx(
        plain.geometry.baseline,
        plain.geometry.border_box.bottom()
    ));
}

#[test]
fn root_rules_and_determinism_hold() {
    let theme = theme();
    // 根未指定宽高：铺满有效 dp 视口；根 margin 不参与定位。
    let root = Box::new().margin(Margin::all(tokens::SPACE_6));
    let layout = root.layout(&theme, Size::new(640.0, 480.0));
    assert_eq!(
        layout.geometry.border_box,
        Rect::new(0.0, 0.0, 640.0, 480.0)
    );
    assert_eq!(layout.geometry.hit_rect, Rect::new(0.0, 0.0, 640.0, 480.0));
    // 根 Fixed：从 (0,0) 起取固定尺寸。
    let fixed = Box::new()
        .width(SizeRule::fixed(tokens::SPACE_10))
        .height(SizeRule::fixed(tokens::SPACE_7));
    let layout = fixed.layout(&theme, Size::new(640.0, 480.0));
    assert_eq!(layout.geometry.border_box, Rect::new(0.0, 0.0, 96.0, 32.0));
    // 根 Hug：按内容尺寸；基线来自叶内容。
    let hug = Box::new()
        .width(SizeRule::hug())
        .height(SizeRule::hug())
        .content(Arc::new(WrapText::new(5)));
    let layout = hug.layout(&theme, Size::new(640.0, 480.0));
    assert!(approx(layout.geometry.border_box.size.width, 40.0));
    assert!(approx(layout.geometry.border_box.size.height, 20.0));
    assert!(approx(layout.geometry.baseline, 15.0));
    // 同输入同结果：重复布局的几何完全相同。
    let scene = Box::new().child(
        Box::new()
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::hug())
            .padding(tokens::SPACE_3)
            .child(
                Box::new()
                    .width(SizeRule::hug())
                    .height(SizeRule::hug())
                    .content(Arc::new(WrapText::new(20))),
            ),
    );
    let first = scene.layout(&theme, Size::new(640.0, 480.0));
    let second = scene.layout(&theme, Size::new(640.0, 480.0));
    assert_eq!(first.geometry, second.geometry);
    assert_eq!(first.children[0].geometry, second.children[0].geometry);
    assert_eq!(
        first.children[0].children[0].geometry,
        second.children[0].children[0].geometry
    );
}

#[test]
fn hit_test_returns_none_outside_geometry_and_deepest_topmost_inside() {
    let theme = theme();
    let scene = Box::new().child(
        Box::new()
            .width(SizeRule::fixed(tokens::SPACE_10))
            .height(SizeRule::fixed(tokens::SPACE_10))
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_7))
                    .height(SizeRule::fixed(tokens::SPACE_7)),
            )
            .child(
                Box::new()
                    .width(SizeRule::fixed(tokens::SPACE_6))
                    .height(SizeRule::fixed(tokens::SPACE_6)),
            ),
    );
    let layout = scene.layout(&theme, Size::new(400.0, 300.0));
    // 视口外不命中。
    assert!(layout.hit_test(Point::new(400.0, 300.0)).is_none());
    assert!(layout.hit_test(Point::new(-1.0, 10.0)).is_none());
    // 两个子项重叠时命中后加入（最后绘制、最上层）的子项。
    let hit = layout.hit_test(Point::new(4.0, 4.0)).expect("重叠区命中");
    assert!(approx(hit.geometry.border_box.size.width, 24.0));
    // 只有第一个子项覆盖的区域命中第一个子项。
    let hit = layout
        .hit_test(Point::new(28.0, 4.0))
        .expect("第一子项独有区命中");
    assert!(approx(hit.geometry.border_box.size.width, 32.0));
}
