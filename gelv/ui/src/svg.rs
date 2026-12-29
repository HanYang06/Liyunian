//! 受限静态 SVG 子集：独立 XML 白名单校验与按目标像素/密度栅格化。
//!
//! 设计依据见 image-assets.md §7 与 §11：矢量图像只接受形状、路径、渐变与本地复用等静态绘制
//! 原语；脚本、事件属性、动画、样式表/内联样式、foreignObject、位图嵌入、文字、滤镜、外部
//! 引用、currentColor/var() 等主题或外部依赖一律在解析与栅格化前拒绝。校验是 fail-closed 的：
//! 未知元素/属性、未解析或类型不符的本地引用、非法尺寸都会返回可读的 UiError，不会交给
//! usvg/resvg 尝试解析。usvg 的选项再显式关闭资源目录与注入样式表，工作池线程内用
//! catch_unwind 兜底。
//!
//! 输出是直通 alpha 的 sRGB RGBA8：resvg 的 tiny-skia Pixmap 内部是预乘缓冲，这里用
//! take_demultiplied() 反预乘，透明区域保持 (0, 0, 0, 0)，颜色由资产自身固定、不随主题改变。

use std::collections::HashMap;
use std::panic::{AssertUnwindSafe, catch_unwind};

use roxmltree::{Document, Node, ParsingOptions};

use crate::UiError;
use crate::geometry::Size;
use crate::image::{ImageBitmap, ImageRuntimeConfig, PixelSize};

/// SVG 命名空间 URI。
const SVG_NS: &str = "http://www.w3.org/2000/svg";
/// xlink 命名空间 URI（只允许 xlink:href）。
const XLINK_NS: &str = "http://www.w3.org/1999/xlink";
/// XML 保留命名空间 URI（只允许声明本身，xml:* 属性仍会被白名单拒绝）。
const XML_NS: &str = "http://www.w3.org/XML/1998/namespace";

/// 允许出现的元素（根 svg 与 14 个静态绘制/复用原语）；未列出的一律拒绝。
const ALLOWED_ELEMENTS: [&str; 15] = [
    "svg",
    "g",
    "defs",
    "clipPath",
    "use",
    "path",
    "rect",
    "circle",
    "ellipse",
    "line",
    "polyline",
    "polygon",
    "linearGradient",
    "radialGradient",
    "stop",
];

/// 允许出现的无命名空间属性；另有 xlink:href 单独允许。style、on* 与未列出属性一律拒绝。
const ALLOWED_ATTRIBUTES: [&str; 44] = [
    "id",
    "width",
    "height",
    "x",
    "y",
    "rx",
    "ry",
    "cx",
    "cy",
    "r",
    "x1",
    "y1",
    "x2",
    "y2",
    "points",
    "d",
    "viewBox",
    "preserveAspectRatio",
    "transform",
    "href",
    "gradientUnits",
    "gradientTransform",
    "spreadMethod",
    "fx",
    "fy",
    "fr",
    "offset",
    "fill",
    "fill-opacity",
    "fill-rule",
    "stroke",
    "stroke-width",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-opacity",
    "opacity",
    "clip-path",
    "clip-rule",
    "stop-color",
    "stop-opacity",
    "pathLength",
];

/// 属性值中一律禁止出现的片段（ASCII 大小写不敏感）：外部协议、主题/脚本依赖。
const FORBIDDEN_VALUE_TOKENS: [&str; 11] = [
    "currentcolor",
    "var(",
    "javascript:",
    "vbscript:",
    "data:",
    "file:",
    "http://",
    "https://",
    "ftp://",
    "@import",
    "expression(",
];

/// 单个 SVG 的元素数量上限（含根与 defs 内的定义）。
const MAX_ELEMENTS: usize = 4096;
/// 元素嵌套深度上限（根为第 1 层）。
const MAX_DEPTH: usize = 64;
/// 单个属性值的字节长度上限（同时限制单条 d/points 的数据量）。
const MAX_ATTRIBUTE_BYTES: usize = 256 * 1024;
/// d 与 points 的累计字节上限。
const MAX_PATH_DATA_BYTES: usize = 1024 * 1024;
/// 引用（href 与 url(#id)）总数上限，防止引用图膨胀。
const MAX_REFERENCES: usize = 512;
/// use 元素数量上限。
const MAX_USE_ELEMENTS: usize = 64;
/// 引用链（use 展开、渐变继承与裁剪引用）最大深度。
const MAX_REFERENCE_DEPTH: usize = 8;
/// use 展开后（含重复展开）的元素实例数上限，防止指数级复用炸弹。
const MAX_EXPANDED_ELEMENTS: usize = 16_384;

/// 栅格化成功的 SVG 结果：位图、输出逻辑尺寸与栅格化使用的请求密度。
pub(crate) struct RasterizedSvg {
    /// 直通 alpha 的 sRGB RGBA8 位图。
    pub(crate) bitmap: ImageBitmap,
    /// 输出逻辑尺寸（dp）：清单声明值，未声明时为 SVG 固有尺寸。
    pub(crate) logical_size: Size,
    /// 目标像素所按的请求密度（元数据记录用）。
    pub(crate) density: f32,
}

/// 按内容判断字节是否像 SVG：跳过 UTF-8 BOM、XML 空白、可选 XML 声明、注释与 DOCTYPE 后，
/// 根元素以 `<svg` 开头且后接空白、`>` 或 `/`（只认小写 svg）。
///
/// 这里只做格式嗅探；白名单校验与拒绝在 [`decode`] 内完成。带 DOCTYPE 的 SVG 仍识别为 SVG，
/// 由校验阶段以 DTD/ENTITY 被拒绝报错。
pub(crate) fn looks_like_svg(bytes: &[u8]) -> bool {
    let mut rest = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    loop {
        rest = trim_xml_whitespace_start(rest);
        if let Some(after) = strip_ascii_prefix(rest, b"<?xml") {
            let Some(end) = find_bytes(after, b"?>") else {
                return false;
            };
            rest = &after[end + 2..];
            continue;
        }
        if let Some(after) = rest.strip_prefix(b"<!--") {
            let Some(end) = find_bytes(after, b"-->") else {
                return false;
            };
            rest = &after[end + 3..];
            continue;
        }
        break;
    }
    if let Some(after) = strip_ascii_prefix(rest, b"<!doctype") {
        let bracket = find_bytes(after, b"[");
        let close = match (bracket, find_bytes(after, b">")) {
            (Some(open), Some(gt)) if open < gt => {
                find_bytes(&after[open..], b"]>").map(|end| open + end + 2)
            }
            (_, Some(gt)) => Some(gt + 1),
            _ => None,
        };
        let Some(end) = close else {
            return false;
        };
        rest = trim_xml_whitespace_start(&after[end..]);
    }
    let Some(after) = rest.strip_prefix(b"<svg") else {
        return false;
    };
    after
        .first()
        .is_some_and(|byte| matches!(byte, b' ' | b'\t' | b'\n' | b'\r' | b'>' | b'/'))
}

