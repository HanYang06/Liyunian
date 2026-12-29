#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn export_list_matches_frozen_snapshot() {
    let lib = strip_non_code(&read_public_file("lib.rs"));
    let mut pub_modules: BTreeSet<String> = BTreeSet::new();
    let mut pub_uses: BTreeSet<String> = BTreeSet::new();
    for line in lib.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("pub mod ") {
            pub_modules.insert(rest.trim_end_matches(';').to_string());
        }
        if trimmed.starts_with("pub use ") && trimmed.ends_with(';') {
            pub_uses.insert(trimmed.to_string());
        }
    }
    let expected_modules: BTreeSet<String> = [
        "box_model",
        "element",
        "focus",
        "geometry",
        "icons",
        "image",
        "interaction",
        "layout",
        "metrics",
        "motion",
        "overlays",
        "runtime",
        "scroll",
        "semantics",
        "testing",
        "text_input",
        "theme",
        "time",
        "tokens",
        "typography",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    assert_eq!(
        pub_modules, expected_modules,
        "公开模块清单变了：新增/删除公开模块必须同步更新导出快照并评审"
    );
    let expected_uses: BTreeSet<String> = [
        "pub use accessible_name::AccessibleName;",
        "pub use box_model::{Box, SizeRule};",
        "pub use element::Element;",
        "pub use error::UiError;",
        "pub use focus::{RovingActivation, RovingAxis, RovingFocus};",
        "pub use host::Host;",
        "pub use icons::{Icon, IconSize};",
        "pub use interaction::{FocusScope, InteractionState, Pressable};",
        "pub use layout::{Adaptive, CrossAxis, Frame, Grid, GridTrack, HStack, MainAxis};",
        "pub use layout::{SizeClass, Spacer, SplitDirection, SplitPane, SplitRatio, SplitState, VStack};",
        "pub use metrics::UiScale;",
        "pub use motion::Activity;",
        "pub use motion::{CompletedTransition, DurationRole, EasingCurve, EasingRole, Interpolate};",
        "pub use motion::{ReducedMotion, StandardTransition, Track, TransitionRuntime};",
        "pub use motion::{TransitionStatus, TransitionTiming, TransitionTokens, TransitionView};",
        "pub use overlays::{DismissReason, Modal, OverlayAlign, OverlayPlacement, OverlaySide};",
        "pub use overlays::{Popup, ToastEndReason, ToastHost, ToastHostState};",
        "pub use overlays::{ToastId, ToastSpec, ToastTone, Tooltip};",
        "pub use runtime::{MessageSender, ViewHost};",
        "pub use scroll::ScrollArea;",
        "pub use text_input::{TextInput, TextInputState};",
        "pub use scroll::{ScrollAlign, ScrollAxis, ScrollBarVisibility, ScrollState};",
        "pub use scroll::{VirtualItemHeight, VirtualListState};",
        "pub use virtual_list::VirtualList;",
        "pub use semantics::SemanticId;",
        "pub use theme::Theme;",
        "pub use time::{Clock, ManualClock, SystemClock};",
        "pub use typography::{Text, TextAlign, TextOverflow, TextRole, TextTone, TextWrap};",
    ]
    .into_iter()
    .map(str::to_string)
    .collect();
    assert_eq!(
        pub_uses, expected_uses,
        "根重导出清单变了：新增/删除公开名字必须同步更新导出快照并评审"
    );
    // testing 模块只能由 test-support 特性开启。
    let raw_lib = read_public_file("lib.rs");
    assert!(
        raw_lib.contains("#[cfg(feature = \"test-support\")]\npub mod testing;"),
        "testing 模块必须由 test-support 特性门控"
    );
    // adapter 与 contract 只能私有。
    assert!(lib.contains("mod adapter;"), "adapter 必须以私有模块声明");
    assert!(lib.contains("mod contract;"), "contract 必须以私有模块声明");
    for forbidden in [
        "pub mod adapter",
        "pub mod contract",
        "pub use adapter",
        "pub use contract",
    ] {
        assert!(
            !lib.contains(forbidden),
            "底座适配层不得公开：发现 [{forbidden}]"
        );
    }
}

