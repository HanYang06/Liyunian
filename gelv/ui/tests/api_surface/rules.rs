#[allow(clippy::wildcard_imports)]
use super::*;

#[test]
fn private_internal_modules_are_the_only_place_with_backend_code() {
    // 反向确认：adapter 目录确实使用了 gpui（它不是空壳），而公共文件一个都没有。
    let adapter_files: Vec<String> = fs::read_dir(module_source_path("adapter"))
        .expect("adapter 目录存在")
        .filter_map(std::result::Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    assert!(adapter_files.iter().any(|name| name == "app.rs"));
    assert!(adapter_files.iter().any(|name| name == "paint.rs"));
    assert!(adapter_files.iter().any(|name| name == "fonts.rs"));
    let adapter_code = read_public_file("adapter/app.rs") + &read_public_file("adapter/paint.rs");
    assert!(
        adapter_code.contains("gpui"),
        "adapter 模块应是对 GPUI 的真实封装"
    );
}

#[test]
fn element_is_exempt_from_backend_identifier_ban_but_gpui_types_stay_forbidden() {
    let forbidden: BTreeSet<&str> = FORBIDDEN_BASE_IDENTIFIERS.into_iter().collect();
    assert!(
        !forbidden.contains("Element"),
        "本地的 Element<M> 按 lead 裁定豁免裸标识符检查"
    );
    for kept in [
        "gpui",
        "gpui_platform",
        "ElementId",
        "AnyElement",
        "IntoElement",
        "Styled",
        "Stateful",
        "AnyWindowHandle",
        "FocusHandle",
    ] {
        assert!(
            forbidden.contains(kept),
            "底座标识符 [{kept}] 必须保留在禁令里"
        );
    }
    // 在本地的 Element 类型与调用形状上扫描：不应命中底座禁令。
    let allowed = strip_non_code(
        "pub struct Element<M: Clone + 'static> { node: u8 } pub fn view() -> Element<Msg> { Element::diagnostic(\"x\") }",
    );
    let local_hits: Vec<String> = identifiers(&allowed)
        .into_iter()
        .filter(|identifier| forbidden.contains(identifier.as_str()))
        .collect();
    assert!(
        local_hits.is_empty(),
        "本地 Element 的合法用法不应被禁：{local_hits:?}"
    );
    // 合成一段泄漏 GPUI 类型/绘制入口的公共代码：扫描必须仍能命中它们。
    let leaked = strip_non_code(
        "pub fn leak(window: &gpui::Window, element: &mut IntoElement) -> ElementId { let _ = Styled::id; ElementId::new() }",
    );
    let leaked_hits: BTreeSet<String> = identifiers(&leaked)
        .into_iter()
        .filter(|identifier| forbidden.contains(identifier.as_str()))
        .collect();
    let expected: BTreeSet<String> = ["ElementId", "IntoElement", "Styled", "gpui"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        leaked_hits, expected,
        "gpui/IntoElement/Styled/ElementId 等底座名字必须仍被扫描命中"
    );
}

#[test]
fn element_module_exports_only_element_and_keeps_node_protocol_crate_private() {
    let code = strip_non_code(&read_public_file("element.rs"));
    let top_level_pub: Vec<&str> = code
        .lines()
        .filter(|line| line.starts_with("pub ") && !line.starts_with("pub use "))
        .map(str::trim)
        .collect();
    assert_eq!(
        top_level_pub,
        ["pub struct Element<M: Clone + 'static> {"],
        "element.rs 的公开项只允许是 Element"
    );
    for needle in [
        "pub trait ",
        "pub enum ",
        "pub type ",
        "pub const ",
        "pub static ",
        "pub mod ",
        "pub use ",
    ] {
        assert!(!code.contains(needle), "element.rs 不应出现 [{needle}]");
    }
    assert!(
        code.contains("pub(crate) trait ElementNode<M: Clone + 'static>: 'static"),
        "节点协议 ElementNode 应存在且保持 crate 私有"
    );
    for internal in [
        "struct BoxNode {",
        "struct TextNode {",
        "struct DiagnosticNode {",
    ] {
        assert!(code.contains(internal), "缺少内部节点 {internal}");
    }
    for accessor in [
        "pub(crate) fn node(&self)",
        "pub(crate) fn as_box(&self)",
        "pub(crate) fn as_text(&self)",
        "pub(crate) fn from_node<N>",
    ] {
        assert!(code.contains(accessor), "缺少 crate 内访问点 {accessor}");
    }
    assert!(!code.contains("pub fn from_node"));
    assert!(!code.contains("pub fn as_box"));
    assert!(!code.contains("pub fn as_text"));
    assert!(!code.contains("pub trait ElementNode"));
}

#[test]
fn interaction_module_exposes_only_primitives_and_keeps_nodes_crate_private() {
    let code = strip_non_code(&read_public_file("interaction.rs"));
    let top_level_pub: Vec<&str> = code
        .lines()
        .filter(|line| line.starts_with("pub ") && !line.starts_with("pub use "))
        .map(str::trim)
        .collect();
    assert_eq!(
        top_level_pub,
        [
            "pub struct InteractionState {",
            "pub struct Pressable<M: Clone + 'static> {",
            "pub struct FocusScope<M: Clone + 'static> {",
        ],
        "interaction.rs 的公开项只允许是 InteractionState/Pressable/FocusScope（节点类型保持 crate 私有）"
    );
    for needle in [
        "pub trait ",
        "pub enum ",
        "pub type ",
        "pub const ",
        "pub static ",
        "pub mod ",
    ] {
        assert!(!code.contains(needle), "interaction.rs 不应出现 [{needle}]");
    }
    let reexported: BTreeSet<String> = code
        .lines()
        .filter_map(|line| line.strip_prefix("pub use "))
        .map(|line| {
            line.trim_end_matches(';')
                .rsplit("::")
                .next()
                .unwrap_or(line)
                .to_owned()
        })
        .collect();
    let expected_reexported: BTreeSet<String> = ["InteractionState", "Pressable", "FocusScope"]
        .into_iter()
        .map(str::to_owned)
        .collect();
    assert_eq!(
        reexported, expected_reexported,
        "interaction 模块根重导出只允许 InteractionState/Pressable/FocusScope"
    );
    for internal in [
        "struct SemanticWrapperNode<M: Clone + 'static> {",
        "pub(crate) struct PressableNode<M: Clone + 'static> {",
        "pub(crate) struct FocusScopeNode<M: Clone + 'static> {",
        "pub(crate) struct SemanticAttrs {",
        "pub(crate) struct InteractiveSemantics {",
        "pub(crate) struct ScopeSemantics {",
    ] {
        assert!(code.contains(internal), "缺少内部类型 {internal}");
    }
    for accessor in [
        "pub(crate) fn semantic_attrs_of<M: Clone + 'static>",
        "pub(crate) fn focus_role_for(role: Role)",
        "pub(crate) fn interaction_state_from_layer(",
        "pub(crate) fn state_weights(state: &InteractionState)",
    ] {
        assert!(code.contains(accessor), "缺少 crate 内访问点 {accessor}");
    }
    for forbidden in [
        "pub fn semantic_attrs_of",
        "pub fn focus_role_for",
        "pub fn interaction_state_from_layer",
        "pub fn state_weights",
        "pub struct PressableNode",
        "pub struct FocusScopeNode",
        "pub struct SemanticWrapperNode",
        "pub struct SemanticAttrs",
        "pub struct InteractiveSemantics",
        "pub struct ScopeSemantics",
    ] {
        assert!(
            !code.contains(forbidden),
            "interaction.rs 不应公开 [{forbidden}]"
        );
    }
    // Element 语义附着方法、Pressable/FocusScope 到 Element 的转换都在本模块；根重导出由导出快照守卫覆盖。
    assert!(
        code.contains("impl<M: Clone + 'static> Element<M> {"),
        "应提供 Element 语义附着方法"
    );
    assert!(code.contains("impl<M: Clone + 'static> From<Pressable<M>> for Element<M>"));
    assert!(code.contains("impl<M: Clone + 'static> From<FocusScope<M>> for Element<M>"));
}

#[test]
fn overlays_module_keeps_nodes_private_and_public_surface_frozen() {
    // overlays.rs 的公开项清单是冻结面：新增/删除公开名字必须评审并同步 lib.rs 导出、README 与编译样例。
    // 浮层节点类型（PopupNode/ModalNode/TooltipNode/ToastHostNode）保持 pub(crate)，运行时在 crate 内
    // 通过 Element::node().as_any().downcast_ref 分派，页面不能命名或构造它们。
    let code = strip_non_code(&read_public_file("overlays.rs"));
    let expected: BTreeSet<&str> = [
        "DismissReason",
        "OverlaySide",
        "OverlayAlign",
        "OverlayPlacement",
        "OverlayInsets",
        "PositionRequest",
        "PositionResult",
        "place_overlay",
        "OverlayLayer",
        "LayerValues",
        "OverlayKey",
        "OverlayState",
        "OpenTrigger",
        "OverlayFocusPolicy",
        "OverlayOptions",
        "DismissIntent",
        "OverlayInfo",
        "OverlayHost",
        "TOOLTIP_SHOW_DELAY",
        "TooltipPhase",
        "TooltipState",
        "TOAST_MAX_VISIBLE",
        "TOAST_WAITING_CAPACITY",
        "TOAST_MAX_DEFERRED",
        "TOAST_CLOSE_LABEL",
        "ToastEndReason",
        "ToastId",
        "ToastTone",
        "ToastAction",
        "ToastSpec",
        "IntoToastSpec",
        "ToastHostState",
        "ToastHostConfig",
        "ToastStatus",
        "ToastInfo",
        "ToastHostEvent",
        "ToastHostModel",
        "Popup",
        "Modal",
        "Tooltip",
        "ToastHost",
    ]
    .into_iter()
    .collect();
    let mut found: BTreeSet<String> = BTreeSet::new();
    for line in code
        .lines()
        .filter(|line| line.starts_with("pub ") && !line.starts_with("pub use "))
    {
        let mut parts = line.split_whitespace();
        let _pub_keyword = parts.next();
        let _kind = parts.next();
        if let Some(rest) = parts.next() {
            let name: String = rest
                .chars()
                .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
                .collect();
            found.insert(name);
        }
    }
    let expected_owned: BTreeSet<String> = expected.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        found, expected_owned,
        "overlays.rs 的公开项清单变了：新增/删除公开名字必须同步 api_surface 与 README 并评审"
    );
    for internal in [
        "pub(crate) struct PopupNode",
        "pub(crate) struct ModalNode",
        "pub(crate) struct TooltipNode",
        "pub(crate) struct ToastHostNode",
    ] {
        assert!(code.contains(internal), "缺少 crate 私有节点：{internal}");
    }
    for forbidden in [
        "pub struct PopupNode",
        "pub struct ModalNode",
        "pub struct TooltipNode",
        "pub struct ToastHostNode",
        "pub fn from_node",
        "pub fn node(&self)",
        "pub fn as_any",
        "pub trait ElementNode",
    ] {
        assert!(
            !code.contains(forbidden),
            "浮层节点协议不得公开：{forbidden}"
        );
    }
}