/// 校验并栅格化一段 SVG 字节。
///
/// - `density` 是请求密度：目标像素 = 逻辑尺寸 × 密度（四舍五入、至少 1 像素）；
/// - `declared_logical` 是清单声明的逻辑尺寸，覆盖 SVG 固有尺寸作为输出逻辑尺寸；
/// - `max_pixels_box` 是请求的最大目标像素盒，只等比缩小、不放大；
/// - 编码字节、单边像素与总像素上限沿用 `config`（与光栅解码一致）。
///
/// # Errors
///
/// 超出源字节上限、不是合法 UTF-8/XML、违反白名单子集、引用缺失/成环/过深、尺寸或像素超限、
/// 栅格化资源分配失败或 usvg/resvg panic 兜底时返回可读的 [`UiError`]。
pub(crate) fn decode(
    bytes: &[u8],
    density: f32,
    declared_logical: Option<Size>,
    max_pixels_box: Option<PixelSize>,
    config: &ImageRuntimeConfig,
) -> Result<RasterizedSvg, UiError> {
    if bytes.len() > config.max_source_bytes() {
        return Err(UiError::new(format!(
            "SVG 编码字节数 {} 超过上限 {}",
            bytes.len(),
            config.max_source_bytes()
        )));
    }
    let raw = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
    let text = std::str::from_utf8(raw)
        .map_err(|error| UiError::new(format!("SVG 不是合法的 UTF-8 文本：{error}")))?;
    reject_forbidden_markup(text)?;
    let intrinsic = validate_document(text)?;
    let (target_width, target_height, logical_size) =
        compute_target(intrinsic, declared_logical, density, max_pixels_box, config)?;
    let raster = catch_unwind(AssertUnwindSafe(|| {
        rasterize(text, intrinsic, target_width, target_height)
    }))
    .map_err(|_| UiError::new("SVG 栅格化异常终止，来源被拒绝"))?;
    let rgba = raster?;
    let bitmap = ImageBitmap::from_rgba8(target_width, target_height, rgba)?;
    Ok(RasterizedSvg {
        bitmap,
        logical_size,
        density,
    })
}

/// 在 XML 解析前拒绝 DOCTYPE/ENTITY 声明（大小写不敏感，覆盖 UTF-8 BOM 之后的内容）。
fn reject_forbidden_markup(text: &str) -> Result<(), UiError> {
    let bytes = text.as_bytes();
    if contains_ascii_case_insensitive(bytes, b"<!doctype")
        || contains_ascii_case_insensitive(bytes, b"<!entity")
    {
        return Err(UiError::new("SVG 含 DOCTYPE/ENTITY 声明（DTD），被拒绝"));
    }
    Ok(())
}

/// 解析并校验 XML：白名单元素/属性、值、引用、图与展开成本全部通过后才返回固有逻辑尺寸。
fn validate_document(text: &str) -> Result<Size, UiError> {
    let options = ParsingOptions {
        allow_dtd: false,
        ..ParsingOptions::default()
    };
    let document = Document::parse_with_options(text, options)
        .map_err(|error| UiError::new(format!("SVG 不是合法的 XML：{error}")))?;
    for child in document.root().children() {
        if !child.is_element() {
            check_non_element(child)?;
        }
    }
    let root = document.root_element();
    let mut scan = Scan::new();
    scan.visit(root, 1, None)?;
    scan.finish()?;
    root_intrinsic_size(root)
}

/// 单个元素上收集到的 id、引用与路径数据量。
struct ElementScan {
    id: Option<String>,
    refs: Vec<PendingRef>,
    path_bytes: usize,
}

impl ElementScan {
    fn new() -> Self {
        Self {
            id: None,
            refs: Vec::new(),
            path_bytes: 0,
        }
    }
}

/// 待解析的本地引用：目标 id 与期望的目标类型。
struct PendingRef {
    target: String,
    kind: RefKind,
}

/// 引用类型：决定目标元素允许的种类。
#[derive(Clone, Copy, PartialEq, Eq)]
enum RefKind {
    /// use 的 href：目标必须是形状或 g。
    Use,
    /// 渐变的 href：目标必须是线性/径向渐变。
    Gradient,
    /// fill/stroke 的 url(#id)：目标必须是渐变。
    Paint,
    /// clip-path 的 url(#id)：目标必须是 clipPath。
    Clip,
}

/// 已扫描的元素记录（父/子索引、id、引用与 use 目标）。
struct Element {
    tag: &'static str,
    id: Option<String>,
    parent: Option<usize>,
    children: Vec<usize>,
    refs: Vec<PendingRef>,
    use_target: Option<usize>,
}

/// 扫描状态：元素表、id 表与数量/规模计数。
struct Scan {
    elements: Vec<Element>,
    ids: HashMap<String, usize>,
    path_bytes: usize,
    references: usize,
    use_count: usize,
}

impl Scan {
    fn new() -> Self {
        Self {
            elements: Vec::new(),
            ids: HashMap::new(),
            path_bytes: 0,
            references: 0,
            use_count: 0,
        }
    }

