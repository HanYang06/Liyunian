//! typography 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 排版请求：低层布局输入（Text 构建器是它的语义封装）。
#[derive(Clone, Debug, PartialEq)]
pub struct TextLayoutRequest {
    /// 排版角色。
    pub role: TextRole,
    /// 语义 tone。
    pub tone: TextTone,
    /// 输入文本（纯文本，不修改语义）。
    pub text: String,
    /// 水平对齐。
    pub align: TextAlign,
    /// 换行策略。
    pub wrap: TextWrap,
    /// 最大行数（None 表示不限；至少 1 行）。
    pub max_lines: Option<usize>,
    /// 溢出策略。
    pub overflow: TextOverflow,
    /// 是否保留换行符为硬换行；false 时换行被丢弃并只作为可选断点。
    pub preserve_newlines: bool,
    /// 可用宽度（dp）；None 表示不按宽度换行且对齐参考宽度取最宽行。
    pub max_width: Option<f64>,
}

impl TextLayoutRequest {
    /// 用角色与文本构造请求：tone=Primary、align=Start、wrap=Word、overflow=Clip、
    /// preserve_newlines=true、无 max_lines 与 max_width。
    #[must_use]
    pub fn new(role: TextRole, text: &str) -> Self {
        Self {
            role,
            tone: TextTone::Primary,
            text: text.to_owned(),
            align: TextAlign::Start,
            wrap: TextWrap::Word,
            max_lines: None,
            overflow: TextOverflow::Clip,
            preserve_newlines: true,
            max_width: None,
        }
    }

    /// 设置语义 tone。
    #[must_use]
    pub fn tone(mut self, tone: TextTone) -> Self {
        self.tone = tone;
        self
    }

    /// 设置对齐。
    #[must_use]
    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    /// 设置换行策略。
    #[must_use]
    pub fn wrap(mut self, wrap: TextWrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// 设置最大行数（0 按 1 行处理）。
    #[must_use]
    pub fn max_lines(mut self, lines: usize) -> Self {
        self.max_lines = Some(lines.max(1));
        self
    }

    /// 设置溢出策略。
    #[must_use]
    pub fn overflow(mut self, overflow: TextOverflow) -> Self {
        self.overflow = overflow;
        self
    }

    /// 设置是否保留换行符为硬换行。
    #[must_use]
    pub fn preserve_newlines(mut self, keep: bool) -> Self {
        self.preserve_newlines = keep;
        self
    }

    /// 设置可用宽度（dp）。
    #[must_use]
    pub fn max_width(mut self, width: f64) -> Self {
        self.max_width = Some(width);
        self
    }
}

/// 文本展示原语（排版层，typography.md §6）：只含语义构造器与组件契约冻结的可调项。
///
/// 语义构造器：Text::heading / title / body / bodystrong / label / caption / code，内容接受 `impl Into<String>`。
/// 可调项只限 tone、align、wrap、max_lines、overflow；不暴露字体族、字号、字重、行高、字距或裸颜色。
/// `Text` 不提供装饰性隐藏（那是 Image/Icon 的语义）。构造与测量都是纯值操作；绘制经适配层 `TextScene`/`Node::Text`、测量经 `TextMeasure` 接入。
///
/// 示例：
///
///     use gelv_ui::{Text, TextAlign, TextOverflow, TextRole, TextTone, TextWrap};
///     let title = Text::heading("理与念")
///         .tone(TextTone::Primary)
///         .align(TextAlign::Start)
///         .wrap(TextWrap::Word)
///         .max_lines(2)
///         .overflow(TextOverflow::Ellipsis);
///     assert_eq!(title.role(), TextRole::Heading);
#[derive(Clone, Debug, PartialEq)]
pub struct Text {
    pub(super) role: TextRole,
    pub(super) content: String,
    pub(super) tone: TextTone,
    pub(super) align: TextAlign,
    pub(super) wrap: TextWrap,
    pub(super) max_lines: Option<usize>,
    pub(super) overflow: TextOverflow,
}

impl Text {
    /// type.heading 角色（22/32/600，UI 栈）的语义构造器。
    #[must_use]
    pub fn heading(text: impl Into<String>) -> Self {
        Self::new(TextRole::Heading, text)
    }

    /// type.title 角色（16/24/600，UI 栈）的语义构造器。
    #[must_use]
    pub fn title(text: impl Into<String>) -> Self {
        Self::new(TextRole::Title, text)
    }

