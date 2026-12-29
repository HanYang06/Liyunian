//! text_input_wiring 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 纯文本剪贴板抽象：接线层只要求纯文本（富文本以后再加并回退到纯文本）。
///
/// 生产实现由适配层把系统剪贴板包成这个接口（GPUI 剪贴板、Windows 剪贴板等）；测试用 [`MemoryClipboard`]。
/// 接线层只调用 `read_text`/`write_text`，不做 IPC、不读业务数据。
pub(crate) trait Clipboard {
    /// 读取纯文本剪贴板内容；没有文本或不可用时返回 `None`。
    fn read_text(&mut self) -> Option<String>;
    /// 写入纯文本剪贴板（复制/剪切）。
    fn write_text(&mut self, text: &str);
}

/// 内存剪贴板：测试与运行时测试用；不接触操作系统剪贴板。
#[derive(Clone, Debug, Default)]
pub(crate) struct MemoryClipboard {
    pub(super) text: String,
}

impl MemoryClipboard {
    /// 空剪贴板（没有文本）。
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// 预置一段纯文本的剪贴板。
    #[must_use]
    pub(crate) fn with_text(text: impl Into<String>) -> Self {
        Self { text: text.into() }
    }

    /// 当前剪贴板文本（空串表示没有内容）。
    #[must_use]
    pub(crate) fn text(&self) -> &str {
        &self.text
    }
}

impl Clipboard for MemoryClipboard {
    fn read_text(&mut self) -> Option<String> {
        (!self.text.is_empty()).then(|| self.text.clone())
    }

    fn write_text(&mut self, text: &str) {
        text.clone_into(&mut self.text);
    }
}

/// 一次接线操作的有效属性（来自已挂载的 `TextInput` 节点；不读业务数据）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TextInputAttributes {
    /// 只读：可聚焦、可选择、可复制，但不能修改文本或历史。
    pub(crate) read_only: bool,
    /// 禁用：不接收焦点/指针/编辑（防御性检查；运行时本不应把事件送给禁用控件）。
    pub(crate) disabled: bool,
}

/// 文本输入接线需要的宿主环境，由运行时实现；接线层本身不读窗口、系统时间或 OS 剪贴板。
pub(crate) trait TextInputHost {
    /// 以给定**显示文本**（已提交文本，组字时组合区间被 preedit 替换）排版并返回几何。
    ///
    /// 运行时用当帧的排版快照实现（[`TextInputGeometry::layout_with`] 或 [`TextInputGeometry::new`]）；
    /// 文本或可用宽度变化后重新给出。返回 `None` 表示当前没有可用布局（接线层按「不移动/不滚入」处理）。
    fn geometry(&mut self, display_text: &str) -> Option<TextInputGeometry>;
    /// 注入时钟的当前时间（撤销合并间隔；不读系统时间）。
    fn now(&self) -> Duration;
    /// 纯文本剪贴板（复制/剪切写入、粘贴读取）。
    fn clipboard(&mut self) -> &mut dyn Clipboard;
    /// 光标滚入用的滚动句柄（`scroll::ScrollState`）：单行输入通常 `ScrollAxis::Horizontal`、多行通常纵向；
    /// 文本未放进滚动容器时返回 `None`（不请求滚入）。接线层直接调用 `scroll_rect_into_view`，不做滚动计算。
    fn scroll_state(&self) -> Option<&ScrollState> {
        None
    }
    /// 一屏可见行数（PageUp/PageDown 的步长；0 按 1 处理）。
    fn page_lines(&self) -> usize;
}

/// 每个已挂载输入控件的短暂接线状态（不进入父层共享句柄；重建时按句柄身份对齐、卸载时丢弃）。
#[derive(Clone, Debug, Default)]
pub(crate) struct TextInputController {
    // 连续上下行移动保持的目标列 x（内容坐标 dp）；其他编辑/移动/点击会清空。
    pub(super) goal_x: Option<f64>,
    // 指针拖动中保持的选区锚点（字节偏移）；None 表示没有在拖动。
    pub(super) drag_anchor: Option<usize>,
}

impl TextInputController {
    /// 新建没有目标列、没有拖动的控制器。
    #[must_use]
    pub(crate) fn new() -> Self {
        Self::default()
    }

    /// 清空短暂状态（失焦、重建对齐失败或卸载时调用）。
    pub(crate) fn reset(&mut self) {
        self.goal_x = None;
        self.drag_anchor = None;
    }

    /// 是否正在指针拖动选区（运行时据此保持指针捕获）。
    #[must_use]
    pub(crate) fn is_dragging(&self) -> bool {
        self.drag_anchor.is_some()
    }