#[test]
fn public_code_never_mentions_backend_types_or_draw_entrypoints() {
    let forbidden: BTreeSet<&str> = FORBIDDEN_BASE_IDENTIFIERS.into_iter().collect();
    let mut violations = Vec::new();
    for file in PUBLIC_FILES {
        let code = strip_non_code(&read_public_file(file));
        for identifier in identifiers(&code) {
            if forbidden.contains(identifier.as_str()) {
                violations.push(format!("{file}: [{identifier}]"));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "公共代码里出现了底座/绘制标识符（页面可导入的名字里不得有 GPUI 类型或绘制入口）:\n{}",
        violations.join("\n")
    );
}

#[test]
fn public_signatures_never_expose_bare_token_value_types() {
    let forbidden: BTreeSet<&str> = FORBIDDEN_VALUE_TYPES.into_iter().collect();
    let mut violations = Vec::new();
    for file in PUBLIC_FILES {
        let code = strip_non_code(&read_public_file(file));
        for (_, name, signature) in fn_signatures(&code) {
            let stripped = strip_token_generics(&signature_type_text(&signature));
            for identifier in identifiers(&stripped) {
                if forbidden.contains(identifier.as_str()) {
                    violations.push(format!("{file}: fn {name} 暴露了裸值类型 [{identifier}]"));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "公共签名只能按 Token<...> 接受值类型，不得直接暴露裸 Color/Length 等:\n{}",
        violations.join("\n")
    );
}

#[test]
fn style_surface_builders_only_accept_token_handles_and_closed_types() {
    // 样式面签名里去掉 Token<...> 后，只允许出现这些标识符（外加函数名本身）。
    // 排版模块（typography.rs）公开的是平台无关算法与 Text 构建器：它的签名除了 token 句柄与闭集语义类型
    // （TextRole / TextTone / TextAlign / TextWrap / TextOverflow、字体目录/覆盖/运行计划值、Shaper/MeasureShaper/
    // TextMeasure/LeafMeasure 测量扩展点）
    // 之外，还合法地使用文本内容（&str）、几何/计数/布尔（f64、usize、bool、u8、u16、u32、char）、
    // 容器与标准接口（Vec、Option、Result、String、Into、AsRef、Path、dyn）。
    // 裸 Color/Length/FontStack/TextStyle 等值类型仍被上面的全局签名检查与下面的 Text 构建器守卫拒绝。
    let allowed: BTreeSet<&str> = [
        "self",
        "mut",
        "Box",
        "SizeRule",
        "bool",
        "impl",
        "IntoIterator",
        "Item",
        "where",
        "Sized",
        "Clone",
        // 排版模块（typography.rs）的合法词表。
        "str",
        "Text",
        "TextRole",
        "TextTone",
        "TextAlign",
        "TextWrap",
        "TextOverflow",
        "MeasureShaper",
        "TextCluster",
        "ResolvedTextStyle",
        "TextLayoutRequest",
        "TextLayout",
        "TextRunPlan",
        "PlannedRun",
        "LaidOutRun",
        "LineBox",
        "RunKind",
        "TypographyDiagnostic",
        "TypographyError",
        "Shaper",
        "ShapeRequest",
        "ShapeResult",
        "FontCatalog",
        "FontCatalogBuilder",
        "FontFace",
        "FontCoverage",
        "FontSource",
        "Theme",
        "Vec",
        "Option",
        "Result",
        "String",
        "Into",
        "AsRef",
        "Path",
        "dyn",
        "f64",
        "u8",
        "u16",
        "u32",
        "char",
        "usize",
        // Box 核心新增的闭集/协议值对象（只放类型名，不放 f64/f32/String：样式入口仍拒绝裸数字与裸字符串）。
        "Margin",
        "FillWeight",
        "Arc",
        "LeafMeasure",
        "Constraints",
        "MeasureResult",
        "Size",
        "LaidOutBox",
        "Point",
        "Activity",
        // 布局原语（layout.rs）的合法词表：子元素/消息泛型、共享闭集与 AccessibleName。
        "Element",
        "M",
        "MainAxis",
        "CrossAxis",
        "GridTrack",
        "SizeClass",
        "SplitDirection",
        "SplitState",
        "SplitRatio",
        "AccessibleName",
        "f32",
        // 交互原语（interaction.rs）：token 句柄（Token<Length> 经 strip 掉）、闭集角色/状态/语义 id、
        // 内容闭包与激活回调；不含裸数字/裸字符串/裸颜色。
        "InteractionState",
        "ToggleState",
        "Role",
        "SemanticId",
        // 集合位置与数值/范围值（semantics.rs 的闭集语义类型）：Pressable/FocusScope 的
        // `.collection()`/`.range()` 语义附着入口接受它们；它们不是样式值（颜色/长度/字号/间距），
        // 仍由全局裸 token 值类型守卫与样式面守卫拒绝真正的裸样式。
        "Collection",
        "RangeValue",
        "Live",
        "RovingFocus",
        "Fn",
        "static",
        // 文本输入接线（text_input.rs）的原语/句柄与内核类型：公开构造器只接受语义角色/tone、占位文本、
        // 结构布尔、无载荷消息、共享句柄与语义 id；内核方法接受纯数据命令/选区/组合值与注入的 Duration，
        // 不含裸样式（颜色/字号/间距/字体）。
        "TextInput",
        "TextInputState",
        "TextInputModel",
        "EditCommand",
        "EditOutcome",
        "Composition",
        "Selection",
        "Duration",
        "Range",
    ]
    .into_iter()
    .collect();
    let keywords: BTreeSet<&str> = ["pub", "const", "fn", "Self", "async", "move"]
        .into_iter()
        .collect();
    let mut violations = Vec::new();
    for file in STYLE_SURFACE_FILES {
        let code = strip_non_code(&read_public_file(file));
        for (is_public, name, signature) in fn_signatures(&code) {
            if !is_public {
                continue;
            }
            let stripped = strip_token_generics(&signature_type_text(&signature));
            for identifier in identifiers(&stripped) {
                if identifier == name || keywords.contains(identifier.as_str()) {
                    continue;
                }
                if !allowed.contains(identifier.as_str()) {
                    violations.push(format!(
                        "{file}: fn {name} 的参数/返回类型里出现了非白名单标识符 [{identifier}]（裸样式入口？）"
                    ));
                }
            }
        }
    }
    assert!(
        violations.is_empty(),
        "原语构造器只能接受 token 句柄、闭集枚举、结构布尔与子 Box（传裸颜色/裸 padding/裸圆角必须不能编译）:\n{}",
        violations.join("\n")
    );
}

/// Text 原语只暴露语义构造器与五个可调项：方法名与参数类型都必须是闭集语义类型。
#[test]
fn text_builder_exposes_only_semantic_controls() {
    let code = strip_non_code(&read_public_file("typography.rs"));
    let start = code
        .find("impl Text {")
        .expect("typography.rs 应有 impl Text 块");
    let rest = &code[start..];
    let bytes = rest.as_bytes();
    let mut depth = 0i32;
    let mut end = rest.len();
    for (index, byte) in bytes.iter().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    end = index + 1;
                    break;
                }
            }
            _ => {}
        }
    }
    let block = &rest[..end];
    let expected: BTreeSet<&str> = [
        "heading",
        "title",
        "body",
        "bodystrong",
        "label",
        "caption",
        "code",
        "tone",
        "align",
        "wrap",
        "max_lines",
        "overflow",
        "content",
        "role",
        "request",
        "plan",
        "layout",
    ]
    .into_iter()
    .collect();
    let mut public_names = BTreeSet::new();
    let allowed_types: BTreeSet<&str> = [
        "self",
        "mut",
        "Text",
        "TextRole",
        "TextTone",
        "TextAlign",
        "TextWrap",
        "TextOverflow",
        "impl",
        "Into",
        "String",
        "usize",
        "str",
        "TextLayoutRequest",
        "Option",
        "f64",
        "FontCatalog",
        "Theme",
        "TextRunPlan",
        "Shaper",
        "dyn",
        "Result",
        "TextLayout",
        "TypographyError",
    ]
    .into_iter()
    .collect();
    let keywords: BTreeSet<&str> = ["pub", "const", "fn", "Self", "async", "move"]
        .into_iter()
        .collect();
    let mut violations = Vec::new();
    for (is_public, name, signature) in fn_signatures(block) {
        if !is_public {
            continue;
        }
        public_names.insert(name.clone());
        if !expected.contains(name.as_str()) {
            violations.push(format!("Text::{name} 不是语义构造器/可调项/测量方法"));
        }
        let stripped = strip_token_generics(&signature_type_text(&signature));
        for identifier in identifiers(&stripped) {
            if identifier == name || keywords.contains(identifier.as_str()) {
                continue;
            }
            if !allowed_types.contains(identifier.as_str()) {
                violations.push(format!(
                    "Text::{name} 的参数/返回类型出现了非白名单标识符 [{identifier}]"
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "Text 构建器只应暴露语义控件（不允许裸字体/字号/字重/行高/字距/颜色入口）:\n{}",
        violations.join("\n")
    );
    let expected_names: BTreeSet<String> = expected.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        public_names, expected_names,
        "Text 的公开方法集合必须恰好是语义构造器、五个可调项与测量/访问方法"
    );
}

/// ScrollArea 原语只暴露契约 §5.3 的六个构造器/可调项：方法名与参数/返回类型都必须是闭集语义类型
/// （滚动句柄、轴/滚动条闭集枚举、SizeRule、消息 M 与内容子元素 `impl Into<Element<M>>`），
/// 不接受裸颜色/裸尺寸/GPUI 类型/trait object。`pub(crate)` 的 `into_node` 不算公开方法。
#[test]
fn scroll_area_builder_exposes_only_contract_controls() {
    let code = strip_non_code(&read_public_file("scroll.rs"));
    let start = code
        .find("impl<M: Clone + 'static> ScrollArea<M> {")
        .expect("scroll.rs 应有 ScrollArea 的 impl 块");
    let rest = &code[start..];
    let bytes = rest.as_bytes();
    let mut depth = 0i32;
    let mut end = rest.len();
    for (index, byte) in bytes.iter().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    end = index + 1;
                    break;
                }
            }
            _ => {}
        }
    }
    let block = &rest[..end];
    let expected: BTreeSet<&str> = [
        "new",
        "axis",
        "scrollbar",
        "width",
        "height",
        "on_scroll",
        "child",
    ]
    .into_iter()
    .collect();
    let allowed_types: BTreeSet<&str> = [
        "self",
        "mut",
        "ScrollState",
        "ScrollAxis",
        "ScrollBarVisibility",
        "SizeRule",
        "M",
        "impl",
        "Into",
        "Element",
    ]
    .into_iter()
    .collect();
    let keywords: BTreeSet<&str> = ["pub", "const", "fn", "Self", "async", "move"]
        .into_iter()
        .collect();
    let mut public_names = BTreeSet::new();
    let mut violations = Vec::new();
    for (is_public, name, signature) in fn_signatures(block) {
        if !is_public {
            continue;
        }
        public_names.insert(name.clone());
        if !expected.contains(name.as_str()) {
            violations.push(format!("ScrollArea::{name} 不是契约 §5.3 的构造器/可调项"));
        }
        let stripped = strip_token_generics(&signature_type_text(&signature));
        for identifier in identifiers(&stripped) {
            if identifier == name || keywords.contains(identifier.as_str()) {
                continue;
            }
            if !allowed_types.contains(identifier.as_str()) {
                violations.push(format!(
                    "ScrollArea::{name} 的参数/返回类型出现了非白名单标识符 [{identifier}]"
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "ScrollArea 只应暴露契约 §5.3 的闭集控件（不接受裸颜色/裸尺寸/GPUI 类型/trait object）:\n{}",
        violations.join("\n")
    );
    let expected_names: BTreeSet<String> = expected.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        public_names, expected_names,
        "ScrollArea 的公开方法集合必须恰好是 new/axis/scrollbar/width/height/on_scroll/child"
    );
}

/// ImageView 低层公开图像原语只暴露 contract §5.1 Image 的一对一构造器/可调项：方法名与参数/返回类型
/// 必须是闭集语义类型（ImageSource、AccessibleName、ImageFit、Token<Length> 经 strip、SizeRule、消息 M、
/// `impl Into<AccessibleName>`），不接受裸颜色/裸尺寸/裸字符串宽度/GPUI 类型；新方法必须同步更新本守卫。
#[test]
fn image_view_builder_exposes_only_contract_controls() {
    let code = strip_non_code(&read_public_file("image.rs"));
    let start = code
        .find("impl<M: Clone + 'static> ImageView<M> {")
        .expect("image.rs 应有 ImageView 的 impl 块");
    let rest = &code[start..];
    let bytes = rest.as_bytes();
    let mut depth = 0i32;
    let mut end = rest.len();
    for (index, byte) in bytes.iter().enumerate() {
        match byte {
            b'{' => depth += 1,
            b'}' => {
                depth -= 1;
                if depth == 0 {
                    end = index + 1;
                    break;
                }
            }
            _ => {}
        }
    }
    let block = &rest[..end];
    let expected: BTreeSet<&str> = [
        "new",
        "decorative",
        "fit",
        "radius",
        "width",
        "height",
        "on_load",
        "on_error",
    ]
    .into_iter()
    .collect();
    let allowed_types: BTreeSet<&str> = [
        "self",
        "mut",
        "ImageView",
        "M",
        "ImageSource",
        "AccessibleName",
        "impl",
        "Into",
        "ImageFit",
        "SizeRule",
    ]
    .into_iter()
    .collect();
    let keywords: BTreeSet<&str> = ["pub", "const", "fn", "Self", "async", "move"]
        .into_iter()
        .collect();
    let mut public_names = BTreeSet::new();
    let mut violations = Vec::new();
    for (is_public, name, signature) in fn_signatures(block) {
        if !is_public {
            continue;
        }
        public_names.insert(name.clone());
        if !expected.contains(name.as_str()) {
            violations.push(format!(
                "ImageView::{name} 不是契约 §5.1 Image 的一对一入口"
            ));
        }
        let stripped = strip_token_generics(&signature_type_text(&signature));
        for identifier in identifiers(&stripped) {
            if identifier == name || keywords.contains(identifier.as_str()) {
                continue;
            }
            if !allowed_types.contains(identifier.as_str()) {
                violations.push(format!(
                    "ImageView::{name} 的参数/返回类型出现了非白名单标识符 [{identifier}]"
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "ImageView 只应暴露闭集语义控件（不接受裸颜色/裸尺寸/裸字符串宽度/GPUI 类型）:\n{}",
        violations.join("\n")
    );
    let expected_names: BTreeSet<String> = expected.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        public_names, expected_names,
        "ImageView 的公开方法集合必须恰好是 new/decorative/fit/radius/width/height/on_load/on_error"
    );
    // 公开低层原语必须可转成 Element<M>（M5 Image 组件包装依赖 From/Into）。
    assert!(
        code.contains("impl<M: Clone + 'static> From<ImageView<M>> for Element<M>"),
        "ImageView 必须提供 From<ImageView<M>> for Element<M>"
    );
}

/// `ScrollNode` 与运行协议（`scroll_wiring`）保持 crate 私有：公开面只有 `ScrollArea`；滚动条绘制与
/// GPUI 事件接入由后续运行时任务消费 crate 内协议。
#[test]
fn scroll_node_protocol_and_wiring_stay_crate_private() {
    let lib = strip_non_code(&read_public_file("lib.rs"));
    assert!(
        lib.contains("mod scroll_wiring;"),
        "scroll_wiring 应以私有模块声明"
    );
    for forbidden in [
        "pub mod scroll_wiring",
        "pub use scroll_wiring",
        "pub use crate::scroll_wiring",
    ] {
        assert!(
            !lib.contains(forbidden),
            "运行协议不得公开：发现 [{forbidden}]"
        );
    }
    assert!(
        !PUBLIC_FILES.contains(&"scroll_wiring.rs"),
        "scroll_wiring.rs 保持 crate 私有，不列入公共源文件清单"
    );

    let code = strip_non_code(&read_public_file("scroll.rs"));
    assert!(
        code.contains("pub struct ScrollArea<M: Clone + 'static> {"),
        "ScrollArea 应是 scroll.rs 的公开项"
    );
    assert!(
        code.contains("pub(crate) struct ScrollNode<M: Clone + 'static>"),
        "ScrollNode 应存在且保持 crate 私有"
    );
    assert!(!code.contains("pub struct ScrollNode"));
    for accessor in [
        "pub(crate) fn state(&self)",
        "pub(crate) fn axis(&self)",
        "pub(crate) fn scrollbar(&self)",
        "pub(crate) fn width(&self)",
        "pub(crate) fn height(&self)",
        "pub(crate) fn on_scroll(&self)",
        "pub(crate) fn content(&self)",
        "pub(crate) fn into_node(self)",
        "pub(crate) fn as_scroll(&self)",
    ] {
        assert!(code.contains(accessor), "缺少 crate 内访问点 {accessor}");
    }
    for leaked in ["pub fn into_node", "pub fn as_scroll"] {
        assert!(
            !code.contains(leaked),
            "ScrollNode 访问器不得公开：发现 [{leaked}]"
        );
    }
}