    /// 深度优先扫描一个元素（根 depth = 1）：检验标签/命名空间/属性/规模，并递归子节点。
    fn visit(
        &mut self,
        node: Node<'_, '_>,
        depth: usize,
        parent: Option<usize>,
    ) -> Result<usize, UiError> {
        if depth > MAX_DEPTH {
            return Err(UiError::new(format!(
                "SVG 元素嵌套深度超过上限 {MAX_DEPTH}，被拒绝"
            )));
        }
        if self.elements.len() >= MAX_ELEMENTS {
            return Err(UiError::new(format!(
                "SVG 元素数量超过上限 {MAX_ELEMENTS}，被拒绝"
            )));
        }
        let tag_name = node.tag_name();
        let name = tag_name.name();
        if depth == 1 && name != "svg" {
            return Err(UiError::new(format!(
                "SVG 根元素必须是 <svg>，收到 <{name}>"
            )));
        }
        if depth > 1 && name == "svg" {
            return Err(UiError::new("SVG 不允许嵌套 svg 视口，被拒绝"));
        }
        if let Some(namespace) = tag_name.namespace()
            && namespace != SVG_NS
        {
            return Err(UiError::new(format!(
                "SVG 元素 <{name}> 使用了不允许的命名空间 `{namespace}`"
            )));
        }
        let Some(&tag) = ALLOWED_ELEMENTS.iter().find(|allowed| **allowed == name) else {
            return Err(reject_element(name));
        };
        for declaration in node.namespaces() {
            let uri = declaration.uri();
            if !matches!(uri, SVG_NS | XLINK_NS | XML_NS) {
                return Err(UiError::new(format!(
                    "SVG 声明了不允许的命名空间 `{uri}`，被拒绝"
                )));
            }
        }
        let scan = collect_attributes(node, tag)?;
        if tag == "use" {
            self.use_count += 1;
            if self.use_count > MAX_USE_ELEMENTS {
                return Err(UiError::new(format!(
                    "SVG 的 use 元素数量超过上限 {MAX_USE_ELEMENTS}，被拒绝"
                )));
            }
        }
        self.path_bytes += scan.path_bytes;
        if self.path_bytes > MAX_PATH_DATA_BYTES {
            return Err(UiError::new(format!(
                "SVG 的路径/点数据累计超过上限 {MAX_PATH_DATA_BYTES} 字节，被拒绝"
            )));
        }
        self.references += scan.refs.len();
        if self.references > MAX_REFERENCES {
            return Err(UiError::new(format!(
                "SVG 的引用数量超过上限 {MAX_REFERENCES}，被拒绝"
            )));
        }
        if let Some(id) = &scan.id
            && self.ids.contains_key(id)
        {
            return Err(UiError::new(format!(
                "SVG 的 id `{}` 重复，被拒绝",
                preview(id)
            )));
        }
        let index = self.elements.len();
        self.elements.push(Element {
            tag,
            id: scan.id,
            parent,
            children: Vec::new(),
            refs: scan.refs,
            use_target: None,
        });
        if let Some(id) = &self.elements[index].id {
            self.ids.insert(id.clone(), index);
        }
        let mut children = Vec::new();
        for child in node.children() {
            if child.is_element() {
                let child_index = self.visit(child, depth + 1, Some(index))?;
                children.push(child_index);
            } else {
                check_non_element(child)?;
            }
        }
        self.elements[index].children = children;
        Ok(index)
    }

    /// 全部元素扫描完成后的检查：引用目标存在且类型正确、引用图无环且不过深、use 展开成本有界。
    fn finish(&mut self) -> Result<(), UiError> {
        self.resolve_references()?;
        self.check_reference_graph()?;
        self.check_expansion_cost()
    }

    /// 解析所有引用目标并检查目标元素类型；同时记录 use 指向的目标索引。
    fn resolve_references(&mut self) -> Result<(), UiError> {
        let mut use_targets = vec![None; self.elements.len()];
        for index in 0..self.elements.len() {
            let tag = self.elements[index].tag;
            for reference in &self.elements[index].refs {
                let Some(&target_index) = self.ids.get(&reference.target) else {
                    return Err(UiError::new(format!(
                        "SVG 的 <{tag}> 引用了不存在的 id `#{}`，被拒绝",
                        preview(&reference.target)
                    )));
                };
                let target_tag = self.elements[target_index].tag;
                let allowed = match reference.kind {
                    RefKind::Use => matches!(
                        target_tag,
                        "g" | "path"
                            | "rect"
                            | "circle"
                            | "ellipse"
                            | "line"
                            | "polyline"
                            | "polygon"
                    ),
                    RefKind::Gradient | RefKind::Paint => {
                        matches!(target_tag, "linearGradient" | "radialGradient")
                    }
                    RefKind::Clip => target_tag == "clipPath",
                };
                if !allowed {
                    return Err(UiError::new(format!(
                        "SVG 的 <{tag}> 引用了不允许的目标 `#{}`（<{target_tag}>），被拒绝",
                        preview(&reference.target)
                    )));
                }
                if tag == "use" && reference.kind == RefKind::Use {
                    use_targets[index] = Some(target_index);
                }
            }
        }
        for (index, target) in use_targets.into_iter().enumerate() {
            self.elements[index].use_target = target;
        }
        Ok(())
    }

    /// 构造引用图（带 id 的元素指向其子树内所有引用的目标），检查环与引用链深度。
    fn check_reference_graph(&self) -> Result<(), UiError> {
        let mut adjacency: Vec<Vec<usize>> = vec![Vec::new(); self.elements.len()];
        for (source_index, element) in self.elements.iter().enumerate() {
            for reference in &element.refs {
                let target_index = self.ids[&reference.target];
                let mut ancestor = Some(source_index);
                while let Some(current) = ancestor {
                    if self.elements[current].id.is_some() {
                        adjacency[current].push(target_index);
                    }
                    ancestor = self.elements[current].parent;
                }
            }
        }
        let mut color = vec![0_u8; self.elements.len()];
        let mut memo = vec![0_usize; self.elements.len()];
        for index in 0..self.elements.len() {
            if self.elements[index].id.is_some() && color[index] == 0 {
                check_reference_depth(index, &adjacency, &mut color, &mut memo, 1)?;
            }
        }
        Ok(())
    }