    /// 当前垂直移动的目标列 x（诊断/测试用）；没有进行中的垂直移动时为 `None`。
    #[must_use]
    pub(crate) fn goal_x(&self) -> Option<f64> {
        self.goal_x
    }
}

/// 一次接线操作的结果：运行时据此发消息、重排与重绘。
// 结果标志是独立的纯值字段（消费/提交/文本/选区/preedit/重排/剪贴板/滚入），不是互斥开关。
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TextInputApply {
    /// 是否消费了这次输入（`false` 表示未归文本输入处理：忽略/禁用/只读拒绝 SetValue 等）。
    pub(crate) consumed: bool,
    /// 单行 Enter 提交：应发一次 `on_submit` 消息；其它情况为 `false`。
    pub(crate) submitted: bool,
    /// 已提交文本是否改变：应发一次 `on_change` 消息（应用读 `state.text()`）。
    pub(crate) text_changed: bool,
    /// 选区/光标是否改变（重绘光标/选区）。
    pub(crate) selection_changed: bool,
    /// preedit/组字会话是否改变（重绘组合下划线；未提交文本改变时 `text_changed` 为假）。
    pub(crate) composition_changed: bool,
    /// 文本或 preedit 是否改变：需要重新排版并重取几何（光标/选区/候选框位置）。
    pub(crate) needs_relayout: bool,
    /// 这次操作是否写了剪贴板（复制/剪切）。
    pub(crate) clipboard_written: bool,
    /// 光标是否被最小必要滚入（调用了 `ScrollState::scroll_rect_into_view` 且偏移改变）。
    pub(crate) scrolled: bool,
}

impl TextInputApply {
    /// 是否需要重绘（文本、选区或 preedit 任一改变）。
    #[must_use]
    pub(crate) fn redraw(&self) -> bool {
        self.text_changed || self.selection_changed || self.composition_changed
    }
}

/// 组合区间在显示文本中的位置（preedit 下划线与光标定位用）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct DisplayComposition {
    /// preedit 在显示文本中的起始字节偏移（已提交文本的组合区间起点）。
    pub(crate) start: usize,
    /// preedit 在显示文本中的结束字节偏移（不含）。
    pub(crate) end: usize,
    /// 组字光标在显示文本中的字节偏移（preedit 内光标）。
    pub(crate) caret: usize,
}

/// 当前显示快照：组字时把 preedit 替换进组合区间，供排版、绘制、指针映射与 IME 候选锚定。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TextInputDisplay {
    /// 显示文本：未组字时等于已提交文本；组字时组合区间被 preedit 替换。
    pub(crate) text: String,
    /// 显示光标（显示文本的字节偏移；组字时是 preedit 内光标）。
    pub(crate) caret: usize,
    /// 显示选区：未组字时是模型选区；组字时为 `None`（preedit 由 [`Self::composition`] 表达）。
    pub(crate) selection: Option<Selection>,
    /// 组字区间与 preedit 光标；未组字时为 `None`。
    pub(crate) composition: Option<DisplayComposition>,
}

impl TextInputDisplay {
    /// 是否有活动组字会话。
    #[must_use]
    pub(crate) fn is_composing(&self) -> bool {
        self.composition.is_some()
    }
}

/// 光标几何（内容坐标，单位 dp；相对排版/内容原点，未做像素取整）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CaretGeometry {
    /// 光标所在的可视行号（0 起）。
    pub(crate) line: usize,
    /// 光标 x（内容坐标；行内对齐偏移已计入）。
    pub(crate) x: f64,
    /// 行顶 y（内容坐标）。
    pub(crate) top: f64,
    /// 行高（dp）。
    pub(crate) height: f64,
    /// 行基线 y（内容坐标；`top + 行内基线`）。
    pub(crate) baseline: f64,
}

impl CaretGeometry {
    /// 光标矩形（内容坐标；宽度 0 表示光标是一条线，绘制层可加 1 物理像素的笔画宽度）。
    #[must_use]
    pub(crate) fn rect(&self) -> Rect {
        Rect::new(self.x, self.top, 0.0, self.height)
    }
}

/// 选区在某一可视行上的高亮矩形（内容坐标 dp；像素取整由绘制层做）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct SelectionRect {
    /// 可视行号（0 起）。
    pub(crate) line: usize,
    /// 左 x（内容坐标）。
    pub(crate) x: f64,
    /// 行顶 y（内容坐标）。
    pub(crate) top: f64,
    /// 宽（dp；选中空行的换行/行尾时为 0，绘制层可加常数宽度）。
    pub(crate) width: f64,
    /// 行高（dp）。
    pub(crate) height: f64,
}