#[test]
fn color_value_layer_stays_crate_private() {
    // 颜色值、source-over 合成与 WCAG 辅助只服务 crate 内部绘制/状态层/测试；
    // 页面与公共样式面仍只能传 Token<Color>，不得导出裸颜色或混合结果。
    let lib = strip_non_code(&read_public_file("lib.rs"));
    assert!(
        lib.contains("mod color;"),
        "颜色值模块应以私有模块声明：mod color;"
    );
    for forbidden in ["pub mod color", "pub use color", "pub use crate::color"] {
        assert!(
            !lib.contains(forbidden),
            "颜色值层不得公开：发现 [{forbidden}]"
        );
    }
    assert!(
        module_source_path("color.rs").exists(),
        "src/color.rs 应存在并保持私有"
    );
    assert!(
        !PUBLIC_FILES.contains(&"color.rs"),
        "color.rs 保持 crate 私有，不列入公共源文件清单"
    );
}

#[test]
fn elevation_layer_stays_crate_private() {
    // 阴影解析、配对与换算只服务 crate 内部绘制；页面只能传 Token<Elevation> 选语义等级，
    // 不得导入 elevation 模块或接触裸阴影/模糊/偏移。
    let lib = strip_non_code(&read_public_file("lib.rs"));
    assert!(
        lib.contains("mod elevation;"),
        "抬升解析模块应以私有模块声明：mod elevation;"
    );
    for forbidden in [
        "pub mod elevation",
        "pub use elevation",
        "pub use crate::elevation",
    ] {
        assert!(
            !lib.contains(forbidden),
            "抬升解析层不得公开：发现 [{forbidden}]"
        );
    }
    assert!(
        module_source_path("elevation.rs").exists(),
        "src/elevation.rs 应存在并保持私有"
    );
    assert!(
        !PUBLIC_FILES.contains(&"elevation.rs"),
        "elevation.rs 保持 crate 私有，不列入公共源文件清单"
    );
    // 解析层不接触 GPUI，GPUI 阴影类型只出现在私有 adapter 里。
    let elevation_code = strip_non_code(&read_public_file("elevation.rs"));
    assert!(
        !identifiers(&elevation_code)
            .iter()
            .any(|name| name == "gpui"),
        "elevation.rs 不应出现 gpui 标识符"
    );
}