    /// 计算根经 use 展开后的元素实例数（含 defs 本身与重复展开），超过上限即拒绝。
    fn check_expansion_cost(&self) -> Result<(), UiError> {
        let mut memo = vec![None; self.elements.len()];
        let cost = expansion_cost(0, &self.elements, &mut memo);
        if cost > MAX_EXPANDED_ELEMENTS {
            return Err(UiError::new(format!(
                "SVG 经 use 展开后的元素实例数超过上限 {MAX_EXPANDED_ELEMENTS}，被拒绝"
            )));
        }
        Ok(())
    }
}

/// 判断一个带 id 的引用节点是否会成环或引用链超过深度上限（DFS 三色 + 记忆化深度）。
fn check_reference_depth(
    node: usize,
    adjacency: &[Vec<usize>],
    color: &mut [u8],
    memo: &mut [usize],
    length: usize,
) -> Result<usize, UiError> {
    if length > MAX_REFERENCE_DEPTH {
        return Err(UiError::new(format!(
            "SVG 的引用链深度超过上限 {MAX_REFERENCE_DEPTH}，被拒绝"
        )));
    }
    match color[node] {
        1 => {
            return Err(UiError::new(
                "SVG 的引用链存在环（use/渐变/clip-path），被拒绝",
            ));
        }
        2 => {
            if length - 1 + memo[node] > MAX_REFERENCE_DEPTH {
                return Err(UiError::new(format!(
                    "SVG 的引用链深度超过上限 {MAX_REFERENCE_DEPTH}，被拒绝"
                )));
            }
            return Ok(memo[node]);
        }
        _ => {}
    }
    color[node] = 1;
    let mut longest = 1_usize;
    for &next in &adjacency[node] {
        let child = check_reference_depth(next, adjacency, color, memo, length + 1)?;
        longest = longest.max(child + 1);
    }
    color[node] = 2;
    memo[node] = longest;
    if longest > MAX_REFERENCE_DEPTH {
        return Err(UiError::new(format!(
            "SVG 的引用链深度超过上限 {MAX_REFERENCE_DEPTH}，被拒绝"
        )));
    }
    Ok(longest)
}

/// 递归计算 use 展开后的实例数：普通元素 = 1 + 子节点；use 另外加上目标子树并计数重复展开。
fn expansion_cost(index: usize, elements: &[Element], memo: &mut [Option<usize>]) -> usize {
    if let Some(cost) = memo[index] {
        return cost;
    }
    let element = &elements[index];
    let mut cost = 1_usize;
    if let Some(target) = element.use_target {
        cost = cost.saturating_add(expansion_cost(target, elements, memo));
    }
    for &child in &element.children {
        cost = cost.saturating_add(expansion_cost(child, elements, memo));
    }
    let cost = cost.min(MAX_EXPANDED_ELEMENTS + 1);
    memo[index] = Some(cost);
    cost
}

/// 收集并校验一个元素的所有属性：命名空间、白名单、禁用值、href 与 url(#id) 引用、id、路径数据量。
fn collect_attributes(node: Node<'_, '_>, tag: &'static str) -> Result<ElementScan, UiError> {
    let mut scan = ElementScan::new();
    let mut href_seen = false;
    for attribute in node.attributes() {
        let name = attribute.name();
        let value = attribute.value();
        let namespace = attribute.namespace();
        if namespace.is_none() && (name == "xmlns" || name.starts_with("xmlns:")) {
            if !matches!(value, SVG_NS | XLINK_NS) {
                return Err(UiError::new(format!(
                    "SVG 声明了不允许的命名空间取值 `{}`",
                    preview(value)
                )));
            }
            continue;
        }
        let lower_name = name.to_ascii_lowercase();
        if lower_name == "style" {
            return Err(UiError::new(format!(
                "SVG 不允许 style 属性（元素 <{tag}>）；样式表与内联样式被拒绝，请用表现属性"
            )));
        }
        if lower_name.starts_with("on") {
            return Err(UiError::new(format!(
                "SVG 不允许事件属性 `{name}`（元素 <{tag}>）"
            )));
        }
        check_attribute_allowed(name, namespace, tag)?;
        if value.len() > MAX_ATTRIBUTE_BYTES {
            return Err(UiError::new(format!(
                "SVG 属性 `{name}` 的值长度 {} 字节超过上限 {MAX_ATTRIBUTE_BYTES}",
                value.len()
            )));
        }
        check_forbidden_tokens(name, value)?;
        let is_href = namespace == Some(XLINK_NS) || (namespace.is_none() && name == "href");
        if is_href {
            if href_seen {
                return Err(UiError::new(format!(
                    "SVG 元素 <{tag}> 同时提供了多个 href，被拒绝"
                )));
            }
            href_seen = true;
            record_href(&mut scan, tag, value)?;
            continue;
        }
        if namespace.is_some() {
            return Err(UiError::new(format!(
                "SVG 含不允许的命名空间属性 `{name}`（元素 <{tag}>）"
            )));
        }
        record_attribute_value(&mut scan, name, value, tag)?;
    }
    Ok(scan)
}

/// 检查属性名/命名空间是否在白名单内（xlink 只接受 xlink:href）。
fn check_attribute_allowed(name: &str, namespace: Option<&str>, tag: &str) -> Result<(), UiError> {
    match namespace {
        None => {
            if ALLOWED_ATTRIBUTES.contains(&name) {
                Ok(())
            } else {
                Err(UiError::new(format!(
                    "SVG 含不允许的属性 `{name}`（元素 <{tag}>），被拒绝"
                )))
            }
        }
        Some(XLINK_NS) => {
            if name == "href" {
                Ok(())
            } else {
                Err(UiError::new(format!(
                    "SVG 的 xlink 命名空间只允许 xlink:href，不接受 `xlink:{name}`"
                )))
            }
        }
        Some(other) => Err(UiError::new(format!(
            "SVG 含不允许的命名空间属性 `{other}`：`{name}`（元素 <{tag}>）"
        ))),
    }
}

/// 检查属性值里被禁止的主题/外部/脚本依赖与 url(...) 的允许范围。
fn check_forbidden_tokens(attribute: &str, value: &str) -> Result<(), UiError> {
    let bytes = value.as_bytes();
    for token in FORBIDDEN_VALUE_TOKENS {
        if contains_ascii_case_insensitive(bytes, token.as_bytes()) {
            return Err(UiError::new(format!(
                "SVG 属性 `{attribute}` 含被禁止的主题/外部依赖 `{token}`，被拒绝"
            )));
        }
    }
    if contains_ascii_case_insensitive(bytes, b"url(")
        && !matches!(attribute, "fill" | "stroke" | "clip-path")
    {
        return Err(UiError::new(format!(
            "SVG 属性 `{attribute}` 不允许使用 url(...)：只有 fill/stroke/clip-path 可以引用本地 #id"
        )));
    }
    Ok(())
}