/// 文本输入的排版几何：`TextLayout` 的行盒 + 用同一 `MeasureShaper` 快照算出的逐簇推进宽度。
///
/// 排版 `TextLayout` 的 `LaidOutRun` 只给整段 run 宽度，指针命中与光标/选区需要每簇的 x；
/// 这里按排版核心与适配层绘制相同的规则（`簇宽 + 字距`，见 `typography::layout_text` 与
/// `adapter::text` 的逐簇定位）用同一 `MeasureShaper` 重算每簇推进：真实运行时传与排版同一份
/// 塑形留痕快照（`adapter::text::RecordedShaper`），测试用 mock shaper。宽度非有限或为负的簇按 0 宽处理。
#[derive(Clone, Debug)]
pub(crate) struct TextInputGeometry {
    pub(super) layout: TextLayout,
    pub(super) lines: Vec<LineGeometry>,
}

impl TextInputGeometry {
    /// 用排版请求直接排版并建立几何（内部调 `typography::layout_text` 与 `MeasureShaper`）。
    ///
    /// # Errors
    ///
    /// 排版核心报告的约束/塑形错误（[`TypographyError`]）。
    pub(crate) fn layout_with(
        shaper: &dyn MeasureShaper,
        catalog: &FontCatalog,
        theme: &Theme,
        request: &TextLayoutRequest,
    ) -> Result<Self, TypographyError> {
        /// 把共享的 `MeasureShaper` 转发成 `layout_text` 需要的 `&mut dyn Shaper`。
        struct ForwardShim<'a>(&'a dyn MeasureShaper);
        impl Shaper for ForwardShim<'_> {
            fn shape(&mut self, request: &ShapeRequest<'_>) -> ShapeResult {
                self.0.shape(request)
            }
        }
        let mut forwarding = ForwardShim(shaper);
        let layout = layout_text(&mut forwarding, catalog, theme, request)?;
        Ok(Self::new(layout, shaper))
    }

    /// 从已排版的 `TextLayout` 建立几何；`shaper` 必须与产生该布局的排版使用同一份簇度量。
    #[must_use]
    pub(crate) fn new(layout: TextLayout, shaper: &dyn MeasureShaper) -> Self {
        let mut lines = Vec::with_capacity(layout.lines.len());
        for line in &layout.lines {
            let mut clusters: Vec<ClusterGeometry> = Vec::new();
            let mut x = line.offset_x;
            for run in &line.runs {
                let tracking = if run.tracking.is_finite() {
                    run.tracking
                } else {
                    0.0
                };
                for cluster in segment_text(&run.text) {
                    let measured = shaper.shape(&ShapeRequest {
                        text: &cluster.text,
                        family: &run.family,
                        weight: run.weight,
                        size_dp: run.size,
                    });
                    let base = if measured.width.is_finite() && measured.width > 0.0 {
                        measured.width
                    } else {
                        0.0
                    };
                    let advance = (base + tracking).max(0.0);
                    let (start, end) = if run.ellipsis {
                        (line.source_end, line.source_end)
                    } else {
                        (run.start + cluster.start, run.start + cluster.end)
                    };
                    clusters.push(ClusterGeometry {
                        start,
                        end,
                        x,
                        width: advance,
                        ellipsis: run.ellipsis,
                    });
                    x += advance;
                }
            }
            lines.push(LineGeometry {
                source_start: line.source_start,
                source_end: line.source_end,
                top: line.top,
                height: line.height,
                baseline: line.baseline,
                offset_x: line.offset_x,
                width: line.width,
                clusters,
                ellipsized: line.ellipsized,
            });
        }
        Self { layout, lines }
    }

    /// 原始排版结果（尺寸、行盒、基线）；绘制层/运行时可用于占位与裁剪。
    #[must_use]
    pub(crate) fn layout(&self) -> &TextLayout {
        &self.layout
    }

    /// 可视行数。
    #[must_use]
    pub(crate) fn line_count(&self) -> usize {
        self.lines.len()
    }

    /// 字节偏移所在的可视行：软换行边界优先归下一行开头；硬换行前的偏移归上一行行尾；空行归自身；
    /// 空文本或越界时返回 0。
    #[must_use]
    pub(crate) fn line_of(&self, offset: usize) -> usize {
        if self.lines.is_empty() {
            return 0;
        }
        if let Some(index) = self
            .lines
            .iter()
            .position(|line| line.source_start == offset && offset <= line.source_end)
        {
            return index;
        }
        self.lines
            .iter()
            .rposition(|line| offset >= line.source_start && offset <= line.source_end)
            .unwrap_or(self.lines.len() - 1)
    }

    /// 某个可视行的行首/行尾字节偏移（`end=true` 取行尾）。
    #[must_use]
    pub(crate) fn line_edge(&self, line: usize, end: bool) -> usize {
        self.lines.get(line).map_or(0, |geometry| {
            if end {
                geometry.source_end
            } else {
                geometry.source_start
            }
        })
    }

    /// 光标几何：偏移是显示文本的字节偏移（组字时用 preedit 内光标）；没有行盒（空文本）时返回零矩形。
    #[must_use]
    pub(crate) fn caret(&self, offset: usize) -> CaretGeometry {
        if self.lines.is_empty() {
            return CaretGeometry::default();
        }
        let line = self.line_of(offset);
        let geometry = &self.lines[line];
        CaretGeometry {
            line,
            x: self.x_in_line(line, offset),
            top: geometry.top,
            height: geometry.height,
            baseline: geometry.top + geometry.baseline,
        }
    }

    /// 选区逐行矩形（显示文本偏移；没有选区返回空）。
    ///
    /// 每行取选区与行内保留原文的交集；选区越过行尾（含换行）时该行延伸到行宽末端；
    /// 空行被选中（含换行）时给出一段零宽矩形，绘制层可加常数宽度表示选中的换行。
    #[must_use]
    pub(crate) fn selection_rects(&self, selection: Selection) -> Vec<SelectionRect> {
        let range = selection.range();
        let (start, end) = (range.start, range.end);
        if start >= end {
            return Vec::new();
        }
        let mut rects = Vec::new();
        for (index, line) in self.lines.iter().enumerate() {
            let has_text_overlap = end > line.source_start && start < line.source_end;
            let covers_newline = end > line.source_end && start <= line.source_start;
            if !has_text_overlap && !covers_newline {
                continue;
            }
            let seg_start = start.max(line.source_start);
            let x1 = if seg_start < line.source_start {
                line.offset_x
            } else {
                self.x_in_line(index, seg_start)
            };
            let x2 = if end > line.source_end {
                line.offset_x + line.width
            } else {
                self.x_in_line(index, end)
            };
            rects.push(SelectionRect {
                line: index,
                x: x1,
                top: line.top,
                width: (x2 - x1).max(0.0),
                height: line.height,
            });
        }
        rects
    }

    /// 把内容坐标的点映射到最近的 grapheme 边界（显示文本字节偏移）。
    ///
    /// y 取所在可视行（首行之上取首行、末行之下取末行）；x 按簇中点取较近的边界；
    /// 行尾之外取行尾（省略号行取被省略的原文末尾）；空行取其行首。
    #[must_use]
    pub(crate) fn offset_at(&self, point: Point) -> usize {
        if self.lines.is_empty() {
            return 0;
        }
        let line = self
            .lines
            .iter()
            .position(|geometry| point.y < geometry.top + geometry.height)
            .unwrap_or(self.lines.len() - 1);
        self.offset_at_x(line, point.x)
    }

    /// 某一可视行内 x → 最近 grapheme 边界（x 是内容坐标；不做像素取整）。
    #[must_use]
    pub(crate) fn offset_at_x(&self, line: usize, x: f64) -> usize {
        let Some(geometry) = self.lines.get(line) else {
            return 0;
        };
        let mut last_end = geometry.source_start;
        for cluster in &geometry.clusters {
            if cluster.ellipsis {
                continue;
            }
            if x < cluster.x + cluster.width * 0.5 {
                return cluster.start;
            }
            last_end = cluster.end;
        }
        if geometry.ellipsized {
            geometry.source_end
        } else {
            last_end.max(geometry.source_start)
        }
    }

    /// 垂直移动：从 `offset` 所在可视行移动 `delta` 行并尽量保持目标列 x。
    ///
    /// 返回 `(目标偏移, 目标列 x)`：`goal_x` 为 `None` 时以当前光标 x 为目标列；到了首/末行不动
    /// （偏移保持、目标列保留）。调用方把返回的目标列存回控制器，连续上下行移动即保持原列。
    #[must_use]
    pub(crate) fn move_vertical(
        &self,
        offset: usize,
        delta: isize,
        goal_x: Option<f64>,
    ) -> (usize, f64) {
        if self.lines.is_empty() {
            return (0, goal_x.unwrap_or(0.0));
        }
        let current = self.line_of(offset);
        let current_x = goal_x.unwrap_or_else(|| self.x_in_line(current, offset));
        let count = isize::try_from(self.lines.len()).unwrap_or(isize::MAX);
        let last = count - 1;
        let current_index = isize::try_from(current).unwrap_or(isize::MAX);
        let target = usize::try_from((current_index + delta).clamp(0, last)).unwrap_or(0);
        if target == current {
            return (offset, current_x);
        }
        (self.offset_at_x(target, current_x), current_x)
    }

    /// 某一可视行内偏移的 x（内容坐标）：行首/行尾/行内簇边界或簇右缘；省略号行行尾取含省略号的行宽。
    pub(super) fn x_in_line(&self, line: usize, offset: usize) -> f64 {
        let Some(geometry) = self.lines.get(line) else {
            return 0.0;
        };
        if offset <= geometry.source_start {
            return geometry.offset_x;
        }
        if offset >= geometry.source_end {
            return geometry.offset_x + geometry.width;
        }
        for (index, cluster) in geometry.clusters.iter().enumerate() {
            if cluster.ellipsis {
                continue;
            }
            if offset < cluster.start {
                return cluster.x;
            }
            if offset == cluster.start {
                return cluster.x;
            }
            if offset < cluster.end {
                return cluster.x;
            }
            if offset == cluster.end {
                return geometry
                    .clusters
                    .get(index + 1)
                    .filter(|next| !next.ellipsis && next.start == cluster.end)
                    .map_or(cluster.x + cluster.width, |next| next.x);
            }
        }
        geometry.offset_x + geometry.width
    }
}