#[test]
fn state_layer_stays_crate_private() {
    // 交互状态机、状态层合成与过渡权重只服务 crate 内消费者（Box / 组件 / 焦点与指针接线）；
    // 页面不直接持有状态机或裸颜色，state 模块不公开、不进入 PUBLIC_FILES。
    let lib = strip_non_code(&read_public_file("lib.rs"));
    assert!(
        lib.contains("mod state;"),
        "状态层模块应以私有模块声明：mod state;"
    );
    for forbidden in ["pub mod state", "pub use state", "pub use crate::state"] {
        assert!(
            !lib.contains(forbidden),
            "状态层不得公开：发现 [{forbidden}]"
        );
    }
    let state_path = module_source_path("state.rs");
    assert!(state_path.exists(), "src/state.rs 应存在并保持私有");
    assert!(
        !PUBLIC_FILES.contains(&"state.rs"),
        "state.rs 保持 crate 私有，不列入公共源文件清单"
    );
    // 状态层不接触底座：私有源文件里也不得出现 GPUI 标识符（平台能力只能经 adapter）。
    let state = strip_non_code(&read_public_file("state.rs"));
    for identifier in ["gpui", "gpui_platform", "Hsla", "Rgba", "Pixels", "Window"] {
        assert!(
            !identifiers(&state).iter().any(|found| found == identifier),
            "状态层不得依赖底座标识符 [{identifier}]（平台能力由 adapter/焦点/绘制消费者负责）"
        );
    }
}