/// 记录并校验 href：只允许本地 #id，且只能出现在 use 与渐变元素上。
fn record_href(scan: &mut ElementScan, tag: &'static str, value: &str) -> Result<(), UiError> {
    let target = parse_local_href(value)?;
    let kind = match tag {
        "use" => RefKind::Use,
        "linearGradient" | "radialGradient" => RefKind::Gradient,
        _ => {
            return Err(UiError::new(format!(
                "SVG 的 href 只允许出现在 use 与渐变元素上（元素 <{tag}>）"
            )));
        }
    };
    scan.refs.push(PendingRef { target, kind });
    Ok(())
}

/// 处理 id、fill/stroke、clip-path 与 d/points 等需要额外语义校验的属性值。
fn record_attribute_value(
    scan: &mut ElementScan,
    name: &str,
    value: &str,
    tag: &'static str,
) -> Result<(), UiError> {
    match name {
        "id" => {
            if !is_valid_id(value) {
                return Err(UiError::new(format!(
                    "SVG 的 id `{}` 不合法（只允许 ASCII 字母、数字、-、_、. 且非空），被拒绝",
                    preview(value)
                )));
            }
            if scan.id.is_some() {
                return Err(UiError::new(format!(
                    "SVG 元素 <{tag}> 提供了多个 id，被拒绝"
                )));
            }
            scan.id = Some(value.to_owned());
        }
        "fill" | "stroke" => {
            if let Some(target) = parse_paint(value)? {
                scan.refs.push(PendingRef {
                    target,
                    kind: RefKind::Paint,
                });
            }
        }
        "clip-path" => {
            if let Some(target) = parse_clip_path(value)? {
                scan.refs.push(PendingRef {
                    target,
                    kind: RefKind::Clip,
                });
            }
        }
        "d" | "points" => {
            scan.path_bytes += value.len();
            if scan.path_bytes > MAX_PATH_DATA_BYTES {
                return Err(UiError::new(format!(
                    "SVG 的路径/点数据累计超过上限 {MAX_PATH_DATA_BYTES} 字节，被拒绝"
                )));
            }
        }
        _ => {}
    }
    Ok(())
}

/// 校验元素之外的节点：注释与纯空白文本允许；非空文本、处理指令与未知节点拒绝。
fn check_non_element(node: Node<'_, '_>) -> Result<(), UiError> {
    if node.is_comment() {
        return Ok(());
    }
    if node.is_text() {
        if node.text().is_some_and(|text| !text.trim().is_empty()) {
            return Err(UiError::new(
                "SVG 含非空文本内容；文字必须在资产中转为轮廓路径，被拒绝",
            ));
        }
        return Ok(());
    }
    if node.is_pi() {
        return Err(UiError::new("SVG 含处理指令（如 xml-stylesheet），被拒绝"));
    }
    Err(UiError::new("SVG 含不允许的节点类型，被拒绝"))
}

/// 未在白名单内的元素拒绝消息：对已知危险类别给出具体原因，其余按未知元素拒绝。
fn reject_element(name: &str) -> UiError {
    let reason = match name {
        "script" => "脚本元素",
        "style" => "样式表元素",
        "foreignObject" => "HTML/外来内容嵌入",
        "image" => "位图/外部图像嵌入",
        "text" | "tspan" | "textPath" | "tref" => "文字（依赖字体的文字必须转为轮廓路径）",
        "filter" => "滤镜",
        "animate" | "animateTransform" | "animateMotion" | "animateColor" | "set" | "discard" => {
            "动画"
        }
        "a" => "超链接",
        "pattern" => "图案填充",
        "mask" => "蒙版",
        "marker" => "标记",
        "symbol" => "symbol 引用",
        "switch" => "条件切换",
        "view" => "视图定义",
        "metadata" => "元数据",
        "title" | "desc" => "描述性元数据",
        "iframe" | "video" | "audio" | "canvas" | "html" | "body" => "HTML 嵌入",
        _ if name.starts_with("fe") => "滤镜原语",
        _ => "未知元素",
    };
    UiError::new(format!("SVG 含不允许的元素 <{name}>（{reason}），被拒绝"))
}

/// 校验 href 值：必须以 # 开头并指向合法 id，外部/远程/data 引用一律拒绝。
fn parse_local_href(value: &str) -> Result<String, UiError> {
    let trimmed = value.trim();
    let Some(id) = trimmed.strip_prefix('#') else {
        return Err(UiError::new(format!(
            "SVG 的 href 必须是本地 #id 引用，收到 `{}`；外部/远程/data 引用被拒绝",
            preview(trimmed)
        )));
    };
    if !is_valid_id(id) {
        return Err(UiError::new(format!(
            "SVG 的 href 指向非法 id `{}`，被拒绝",
            preview(trimmed)
        )));
    }
    Ok(id.to_owned())
}

/// 校验 fill/stroke：none、颜色字面量或单个本地 url(#id)；组合/回退写法拒绝。
fn parse_paint(value: &str) -> Result<Option<String>, UiError> {
    let trimmed = value.trim();
    if trimmed.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    let bytes = trimmed.as_bytes();
    if bytes.len() >= 4 && bytes[..4].eq_ignore_ascii_case(b"url(") {
        return Ok(Some(parse_local_url(trimmed, "fill/stroke")?));
    }
    if contains_ascii_case_insensitive(bytes, b"url(") {
        return Err(UiError::new(
            "SVG 的 fill/stroke 只接受单个本地 url(#id) 或颜色字面量，不允许回退/组合写法",
        ));
    }
    Ok(None)
}