/// 当前显示状态的光标几何（组字时为 preedit 内光标）；没有可用布局时返回 `None`。
#[must_use]
pub(crate) fn caret_geometry(
    state: &TextInputState,
    host: &mut dyn TextInputHost,
) -> Option<CaretGeometry> {
    let display = state.display();
    let geometry = host.geometry(&display.text)?;
    Some(geometry.caret(display.caret))
}

/// 当前显示选区的逐行矩形（组字期间没有显示选区，返回空；preedit 用 [`composition_geometry`]）。
#[must_use]
pub(crate) fn selection_geometry(
    state: &TextInputState,
    host: &mut dyn TextInputHost,
) -> Vec<SelectionRect> {
    let display = state.display();
    let Some(selection) = display.selection else {
        return Vec::new();
    };
    host.geometry(&display.text)
        .map_or_else(Vec::new, |geometry| geometry.selection_rects(selection))
}

/// 活动 preedit 的逐行矩形（组合下划线/命中用）；未组字时返回空。
#[must_use]
pub(crate) fn composition_geometry(
    state: &TextInputState,
    host: &mut dyn TextInputHost,
) -> Vec<SelectionRect> {
    let display = state.display();
    let Some(composition) = display.composition else {
        return Vec::new();
    };
    host.geometry(&display.text)
        .map_or_else(Vec::new, |geometry| {
            geometry.selection_rects(Selection::new(composition.start, composition.end))
        })
}