#[test]
fn layout_module_is_public_and_accessible_name_module_stays_private() {
    let lib = strip_non_code(&read_public_file("lib.rs"));
    assert!(
        lib.contains("pub mod layout;"),
        "布局模块必须以 pub mod layout; 公开"
    );
    assert!(
        lib.contains("mod accessible_name;"),
        "accessible_name 模块必须私有声明"
    );
    assert!(
        lib.contains("pub use accessible_name::AccessibleName;"),
        "AccessibleName 必须从 crate 根重导出"
    );
    assert!(
        !lib.contains("pub mod accessible_name"),
        "accessible_name 模块不得公开：pub mod accessible_name 必须不存在"
    );
    assert!(
        !lib.contains("pub use accessible_name::{"),
        "AccessibleName 只允许单向重导出，不公开模块内其他名字"
    );
    let layout_path = module_source_path("layout.rs");
    let accessible_path = module_source_path("accessible_name.rs");
    assert!(layout_path.exists(), "src/layout.rs 应存在");
    assert!(accessible_path.exists(), "src/accessible_name.rs 应存在");
    assert!(PUBLIC_FILES.contains(&"layout.rs"));
    assert!(PUBLIC_FILES.contains(&"accessible_name.rs"));
    assert!(STYLE_SURFACE_FILES.contains(&"layout.rs"));
    assert!(
        !STYLE_SURFACE_FILES.contains(&"accessible_name.rs"),
        "AccessibleName 不是样式面，不列入 STYLE_SURFACE_FILES"
    );

    // 布局的 lowering / 文本叶工厂 / SplitPane 交互钩子保持 crate 私有，不进入页面可见的公共名字。
    let layout = strip_non_code(&read_public_file("layout.rs"));
    for internal in [
        "pub(crate) fn lower_element",
        "pub(crate) fn typography_text_factory",
        "pub(crate) type TextLeafFactory",
        "pub(crate) struct SplitGeometry",
        "pub(crate) enum SplitKey",
    ] {
        assert!(
            layout.contains(internal),
            "缺少 crate 内布局接点 {internal}"
        );
    }
    for forbidden in [
        "pub fn lower_element",
        "pub fn typography_text_factory",
        "pub trait TextMeasure",
        "pub struct TextMeasure",
        "pub fn select_size_class",
        "pub fn apply_drag",
    ] {
        assert!(
            !layout.contains(forbidden),
            "布局 crate 内接点不得公开：发现 [{forbidden}]"
        );
    }

    // AccessibleName 模块的公开项只有 AccessibleName 类型（字段私有）；方法在 impl 内。
    let accessible = strip_non_code(&read_public_file("accessible_name.rs"));
    let top_level_pub: Vec<&str> = accessible
        .lines()
        .filter(|line| line.starts_with("pub ") && !line.starts_with("pub use "))
        .map(str::trim)
        .collect();
    assert_eq!(
        top_level_pub,
        ["pub struct AccessibleName(String);"],
        "accessible_name.rs 的公开项只允许是 AccessibleName"
    );
    assert!(
        accessible.contains("pub fn new(text: impl Into<String>) -> Result<Self, UiError>"),
        "AccessibleName::new(impl Into<String>) -> Result<Self, UiError> 是冻结签名"
    );
    assert!(accessible.contains("pub fn as_str(&self) -> &str"));
    assert!(accessible.contains("#[track_caller]"));
    let accessible_raw = read_public_file("accessible_name.rs");
    assert!(
        accessible_raw.contains("可访问名称不能为空或仅空白"),
        "AccessibleName 的错误消息必须与契约原文一致"
    );
}