/// 校验 clip-path：none 或指向 clipPath 的本地 url(#id)。
fn parse_clip_path(value: &str) -> Result<Option<String>, UiError> {
    let trimmed = value.trim();
    if trimmed.eq_ignore_ascii_case("none") {
        return Ok(None);
    }
    if !contains_ascii_case_insensitive(trimmed.as_bytes(), b"url(") {
        return Err(UiError::new(format!(
            "SVG 的 clip-path 只接受 none 或本地 url(#id)，收到 `{}`",
            preview(trimmed)
        )));
    }
    Ok(Some(parse_local_url(trimmed, "clip-path")?))
}

/// 解析本地 url(#id)：仅允许整段值形如 url(#id)（可带成对引号与空白），禁止回退与远程目标。
fn parse_local_url(value: &str, context: &str) -> Result<String, UiError> {
    let trimmed = value.trim();
    let Some(prefix) = trimmed.get(..4) else {
        return Err(UiError::new(format!(
            "SVG 的 {context} 只接受本地 url(#id) 或 none"
        )));
    };
    if !prefix.eq_ignore_ascii_case("url(") {
        return Err(UiError::new(format!(
            "SVG 的 {context} 只接受本地 url(#id) 或 none，收到 `{}`",
            preview(trimmed)
        )));
    }
    let Some(close) = trimmed.find(')') else {
        return Err(UiError::new(format!(
            "SVG 的 {context} 中 url(...) 缺少右括号"
        )));
    };
    let mut inner = trimmed[4..close].trim();
    let quoted = inner.len() >= 2
        && ((inner.starts_with('"') && inner.ends_with('"'))
            || (inner.starts_with('\'') && inner.ends_with('\'')));
    if quoted {
        inner = &inner[1..inner.len() - 1];
    }
    let Some(id) = inner.strip_prefix('#') else {
        return Err(UiError::new(format!(
            "SVG 的 {context} 只接受本地 #id 引用，收到 `{}`；外部/远程/data 引用被拒绝",
            preview(trimmed)
        )));
    };
    if !is_valid_id(id) {
        return Err(UiError::new(format!(
            "SVG 的 {context} 中 url(#id) 的 id 不合法：`{}`",
            preview(inner)
        )));
    }
    if !trimmed[close + 1..].trim().is_empty() {
        return Err(UiError::new(format!(
            "SVG 的 {context} 在 url(#id) 后不允许附加回退或其它内容"
        )));
    }
    Ok(id.to_owned())
}