/// 键盘事件映射出的意图（与内核 `EditCommand` 分开：有些键需要布局、剪贴板或提交语义）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum KeyIntent {
    /// 直接交给内核的编辑/移动命令（左右/词移动、删除、撤销/重做、全选、复制、剪切、换行等）。
    Edit(EditCommand),
    /// 上/下方向键：按布局行盒移动到相邻可视行并保持目标列。
    VisualLine {
        /// 行增量（-1 上、+1 下）。
        delta: isize,
        /// 是否保持 anchor 扩展/收缩选区。
        extend: bool,
    },
    /// PageUp/PageDown：按布局行盒移动一页（步长由宿主 `page_lines` 给定；方向 -1/+1）。
    Page {
        /// 页方向（-1 上一页、+1 下一页）。
        direction: isize,
        /// 是否保持 anchor 扩展/收缩选区。
        extend: bool,
    },
    /// Home/End：按布局行盒到当前可视行的行首/行尾（`end = true` 为行尾）。
    LineEdge {
        /// 是否到行尾。
        end: bool,
        /// 是否保持 anchor 扩展/收缩选区。
        extend: bool,
    },
    /// 主修饰键 + 上/下：按逻辑段落（LF 分隔）跳转。
    Paragraph {
        /// 是否向后（下）跳。
        forward: bool,
        /// 是否保持 anchor 扩展/收缩选区。
        extend: bool,
    },
    /// Enter：单行提交、多行换行（由 [`apply_key`] 按句柄与是否组字决定）。
    Enter,
    /// 主修饰键 + V：读取剪贴板后粘贴。
    Paste,
    /// 不归文本输入处理（Tab/Escape、释放、带 Alt、未识别的修饰组合、控制字符）。
    Ignore,
}