    /// type.body 角色（14/22/400，UI 栈）的语义构造器。
    #[must_use]
    pub fn body(text: impl Into<String>) -> Self {
        Self::new(TextRole::Body, text)
    }

    /// type.bodystrong 角色（14/22/600，UI 栈）的语义构造器。
    #[must_use]
    pub fn bodystrong(text: impl Into<String>) -> Self {
        Self::new(TextRole::BodyStrong, text)
    }

    /// type.label 角色（13/18/500，UI 栈）的语义构造器。
    #[must_use]
    pub fn label(text: impl Into<String>) -> Self {
        Self::new(TextRole::Label, text)
    }

    /// type.caption 角色（12/18/400，UI 栈）的语义构造器。
    #[must_use]
    pub fn caption(text: impl Into<String>) -> Self {
        Self::new(TextRole::Caption, text)
    }

    /// type.code 角色（13/20/400，Mono 栈）的语义构造器。
    #[must_use]
    pub fn code(text: impl Into<String>) -> Self {
        Self::new(TextRole::Code, text)
    }

    pub(super) fn new(role: TextRole, text: impl Into<String>) -> Self {
        Self {
            role,
            content: text.into(),
            tone: TextTone::Primary,
            align: TextAlign::Start,
            wrap: TextWrap::Word,
            max_lines: None,
            overflow: TextOverflow::Clip,
        }
    }

    /// 设置语义 tone（映射到 color.text.* 角色）。
    #[must_use]
    pub fn tone(mut self, tone: TextTone) -> Self {
        self.tone = tone;
        self
    }

    /// 设置水平对齐。
    #[must_use]
    pub fn align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    /// 设置换行策略。
    ///
    /// NoWrap 视为单行标签：从 [Self::request] 得到的请求不保留换行符；
    /// Word / Anywhere 视为段落，保留换行符为硬换行。
    #[must_use]
    pub fn wrap(mut self, wrap: TextWrap) -> Self {
        self.wrap = wrap;
        self
    }

    /// 设置最大行数。
    ///
    /// `0` 是非法值：保留在 `Text` 上，由 `Element::validate()` 报「Text 的 max_lines 必须 ≥ 1」；
    /// 直接排版（`request`/`layout`）对 0 按 1 行处理，不让非法值进入行截断算法。
    #[must_use]
    pub fn max_lines(mut self, lines: usize) -> Self {
        self.max_lines = Some(lines);
        self
    }

    /// 设置溢出策略。
    #[must_use]
    pub fn overflow(mut self, overflow: TextOverflow) -> Self {
        self.overflow = overflow;
        self
    }

    /// 原始设置的最大行数（未夹取；`Some(0)` 表示待静态校验的非法值）。
    pub(crate) fn raw_max_lines(&self) -> Option<usize> {
        self.max_lines
    }

    /// 文本内容。
    #[must_use]
    pub fn content(&self) -> &str {
        &self.content
    }

    /// 排版角色。
    #[must_use]
    pub fn role(&self) -> TextRole {
        self.role
    }

    /// 转为低层排版请求；max_width 是可用宽度（dp）。
    ///
    /// preserve_newlines 由 wrap 推导：NoWrap 为 false（单行标签不保留换行符），
    /// Word / Anywhere 为 true（段落保留硬换行）。
    #[must_use]
    pub fn request(&self, max_width: Option<f64>) -> TextLayoutRequest {
        TextLayoutRequest {
            role: self.role,
            tone: self.tone,
            text: self.content.clone(),
            align: self.align,
            wrap: self.wrap,
            max_lines: self.max_lines.map(|lines| lines.max(1)),
            overflow: self.overflow,
            preserve_newlines: !matches!(self.wrap, TextWrap::NoWrap),
            max_width,
        }
    }

    /// 生成该文本的字体运行计划（不塑形）。
    #[must_use]
    pub fn plan(&self, catalog: &FontCatalog, theme: &Theme) -> TextRunPlan {
        plan_text_runs(catalog, theme, self.role, self.tone, &self.content)
    }