/// 合法本地 id：非空，只含 ASCII 字母/数字与 -、_、.。
fn is_valid_id(id: &str) -> bool {
    !id.is_empty()
        && id
            .bytes()
            .all(|byte| byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.'))
}

/// 读取根元素的固有逻辑尺寸：width/height（数字或 px）优先，都缺省时取 viewBox 宽高。
fn root_intrinsic_size(root: Node<'_, '_>) -> Result<Size, UiError> {
    let width = root.attribute("width");
    let height = root.attribute("height");
    let view_box = root.attribute("viewBox").map(parse_view_box).transpose()?;
    match (width, height) {
        (Some(w), Some(h)) => Ok(Size::new(
            parse_root_length(w, "width")?,
            parse_root_length(h, "height")?,
        )),
        (None, None) => {
            let (vb_width, vb_height) = view_box.ok_or_else(|| {
                UiError::new(
                    "SVG 必须在根元素提供 width/height（数字或 px）或 viewBox 才能确定固有尺寸",
                )
            })?;
            Ok(Size::new(vb_width, vb_height))
        }
        _ => Err(UiError::new(
            "SVG 根元素的 width 与 height 必须同时提供或同时省略（省略时改用 viewBox）",
        )),
    }
}

/// 解析根元素长度：接受非负十进制/科学计数法数字与可选 px 后缀；百分比、其它单位、0、非有限拒绝。
fn parse_root_length(value: &str, axis: &str) -> Result<f64, UiError> {
    let trimmed = value.trim();
    let number = trimmed.strip_suffix("px").unwrap_or(trimmed);
    let parsed: f64 = number.parse().map_err(|_| {
        UiError::new(format!(
            "SVG 根元素的 {axis} 必须是数字或 px 单位，收到 `{}`",
            preview(trimmed)
        ))
    })?;
    if !parsed.is_finite() || parsed <= 0.0 {
        return Err(UiError::new(format!(
            "SVG 根元素的 {axis} 必须是有限正数，收到 `{}`",
            preview(trimmed)
        )));
    }
    Ok(parsed)
}

/// 解析 viewBox：恰好 4 个有限数字，宽高必须为正；返回宽高。
fn parse_view_box(value: &str) -> Result<(f64, f64), UiError> {
    let tokens: Vec<&str> = value
        .split(|ch: char| ch.is_ascii_whitespace() || ch == ',')
        .filter(|token| !token.is_empty())
        .collect();
    if tokens.len() != 4 {
        return Err(UiError::new(format!(
            "SVG 的 viewBox 必须恰好包含 4 个数字，收到 `{}`",
            preview(value)
        )));
    }
    let mut numbers = [0.0_f64; 4];
    for (slot, token) in numbers.iter_mut().zip(&tokens) {
        let parsed: f64 = token
            .parse()
            .map_err(|_| UiError::new(format!("SVG 的 viewBox 含非法数字 `{}`", preview(token))))?;
        if !parsed.is_finite() {
            return Err(UiError::new("SVG 的 viewBox 含非有限数字，被拒绝"));
        }
        *slot = parsed;
    }
    if numbers[2] <= 0.0 || numbers[3] <= 0.0 {
        return Err(UiError::new(format!(
            "SVG 的 viewBox 宽高必须为正，收到 `{}`",
            preview(value)
        )));
    }
    Ok((numbers[2], numbers[3]))
}

/// 计算目标像素与输出逻辑尺寸：逻辑尺寸 × 请求密度取整（至少 1），再按 max_pixels 等比夹到盒内。
///
/// 逻辑尺寸超过单边上限、目标超过单边或总像素上限时拒绝；max_pixels 只缩小不放大。
fn compute_target(
    intrinsic: Size,
    declared_logical: Option<Size>,
    density: f32,
    max_pixels_box: Option<PixelSize>,
    config: &ImageRuntimeConfig,
) -> Result<(u32, u32, Size), UiError> {
    let logical = declared_logical.unwrap_or(intrinsic);
    let max_dimension = f64::from(config.max_dimension());
    if logical.width > max_dimension || logical.height > max_dimension {
        return Err(UiError::new(format!(
            "SVG 逻辑尺寸 {}×{} 超过单边上限 {max_dimension} 像素，被拒绝",
            logical.width, logical.height
        )));
    }
    let scale = f64::from(density);
    let mut target_width = (logical.width * scale).round().max(1.0);
    let mut target_height = (logical.height * scale).round().max(1.0);
    if !target_width.is_finite() || !target_height.is_finite() {
        return Err(UiError::new("SVG 栅格目标尺寸不是有限正数，被拒绝"));
    }
    if let Some(limit) = max_pixels_box {
        let box_width = f64::from(limit.width());
        let box_height = f64::from(limit.height());
        if target_width > box_width || target_height > box_height {
            let shrink = (box_width / target_width).min(box_height / target_height);
            target_width = (target_width * shrink).round().clamp(1.0, box_width);
            target_height = (target_height * shrink).round().clamp(1.0, box_height);
        }
    }
    if target_width > max_dimension || target_height > max_dimension {
        return Err(UiError::new(format!(
            "SVG 栅格目标 {target_width}×{target_height} 超过单边上限 {max_dimension} 像素，被拒绝"
        )));
    }
    let width = target_width as u32;
    let height = target_height as u32;
    let pixel_count = u64::from(width).saturating_mul(u64::from(height));
    if pixel_count > config.max_pixels() {
        return Err(UiError::new(format!(
            "SVG 栅格目标 {width}×{height}（{pixel_count} 像素）超过像素上限 {}，被拒绝",
            config.max_pixels()
        )));
    }
    Ok((width, height, logical))
}

/// 用 usvg 解析已通过白名单校验的文本并栅格化到目标像素尺寸，返回直通 alpha 的 RGBA8。
fn rasterize(
    text: &str,
    intrinsic: Size,
    target_width: u32,
    target_height: u32,
) -> Result<Vec<u8>, UiError> {
    let default_size = resvg::usvg::Size::from_wh(intrinsic.width as f32, intrinsic.height as f32)
        .ok_or_else(|| UiError::new("SVG 固有尺寸无效，无法解析"))?;
    let options = resvg::usvg::Options {
        default_size,
        resources_dir: None,
        style_sheet: None,
        ..resvg::usvg::Options::default()
    };
    // usvg 0.51 起解析需要显式传入资源解析器；白名单已经拒绝外部引用，默认解析器即可。
    let resolvers = resvg::usvg::Resolvers::default();
    let tree = resvg::usvg::Tree::from_data(text.as_bytes(), &options, &resolvers)
        .map_err(|error| UiError::new(format!("SVG 解析失败：{error}")))?;
    let tree_size = tree.size();
    if !(tree_size.width() > 0.0 && tree_size.height() > 0.0) {
        return Err(UiError::new("SVG 解析后的画布尺寸无效，被拒绝"));
    }
    let scale_x = target_width as f32 / tree_size.width();
    let scale_y = target_height as f32 / tree_size.height();
    if !scale_x.is_finite() || !scale_y.is_finite() || scale_x <= 0.0 || scale_y <= 0.0 {
        return Err(UiError::new("SVG 栅格缩放比例无效，被拒绝"));
    }
    let mut pixmap =
        resvg::tiny_skia::Pixmap::new(target_width, target_height).ok_or_else(|| {
            UiError::new(format!(
                "SVG 栅格目标 {target_width}×{target_height} 无法分配像素缓冲"
            ))
        })?;
    resvg::render(
        &tree,
        resvg::tiny_skia::Transform::from_scale(scale_x, scale_y),
        &mut pixmap.as_mut(),
    );
    let rgba = pixmap.take_demultiplied();
    let expected = (target_width as usize)
        .saturating_mul(target_height as usize)
        .saturating_mul(4);
    if rgba.len() != expected {
        return Err(UiError::new("SVG 栅格结果长度与目标尺寸不符，被拒绝"));
    }
    Ok(rgba)
}

/// ASCII 大小写不敏感的字节子串查找（空串视为不匹配）。
fn contains_ascii_case_insensitive(haystack: &[u8], needle: &[u8]) -> bool {
    !needle.is_empty()
        && haystack
            .windows(needle.len())
            .any(|window| window.eq_ignore_ascii_case(needle))
}

/// 查找字节子串首次出现的位置。
fn find_bytes(haystack: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() || haystack.len() < needle.len() {
        return None;
    }
    haystack
        .windows(needle.len())
        .position(|window| window == needle)
}

/// ASCII 大小写不敏感地跳过给定前缀，返回其余部分。
fn strip_ascii_prefix<'a>(haystack: &'a [u8], prefix: &[u8]) -> Option<&'a [u8]> {
    let head = haystack.get(..prefix.len())?;
    head.eq_ignore_ascii_case(prefix)
        .then(|| &haystack[prefix.len()..])
}

/// 跳过 XML 空白（空格、制表、CR、LF）。
fn trim_xml_whitespace_start(mut bytes: &[u8]) -> &[u8] {
    while let Some((first, rest)) = bytes.split_first() {
        if matches!(first, b' ' | b'\t' | b'\n' | b'\r') {
            bytes = rest;
        } else {
            break;
        }
    }
    bytes
}

/// 错误消息里展示用户输入的前 40 个字符，避免把超大值整段写进错误文本。
fn preview(value: &str) -> String {
    const LIMIT: usize = 40;
    if value.chars().count() <= LIMIT {
        return value.to_owned();
    }
    let mut out: String = value.chars().take(LIMIT).collect();
    out.push('…');
    out
}

#[cfg(test)]
mod tests {
    use std::fmt::Write as _;

    use super::*;

    /// 最小合法 SVG 文本（8×8 红底矩形）。
    const MINIMAL: &str = "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8' viewBox='0 0 8 8'><rect width='8' height='8' fill='#ff0000'/></svg>";

    /// 用默认配置与密度 1.0 栅格化，返回位图与元数据输入。
    fn raster(svg: &str) -> Result<RasterizedSvg, UiError> {
        let config = ImageRuntimeConfig::new();
        decode(svg.as_bytes(), 1.0, None, None, &config)
    }