/// 把一次按键映射成文本输入的意图（纯函数；与 `focus.rs` 的 `is_text_editing_key` 集合一致）。
///
/// - 只处理按下阶段（释放归焦点层的激活规则）；带 Alt 的键不归文本输入（与焦点层一致）；
/// - 无主修饰键（可带 Shift）：字符（控制字符忽略）、Space、退格/删除、方向键、Home/End、PageUp/PageDown、Enter；
/// - 主修饰键（不带 Alt）：A 全选、C 复制、X 剪切、V 粘贴、Z 撤销、Shift+Z 或 Y 重做、
///   Backspace/Delete 按词删除、左右按词移动、Home/End 文首/文尾、上/下按段落跳转；带 Shift 的方向/Home/End 扩展选区；
/// - Tab 与 Escape 不归文本输入（Tab 走焦点顺序，Escape 归浮层/快捷键）；
/// - 带主修饰键的 A/C/V/X 若同时按 Shift 不映射（`Ignore`）；Shift+Z 为多平台通用的重做。
#[must_use]
pub(crate) fn map_key_event(event: KeyEvent) -> KeyIntent {
    if event.phase != KeyPhase::Press {
        return KeyIntent::Ignore;
    }
    let modifiers = event.modifiers;
    let shift = modifiers.shift();
    if modifiers.alt() {
        // 与 focus 层一致：Alt 组合不进入文本编辑（留给快捷键/菜单助记键）。
        return KeyIntent::Ignore;
    }
    if modifiers.primary() {
        return match event.key {
            Key::Character(character) => match character.to_ascii_lowercase() {
                'a' if !shift => KeyIntent::Edit(EditCommand::SelectAll),
                'c' if !shift => KeyIntent::Edit(EditCommand::Copy),
                'x' if !shift => KeyIntent::Edit(EditCommand::Cut),
                'v' if !shift => KeyIntent::Paste,
                'z' if shift => KeyIntent::Edit(EditCommand::Redo),
                'z' => KeyIntent::Edit(EditCommand::Undo),
                'y' if !shift => KeyIntent::Edit(EditCommand::Redo),
                _ => KeyIntent::Ignore,
            },
            Key::Backspace => KeyIntent::Edit(EditCommand::BackspaceWord),
            Key::Delete => KeyIntent::Edit(EditCommand::DeleteWord),
            Key::ArrowLeft => KeyIntent::Edit(EditCommand::Move {
                motion: crate::text_input::Motion::PrevWord,
                extend: shift,
            }),
            Key::ArrowRight => KeyIntent::Edit(EditCommand::Move {
                motion: crate::text_input::Motion::NextWord,
                extend: shift,
            }),
            Key::ArrowUp => KeyIntent::Paragraph {
                forward: false,
                extend: shift,
            },
            Key::ArrowDown => KeyIntent::Paragraph {
                forward: true,
                extend: shift,
            },
            Key::Home => KeyIntent::Edit(EditCommand::Move {
                motion: crate::text_input::Motion::DocumentStart,
                extend: shift,
            }),
            Key::End => KeyIntent::Edit(EditCommand::Move {
                motion: crate::text_input::Motion::DocumentEnd,
                extend: shift,
            }),
            _ => KeyIntent::Ignore,
        };
    }
    match event.key {
        Key::Character(character) => {
            if character.is_control() {
                KeyIntent::Ignore
            } else {
                // 字符已由适配层按当前布局与 Shift 归一化（中文标点/emoji 文本由 IME 事件进来，不经过这里）。
                KeyIntent::Edit(EditCommand::InsertText(character.to_string()))
            }
        }
        Key::Space => KeyIntent::Edit(EditCommand::InsertText(" ".to_owned())),
        Key::Backspace => KeyIntent::Edit(EditCommand::Backspace),
        Key::Delete => KeyIntent::Edit(EditCommand::Delete),
        Key::Enter => KeyIntent::Enter,
        Key::ArrowLeft => KeyIntent::Edit(EditCommand::Move {
            motion: crate::text_input::Motion::PrevGrapheme,
            extend: shift,
        }),
        Key::ArrowRight => KeyIntent::Edit(EditCommand::Move {
            motion: crate::text_input::Motion::NextGrapheme,
            extend: shift,
        }),
        Key::ArrowUp => KeyIntent::VisualLine {
            delta: -1,
            extend: shift,
        },
        Key::ArrowDown => KeyIntent::VisualLine {
            delta: 1,
            extend: shift,
        },
        Key::Home => KeyIntent::LineEdge {
            end: false,
            extend: shift,
        },
        Key::End => KeyIntent::LineEdge {
            end: true,
            extend: shift,
        },
        Key::PageUp => KeyIntent::Page {
            direction: -1,
            extend: shift,
        },
        Key::PageDown => KeyIntent::Page {
            direction: 1,
            extend: shift,
        },
        Key::Tab | Key::Escape => KeyIntent::Ignore,
    }
}