    /// 用给定 Shaper、字体目录与主题测量并排版该文本。
    pub fn layout(
        &self,
        shaper: &mut dyn Shaper,
        catalog: &FontCatalog,
        theme: &Theme,
        max_width: Option<f64>,
    ) -> Result<TextLayout, TypographyError> {
        layout_text(shaper, catalog, theme, &self.request(max_width))
    }
}

/// 可共享的测量 Shaper（`Send + Sync`）：`TextMeasure` 在 Box 的 `LeafMeasure::measure(&self, ...)`
/// 中用 `&self` 反复取簇度量；真实 GPUI 塑形快照与测试 mock 都可实现它。
///
/// 约定与 [`Shaper::shape`] 相同：每次传入单簇文本、空串（取 strut 度量）或省略号 `…`；`width` 是
/// 字形推进宽度（不含字距，字距由排版核心按簇添加）；`height`/`baseline` 是该 run 的行盒度量
///（`baseline` 是 run 顶到基线的距离）；结果必须有限且 `width/height` 非负，否则 `layout_text` 返回
/// [`TypographyError::InvalidShape`]。
pub trait MeasureShaper: Send + Sync {
    /// 测量一个单 run 片段。
    fn shape(&self, request: &ShapeRequest<'_>) -> ShapeResult;
}

/// 文本的 Box 叶内容测量（[`LeafMeasure`]）实现：公开 [`Text`] + 字体目录 + 主题 + 可共享测量 Shaper。
///
/// `LeafMeasure::measure(&self, constraints)` 是纯函数、无窗口：在内容区约束下调用 [`layout_text`]
/// （Word/Anywhere 以 `min(max_width, available_width)` 为换行上界，NoWrap 不按宽度换行；固定 `Text`
/// 原语的 wrap/align/max_lines/overflow 语义不变），返回内容宽高、首行基线（相对内容区顶边）、
/// 固有宽度（自然宽 / 最小内容宽）与溢出诊断。`TextMeasure` 不读 GPUI、全局状态、时间或文件。
///
/// 真实 GPUI 塑形如何进入无窗口的 Box 测量：在窗口会话里用真实 [`Shaper`] 先跑一次 `layout_text`，
/// 记录全部簇/空串/省略号度量，得到实现 [`MeasureShaper`] 的纯值快照；`TextMeasure` 的测量结果
/// 与该快照一致（见 `tests/typography_leaf.rs`）。运行时跨主题/缩放/字体变化时应重建快照。
pub struct TextMeasure {
    pub(super) text: Text,
    pub(super) catalog: Arc<FontCatalog>,
    pub(super) theme: Theme,
    pub(super) shaper: Arc<dyn MeasureShaper>,
}

impl TextMeasure {
    /// 构造文本叶测量器（文本 + 字体目录 + 主题 + 可共享测量 Shaper）。
    #[must_use]
    pub fn new(
        text: Text,
        catalog: Arc<FontCatalog>,
        theme: Theme,
        shaper: Arc<dyn MeasureShaper>,
    ) -> Self {
        Self {
            text,
            catalog,
            theme,
            shaper,
        }
    }

    /// 被测量的公开文本原语。
    #[must_use]
    pub fn text(&self) -> &Text {
        &self.text
    }

    /// 内容区约束下用于换行的宽度（dp）：`min(max_width, available_width)`；都为无限时 `None`。
    ///
    /// 运行时文本叶的换行宽度记录（绘制复用同一换行上界）也走这一函数，保证测量与绘制同一口径。
    pub(crate) fn wrap_width(constraints: Constraints) -> Option<f64> {
        let bound = constraints.max_width.min(constraints.available_width);
        bound.is_finite().then(|| bound.max(0.0))
    }

    pub(super) fn layout_with(
        &self,
        request: &TextLayoutRequest,
    ) -> Result<TextLayout, TypographyError> {
        let mut shaper = SharedShaper(self.shaper.as_ref());
        layout_text(&mut shaper, &self.catalog, &self.theme, request)
    }

    /// 在内容区约束下排版文本并返回完整 [`TextLayout`]（可失败，调用方可读原始排版错误）。
    ///
    /// # Errors
    ///
    /// 换行上界非法或测量 Shaper 返回非法度量时返回 [`TypographyError`]。
    pub fn layout_for(&self, constraints: Constraints) -> Result<TextLayout, TypographyError> {
        let wrap_width = Self::wrap_width(constraints);
        self.layout_with(&self.text.request(wrap_width))
    }