    /// 断言错误消息包含关键词。
    fn assert_rejects(svg: &str, keyword: &str) {
        let Err(error) = raster(svg) else {
            panic!("应拒绝含 {keyword} 的 SVG");
        };
        assert!(
            error.message().contains(keyword),
            "错误消息应包含 {keyword}，实际：{}",
            error.message()
        );
    }

    #[test]
    fn detection_skips_bom_declaration_whitespace_and_comments() {
        assert!(looks_like_svg(
            b"\xEF\xBB\xBF  <?xml version='1.0' encoding='UTF-8'?>\n<!-- c -->\n<svg width='1' height='1'/>"
        ));
        assert!(looks_like_svg(b"<svg/>"));
        assert!(looks_like_svg(b"<svg >"));
        assert!(!looks_like_svg(b"<svgfoo/>"));
        assert!(!looks_like_svg(b"<SVG/>"));
        assert!(!looks_like_svg(b"<html><svg/></html>"));
        assert!(!looks_like_svg(b"<!-- unterminated <svg/>"));
        assert!(!looks_like_svg(b"<?xml version='1.0'"));
        // 带 DOCTYPE 的 SVG 仍识别为 SVG，交给校验阶段报 DTD 被拒绝。
        assert!(looks_like_svg(
            b"<?xml version='1.0'?><!DOCTYPE svg PUBLIC '-//W3C//DTD SVG 1.1//EN' 'http://www.w3.org/Graphics/SVG/1.1/DTD/svg11.dtd'><svg width='1' height='1'/>"
        ));
        assert!(!looks_like_svg(b"<!DOCTYPE html><html></html>"));
    }

    #[test]
    fn minimal_svg_rasterizes_to_straight_alpha_rgba8() {
        let result = raster(MINIMAL).expect("最小 SVG 可栅格化");
        assert_eq!(result.bitmap.pixel_size(), PixelSize::new(8, 8));
        assert_eq!(result.logical_size, Size::new(8.0, 8.0));
        assert_eq!(result.bitmap.rgba8(), &[255, 0, 0, 255].repeat(64)[..]);
    }

    #[test]
    fn forbidden_elements_and_attributes_are_rejected() {
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><script>alert(1)</script></svg>",
            "script",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8' onload='alert(1)'><rect width='8' height='8'/></svg>",
            "事件属性",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' style='fill:red'/></svg>",
            "style 属性",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><style>rect{fill:red}</style></svg>",
            "<style>",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' fill='currentColor'/></svg>",
            "currentcolor",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' fill='var(--x)'/></svg>",
            "var(",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><foreignObject width='8' height='8'/></svg>",
            "foreignObject",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><filter id='f'><feGaussianBlur stdDeviation='1'/></filter></svg>",
            "filter",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><text x='0' y='8'>hi</text></svg>",
            "<text>",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' unknown='1'/></svg>",
            "不允许的属性",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><unknown/></svg>",
            "不允许的元素",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><svg width='4' height='4'/></svg>",
            "嵌套",
        );
    }

    #[test]
    fn doctype_entities_and_processing_instructions_are_rejected() {
        assert_rejects(
            "<!DOCTYPE svg [<!ENTITY x 'y'>]><svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'/>",
            "DOCTYPE",
        );
        assert_rejects(
            "<?xml version='1.0'?><?xml-stylesheet href='http://example.com/a.css'?><svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'/>",
            "处理指令",
        );
    }

    #[test]
    fn external_and_invalid_references_are_rejected() {
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' xmlns:xlink='http://www.w3.org/1999/xlink' width='8' height='8'><use xlink:href='https://example.com/a.svg#x'/></svg>",
            "外部",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' fill='url(https://example.com/a.svg#g)'/></svg>",
            "外部",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8' fill='url(#missing)'/></svg>",
            "不存在",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect id='shape' width='8' height='8'/><rect width='8' height='8' fill='url(#shape)'/></svg>",
            "不允许的目标",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><defs><linearGradient id='g' href='#g'/></defs><rect width='8' height='8' fill='url(#g)'/></svg>",
            "环",
        );
    }

    #[test]
    fn use_cycles_and_depth_are_bounded() {
        // 两组互相 use：环。
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><defs><g id='a'><use href='#b'/></g><g id='b'><use href='#a'/></g></defs><use href='#a'/></svg>",
            "环",
        );
        // 9 层引用链：超过深度上限 8。
        let mut svg = String::from(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><defs><g id='g9'><rect width='1' height='1'/></g>",
        );
        for level in (1..9).rev() {
            write!(svg, "<g id='g{level}'><use href='#g{}'/></g>", level + 1)
                .expect("写入测试 SVG");
        }
        svg.push_str("</defs><use href='#g1'/></svg>");
        assert_rejects(&svg, "深度");
    }

    #[test]
    fn dimensions_and_limits_are_validated() {
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg'><rect width='8' height='8'/></svg>",
            "固有尺寸",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='100%' height='100%'/>",
            "width",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 0 8'/>",
            "viewBox",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='10000' height='8'/>",
            "单边上限",
        );
        assert_rejects(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><rect width='8' height='8'/></svg><x/>",
            "XML",
        );
        // 像素上限：默认 16,777,216；这里用 1 像素上限配置直接验证拒绝。
        let config = ImageRuntimeConfig::new().with_decode_limits(8192, 1);
        let error = decode(MINIMAL.as_bytes(), 1.0, None, None, &config)
            .err()
            .expect("应拒绝");
        assert!(error.message().contains("像素上限"), "{}", error.message());
    }

    #[test]
    fn path_data_and_source_byte_limits_are_enforced() {
        let huge_path = format!(
            "<svg xmlns='http://www.w3.org/2000/svg' width='8' height='8'><path d='{}'/></svg>",
            "M0 0 ".repeat(60_000)
        );
        assert_rejects(&huge_path, "超过上限");
        let config = ImageRuntimeConfig::new().with_max_source_bytes(16);
        let error = decode(MINIMAL.as_bytes(), 1.0, None, None, &config)
            .err()
            .expect("应拒绝");
        assert!(
            error.message().contains("编码字节数"),
            "{}",
            error.message()
        );
    }
}