/// 应用一次键盘事件（来自 `focus::KeyCommand::TextInput(event)` 或适配层直接归一化的文本编辑键）。
///
/// - 未映射的键、禁用控件返回未消费（`consumed = false`）；只读控件允许移动/全选/复制，拒绝一切会改文本
///   或历史的命令（返回 `consumed = true`、无变化、历史不变）；
/// - 单行 Enter（非组字）是提交：`submitted = true`、文本不变；多行 Enter 插入换行；组字中 Enter 只确认组字；
/// - 上下行/Home/End/翻页/段落在组字时先确认组字，再按确认后的文本重排后移动；
/// - 复制/剪切通过 `host.clipboard()` 写入；粘贴从 `host.clipboard()` 读取（空剪贴板不改文本）；
/// - 每个会改变文本/选区/preedit 的操作用 `host.geometry` 取当前显示文本的光标，调用宿主的 `ScrollState`
///   做最小必要滚入。
pub(crate) fn apply_key(
    state: &TextInputState,
    controller: &mut TextInputController,
    attributes: TextInputAttributes,
    event: KeyEvent,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    let intent = map_key_event(event);
    if intent == KeyIntent::Ignore || attributes.disabled {
        return TextInputApply::default();
    }
    match intent {
        KeyIntent::Ignore => TextInputApply::default(),
        KeyIntent::Edit(command) => apply_edit(state, controller, attributes, command, host),
        KeyIntent::Paste => {
            let Some(text) = host.clipboard().read_text() else {
                controller.goal_x = None;
                return TextInputApply {
                    consumed: true,
                    ..TextInputApply::default()
                };
            };
            apply_edit(
                state,
                controller,
                attributes,
                EditCommand::Paste(text),
                host,
            )
        }
        KeyIntent::Enter => apply_enter(state, controller, attributes, host),
        KeyIntent::VisualLine { delta, extend } => {
            move_vertically(state, controller, attributes, delta, extend, host)
        }
        KeyIntent::Page { direction, extend } => {
            let page = isize::try_from(host.page_lines().max(1)).unwrap_or(isize::MAX);
            move_vertically(
                state,
                controller,
                attributes,
                direction * page,
                extend,
                host,
            )
        }
        KeyIntent::LineEdge { end, extend } => {
            move_to_line_edge(state, controller, attributes, end, extend, host)
        }
        KeyIntent::Paragraph { forward, extend } => {
            jump_paragraph(state, controller, attributes, forward, extend, host)
        }
    }
}

/// 输入法事件（适配层把平台 IME 事件归一化到这里；纯值）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ImeEvent {
    /// 组字开始（可带初始 preedit 与 preedit 内光标）；已有会话时不重置。
    Start {
        /// 初始 preedit（可为空）。
        preedit: String,
        /// preedit 内光标字节偏移；`None` 表示末尾。
        caret: Option<usize>,
    },
    /// 组字更新：preedit 与 preedit 内光标（`None` 表示末尾）；没有活动会话时以当前选区自动开始。
    Update {
        /// 新的 preedit 文本。
        preedit: String,
        /// preedit 内光标字节偏移；`None` 表示末尾。
        caret: Option<usize>,
    },
    /// 提交：`text` 为 `Some` 时以该文本作为最终提交内容（平台直接给结果串），否则提交当前 preedit。
    /// 提交作为一个整体事务写入缓冲区与历史，并在文本改变时触发一次 on_change。
    Commit {
        /// 平台给出的最终提交文本；`None` 表示提交当前 preedit。
        text: Option<String>,
    },
    /// 取消并丢弃 preedit：不改已提交文本、选区与历史。
    Cancel,
    /// 失去焦点：按固定规则**提交** preedit（不丢用户已输入内容）并清理会话；只读时取消。
    Blur,
}