#[test]
fn text_input_builder_exposes_only_semantic_controls() {
    let code = strip_non_code(&read_public_file("text_input.rs"));
    let start = code
        .find("impl<M: Clone + 'static> TextInput<M> {")
        .expect("text_input.rs 应有 impl<M: Clone + 'static> TextInput<M> 块");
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
    // semantic_id/labelled_by/described_by/error_message 写入节点 SemanticAttrs（SemanticId 由 semantics 提供）；
    // 本守卫强制它们只接受 impl Into<SemanticId>，不接受裸样式入口。
    let expected: BTreeSet<&str> = [
        "new",
        "text_role",
        "tone",
        "placeholder",
        "disabled",
        "read_only",
        "invalid",
        "required",
        "name",
        "min_rows",
        "max_rows",
        "on_change",
        "on_submit",
        "on_focus",
        "on_blur",
        "semantic_id",
        "labelled_by",
        "described_by",
        "error_message",
    ]
    .into_iter()
    .collect();
    let mut public_names = BTreeSet::new();
    let allowed_types: BTreeSet<&str> = [
        "self",
        "mut",
        "TextInput",
        "M",
        "TextInputState",
        "TextRole",
        "TextTone",
        "impl",
        "Into",
        "String",
        "bool",
        "u8",
        "SemanticId",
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
            violations.push(format!(
                "TextInput::{name} 不是冻结契约里的语义构造器/可调项/回调"
            ));
        }
        let stripped = strip_token_generics(&signature_type_text(&signature));
        for identifier in identifiers(&stripped) {
            if identifier == name || keywords.contains(identifier.as_str()) {
                continue;
            }
            if !allowed_types.contains(identifier.as_str()) {
                violations.push(format!(
                    "TextInput::{name} 的参数/返回类型出现了非白名单标识符 [{identifier}]"
                ));
            }
        }
    }
    assert!(
        violations.is_empty(),
        "TextInput 只应暴露语义角色/tone、占位文本、结构布尔、无载荷消息、共享句柄与语义 id（不允许裸颜色/字号/字体/间距入口）:\n{}",
        violations.join("\n")
    );
    let expected_names: BTreeSet<String> = expected.iter().map(|name| (*name).to_owned()).collect();
    assert_eq!(
        public_names, expected_names,
        "TextInput 的公开方法集合必须恰好是冻结契约的构造器、可调项与回调方法"
    );
}