    pub(super) fn measure_leaf(
        &self,
        constraints: Constraints,
    ) -> Result<MeasureResult, TypographyError> {
        let bound = Self::wrap_width(constraints);
        let layout = self.layout_for(constraints)?;
        // 固有宽度：自然宽（不按宽度换行、不截断）与最小内容宽（Anywhere 每簇一行、不截断）。
        let mut natural_request = self.text.request(None);
        natural_request.max_lines = None;
        natural_request.overflow = TextOverflow::Clip;
        natural_request.align = TextAlign::Start;
        let natural = self.layout_with(&natural_request)?;
        let mut min_request = natural_request;
        min_request.wrap = TextWrap::Anywhere;
        min_request.preserve_newlines = true;
        min_request.max_width = Some(0.0);
        let min_layout = self.layout_with(&min_request)?;
        let width = layout.content_width;
        let height = layout.size.height;
        let width_limit = bound.unwrap_or(f64::INFINITY);
        let height_limit = constraints.max_height.min(constraints.available_height);
        Ok(MeasureResult {
            size: Size::new(width, height),
            baseline: layout.first_baseline.unwrap_or(height),
            has_baseline: layout.first_baseline.is_some(),
            intrinsic: IntrinsicSize {
                min_width: min_layout.content_width,
                max_width: natural.content_width.max(min_layout.content_width),
            },
            overflow: Overflow {
                width: if width_limit.is_finite() {
                    (width - width_limit).max(0.0)
                } else {
                    0.0
                },
                height: if height_limit.is_finite() {
                    (height - height_limit).max(0.0)
                } else {
                    0.0
                },
                unbounded_fill: false,
            },
        })
    }
}

impl LeafMeasure for TextMeasure {
    /// 在内容区约束下测量文本；排版错误（非法约束/非法 Shaper 度量）按 0×0 无基线内容返回，
    /// 需要错误细节时用 [`TextMeasure::layout_for`]。
    fn measure(&self, constraints: Constraints) -> MeasureResult {
        self.measure_leaf(constraints).unwrap_or(MeasureResult {
            size: Size::default(),
            baseline: 0.0,
            has_baseline: false,
            intrinsic: IntrinsicSize::default(),
            overflow: Overflow::default(),
        })
    }
}

/// 排版并测量文本：字体选择、断行、省略号、对齐、行盒与基线。
///
/// max_width 是可用宽度（dp）：Some 时用于按宽度换行与对齐参考（size.width 等于该值），
/// None 时只按换行符/段落分行且对齐参考宽度取最宽行。max_width 必须有限且非负。
/// 空文本（或 NoWrap 下只剩被丢弃的换行）得到 0 行、0×0 的空布局。
pub fn layout_text(
    shaper: &mut dyn Shaper,
    catalog: &FontCatalog,
    theme: &Theme,
    request: &TextLayoutRequest,
) -> Result<TextLayout, TypographyError> {
    if let Some(width) = request.max_width
        && (!width.is_finite() || width < 0.0)
    {
        return Err(TypographyError::InvalidConstraint {
            reason: format!("max_width 必须是有限非负数，收到 {width}"),
        });
    }
    let mut sink = DiagnosticSink::default();
    let plan = plan_text(
        catalog,
        theme,
        request.role,
        request.tone,
        &request.text,
        &mut sink,
    );
    let style = plan.style.clone();
    if plan.items.is_empty() {
        return Ok(empty_layout(sink));
    }
    // 逐簇塑形度量（换行簇不塑形）。
    let mut metrics: Vec<Option<ClusterMetric>> = Vec::with_capacity(plan.items.len());
    for item in &plan.items {
        match &item.selection {
            None => metrics.push(None),
            Some(selection) => {
                let metric = shape_cluster(shaper, &style, selection, &item.cluster.text)?;
                metrics.push(Some(metric));
            }
        }
    }
    // strut：取角色字体栈第一个打包族的空串度量，保证空行与短行基线稳定。
    let strut_selection =
        select_strut(catalog, &plan.text_stack, style.requested_weight, &mut sink);
    let strut = shape_cluster(shaper, &style, &strut_selection, "")?;

    // 构造段落：保留换行时换行簇分隔段落；不保留时整体成一段，换行簇被丢弃并只作为可选断点。
    let mut paragraphs: Vec<Paragraph> = Vec::new();
    if request.preserve_newlines {
        let mut start = 0usize;
        let mut index = 0usize;
        loop {
            if index == plan.items.len() || plan.items[index].cluster.newline {
                let para_items: Vec<usize> = (start..index).collect();
                let anchor = if start < index {
                    plan.items[start].cluster.start
                } else if index < plan.items.len() {
                    plan.items[index].cluster.start
                } else {
                    request.text.len()
                };
                let anchor_end = if start < index {
                    plan.items[index - 1].cluster.end
                } else {
                    anchor
                };
                paragraphs.push(build_paragraph(
                    &plan.items,
                    para_items,
                    anchor,
                    anchor_end,
                    request.wrap,
                ));
                if index == plan.items.len() {
                    break;
                }
                start = index + 1;
                index += 1;
            } else {
                index += 1;
            }
        }
    } else {
        let para_items: Vec<usize> = (0..plan.items.len())
            .filter(|&index| !plan.items[index].cluster.newline)
            .collect();
        if para_items.is_empty() {
            return Ok(empty_layout(sink));
        }
        let anchor_start = plan.items[para_items[0]].cluster.start;
        let anchor_end = plan.items[*para_items.last().unwrap_or(&para_items[0])]
            .cluster
            .end;
        paragraphs.push(build_paragraph(
            &plan.items,
            para_items,
            anchor_start,
            anchor_end,
            request.wrap,
        ));
    }

    let mut line_specs: Vec<LineSpec> = Vec::new();
    for paragraph in &paragraphs {
        line_specs.extend(wrap_paragraph(
            paragraph,
            &plan.items,
            &metrics,
            request.wrap,
            request.max_width,
        ));
    }
    let mut truncated = false;
    if let Some(limit) = request.max_lines {
        let limit = limit.max(1);
        if line_specs.len() > limit {
            line_specs.truncate(limit);
            truncated = true;
        }
    }

    // 省略号运行：按角色文字栈选择“…”的字体，权重按角色请求字重匹配；属于文字运行（非 emoji）。
    let ellipsis_ready = if request.overflow == TextOverflow::Ellipsis {
        let selection = select_for_cluster(
            catalog,
            &plan.text_stack,
            "…",
            false,
            style.requested_weight,
            &mut sink,
        );
        let metric = shape_cluster(shaper, &style, &selection, "…")?;
        Some((selection, metric))
    } else {
        None
    };

    // 逐行处理省略号（超越宽度预算的行，或 max_lines 截断后的末行）。
    let last_line_index = line_specs.len().saturating_sub(1);
    // max_lines 是否真的丢了行；行内溢出另行把 truncated 置真，但不应让末行无故加省略号。
    let lines_truncated = truncated;
    let mut rendered: Vec<RenderedLine> = Vec::with_capacity(line_specs.len());
    for (line_index, spec) in line_specs.into_iter().enumerate() {
        let mut items = spec.items;
        let mut ellipsized = false;
        if let Some((_, ellipsis_metric)) = &ellipsis_ready {
            let line_width: f64 = items.iter().map(|&item| advance_of(&metrics, item)).sum();
            let exceeds = request.max_width.is_some_and(|limit| line_width > limit);
            let is_last = line_index == last_line_index;
            let must_ellipsize = exceeds || (lines_truncated && is_last);
            if must_ellipsize {
                if let Some(limit) = request.max_width {
                    let mut width = line_width;
                    while !items.is_empty() && width + ellipsis_metric.advance > limit {
                        if let Some(removed) = items.pop() {
                            width -= advance_of(&metrics, removed);
                        }
                    }
                    truncated = true;
                    if ellipsis_metric.advance <= limit {
                        ellipsized = true;
                    }
                } else {
                    // 没有宽度预算时只有 max_lines 截断会走到这里，直接追加省略号。
                    ellipsized = true;
                    truncated = true;
                }
            }
        }
        let (anchor_start, anchor_end) = if items.is_empty() {
            (spec.anchor_start, spec.anchor_start)
        } else {
            (
                plan.items[items[0]].cluster.start,
                plan.items[*items.last().unwrap_or(&items[0])].cluster.end,
            )
        };
        rendered.push(RenderedLine {
            spec: LineSpec {
                items,
                anchor_start,
                anchor_end,
            },
            ellipsized,
        });
    }

    // 计算行宽、内容宽度与对齐参考宽度。
    let mut widths: Vec<f64> = Vec::with_capacity(rendered.len());
    let mut content_width = 0.0f64;
    for line in &rendered {
        let mut width: f64 = line
            .spec
            .items
            .iter()
            .map(|&item| advance_of(&metrics, item))
            .sum();
        if line.ellipsized
            && let Some((_, metric)) = &ellipsis_ready
        {
            width += metric.advance;
        }
        content_width = content_width.max(width);
        widths.push(width);
    }
    let reference_width = request.max_width.unwrap_or(content_width);
    let line_height = style.line_height;

    // 构造行盒与行内运行。
    let mut lines: Vec<LineBox> = Vec::with_capacity(rendered.len());
    for (line_index, (line, width)) in rendered.iter().zip(widths.iter()).enumerate() {
        struct RunDraft {
            start: usize,
            end: usize,
            selection: Selection,
            width: f64,
            kind: RunKind,
        }
        let mut drafts: Vec<RunDraft> = Vec::new();
        let mut ascent = strut.baseline;
        let mut descent = strut.height - strut.baseline;
        let mut display_text = String::new();
        for &item_index in &line.spec.items {
            let item = &plan.items[item_index];
            let Some(selection) = &item.selection else {
                continue;
            };
            let cluster = &item.cluster;
            display_text.push_str(&cluster.text);
            if let Some(metric) = &metrics[item_index] {
                ascent = ascent.max(metric.baseline);
                descent = descent.max(metric.height - metric.baseline);
            }
            let kind = if cluster.emoji {
                RunKind::Emoji
            } else {
                RunKind::Text
            };
            let advance = advance_of(&metrics, item_index);
            let same_run = drafts.last().is_some_and(|draft| {
                draft.end == cluster.start
                    && draft.selection.family == selection.family
                    && draft.selection.weight == selection.weight
                    && draft.selection.requested_weight == selection.requested_weight
                    && draft.selection.bundled == selection.bundled
                    && draft.selection.fallback == selection.fallback
                    && draft.kind == kind
            });
            if same_run {
                if let Some(draft) = drafts.last_mut() {
                    draft.end = cluster.end;
                    draft.width += advance;
                }
            } else {
                drafts.push(RunDraft {
                    start: cluster.start,
                    end: cluster.end,
                    selection: selection.clone(),
                    width: advance,
                    kind,
                });
            }
        }
        let mut runs: Vec<LaidOutRun> =
            Vec::with_capacity(drafts.len() + usize::from(line.ellipsized));
        for draft in drafts {
            runs.push(LaidOutRun {
                start: draft.start,
                end: draft.end,
                text: request
                    .text
                    .get(draft.start..draft.end)
                    .unwrap_or_default()
                    .to_owned(),
                family: draft.selection.family,
                weight: draft.selection.weight,
                requested_weight: draft.selection.requested_weight,
                size: style.font_size,
                line_height,
                tracking: style.tracking,
                width: draft.width,
                kind: draft.kind,
                bundled: draft.selection.bundled,
                fallback: draft.selection.fallback,
                ellipsis: false,
            });
        }
        if line.ellipsized
            && let Some((selection, metric)) = &ellipsis_ready
        {
            display_text.push('…');
            ascent = ascent.max(metric.baseline);
            descent = descent.max(metric.height - metric.baseline);
            runs.push(LaidOutRun {
                start: line.spec.anchor_end,
                end: line.spec.anchor_end,
                text: "…".to_owned(),
                family: selection.family.clone(),
                weight: selection.weight,
                requested_weight: selection.requested_weight,
                size: style.font_size,
                line_height,
                tracking: style.tracking,
                width: metric.advance,
                kind: RunKind::Text,
                bundled: selection.bundled,
                fallback: selection.fallback,
                ellipsis: true,
            });
        }
        let baseline = (line_height - (ascent + descent)) / 2.0 + ascent;
        let offset_x = match request.align {
            TextAlign::Start => 0.0,
            TextAlign::Center => (reference_width - width) / 2.0,
            TextAlign::End => reference_width - width,
        };
        lines.push(LineBox {
            index: line_index,
            source_start: line.spec.anchor_start,
            source_end: line.spec.anchor_end,
            text: display_text,
            width: *width,
            height: line_height,
            baseline,
            top: line_index as f64 * line_height,
            offset_x,
            runs,
            ellipsized: line.ellipsized,
        });
    }
    let first_baseline = lines.first().map(|line| line.top + line.baseline);
    let size = Size::new(reference_width, lines.len() as f64 * line_height);
    Ok(TextLayout {
        size,
        content_width,
        first_baseline,
        lines,
        truncated,
        diagnostics: sink.into_vec(),
    })
}