/// 应用一次输入法事件。
///
/// - preedit 更新（Start/Update）不写已提交缓冲区、不进撤销、`text_changed = false`，只报 `composition_changed`；
/// - `Commit` 的整体提交是一次撤销组并把选区折叠到插入文本末尾；文本改变时 `text_changed = true`（→ 一次 on_change）；
/// - `Cancel` 丢弃 preedit，不改文本/历史/选区；
/// - `Blur` 统一选择**提交** preedit（平台惯例之一，保证不丢已输入内容；只读时取消），并断开连续键入合并；
///   无论哪种都清理会话，不留下悬挂 preedit；
/// - 只读控件不接受组字（Start/Update/Commit 被忽略；Cancel/Blur 只做清理）；禁用控件只做 `Blur` 清理；
/// - 需要绘制/滚入时用 `host.geometry` 取当前显示快照（含 preedit）的光标几何。
pub(crate) fn apply_ime(
    state: &TextInputState,
    attributes: TextInputAttributes,
    event: ImeEvent,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    let read_only = attributes.read_only;
    if attributes.disabled {
        if matches!(event, ImeEvent::Blur) {
            let flags = state.with_model(|model| {
                let mut flags = Flags::default();
                flags.merge(&model.blur(false));
                flags
            });
            return complete(state, host, true, flags, false);
        }
        return TextInputApply::default();
    }
    match event {
        ImeEvent::Start { preedit, caret } => {
            if read_only {
                return TextInputApply::default();
            }
            let flags = state.with_model(|model| {
                let mut flags = Flags::default();
                flags.merge(&model.begin_composition());
                if !preedit.is_empty() || caret.is_some() {
                    flags.merge(&model.update_preedit(preedit, caret));
                }
                flags
            });
            complete(state, host, true, flags, false)
        }
        ImeEvent::Update { preedit, caret } => {
            if read_only {
                return TextInputApply::default();
            }
            let flags = state.with_model(|model| {
                let mut flags = Flags::default();
                flags.merge(&model.update_preedit(preedit, caret));
                flags
            });
            complete(state, host, true, flags, false)
        }
        ImeEvent::Commit { text } => {
            if read_only {
                return TextInputApply::default();
            }
            let flags = state.with_model(|model| {
                let mut flags = Flags::default();
                if let Some(text) = text {
                    flags.merge(&model.update_preedit(text, None));
                    flags.merge(&model.commit_composition());
                } else {
                    flags.merge(&model.commit_composition());
                }
                flags
            });
            complete(state, host, true, flags, false)
        }
        ImeEvent::Cancel => {
            let flags = state.with_model(|model| {
                let mut flags = Flags::default();
                flags.merge(&model.cancel_composition());
                flags
            });
            complete(state, host, true, flags, false)
        }
        ImeEvent::Blur => {
            let flags = state.with_model(|model| {
                let mut flags = Flags::default();
                flags.merge(&model.blur(!read_only));
                flags
            });
            complete(state, host, true, flags, false)
        }
    }
}

/// 指针按下（内容坐标 dp）：置光标；`shift` 时从当前选区 anchor 扩展选区；开始拖动。
///
/// - 组字中点击：先按 Enter 的确认规则结束组字（只读时丢弃），再用确认后的文本定位；
/// - 禁用控件不响应（返回未消费）；只读控件允许定位与选择（用于复制）；
/// - 点击行尾空白/控件内任意空白映射到最近 grapheme 边界（越界坐标夹到首/末行与行首/行尾）；
/// - 拖动期间调用 [`pointer_move`] 扩展选区、[`pointer_up`] 结束拖动；拖出控件的视口追踪由运行时指针捕获负责。
pub(crate) fn pointer_down(
    state: &TextInputState,
    controller: &mut TextInputController,
    attributes: TextInputAttributes,
    point: Point,
    shift: bool,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    if attributes.disabled {
        return TextInputApply::default();
    }
    let commit = settle_composition(state, attributes.read_only);
    let mut flags = commit;
    let anchor_before = state.with_model(|model| model.selection().anchor());
    let display = state.display();
    let Some(geometry) = host.geometry(&display.text) else {
        controller.goal_x = None;
        return complete(state, host, true, flags, false);
    };
    let hit = geometry.offset_at(point);
    let outcome = state.with_model(|model| {
        if shift {
            model.set_selection(anchor_before, hit)
        } else {
            model.set_caret(hit)
        }
    });
    flags.merge(&outcome);
    let anchor = state.with_model(|model| model.selection().anchor());
    controller.drag_anchor = Some(anchor);
    controller.goal_x = None;
    complete(state, host, true, flags, false)
}