#[test]
fn text_input_wiring_stays_crate_private() {
    // 键/IME/指针/几何/语义的纯接线只服务 crate 内运行时与适配层；页面只看到 TextInputState 与 TextInput。
    let lib = strip_non_code(&read_public_file("lib.rs"));
    assert!(
        lib.contains("mod text_input_wiring;"),
        "接线模块应以私有模块声明：mod text_input_wiring;"
    );
    for forbidden in [
        "pub mod text_input_wiring",
        "pub use text_input_wiring",
        "pub use crate::text_input_wiring",
    ] {
        assert!(
            !lib.contains(forbidden),
            "文本输入接线模块不得公开：发现 [{forbidden}]"
        );
    }
    let path = module_source_path("text_input_wiring.rs");
    assert!(path.exists(), "src/text_input_wiring.rs 应存在并保持私有");
    assert!(
        !PUBLIC_FILES.contains(&"text_input_wiring.rs"),
        "text_input_wiring.rs 保持 crate 私有，不列入公共源文件清单"
    );
    let wiring = strip_non_code(&read_public_file("text_input_wiring.rs"));
    for identifier in ["gpui", "gpui_platform", "Hsla", "Rgba", "Pixels", "Window"] {
        assert!(
            !identifiers(&wiring).iter().any(|found| found == identifier),
            "文本输入接线不得依赖底座标识符 [{identifier}]（平台能力由 adapter/运行时负责）"
        );
    }
}

/// 图标管线守卫：公开面只含闭集图标/尺寸/只读几何；几何表在构建期从资产生成，不检入 src；
/// 绘制入口（GPUI PathBuilder/paint_path）保持在私有 adapter，不预栅格化、不进入公共签名。
#[test]
fn icons_module_is_public_and_generation_stays_build_time() {
    assert!(
        PUBLIC_FILES.contains(&"icons.rs"),
        "icons.rs 是公开模块，必须登记进公共文件清单"
    );
    let icons = read_public_file("icons.rs");
    let icons_code = strip_non_code(&icons);
    assert!(
        icons.contains("include!(concat!(env!(\"OUT_DIR\"), \"/icon_table.rs\"))"),
        "图标几何表必须由构建期生成到 OUT_DIR 并被 icons.rs include"
    );
    assert!(
        !icons.contains("Token<Color>"),
        "低层 icons 模块不接收颜色：tone token 由消费组件/绘制入口解析"
    );
    for key in ["tokens::ICON_SM", "tokens::ICON_MD", "tokens::ICON_LG"] {
        assert!(icons_code.contains(key), "IconSize 必须映射 {key}");
    }
    let manifest = PathBuf::from(env!("CARGO_MANIFEST_DIR"));
    assert!(manifest.join("build.rs").is_file(), "build.rs 必须存在");
    assert!(
        manifest.join("icon_gen.rs").is_file(),
        "生成器/校验器 icon_gen.rs 必须存在"
    );
    assert!(
        !manifest.join("src/icon_table.rs").exists(),
        "图标几何表在构建期生成到 OUT_DIR，不检入 src（避免手改生成物）"
    );
    let lib = strip_non_code(&read_public_file("lib.rs"));
    for forbidden in ["pub mod adapter", "pub mod icon_gen", "pub mod build"] {
        assert!(
            !lib.contains(forbidden),
            "生成器/适配层不得公开：发现 [{forbidden}]"
        );
    }
    // 绘制入口在私有 adapter：使用 GPUI 路径绘制（矢量），不做预栅格化位图/纹理缓存。
    let adapter = read_public_file("adapter/icon.rs");
    for needle in ["paint_path", "PathBuilder", "paint_icon", "icon_element"] {
        assert!(adapter.contains(needle), "adapter/icon.rs 应包含 {needle}");
    }
    assert!(
        !adapter.contains("resvg") && !adapter.contains("tiny_skia"),
        "图标绘制走 GPUI 路径绘制，不预栅格化"
    );
    // 低层图标元素原语：公开 IconGlyph（闭集/尺寸/tone/装饰性/可访问名称），节点与属性读取保持 crate 内。
    let icons = read_public_file("icons.rs");
    for needle in [
        "pub struct IconGlyph",
        "impl<M: Clone + 'static> From<IconGlyph> for Element<M>",
        "pub(crate) fn icon_glyph_of",
        "\"icon-glyph\"",
    ] {
        assert!(icons.contains(needle), "icons.rs 应包含 {needle}");
    }
    let glyph_code = strip_non_code(&icons);
    let start = glyph_code
        .find("impl IconGlyph {")
        .expect("icons.rs 应有 impl IconGlyph 块");
    let rest = &glyph_code[start..];
    let end = rest.find("\n}\n").map_or(rest.len(), |offset| offset + 3);
    let glyph_impl = &rest[..end];
    for needle in [
        "pub fn new(",
        "pub fn size(",
        "pub fn tone(",
        "pub fn decorative(",
        "pub fn accessible_name(",
    ] {
        assert!(glyph_impl.contains(needle), "IconGlyph 构造器缺少 {needle}");
    }
    assert!(
        !glyph_impl.contains("Color") && !glyph_impl.contains("f64") && !glyph_impl.contains("u32"),
        "IconGlyph 不接受裸颜色/裸像素（只接 IconSize/TextTone/AccessibleName 与 bool）"
    );
}

/// README §11 的「根重导出」清单必须与 `src/lib.rs` 的真实根导出双向一致。
///
/// 2026-12-27 API 审计发现该清单漏了 `TextInput`/`TextInputState`/`VirtualList` 三个根导出名
/// （此前 README 没有守卫，只有导出快照冻结 lib.rs）。这里把 README 清单也纳入守卫：
/// 清单里多写、少写、拼错名字都会失败；新增根导出时必须同时更新 lib.rs、导出快照与 README。
#[test]
fn readme_root_export_list_matches_lib_exports() {
    let lib = strip_non_code(&read_public_file("lib.rs"));
    let mut root_names: BTreeSet<String> = BTreeSet::new();
    for line in lib.lines() {
        let trimmed = line.trim();
        if let Some(rest) = trimmed.strip_prefix("pub use ") {
            let rest = rest.trim_end_matches(';');
            if let (Some(open), Some(close)) = (rest.find('{'), rest.rfind('}')) {
                for item in rest[open + 1..close].split(',') {
                    let name = item.trim();
                    if !name.is_empty() {
                        root_names.insert(name.to_string());
                    }
                }
            } else if let Some(name) = rest.rsplit("::").next() {
                let name = name.trim();
                if !name.is_empty() {
                    root_names.insert(name.to_string());
                }
            }
        }
    }
    assert!(
        !root_names.is_empty(),
        "lib.rs 应至少解析出一个根重导出名字"
    );
    let readme = fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("README.md"))
        .expect("读取 gelv/ui/README.md");
    let root_line = readme
        .lines()
        .find(|line| line.starts_with("- **根重导出：**"))
        .expect("gelv/ui/README.md 应有「根重导出」清单行（§11）");
    for name in &root_names {
        assert!(
            root_line.contains(&format!("`{name}`")),
            "gelv/ui/README.md 根重导出清单缺少 `{name}`（与 src/lib.rs / 导出快照不一致）"
        );
    }
    let mut listed: BTreeSet<String> = BTreeSet::new();
    for span in root_line.split('`').skip(1).step_by(2) {
        listed.insert(span.trim().to_string());
    }
    let extra: Vec<&String> = listed.difference(&root_names).collect();
    assert!(
        extra.is_empty(),
        "gelv/ui/README.md 根重导出清单列出了 lib.rs 未导出的名字：{extra:?}"
    );
}
