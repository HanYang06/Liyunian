//! 文本输入接线（crate 私有）：把焦点层的键盘事件、输入法事件、指针与排版几何接到
//! [`TextInputState`](crate::text_input::TextInputState) 的编辑内核，给出运行时/适配层要用的纯逻辑结果。
//!
//! 设计依据：[text-input.md](../../../docs/design/liyunian-gelv/text-input.md)、
//! [component-runtime.md](../../../docs/design/liyunian-gelv/component-runtime.md) §3.3、§6.7 与
//! [component-api.md](../../../docs/design/liyunian-gelv/component-api.md) §4。
//!
//! 本模块只做平台无关的「事件 → 编辑/选区/几何/消息条件」：
//!
//! - **键盘**：`focus::KeyCommand::TextInput(KeyEvent)` 的键位映射（与 `focus.rs` 的文本输入编辑键集合一致：
//!   字符、Space、退格/删除、方向键、Home/End、PageUp/PageDown，以及主修饰键 A/C/V/X/Z/Y/Backspace/Delete/方向键/Home/End）、
//!   只读/禁用规则、单行 Enter 提交与多行换行、剪贴板（[`Clipboard`] 抽象）、撤销/重做与垂直移动的目标列；
//! - **输入法**：组字开始/更新/提交/取消/失焦（统一规则：失焦提交 preedit 并清理会话；只读时不接受组字）；
//! - **指针**：按下置光标、拖动扩展选区、Shift+点击扩展；点击空白到最近 grapheme 边界（内容坐标 dp → 字节偏移）；
//! - **几何**：用排版 `TextLayout` 与同一 `MeasureShaper` 快照算每簇推进宽度，给出光标矩形、选区逐行矩形、
//!   preedit 下划线范围、IME 候选锚点与最小必要滚入量；
//! - **语义**：textbox 描述（角色、值、选区、只读/禁用/无效、SetValue 是否可用）与 SetValue 的应用。
//!
//! **不在这里做的**：GPUI 的键盘/IME/剪贴板事件接入、光标/选区/preedit 绘制、运行时命令分发与焦点路由、
//! 真实中文输入法人工验收（属于 `m4-text-wiring` 接线任务与 adapter/runtime）。本模块不读系统时间（时钟由
//! [`TextInputHost::now`] 注入）、不读主题/文件（布局几何由 [`TextInputHost::geometry`] 给出）、不持有窗口或全局状态。
//!
//! # 与运行时/适配层的接口
//!
//! - 运行时每个已挂载输入控件持有一个 [`TextInputController`]（短暂状态：垂直目标列、拖动锚点）与一个
//!   实现 [`TextInputHost`] 的宿主：`geometry` 用当帧排版快照（[`TextInputGeometry::layout_with`] 或
//!   [`TextInputGeometry::new`]，真实塑形留痕 `adapter::text::RecordedShaper` 作为 `MeasureShaper`）、`now` 用注入时钟、
//!   `clipboard` 接适配层系统剪贴板、`viewport`/`page_lines` 给出可见内容视口与翻页行数。
//! - 焦点层把 `KeyCommand::TextInput(event)` 交给 [`apply_key`]；输入法事件交给 [`apply_ime`]；指针按下/移动/抬起
//!   交给 [`pointer_down`]/[`pointer_move`]/[`pointer_up`]；语义 SetValue 交给 [`apply_set_value`]。
//! - 每个操作返回 [`TextInputApply`]：`consumed`（是否消费）、`text_changed`（→ on_change 一次）、`submitted`
//!   （→ on_submit 一次）、`selection_changed`/`composition_changed`（重绘）、`needs_relayout`（文本或 preedit 变了，
//!   重新取排版几何）、`clipboard_written`（复制/剪切写了剪贴板）、`scrolled`（光标被最小必要滚入：直接调用
//!   `scroll::ScrollState::scroll_rect_into_view`，偏移是否改变）。
//! - 光标/选区/预编辑的绘制几何由 [`caret_geometry`]、[`selection_geometry`]、[`composition_geometry`] 给出；
//!   像素取整与颜色 token 由绘制层负责。

// 接线层还没有生产调用点：运行时（ViewHost / m4-text-wiring）与适配层接线在后续任务接入；
// 在那之前由模块统一放行 dead_code（与 color.rs / state.rs 同一约定），接入后移除。
#![allow(dead_code)]

use std::time::Duration;

use crate::focus::{Key, KeyEvent, KeyPhase};
use crate::geometry::{Point, Rect};
use crate::scroll::ScrollState;
use crate::semantics::{Action, Role};
use crate::text_input::{EditCommand, EditOutcome, Selection, TextInputState};
use crate::theme::Theme;
use crate::typography::{
    FontCatalog, MeasureShaper, ShapeRequest, ShapeResult, Shaper, TextLayout, TextLayoutRequest,
    TypographyError, layout_text, segment_text,
};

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
    text: String,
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
    goal_x: Option<f64>,
    // 指针拖动中保持的选区锚点（字节偏移）；None 表示没有在拖动。
    drag_anchor: Option<usize>,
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

/// 一个可视行的几何：来源区间、行盒与逐簇推进（含省略号簇）。
#[derive(Clone, Debug)]
struct LineGeometry {
    source_start: usize,
    source_end: usize,
    top: f64,
    height: f64,
    baseline: f64,
    offset_x: f64,
    width: f64,
    clusters: Vec<ClusterGeometry>,
    ellipsized: bool,
}

/// 一个显示簇的几何：原文区间（省略号簇为行尾锚点）、x 与推进宽度。
#[derive(Clone, Debug)]
struct ClusterGeometry {
    start: usize,
    end: usize,
    x: f64,
    width: f64,
    ellipsis: bool,
}

/// 文本输入的排版几何：`TextLayout` 的行盒 + 用同一 `MeasureShaper` 快照算出的逐簇推进宽度。
///
/// 排版 `TextLayout` 的 `LaidOutRun` 只给整段 run 宽度，指针命中与光标/选区需要每簇的 x；
/// 这里按排版核心与适配层绘制相同的规则（`簇宽 + 字距`，见 `typography::layout_text` 与
/// `adapter::text` 的逐簇定位）用同一 `MeasureShaper` 重算每簇推进：真实运行时传与排版同一份
/// 塑形留痕快照（`adapter::text::RecordedShaper`），测试用 mock shaper。宽度非有限或为负的簇按 0 宽处理。
#[derive(Clone, Debug)]
pub(crate) struct TextInputGeometry {
    layout: TextLayout,
    lines: Vec<LineGeometry>,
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
    fn x_in_line(&self, line: usize, offset: usize) -> f64 {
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

/// 一次操作累计的编辑标志（合并多个内核结果；剪贴板单独处理）。
// 累计的变化标志（与 TextInputApply 对应）。
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Copy, Debug, Default)]
struct Flags {
    text_changed: bool,
    selection_changed: bool,
    composition_changed: bool,
    submitted: bool,
}

impl Flags {
    /// 合并一个内核结果的变化标志。
    fn merge(&mut self, outcome: &EditOutcome) {
        self.text_changed |= outcome.text_changed();
        self.selection_changed |= outcome.selection_changed();
        self.composition_changed |= outcome.composition_changed();
    }
}

/// 把累计标志整理成 [`TextInputApply`]，并在内容/选区变化后让光标最小必要滚入。
///
/// 滚入直接调用 `ScrollState::scroll_rect_into_view(caret_rect)`：宿主给出滚动句柄时按其滚动轴
/// 只滚刚好露出的量；单行输入用水平轴、多行用纵轴（由宿主配置）。`geometry` 可能因重排/滚入被多次调用。
fn complete(
    state: &TextInputState,
    host: &mut dyn TextInputHost,
    consumed: bool,
    flags: Flags,
    clipboard_written: bool,
) -> TextInputApply {
    let needs_relayout = flags.text_changed || flags.composition_changed;
    let mut apply = TextInputApply {
        consumed,
        submitted: flags.submitted,
        text_changed: flags.text_changed,
        selection_changed: flags.selection_changed,
        composition_changed: flags.composition_changed,
        needs_relayout,
        clipboard_written,
        scrolled: false,
    };
    if consumed && (needs_relayout || flags.selection_changed) {
        let display = state.display();
        if let Some(geometry) = host.geometry(&display.text) {
            let caret = geometry.caret(display.caret);
            if let Some(scroll) = host.scroll_state() {
                apply.scrolled = scroll.scroll_rect_into_view(caret.rect());
            }
        }
    }
    apply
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

/// 若在组字，结束组字会话（只读时取消、否则确认 preedit），返回合并的变化标志。
///
/// 用于需要布局的移动（上下行/Home/End/段落/指针）：组字中的这些操作先把 preedit 落到缓冲区，
/// 再由调用方用确认后的显示快照重新取几何；只读控件不接受组字，防御性地丢弃。
fn settle_composition(state: &TextInputState, read_only: bool) -> Flags {
    state.with_model(|model| {
        let mut flags = Flags::default();
        if model.is_composing() {
            let outcome = if read_only {
                model.cancel_composition()
            } else {
                model.commit_composition()
            };
            flags.merge(&outcome);
        }
        flags
    })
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

/// 直接应用内核编辑/移动命令（只读过滤、剪贴板写入、目标列清空）。
fn apply_edit(
    state: &TextInputState,
    controller: &mut TextInputController,
    attributes: TextInputAttributes,
    command: EditCommand,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    let read_only = attributes.read_only;
    let modifies = matches!(
        command,
        EditCommand::InsertText(_)
            | EditCommand::InsertNewline
            | EditCommand::Backspace
            | EditCommand::Delete
            | EditCommand::BackspaceWord
            | EditCommand::DeleteWord
            | EditCommand::Paste(_)
            | EditCommand::Cut
            | EditCommand::Undo
            | EditCommand::Redo
    );
    let now = host.now();
    let (flags, clipboard) = state.with_model(|model| {
        let mut flags = Flags::default();
        // 只读控件不接受组字提交：防御性地丢弃活动 preedit，再按只读规则处理移动/复制。
        if read_only && model.is_composing() {
            flags.merge(&model.cancel_composition());
        }
        let mut clipboard: Option<String> = None;
        if !(read_only && modifies) {
            let outcome = model.apply(command, now);
            flags.merge(&outcome);
            clipboard = outcome.clipboard().map(str::to_owned);
        }
        (flags, clipboard)
    });
    let clipboard_written = if let Some(text) = &clipboard {
        host.clipboard().write_text(text);
        true
    } else {
        false
    };
    controller.goal_x = None;
    complete(state, host, true, flags, clipboard_written)
}

/// Enter：组字中确认组字；单行提交（不插入换行，只读也可提交）；多行插入换行（只读拒绝）。
fn apply_enter(
    state: &TextInputState,
    controller: &mut TextInputController,
    attributes: TextInputAttributes,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    let multiline = state.is_multiline();
    let read_only = attributes.read_only;
    let now = host.now();
    let flags = state.with_model(|model| {
        let mut flags = Flags::default();
        if read_only && model.is_composing() {
            flags.merge(&model.cancel_composition());
        }
        if model.is_composing() {
            // 组字中 Enter：确认组字（只确认这一次，不提交表单、不插入换行；下一次 Enter 才按单/多行规则）。
            flags.merge(&model.commit_composition());
            return flags;
        }
        if multiline {
            if !read_only {
                flags.merge(&model.apply(EditCommand::InsertNewline, now));
            }
        } else {
            flags.submitted = true;
        }
        flags
    });
    controller.goal_x = None;
    complete(state, host, true, flags, false)
}

/// 上下行/翻页：组字先确认；按布局行盒垂直移动并保持目标列（上下到边界不动）。
fn move_vertically(
    state: &TextInputState,
    controller: &mut TextInputController,
    attributes: TextInputAttributes,
    delta_lines: isize,
    extend: bool,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    let mut flags = settle_composition(state, attributes.read_only);
    let display = state.display();
    let Some(geometry) = host.geometry(&display.text) else {
        return complete(state, host, true, flags, false);
    };
    let (target, goal) = geometry.move_vertical(display.caret, delta_lines, controller.goal_x);
    controller.goal_x = Some(goal);
    let anchor = state.with_model(|model| model.selection().anchor());
    let outcome = state.with_model(|model| {
        if extend {
            model.set_selection(anchor, target)
        } else {
            model.set_caret(target)
        }
    });
    flags.merge(&outcome);
    complete(state, host, true, flags, false)
}

/// Home/End：组字先确认；到当前可视行的行首/行尾（不是逻辑段落边界）。
fn move_to_line_edge(
    state: &TextInputState,
    controller: &mut TextInputController,
    attributes: TextInputAttributes,
    end: bool,
    extend: bool,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    let mut flags = settle_composition(state, attributes.read_only);
    let display = state.display();
    let Some(geometry) = host.geometry(&display.text) else {
        return complete(state, host, true, flags, false);
    };
    let line = geometry.line_of(display.caret);
    let target = geometry.line_edge(line, end);
    controller.goal_x = None;
    let anchor = state.with_model(|model| model.selection().anchor());
    let outcome = state.with_model(|model| {
        if extend {
            model.set_selection(anchor, target)
        } else {
            model.set_caret(target)
        }
    });
    flags.merge(&outcome);
    complete(state, host, true, flags, false)
}

/// 主修饰键 + 上/下：组字先确认；按 LF 分隔的逻辑段落跳到上一段/下一段的开头（文首/文末为界）。
fn jump_paragraph(
    state: &TextInputState,
    controller: &mut TextInputController,
    attributes: TextInputAttributes,
    forward: bool,
    extend: bool,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    let mut flags = settle_composition(state, attributes.read_only);
    let display = state.display();
    let target = paragraph_boundary(&display.text, display.caret, forward);
    controller.goal_x = None;
    let anchor = state.with_model(|model| model.selection().anchor());
    let outcome = state.with_model(|model| {
        if extend {
            model.set_selection(anchor, target)
        } else {
            model.set_caret(target)
        }
    });
    flags.merge(&outcome);
    complete(state, host, true, flags, false)
}

/// 段落边界：LF 分隔的段落开头（`forward = false` 为当前段或上一段开头；`true` 为下一段开头或文末）。
fn paragraph_boundary(text: &str, offset: usize, forward: bool) -> usize {
    let offset = offset.min(text.len());
    if forward {
        match text[offset..].find('\n') {
            Some(relative) => offset + relative + 1,
            None => text.len(),
        }
    } else {
        let before = &text[..offset];
        let trimmed = before.strip_suffix('\n').unwrap_or(before);
        match trimmed.rfind('\n') {
            Some(position) => position + 1,
            None => 0,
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

/// 指针拖动（内容坐标 dp）：拖动中把选区焦点扩展到最近的 grapheme 边界（保持按下时的 anchor）。
/// 没有在拖动、控件禁用或没有可用布局时返回未消费/无变化。
pub(crate) fn pointer_move(
    state: &TextInputState,
    controller: &mut TextInputController,
    attributes: TextInputAttributes,
    point: Point,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    if attributes.disabled {
        return TextInputApply::default();
    }
    let Some(anchor) = controller.drag_anchor else {
        return TextInputApply::default();
    };
    let mut flags = settle_composition(state, attributes.read_only);
    // 组字确认可能改写文本；anchor 只在文本没变时仍然有效。
    let anchor = if flags.text_changed || flags.composition_changed {
        state.with_model(|model| model.selection().anchor())
    } else {
        anchor
    };
    let display = state.display();
    let Some(geometry) = host.geometry(&display.text) else {
        return complete(state, host, true, flags, false);
    };
    let hit = geometry.offset_at(point);
    let outcome = state.with_model(|model| model.set_selection(anchor, hit));
    flags.merge(&outcome);
    controller.goal_x = None;
    complete(state, host, true, flags, false)
}

/// 指针抬起或捕获丢失：结束拖动（不改选区、不激活）；返回之前是否在拖动。
pub(crate) fn pointer_up(controller: &mut TextInputController) -> bool {
    controller.drag_anchor.take().is_some()
}

/// 语义 SetValue 动作：用 `replace_text_with_history` 把请求文本作为一次可撤销的用户级替换写入缓冲区，
/// 并触发 on_change 规则（文本改变时 `text_changed = true`，只发一次；相同文本不改变）。
///
/// 归一化按单/多行规则（单行换行/制表符转空格，多行 CRLF→LF）；禁用或只读时拒绝（返回未消费，由语义层
/// 的只读校验与运行时状态共同保证）。组字中的 SetValue 取消活动组字再替换。
pub(crate) fn apply_set_value(
    state: &TextInputState,
    attributes: TextInputAttributes,
    value: &str,
    host: &mut dyn TextInputHost,
) -> TextInputApply {
    if attributes.disabled || attributes.read_only {
        return TextInputApply::default();
    }
    let flags = state.with_model(|model| {
        let mut flags = Flags::default();
        flags.merge(&model.replace_text_with_history(value));
        flags
    });
    complete(state, host, true, flags, false)
}

/// textbox 的语义描述（运行时把它写成语义节点；本任务不建语义树、不做 UIA 桥）。
///
/// 角色：单行 `Role::TextInput`、多行 `Role::MultilineTextInput`；值：已提交文本（不含 preedit）；
/// 状态：`States::{read_only, disabled, invalid}`（focused 由语义树焦点派生，不在这里写）；
/// 动作：`TextInputSemantics::ACTIONS`（`SetValue` 与 `Focus`；只读/禁用时 `accepts_set_value = false`，语义层
/// 也会对只读节点拒绝 SetValue）。名称/标签/说明/错误关系由组件通过语义属性（`labelled_by`/`described_by`/
/// `error_message`）关联，不在此重复；本描述不产生任何 live 播报（每次击键不向辅助技术狂发消息）。
/// 当前语义模型没有选区字段：`selection` 作为平台桥（UIA/TextPattern 选区）的接点暴露，待语义层扩展。
// 无障碍状态位（只读/禁用/无效/SetValue 可用）是独立可同时成立的属性。
#[allow(clippy::struct_excessive_bools)]
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct TextInputSemantics {
    /// 单行 `Role::TextInput`；多行 `Role::MultilineTextInput`。
    pub(crate) role: Role,
    /// 已提交文本（不含 preedit）；写入语义节点 value。
    pub(crate) value: String,
    /// 选区（anchor/focus 字节偏移）；当前语义模型没有选区字段，作为平台桥的接点暴露。
    pub(crate) selection: Selection,
    /// 只读（`States::read_only`）。
    pub(crate) read_only: bool,
    /// 禁用（`States::disabled`）。
    pub(crate) disabled: bool,
    /// 校验失败（`States::invalid`）。
    pub(crate) invalid: bool,
    /// 必填（`States::required`；由运行时按 `TextInput` 节点的 required 属性回填）。
    pub(crate) required: bool,
    /// SetValue 动作是否可用（未禁用且未只读）。
    pub(crate) accepts_set_value: bool,
}

impl TextInputSemantics {
    /// 文本输入框允许的语义动作：`SetValue` 与 `Focus`（与 `semantics` 的角色表一致）。
    pub(crate) const ACTIONS: [Action; 2] = [Action::SetValue, Action::Focus];
}

/// 读取当前 textbox 语义描述；不改变输入状态。
#[must_use]
pub(crate) fn semantics(
    state: &TextInputState,
    attributes: TextInputAttributes,
    invalid: bool,
) -> TextInputSemantics {
    let (value, selection) = state.with_model(|model| (model.text().to_owned(), model.selection()));
    TextInputSemantics {
        role: if state.is_multiline() {
            Role::MultilineTextInput
        } else {
            Role::TextInput
        },
        value,
        selection,
        read_only: attributes.read_only,
        disabled: attributes.disabled,
        invalid,
        required: false,
        accepts_set_value: !attributes.disabled && !attributes.read_only,
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::too_many_lines, clippy::float_cmp)]

    use std::path::Path;
    use std::sync::{Arc, OnceLock};

    use gelv_theme::{ThemeBundle, ThemeProfile};
    use gelv_token::{CssAdapter, KvAdapter};

    use super::*;
    use crate::focus::Modifiers;
    use crate::geometry::Size;
    use crate::scroll::ScrollAxis;
    use crate::typography::{TextRole, TextTone, TextWrap};

    /// 固定规则的 mock 测量：ASCII（含标点）8dp、空格 4dp、CJK/emoji 等非 ASCII 16dp、省略号 8dp；
    /// 行盒度量固定 20 高 / 15 基线（与真实字体无关，纯确定性）。
    struct MockShaper;

    impl MeasureShaper for MockShaper {
        fn shape(&self, request: &ShapeRequest<'_>) -> ShapeResult {
            let width: f64 = request
                .text
                .chars()
                .map(|ch| match ch {
                    ' ' => 4.0,
                    '…' => 8.0,
                    c if c.is_ascii() => 8.0,
                    _ => 16.0,
                })
                .sum();
            ShapeResult {
                width,
                height: 20.0,
                baseline: 15.0,
            }
        }
    }

    /// 仓库真实主题（Light）与打包字体目录：测试只读一次。
    fn shared() -> &'static (Theme, FontCatalog) {
        static SHARED: OnceLock<(Theme, FontCatalog)> = OnceLock::new();
        SHARED.get_or_init(|| {
            let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
            let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
            let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
            let theme =
                Theme::prepare(&bundle, ThemeProfile::Light).expect("仓库真实主题必须能准备");
            let catalog = FontCatalog::from_bundled_dir(
                Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/fonts"),
            )
            .expect("打包字体目录必须可加载");
            (theme, catalog)
        })
    }

    /// 测试宿主：真实主题 + 打包字体目录 + mock 测量 + 内存剪贴板 + 可控时钟与可选滚动句柄。
    struct TestHost {
        clipboard: MemoryClipboard,
        now: Duration,
        page_lines: usize,
        scroll: Option<ScrollState>,
        role: TextRole,
        tone: TextTone,
        max_width: Option<f64>,
        wrap: TextWrap,
    }

    impl TestHost {
        fn new() -> Self {
            Self {
                clipboard: MemoryClipboard::new(),
                now: Duration::ZERO,
                page_lines: 3,
                scroll: None,
                role: TextRole::Body,
                tone: TextTone::Primary,
                max_width: None,
                wrap: TextWrap::Word,
            }
        }

        fn with_clipboard(text: &str) -> Self {
            let mut host = Self::new();
            host.clipboard = MemoryClipboard::with_text(text);
            host
        }

        fn geometry_for(&self, display_text: &str) -> Option<TextInputGeometry> {
            let (theme, catalog) = shared();
            let mut request = TextLayoutRequest::new(self.role, display_text)
                .tone(self.tone)
                .wrap(self.wrap);
            if let Some(width) = self.max_width {
                request = request.max_width(width);
            }
            TextInputGeometry::layout_with(&MockShaper, catalog, theme, &request).ok()
        }
    }

    impl TextInputHost for TestHost {
        fn geometry(&mut self, display_text: &str) -> Option<TextInputGeometry> {
            self.geometry_for(display_text)
        }

        fn now(&self) -> Duration {
            self.now
        }

        fn clipboard(&mut self) -> &mut dyn Clipboard {
            &mut self.clipboard
        }

        fn scroll_state(&self) -> Option<&ScrollState> {
            self.scroll.as_ref()
        }

        fn page_lines(&self) -> usize {
            self.page_lines
        }
    }

    fn single(text: &str) -> TextInputState {
        let state = TextInputState::single_line();
        state.set_text(text);
        state
    }

    fn multi(text: &str) -> TextInputState {
        let state = TextInputState::multiline();
        state.set_text(text);
        state
    }

    fn plain() -> TextInputAttributes {
        TextInputAttributes::default()
    }

    fn readonly() -> TextInputAttributes {
        TextInputAttributes {
            read_only: true,
            disabled: false,
        }
    }

    fn disabled() -> TextInputAttributes {
        TextInputAttributes {
            read_only: false,
            disabled: true,
        }
    }

    fn press(key: Key) -> KeyEvent {
        KeyEvent::press(key)
    }

    fn chord(key: Key, modifiers: Modifiers) -> KeyEvent {
        KeyEvent::press(key).with_modifiers(modifiers)
    }

    fn press_key(
        state: &TextInputState,
        controller: &mut TextInputController,
        attributes: TextInputAttributes,
        event: KeyEvent,
        host: &mut TestHost,
    ) -> TextInputApply {
        apply_key(state, controller, attributes, event, host)
    }

    fn geometry_of(host: &mut TestHost, state: &TextInputState) -> TextInputGeometry {
        let display = state.display();
        host.geometry(&display.text).expect("测试布局必须可用")
    }

    fn selection_of(state: &TextInputState) -> (usize, usize) {
        let selection = state.with_model(|model| model.selection());
        (selection.anchor(), selection.focus())
    }

    #[test]
    fn geometry_maps_carets_and_pointer_positions_to_grapheme_boundaries() {
        let state = multi("ab\ncd");
        let mut host = TestHost::new();
        let geometry = geometry_of(&mut host, &state);
        assert_eq!(geometry.line_count(), 2);
        assert_eq!(geometry.layout().lines.len(), 2);
        let caret = geometry.caret(0);
        assert_eq!(
            (caret.line, caret.x, caret.top, caret.height, caret.baseline),
            (0, 0.0, 0.0, 22.0, 16.0)
        );
        assert_eq!(caret.rect(), Rect::new(0.0, 0.0, 0.0, 22.0));
        assert_eq!((geometry.caret(1).line, geometry.caret(1).x), (0, 8.0));
        assert_eq!((geometry.caret(2).line, geometry.caret(2).x), (0, 16.0));
        assert_eq!(
            (
                geometry.caret(3).line,
                geometry.caret(3).x,
                geometry.caret(3).top
            ),
            (1, 0.0, 22.0)
        );
        assert_eq!((geometry.caret(5).line, geometry.caret(5).x), (1, 16.0));
        assert_eq!(geometry.line_of(0), 0);
        assert_eq!(geometry.line_of(2), 0);
        assert_eq!(geometry.line_of(3), 1);
        assert_eq!(geometry.line_edge(0, false), 0);
        assert_eq!(geometry.line_edge(0, true), 2);
        assert_eq!(geometry.line_edge(1, true), 5);
        // 指针：按簇中点取最近边界；越界夹到首/末行与行首/行尾。
        assert_eq!(geometry.offset_at(Point::new(3.0, 5.0)), 0);
        assert_eq!(geometry.offset_at(Point::new(5.0, 5.0)), 1);
        assert_eq!(geometry.offset_at(Point::new(100.0, 5.0)), 2);
        assert_eq!(geometry.offset_at(Point::new(0.0, 30.0)), 3);
        assert_eq!(geometry.offset_at(Point::new(100.0, 30.0)), 5);
        assert_eq!(geometry.offset_at(Point::new(10.0, 1000.0)), 4);
        assert_eq!(geometry.offset_at(Point::new(-5.0, -5.0)), 0);
        // 中文按 16dp 宽："你好" 边界 0/3/6。
        let cjk = single("你好");
        let mut host = TestHost::new();
        let geometry = geometry_of(&mut host, &cjk);
        assert_eq!(geometry.caret(3).x, 16.0);
        assert_eq!(geometry.offset_at(Point::new(7.0, 5.0)), 0);
        assert_eq!(geometry.offset_at(Point::new(9.0, 5.0)), 3);
        assert_eq!(geometry.offset_at(Point::new(30.0, 5.0)), 6);
        // 空行与行尾空行："ab\n\ncd" 的三行来源区间 0..2 / 3..3 / 4..6。
        let empty_line = multi("ab\n\ncd");
        let mut host = TestHost::new();
        let geometry = geometry_of(&mut host, &empty_line);
        assert_eq!(geometry.line_count(), 3);
        assert_eq!(geometry.line_of(3), 1);
        assert_eq!(geometry.line_edge(1, false), 3);
        assert_eq!(geometry.line_edge(1, true), 3);
        assert_eq!(geometry.offset_at(Point::new(50.0, 30.0)), 3);
        assert_eq!(geometry.offset_at(Point::new(0.0, 50.0)), 4);
        // 末尾换行产生空行，光标在文末落在空行行首。
        let trailing = multi("ab\n");
        let mut host = TestHost::new();
        let geometry = geometry_of(&mut host, &trailing);
        assert_eq!(geometry.line_count(), 2);
        assert_eq!(
            (
                geometry.caret(3).line,
                geometry.caret(3).x,
                geometry.caret(3).top
            ),
            (1, 0.0, 22.0)
        );
    }

    #[test]
    fn geometry_selection_rects_cover_lines_and_wrapped_boundaries() {
        let state = multi("ab\n\ncd");
        let mut host = TestHost::new();
        let geometry = geometry_of(&mut host, &state);
        let rects = geometry.selection_rects(Selection::new(0, 6));
        assert_eq!(rects.len(), 3);
        assert_eq!(
            (
                rects[0].line,
                rects[0].x,
                rects[0].top,
                rects[0].width,
                rects[0].height
            ),
            (0, 0.0, 0.0, 16.0, 22.0)
        );
        assert_eq!(
            (
                rects[1].line,
                rects[1].x,
                rects[1].top,
                rects[1].width,
                rects[1].height
            ),
            (1, 0.0, 22.0, 0.0, 22.0)
        );
        assert_eq!(
            (
                rects[2].line,
                rects[2].x,
                rects[2].top,
                rects[2].width,
                rects[2].height
            ),
            (2, 0.0, 44.0, 16.0, 22.0)
        );
        // 反向选区（anchor > focus）与正向相同。
        assert_eq!(geometry.selection_rects(Selection::new(6, 0)), rects);
        // 折叠选区没有矩形。
        assert_eq!(geometry.selection_rects(Selection::new(2, 2)).len(), 0);
        // 选择部分行：第一行从 x8 到行尾；空行只选中换行时为零宽；第三行未开始。
        let rects = geometry.selection_rects(Selection::new(1, 4));
        assert_eq!(rects.len(), 2);
        assert_eq!((rects[0].line, rects[0].x, rects[0].width), (0, 8.0, 8.0));
        assert_eq!(
            (rects[1].line, rects[1].x, rects[1].top, rects[1].width),
            (1, 0.0, 22.0, 0.0)
        );
        // 软换行："aaaaaa" 按 Anywhere 25 宽折成两行（每行 3 簇 24 宽）；边界 3 属下一行开头。
        let mut wrapped_host = TestHost::new();
        wrapped_host.wrap = TextWrap::Anywhere;
        wrapped_host.max_width = Some(25.0);
        let wrapped = single("aaaaaa");
        let geometry = geometry_of(&mut wrapped_host, &wrapped);
        assert_eq!(geometry.line_count(), 2);
        assert_eq!(
            (
                geometry.caret(3).line,
                geometry.caret(3).x,
                geometry.caret(3).top
            ),
            (1, 0.0, 22.0)
        );
        assert_eq!((geometry.caret(2).line, geometry.caret(2).x), (0, 16.0));
        assert_eq!((geometry.caret(6).line, geometry.caret(6).x), (1, 24.0));
        let rects = geometry.selection_rects(Selection::new(2, 4));
        assert_eq!(rects.len(), 2);
        assert_eq!((rects[0].line, rects[0].x, rects[0].width), (0, 16.0, 8.0));
        assert_eq!((rects[1].line, rects[1].x, rects[1].width), (1, 0.0, 8.0));
        // Home/End 按可视行（软换行边界）：行 1 的行首是 3、行尾是 6。
        assert_eq!(geometry.line_edge(geometry.line_of(4), false), 3);
        assert_eq!(geometry.line_edge(geometry.line_of(4), true), 6);
        // 空文本：没有行盒，光标为零矩形、点击返回 0。
        let empty = single("");
        let mut host = TestHost::new();
        assert!(geometry_of(&mut host, &empty).layout().is_empty());
        let geometry = geometry_of(&mut host, &empty);
        assert_eq!(geometry.caret(0).height, 0.0);
        assert_eq!(geometry.offset_at(Point::new(5.0, 5.0)), 0);
        assert_eq!(geometry.selection_rects(Selection::new(0, 0)).len(), 0);
    }

    #[test]
    fn geometry_vertical_movement_keeps_the_goal_column_and_clamps() {
        let mut host = TestHost::new();
        host.wrap = TextWrap::Anywhere;
        host.max_width = Some(25.0);
        let state = single("aaaaaa");
        let geometry = geometry_of(&mut host, &state);
        // 从行 0 偏移 1（x8）下移：行 1 取最近边界 4（x8），目标列 8。
        assert_eq!(geometry.move_vertical(1, 1, None), (4, 8.0));
        // 从行 1 偏移 4（x8）上移并保持目标列：回到偏移 1。
        assert_eq!(geometry.move_vertical(4, -1, Some(8.0)), (1, 8.0));
        // 目标列 20（超出窄行）在行 1 落到行尾 6，并把目标列 20 保留给下一次移动。
        assert_eq!(geometry.move_vertical(2, 1, Some(20.0)), (6, 20.0));
        assert_eq!(
            geometry.move_vertical(6, -1, Some(20.0)),
            (3, 20.0),
            "回到行 0 时按保留的目标列取最近边界"
        );
        // 到了首/末行：偏移保持、目标列保留。
        assert_eq!(geometry.move_vertical(1, -1, None), (1, 8.0));
        assert_eq!(geometry.move_vertical(5, 3, None), (5, 16.0));
        // 多行硬换行：从行首下移到下一行行首、再下移到行尾。
        let multi_state = multi("ab\ncd\nef");
        let mut host = TestHost::new();
        let geometry = geometry_of(&mut host, &multi_state);
        assert_eq!(geometry.move_vertical(0, 1, None), (3, 0.0));
        assert_eq!(geometry.move_vertical(3, 1, Some(0.0)), (6, 0.0));
        assert_eq!(geometry.move_vertical(1, 1, None), (4, 8.0));
        assert_eq!(geometry.move_vertical(4, 2, None), (7, 8.0));
        // 空行垂直移动：行 1 是空行（3..3），从行 0 下移落到空行行首 3；
        // 从空行下移到行 2 时保持目标列 8（恰在 "c" 与 "d" 之间 → 边界 5）。
        let gaps = multi("ab\n\ncd");
        let geometry = geometry_of(&mut host, &gaps);
        assert_eq!(geometry.move_vertical(1, 1, None), (3, 8.0));
        assert_eq!(geometry.move_vertical(3, 1, Some(8.0)), (5, 8.0));
    }

    #[test]
    fn map_key_event_covers_editing_navigation_and_modifiers() {
        use crate::text_input::Motion;
        assert_eq!(
            map_key_event(press(Key::Character('a'))),
            KeyIntent::Edit(EditCommand::InsertText("a".into()))
        );
        assert_eq!(
            map_key_event(press(Key::Character('中'))),
            KeyIntent::Edit(EditCommand::InsertText("中".into()))
        );
        assert_eq!(
            map_key_event(press(Key::Character('😀'))),
            KeyIntent::Edit(EditCommand::InsertText("😀".into()))
        );
        assert_eq!(
            map_key_event(press(Key::Space)),
            KeyIntent::Edit(EditCommand::InsertText(" ".into()))
        );
        assert_eq!(
            map_key_event(press(Key::Backspace)),
            KeyIntent::Edit(EditCommand::Backspace)
        );
        assert_eq!(
            map_key_event(press(Key::Delete)),
            KeyIntent::Edit(EditCommand::Delete)
        );
        assert_eq!(map_key_event(press(Key::Enter)), KeyIntent::Enter);
        assert_eq!(
            map_key_event(press(Key::ArrowLeft)),
            KeyIntent::Edit(EditCommand::Move {
                motion: Motion::PrevGrapheme,
                extend: false
            })
        );
        assert_eq!(
            map_key_event(chord(Key::ArrowRight, Modifiers::SHIFT)),
            KeyIntent::Edit(EditCommand::Move {
                motion: Motion::NextGrapheme,
                extend: true
            })
        );
        assert_eq!(
            map_key_event(press(Key::ArrowUp)),
            KeyIntent::VisualLine {
                delta: -1,
                extend: false
            }
        );
        assert_eq!(
            map_key_event(chord(Key::ArrowDown, Modifiers::SHIFT)),
            KeyIntent::VisualLine {
                delta: 1,
                extend: true
            }
        );
        assert_eq!(
            map_key_event(press(Key::Home)),
            KeyIntent::LineEdge {
                end: false,
                extend: false
            }
        );
        assert_eq!(
            map_key_event(chord(Key::End, Modifiers::SHIFT)),
            KeyIntent::LineEdge {
                end: true,
                extend: true
            }
        );
        assert_eq!(
            map_key_event(press(Key::PageUp)),
            KeyIntent::Page {
                direction: -1,
                extend: false
            }
        );
        assert_eq!(
            map_key_event(chord(Key::PageDown, Modifiers::SHIFT)),
            KeyIntent::Page {
                direction: 1,
                extend: true
            }
        );
        // Tab/Escape 不归文本输入；释放阶段、Alt 组合与控制字符不映射。
        assert_eq!(map_key_event(press(Key::Tab)), KeyIntent::Ignore);
        assert_eq!(map_key_event(press(Key::Escape)), KeyIntent::Ignore);
        assert_eq!(
            map_key_event(KeyEvent::release(Key::Character('a'))),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(KeyEvent::release(Key::Enter)),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(chord(Key::Backspace, Modifiers::ALT)),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(chord(Key::Character('a'), Modifiers::ALT)),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(chord(
                Key::Character('a'),
                Modifiers::PRIMARY.union(Modifiers::ALT)
            )),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(press(Key::Character('\u{7}'))),
            KeyIntent::Ignore
        );
        // 主修饰键编辑集合：A/C/V/X/Z/Y、按词删除/移动、段落、文首/文尾。
        assert_eq!(
            map_key_event(chord(Key::Character('a'), Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::SelectAll)
        );
        assert_eq!(
            map_key_event(chord(Key::Character('C'), Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::Copy)
        );
        assert_eq!(
            map_key_event(chord(Key::Character('x'), Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::Cut)
        );
        assert_eq!(
            map_key_event(chord(Key::Character('v'), Modifiers::PRIMARY)),
            KeyIntent::Paste
        );
        assert_eq!(
            map_key_event(chord(Key::Character('z'), Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::Undo)
        );
        assert_eq!(
            map_key_event(chord(
                Key::Character('z'),
                Modifiers::PRIMARY.union(Modifiers::SHIFT)
            )),
            KeyIntent::Edit(EditCommand::Redo)
        );
        assert_eq!(
            map_key_event(chord(Key::Character('y'), Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::Redo)
        );
        assert_eq!(
            map_key_event(chord(
                Key::Character('a'),
                Modifiers::PRIMARY.union(Modifiers::SHIFT)
            )),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(chord(Key::Backspace, Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::BackspaceWord)
        );
        assert_eq!(
            map_key_event(chord(Key::Delete, Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::DeleteWord)
        );
        assert_eq!(
            map_key_event(chord(Key::ArrowLeft, Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::Move {
                motion: Motion::PrevWord,
                extend: false
            })
        );
        assert_eq!(
            map_key_event(chord(
                Key::ArrowRight,
                Modifiers::PRIMARY.union(Modifiers::SHIFT)
            )),
            KeyIntent::Edit(EditCommand::Move {
                motion: Motion::NextWord,
                extend: true
            })
        );
        assert_eq!(
            map_key_event(chord(Key::ArrowUp, Modifiers::PRIMARY)),
            KeyIntent::Paragraph {
                forward: false,
                extend: false
            }
        );
        assert_eq!(
            map_key_event(chord(
                Key::ArrowDown,
                Modifiers::PRIMARY.union(Modifiers::SHIFT)
            )),
            KeyIntent::Paragraph {
                forward: true,
                extend: true
            }
        );
        assert_eq!(
            map_key_event(chord(Key::Home, Modifiers::PRIMARY)),
            KeyIntent::Edit(EditCommand::Move {
                motion: Motion::DocumentStart,
                extend: false
            })
        );
        assert_eq!(
            map_key_event(chord(Key::End, Modifiers::PRIMARY.union(Modifiers::SHIFT))),
            KeyIntent::Edit(EditCommand::Move {
                motion: Motion::DocumentEnd,
                extend: true
            })
        );
        // 主修饰键 + Enter / Space / Tab / 上下翻页不在文本输入集合里。
        assert_eq!(
            map_key_event(chord(Key::Enter, Modifiers::PRIMARY)),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(chord(Key::Space, Modifiers::PRIMARY)),
            KeyIntent::Ignore
        );
        assert_eq!(
            map_key_event(chord(Key::PageDown, Modifiers::PRIMARY)),
            KeyIntent::Ignore
        );
    }

    #[test]
    fn apply_key_edits_text_by_graphemes_and_reports_changes() {
        let state = single("");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        for (millis, event) in [
            (0u64, press(Key::Character('a'))),
            (600, press(Key::Character('中'))),
            (1200, press(Key::Character('😀'))),
            (1800, press(Key::Space)),
        ] {
            host.now = Duration::from_millis(millis);
            let apply = press_key(&state, &mut controller, plain(), event, &mut host);
            assert!(
                apply.consumed
                    && apply.text_changed
                    && apply.selection_changed
                    && apply.needs_relayout
            );
            assert!(
                !apply.submitted && apply.redraw() && !apply.clipboard_written && !apply.scrolled
            );
        }
        assert_eq!(state.text(), "a中😀 ");
        assert_eq!(selection_of(&state), (9, 9));
        // 左移一个 grapheme：只改选区，不改文本、不重排。
        host.now = Duration::from_millis(2400);
        let left = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowLeft),
            &mut host,
        );
        assert!(
            left.consumed && left.selection_changed && !left.text_changed && !left.needs_relayout
        );
        assert_eq!(selection_of(&state), (8, 8));
        // Backspace 删除前一个 grapheme（😀，不拆 4 字节）；Delete 删除后面的字符。
        let back = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::Backspace),
            &mut host,
        );
        assert!(back.consumed && back.text_changed);
        assert_eq!(state.text(), "a中 ");
        assert_eq!(selection_of(&state), (4, 4));
        let delete = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::Delete),
            &mut host,
        );
        assert!(delete.consumed && delete.text_changed);
        assert_eq!(state.text(), "a中");
        assert_eq!(selection_of(&state), (4, 4));
        // Shift+Left 扩展选区；Shift+Right 收缩。
        let extend = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::ArrowLeft, Modifiers::SHIFT),
            &mut host,
        );
        assert!(extend.selection_changed && !extend.text_changed);
        assert_eq!(selection_of(&state), (4, 1));
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::ArrowRight, Modifiers::SHIFT),
            &mut host,
        );
        assert_eq!(selection_of(&state), (4, 4));
    }

    #[test]
    fn enter_submits_single_line_and_inserts_newline_in_multiline() {
        let single_state = single("ab");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        let enter = press_key(
            &single_state,
            &mut controller,
            plain(),
            press(Key::Enter),
            &mut host,
        );
        assert!(enter.consumed && enter.submitted && !enter.text_changed && !enter.needs_relayout);
        assert_eq!(single_state.text(), "ab");
        // 多行：Enter 插入换行；Shift+Enter 同样插入换行；都不触发提交。
        let multi_state = multi("ab");
        let inserted = press_key(
            &multi_state,
            &mut controller,
            plain(),
            press(Key::Enter),
            &mut host,
        );
        assert!(inserted.consumed && inserted.text_changed && !inserted.submitted);
        assert_eq!(multi_state.text(), "ab\n");
        assert_eq!(selection_of(&multi_state), (3, 3));
        let shifted = press_key(
            &multi_state,
            &mut controller,
            plain(),
            chord(Key::Enter, Modifiers::SHIFT),
            &mut host,
        );
        assert!(shifted.text_changed && !shifted.submitted);
        assert_eq!(multi_state.text(), "ab\n\n");
        // 主修饰键 + Enter 不归文本输入（多行提交由组件决定，不由原语映射）。
        let primary_enter = press_key(
            &multi_state,
            &mut controller,
            plain(),
            chord(Key::Enter, Modifiers::PRIMARY),
            &mut host,
        );
        assert!(!primary_enter.consumed && !primary_enter.submitted);
        assert_eq!(multi_state.text(), "ab\n\n");
    }

    #[test]
    fn read_only_allows_navigation_and_copy_but_rejects_modification() {
        let state = single("hello");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        let all = press_key(
            &state,
            &mut controller,
            readonly(),
            chord(Key::Character('a'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(all.consumed && all.selection_changed && !all.text_changed);
        assert_eq!(selection_of(&state), (0, 5));
        let copy = press_key(
            &state,
            &mut controller,
            readonly(),
            chord(Key::Character('c'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(copy.consumed && copy.clipboard_written && !copy.text_changed);
        assert_eq!(host.clipboard.text(), "hello");
        // 修改类命令被拒绝：consumed=true、无变化、不写剪贴板、历史不变。
        for event in [
            press(Key::Character('x')),
            press(Key::Space),
            press(Key::Backspace),
            press(Key::Delete),
            chord(Key::Backspace, Modifiers::PRIMARY),
            chord(Key::Character('x'), Modifiers::PRIMARY),
            chord(Key::Character('v'), Modifiers::PRIMARY),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            chord(Key::Character('y'), Modifiers::PRIMARY),
        ] {
            let before = selection_of(&state);
            let apply = press_key(&state, &mut controller, readonly(), event, &mut host);
            assert!(apply.consumed, "{event:?}");
            assert!(
                !apply.text_changed && !apply.clipboard_written && !apply.selection_changed,
                "{event:?}"
            );
            assert_eq!(state.text(), "hello");
            assert_eq!(selection_of(&state), before);
        }
        // 只读多行 Enter 不插入换行；只读单行 Enter 可提交。
        let multi_state = multi("ab");
        let enter = press_key(
            &multi_state,
            &mut controller,
            readonly(),
            press(Key::Enter),
            &mut host,
        );
        assert!(enter.consumed && !enter.text_changed && !enter.submitted);
        assert_eq!(multi_state.text(), "ab");
        let submitted = press_key(
            &state,
            &mut controller,
            readonly(),
            press(Key::Enter),
            &mut host,
        );
        assert!(submitted.consumed && submitted.submitted && !submitted.text_changed);
        // 方向键移动允许；粘贴在剪贴板有内容时也不改文本。
        let left = press_key(
            &state,
            &mut controller,
            readonly(),
            press(Key::ArrowLeft),
            &mut host,
        );
        assert!(left.consumed && left.selection_changed);
        host.clipboard = MemoryClipboard::with_text("zzz");
        let paste = press_key(
            &state,
            &mut controller,
            readonly(),
            chord(Key::Character('v'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(paste.consumed && !paste.text_changed && !paste.clipboard_written);
        assert_eq!(state.text(), "hello");
    }

    #[test]
    fn disabled_controls_ignore_keys_pointer_editor_actions_and_ime() {
        let state = single("ab");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        let before = selection_of(&state);
        let key = press_key(
            &state,
            &mut controller,
            disabled(),
            press(Key::Character('x')),
            &mut host,
        );
        assert!(!key.consumed && !key.text_changed);
        let down = pointer_down(
            &state,
            &mut controller,
            disabled(),
            Point::new(4.0, 5.0),
            false,
            &mut host,
        );
        assert!(!down.consumed);
        assert!(!controller.is_dragging());
        let ime = apply_ime(
            &state,
            disabled(),
            ImeEvent::Update {
                preedit: "ni".into(),
                caret: None,
            },
            &mut host,
        );
        assert!(!ime.consumed);
        assert!(!state.display().is_composing());
        let set = apply_set_value(&state, disabled(), "zz", &mut host);
        assert!(!set.consumed && !set.text_changed);
        assert_eq!(selection_of(&state), before);
        assert_eq!(state.text(), "ab");
        // 禁用时失焦只做清理（没有组字时无变化）。
        let blur = apply_ime(&state, disabled(), ImeEvent::Blur, &mut host);
        assert!(blur.consumed && !blur.text_changed);
    }

    #[test]
    fn undo_redo_and_clipboard_paste_follow_normalisation_rules() {
        let state = single("");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        host.now = Duration::from_millis(0);
        press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::Character('a')),
            &mut host,
        );
        host.now = Duration::from_millis(600);
        press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::Character('b')),
            &mut host,
        );
        assert_eq!(state.text(), "ab");
        let undo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(undo.consumed && undo.text_changed && undo.needs_relayout);
        assert_eq!(state.text(), "a");
        let undo_again = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(undo_again.text_changed);
        assert_eq!(state.text(), "");
        let redo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('y'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(redo.text_changed);
        assert_eq!(state.text(), "a");
        let redo_shift = press_key(
            &state,
            &mut controller,
            plain(),
            chord(
                Key::Character('z'),
                Modifiers::PRIMARY.union(Modifiers::SHIFT),
            ),
            &mut host,
        );
        assert!(redo_shift.text_changed);
        assert_eq!(state.text(), "ab");
        // 单行粘贴：CRLF/CR/LF/制表符都归一化为空格。
        host.clipboard = MemoryClipboard::with_text("x\r\ny\tz\rw");
        let paste = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('v'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(paste.consumed && paste.text_changed && paste.needs_relayout);
        assert_eq!(state.text(), "abx y z w");
        // 空剪贴板粘贴：消费但不改文本。
        host.clipboard = MemoryClipboard::new();
        let empty = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('v'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(empty.consumed && !empty.text_changed && !empty.clipboard_written);
        assert_eq!(state.text(), "abx y z w");
        // 多行粘贴：保留换行，CRLF/CR 归一化为 LF。
        let multi_state = multi("");
        host.clipboard = MemoryClipboard::with_text("l1\r\nl2\rl3");
        let paste = press_key(
            &multi_state,
            &mut controller,
            plain(),
            chord(Key::Character('v'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(paste.text_changed);
        assert_eq!(multi_state.text(), "l1\nl2\nl3");
    }

    #[test]
    fn copy_and_cut_write_the_host_clipboard_and_only_cut_changes_text() {
        let state = single("hello world");
        state.with_model(|model| model.set_selection(6, 11));
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        let copy = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('c'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(
            copy.consumed
                && copy.clipboard_written
                && !copy.text_changed
                && !copy.selection_changed
        );
        assert_eq!(host.clipboard.text(), "world");
        assert_eq!(state.text(), "hello world");
        let cut = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('x'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(cut.consumed && cut.clipboard_written && cut.text_changed);
        assert_eq!(host.clipboard.text(), "world");
        assert_eq!(state.text(), "hello ");
        assert_eq!(selection_of(&state), (6, 6));
        // 无选区复制：消费但不写剪贴板。
        host.clipboard = MemoryClipboard::new();
        let copy = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('c'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(copy.consumed && !copy.clipboard_written);
        assert_eq!(host.clipboard.text(), "");
    }

    #[test]
    fn vertical_navigation_line_edges_and_pages_follow_layout() {
        let state = multi("ab\ncd\nef");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        let home = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Home, Modifiers::PRIMARY),
            &mut host,
        );
        assert!(home.selection_changed);
        assert_eq!(selection_of(&state), (0, 0));
        let down = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowDown),
            &mut host,
        );
        assert!(
            down.consumed && down.selection_changed && !down.text_changed && !down.needs_relayout
        );
        assert_eq!(selection_of(&state), (3, 3));
        assert_eq!(controller.goal_x(), Some(0.0));
        press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowDown),
            &mut host,
        );
        assert_eq!(selection_of(&state), (6, 6));
        // 到底后再下移：光标不动。
        let bottom = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowDown),
            &mut host,
        );
        assert!(!bottom.selection_changed);
        assert_eq!(selection_of(&state), (6, 6));
        // End：当前可视行行尾 8；Home：行首 6；水平移动清掉目标列。
        press_key(&state, &mut controller, plain(), press(Key::End), &mut host);
        assert_eq!(selection_of(&state), (8, 8));
        assert_eq!(controller.goal_x(), None);
        press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::Home),
            &mut host,
        );
        assert_eq!(selection_of(&state), (6, 6));
        press_key(&state, &mut controller, plain(), press(Key::End), &mut host);
        assert_eq!(selection_of(&state), (8, 8));
        // Shift+Home 扩展选区（anchor 8, focus 6）。
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Home, Modifiers::SHIFT),
            &mut host,
        );
        assert_eq!(selection_of(&state), (8, 6));
        // 向上移动从活动端（focus 6，行 2 行首 x0）按目标列 0 移到行 1 行首 3、再移到行 0 行首 0。
        press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowUp),
            &mut host,
        );
        assert_eq!(selection_of(&state), (3, 3));
        press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowUp),
            &mut host,
        );
        assert_eq!(selection_of(&state), (0, 0));
        // Shift+Down 保持 anchor 0 扩展：行 1 行首 3。
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::ArrowDown, Modifiers::SHIFT),
            &mut host,
        );
        assert_eq!(selection_of(&state), (0, 3));
        // PageDown/PageUp 按 page_lines 行步长：5 行文本从行 0 翻 2 行到行 2。
        let paged = multi("a\nb\nc\nd\ne");
        let mut host = TestHost::new();
        host.page_lines = 2;
        let mut controller = TextInputController::new();
        press_key(
            &paged,
            &mut controller,
            plain(),
            chord(Key::Home, Modifiers::PRIMARY),
            &mut host,
        );
        let page_down = press_key(
            &paged,
            &mut controller,
            plain(),
            press(Key::PageDown),
            &mut host,
        );
        assert!(page_down.selection_changed);
        assert_eq!(selection_of(&paged), (4, 4));
        let page_up = press_key(
            &paged,
            &mut controller,
            plain(),
            press(Key::PageUp),
            &mut host,
        );
        assert!(page_up.selection_changed);
        assert_eq!(selection_of(&paged), (0, 0));
        // 从行 4 再 PageDown：夹到最后一行行首 8。
        paged.with_model(|model| model.set_caret(8));
        press_key(
            &paged,
            &mut controller,
            plain(),
            press(Key::PageDown),
            &mut host,
        );
        assert_eq!(selection_of(&paged), (8, 8));
    }

    #[test]
    fn paragraph_jumps_and_document_edges() {
        let state = multi("aa\nbb\ncc");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Home, Modifiers::PRIMARY),
            &mut host,
        );
        assert_eq!(selection_of(&state), (0, 0));
        for expected in [3usize, 6, 8] {
            let apply = press_key(
                &state,
                &mut controller,
                plain(),
                chord(Key::ArrowDown, Modifiers::PRIMARY),
                &mut host,
            );
            assert!(apply.consumed && apply.selection_changed && !apply.text_changed);
            assert_eq!(selection_of(&state), (expected, expected));
        }
        // 已在文末：Ctrl+Down 被消费但没有变化。
        let at_end = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::ArrowDown, Modifiers::PRIMARY),
            &mut host,
        );
        assert!(at_end.consumed && !at_end.selection_changed && !at_end.text_changed);
        assert_eq!(selection_of(&state), (8, 8));
        for expected in [6usize, 3, 0] {
            press_key(
                &state,
                &mut controller,
                plain(),
                chord(Key::ArrowUp, Modifiers::PRIMARY),
                &mut host,
            );
            assert_eq!(selection_of(&state), (expected, expected));
        }
        let at_start = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::ArrowUp, Modifiers::PRIMARY),
            &mut host,
        );
        assert!(at_start.consumed && !at_start.selection_changed);
        assert_eq!(selection_of(&state), (0, 0));
        // 重新把光标放到文首，供后面的 Shift 扩展断言使用。
        state.with_model(|model| model.set_caret(0));
        // Shift + 主修饰键向下扩展选区：anchor 0, focus 3。
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::ArrowDown, Modifiers::PRIMARY.union(Modifiers::SHIFT)),
            &mut host,
        );
        assert_eq!(selection_of(&state), (0, 3));
        // Ctrl+Down 从行尾（换行前）跳到下一段起点；Ctrl+End 到文末；Ctrl+Home 到文首。
        state.with_model(|model| model.set_caret(2));
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::ArrowDown, Modifiers::PRIMARY),
            &mut host,
        );
        assert_eq!(selection_of(&state), (3, 3));
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::End, Modifiers::PRIMARY),
            &mut host,
        );
        assert_eq!(selection_of(&state), (8, 8));
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Home, Modifiers::PRIMARY),
            &mut host,
        );
        assert_eq!(selection_of(&state), (0, 0));
    }

    #[test]
    fn caret_is_scrolled_into_view_with_minimal_scroll_state_changes() {
        let state = multi("aa\nbb\ncc");
        let scroll = ScrollState::new();
        scroll.set_axis(ScrollAxis::Vertical);
        scroll.set_metrics(Size::new(100.0, 44.0), Size::new(100.0, 66.0));
        let mut host = TestHost::new();
        host.scroll = Some(scroll.clone());
        let mut controller = TextInputController::new();
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Home, Modifiers::PRIMARY),
            &mut host,
        );
        assert_eq!(scroll.offset().y, 0.0);
        let first = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowDown),
            &mut host,
        );
        assert_eq!(selection_of(&state), (3, 3));
        assert!(!first.scrolled);
        assert_eq!(scroll.offset().y, 0.0);
        let second = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowDown),
            &mut host,
        );
        assert_eq!(selection_of(&state), (6, 6));
        assert!(second.scrolled);
        assert_eq!(scroll.offset().y, 22.0, "行 2 刚好露出：只滚 22dp");
        // 回到完全可见的行 1：不再滚动。
        let up = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::ArrowUp),
            &mut host,
        );
        assert_eq!(selection_of(&state), (3, 3));
        assert!(!up.scrolled);
        assert_eq!(scroll.offset().y, 22.0);
        // 单行横向：8 个 ASCII = 64 宽，在 30 宽视口里；End 后滚到刚好露出右缘（64 - 30 = 34）。
        let single_state = single("abcdefgh");
        let scroll = ScrollState::new();
        scroll.set_axis(ScrollAxis::Horizontal);
        scroll.set_metrics(Size::new(30.0, 22.0), Size::new(64.0, 22.0));
        let mut host = TestHost::new();
        host.scroll = Some(scroll.clone());
        let mut controller = TextInputController::new();
        press_key(
            &single_state,
            &mut controller,
            plain(),
            chord(Key::Home, Modifiers::PRIMARY),
            &mut host,
        );
        let end = press_key(
            &single_state,
            &mut controller,
            plain(),
            press(Key::End),
            &mut host,
        );
        assert!(end.scrolled);
        assert_eq!(scroll.offset().x, 34.0);
        assert_eq!(scroll.offset().y, 0.0);
        // 再次 End 不重复滚动；Home 滚回可见区。
        let again = press_key(
            &single_state,
            &mut controller,
            plain(),
            press(Key::End),
            &mut host,
        );
        assert!(!again.scrolled);
        let home = press_key(
            &single_state,
            &mut controller,
            plain(),
            press(Key::Home),
            &mut host,
        );
        assert!(home.scrolled);
        assert_eq!(scroll.offset().x, 0.0);
    }

    #[test]
    fn composition_updates_the_display_snapshot_without_touching_committed_text() {
        let state = single("");
        let mut host = TestHost::new();
        let started = apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "n".into(),
                caret: None,
            },
            &mut host,
        );
        assert!(
            started.consumed
                && started.composition_changed
                && !started.text_changed
                && started.needs_relayout
        );
        assert!(started.redraw() && !started.submitted);
        assert_eq!(state.text(), "");
        let display = state.display();
        assert!(display.is_composing());
        assert_eq!(display.text, "n");
        assert_eq!(display.caret, 1);
        assert!(display.selection.is_none());
        assert_eq!(
            display.composition,
            Some(DisplayComposition {
                start: 0,
                end: 1,
                caret: 1
            })
        );
        // 更新 preedit：不写已提交缓冲区、不进撤销、不发 on_change；显示文本替换组合区间。
        let updated = apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "ni".into(),
                caret: Some(1),
            },
            &mut host,
        );
        assert!(updated.composition_changed && !updated.text_changed && updated.needs_relayout);
        assert_eq!(state.text(), "");
        let display = state.display();
        assert_eq!(display.text, "ni");
        assert_eq!(display.caret, 1);
        assert_eq!(
            display.composition,
            Some(DisplayComposition {
                start: 0,
                end: 2,
                caret: 1
            })
        );
        // 光标几何与 preedit 下划线按显示文本（preedit 光标在第一个 ASCII 之后：x=8）。
        let caret = caret_geometry(&state, &mut host).expect("caret");
        assert_eq!((caret.line, caret.x), (0, 8.0));
        let rects = composition_geometry(&state, &mut host);
        assert_eq!(rects.len(), 1);
        assert_eq!((rects[0].x, rects[0].width), (0.0, 16.0));
        assert!(
            selection_geometry(&state, &mut host).is_empty(),
            "组字期间不显示选区矩形"
        );
        // 提交：一次整体写入（文本改变一次、组字结束、选区折叠到末尾）。
        let committed = apply_ime(
            &state,
            plain(),
            ImeEvent::Commit {
                text: Some("你".into()),
            },
            &mut host,
        );
        assert!(
            committed.consumed
                && committed.text_changed
                && committed.composition_changed
                && committed.needs_relayout
        );
        assert_eq!(state.text(), "你");
        assert!(!state.display().is_composing());
        assert_eq!(selection_of(&state), (3, 3));
        // 一次提交是一个撤销组：撤销回到空文本。
        let mut controller = TextInputController::new();
        let undo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(undo.text_changed);
        assert_eq!(state.text(), "");
        // 重做恢复这次提交（一次提交就是一个撤销组）。
        let redo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('y'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(redo.text_changed);
        assert_eq!(state.text(), "你");
    }

    #[test]
    fn commit_without_text_uses_preedit_and_cancel_or_blur_clean_the_session() {
        let state = single("x");
        let mut host = TestHost::new();
        // 在光标（文末 1）处组字：组合区间 1..1，显示文本 "xni"。
        apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "ni".into(),
                caret: None,
            },
            &mut host,
        );
        let display = state.display();
        assert_eq!(display.text, "xni");
        assert_eq!(
            (
                display.caret,
                display.composition.clone().map(|c| (c.start, c.end))
            ),
            (3, Some((1, 3)))
        );
        // Commit{text: None} 提交当前 preedit。
        let committed = apply_ime(&state, plain(), ImeEvent::Commit { text: None }, &mut host);
        assert!(committed.text_changed && committed.composition_changed);
        assert_eq!(state.text(), "xni");
        assert_eq!(selection_of(&state), (3, 3));
        // 取消：丢弃 preedit，不改文本与选区。
        apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "hao".into(),
                caret: None,
            },
            &mut host,
        );
        assert_eq!(state.display().text, "xnihao");
        let cancelled = apply_ime(&state, plain(), ImeEvent::Cancel, &mut host);
        assert!(cancelled.consumed && cancelled.composition_changed && !cancelled.text_changed);
        assert_eq!(state.text(), "xni");
        assert_eq!(selection_of(&state), (3, 3));
        assert!(!state.display().is_composing());
        assert_eq!(state.display().text, "xni");
        // 取消不进历史：撤销回到上一个真实编辑（提交的 "ni"）。
        let mut controller = TextInputController::new();
        let undo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(undo.text_changed);
        assert_eq!(state.text(), "x");
        // 失焦：提交 preedit 并清理会话（不丢已输入内容）。
        let redo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('y'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(redo.text_changed);
        assert_eq!(state.text(), "xni");
        apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "ma".into(),
                caret: None,
            },
            &mut host,
        );
        assert_eq!(state.display().text, "xnima");
        let blurred = apply_ime(&state, plain(), ImeEvent::Blur, &mut host);
        assert!(blurred.consumed && blurred.text_changed && blurred.composition_changed);
        assert_eq!(state.text(), "xnima");
        assert!(!state.display().is_composing());
        assert_eq!(selection_of(&state), (5, 5));
        assert!(state.display().selection.is_some());
    }

    #[test]
    fn composition_replaces_the_selection_and_ignores_editing_keys_until_committed() {
        let state = single("hello world");
        state.with_model(|model| model.set_selection(6, 11));
        let mut host = TestHost::new();
        let updated = apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "shijie".into(),
                caret: None,
            },
            &mut host,
        );
        assert!(updated.composition_changed && !updated.text_changed);
        let display = state.display();
        assert_eq!(display.text, "hello shijie");
        assert_eq!(display.caret, 12);
        assert_eq!(
            display.composition,
            Some(DisplayComposition {
                start: 6,
                end: 12,
                caret: 12
            })
        );
        // 组字期间：输入法未消费的 Backspace/字符/粘贴/撤销被内核忽略（接线消费但不改文本、不改 preedit）。
        let mut controller = TextInputController::new();
        for event in [
            press(Key::Backspace),
            press(Key::Character('a')),
            press(Key::Space),
            chord(Key::Character('v'), Modifiers::PRIMARY),
            chord(Key::Character('z'), Modifiers::PRIMARY),
        ] {
            let apply = press_key(&state, &mut controller, plain(), event, &mut host);
            assert!(apply.consumed, "{event:?}");
            assert!(
                !apply.text_changed && !apply.composition_changed && !apply.clipboard_written,
                "{event:?}"
            );
            assert_eq!(state.text(), "hello world");
            assert_eq!(state.display().text, "hello shijie");
        }
        // 组字中 Enter：只确认组字、不提交表单、不插入换行（单行）。
        let enter = press_key(
            &state,
            &mut controller,
            plain(),
            press(Key::Enter),
            &mut host,
        );
        assert!(enter.consumed && enter.text_changed && !enter.submitted);
        assert_eq!(state.text(), "hello shijie");
        assert_eq!(selection_of(&state), (12, 12));
        // 撤销恢复被替换的选区文本。
        let undo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(undo.text_changed);
        assert_eq!(state.text(), "hello world");
        // 多行：组字中 Enter 只确认组字；再按 Enter 才插入换行。
        let multi_state = multi("ab");
        apply_ime(
            &multi_state,
            plain(),
            ImeEvent::Update {
                preedit: "ni".into(),
                caret: None,
            },
            &mut host,
        );
        let confirm = press_key(
            &multi_state,
            &mut controller,
            plain(),
            press(Key::Enter),
            &mut host,
        );
        assert!(confirm.consumed && confirm.text_changed && !confirm.submitted);
        assert_eq!(multi_state.text(), "abni");
        let newline = press_key(
            &multi_state,
            &mut controller,
            plain(),
            press(Key::Enter),
            &mut host,
        );
        assert!(newline.text_changed && !newline.submitted);
        assert_eq!(multi_state.text(), "abni\n");
    }

    #[test]
    fn read_only_ignores_composition_and_cleans_up_existing_sessions() {
        let state = single("ab");
        let mut host = TestHost::new();
        for event in [
            ImeEvent::Update {
                preedit: "ni".into(),
                caret: None,
            },
            ImeEvent::Commit {
                text: Some("你".into()),
            },
            ImeEvent::Commit { text: None },
        ] {
            let apply = apply_ime(&state, readonly(), event, &mut host);
            assert!(!apply.consumed);
            assert!(!state.display().is_composing());
            assert_eq!(state.text(), "ab");
        }
        // 若只读切换前已有组字（属性在会话中途变只读）：读取期间不提交，取消/失焦只丢弃。
        apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "ni".into(),
                caret: None,
            },
            &mut host,
        );
        assert!(state.display().is_composing());
        let cancelled = apply_ime(&state, readonly(), ImeEvent::Cancel, &mut host);
        assert!(cancelled.composition_changed && !cancelled.text_changed);
        assert_eq!(state.text(), "ab");
        assert!(!state.display().is_composing());
    }

    #[test]
    fn pointer_down_places_caret_extends_with_shift_and_drag_selects() {
        let state = multi("ab\ncd");
        let mut host = TestHost::new();
        let mut controller = TextInputController::new();
        let down = pointer_down(
            &state,
            &mut controller,
            plain(),
            Point::new(5.0, 5.0),
            false,
            &mut host,
        );
        assert!(down.consumed && down.selection_changed && !down.text_changed);
        assert_eq!(selection_of(&state), (1, 1));
        assert!(controller.is_dragging());
        // 拖到下一行 x10：最近边界 4。
        let moved = pointer_move(
            &state,
            &mut controller,
            plain(),
            Point::new(10.0, 30.0),
            &mut host,
        );
        assert!(moved.consumed && moved.selection_changed);
        assert_eq!(selection_of(&state), (1, 4));
        // 拖出控件右下：夹到最后一行行尾 5。
        pointer_move(
            &state,
            &mut controller,
            plain(),
            Point::new(500.0, 500.0),
            &mut host,
        );
        assert_eq!(selection_of(&state), (1, 5));
        // 拖出控件上方/左侧：夹到第一行行首 0。
        pointer_move(
            &state,
            &mut controller,
            plain(),
            Point::new(-50.0, -50.0),
            &mut host,
        );
        assert_eq!(selection_of(&state), (1, 0));
        assert!(pointer_up(&mut controller));
        assert!(!controller.is_dragging());
        assert!(!pointer_up(&mut controller), "抬起后再次抬起没有拖动可结束");
        let idle_move = pointer_move(
            &state,
            &mut controller,
            plain(),
            Point::new(10.0, 30.0),
            &mut host,
        );
        assert!(!idle_move.consumed);
        assert_eq!(selection_of(&state), (1, 0));
        // Shift+点击：从当前选区 anchor 扩展（anchor 1，点行 1 行首 3 → 选区 1..3）。
        let extend = pointer_down(
            &state,
            &mut controller,
            plain(),
            Point::new(0.0, 30.0),
            true,
            &mut host,
        );
        assert!(extend.consumed && extend.selection_changed);
        assert_eq!(selection_of(&state), (1, 3));
        assert!(pointer_up(&mut controller));
        // 普通点击清掉旧选区并开始新的拖动锚点；点击空行落到空行行首。
        let state = multi("ab\n\ncd");
        let mut controller = TextInputController::new();
        pointer_down(
            &state,
            &mut controller,
            plain(),
            Point::new(40.0, 30.0),
            false,
            &mut host,
        );
        assert_eq!(selection_of(&state), (3, 3));
        assert!(pointer_up(&mut controller));
        // 只读控件允许定位与拖动选择（用于复制），不改文本。
        let readonly_state = single("hello");
        let mut controller = TextInputController::new();
        let down = pointer_down(
            &readonly_state,
            &mut controller,
            readonly(),
            Point::new(1.0, 5.0),
            false,
            &mut host,
        );
        assert!(down.consumed && down.selection_changed && !down.text_changed);
        pointer_move(
            &readonly_state,
            &mut controller,
            readonly(),
            Point::new(100.0, 5.0),
            &mut host,
        );
        assert_eq!(selection_of(&readonly_state), (0, 5));
        assert_eq!(readonly_state.text(), "hello");
        assert!(pointer_up(&mut controller));
        // 禁用控件不响应指针。
        let down = pointer_down(
            &state,
            &mut controller,
            disabled(),
            Point::new(0.0, 0.0),
            false,
            &mut host,
        );
        assert!(!down.consumed);
    }

    #[test]
    fn pointer_down_commits_composition_before_placing_the_caret() {
        let state = single("ab");
        state.with_model(|model| model.set_caret(1));
        let mut host = TestHost::new();
        apply_ime(
            &state,
            plain(),
            ImeEvent::Update {
                preedit: "XY".into(),
                caret: None,
            },
            &mut host,
        );
        assert_eq!(state.display().text, "aXYb");
        assert_eq!(state.display().caret, 3);
        let mut controller = TextInputController::new();
        let down = pointer_down(
            &state,
            &mut controller,
            plain(),
            Point::new(0.0, 5.0),
            false,
            &mut host,
        );
        assert!(down.consumed && down.text_changed && down.composition_changed);
        assert_eq!(
            state.text(),
            "aXYb",
            "点击先确认组字（preedit 一次整体写入）"
        );
        assert_eq!(selection_of(&state), (0, 0));
        assert!(state.display().selection.is_some());
        assert!(controller.is_dragging());
        assert!(pointer_up(&mut controller));
    }

    #[test]
    fn semantics_describe_the_textbox_and_set_value_uses_a_history_transaction() {
        let state = single("ab");
        state.with_model(|model| model.set_selection(0, 1));
        let described = semantics(&state, plain(), false);
        assert_eq!(described.role, Role::TextInput);
        assert_eq!(described.value, "ab");
        assert_eq!(described.selection, Selection::new(0, 1));
        assert!(!described.read_only && !described.disabled && !described.invalid);
        assert!(described.accepts_set_value);
        assert_eq!(
            TextInputSemantics::ACTIONS,
            [Action::SetValue, Action::Focus]
        );
        let multi_state = multi("a\nb");
        let described = semantics(&multi_state, readonly(), true);
        assert_eq!(described.role, Role::MultilineTextInput);
        assert_eq!(described.value, "a\nb");
        assert!(described.read_only && described.invalid && !described.disabled);
        assert!(!described.accepts_set_value);
        let described = semantics(&state, disabled(), false);
        assert!(described.disabled && !described.read_only && !described.accepts_set_value);
        // SetValue：一次可撤销的用户级替换；文本改变时 text_changed（一次 on_change）。
        let mut host = TestHost::new();
        let set = apply_set_value(&state, plain(), "你好\r\n世界", &mut host);
        assert!(set.consumed && set.text_changed && set.needs_relayout && set.selection_changed);
        assert_eq!(state.text(), "你好 世界", "单行把 CRLF 归一化为空格");
        assert_eq!(selection_of(&state), (13, 13));
        // 相同文本的 SetValue 不改文本、不报告变化。
        let same = apply_set_value(&state, plain(), "你好 世界", &mut host);
        assert!(same.consumed && !same.text_changed && !same.needs_relayout);
        // 撤销 SetValue：恢复旧文本（它进入了历史、是单个可撤销事务）。
        let mut controller = TextInputController::new();
        let undo = press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            &mut host,
        );
        assert!(undo.text_changed);
        assert_eq!(state.text(), "ab");
        // 只读/禁用拒绝 SetValue。
        let denied = apply_set_value(&state, readonly(), "zz", &mut host);
        assert!(!denied.consumed && !denied.text_changed);
        assert_eq!(state.text(), "ab");
        // 多行 SetValue：保留换行、CRLF 归一化为 LF。
        let multi_state = multi("");
        let set = apply_set_value(&multi_state, plain(), "l1\r\nl2", &mut host);
        assert!(set.text_changed);
        assert_eq!(multi_state.text(), "l1\nl2");
    }

    #[test]
    fn state_handles_share_buffers_track_binding_and_recover_from_poisoning() {
        // 克隆共享同一缓冲区；不同句柄身份不同。
        let state = single("ab");
        let clone = state.clone();
        assert!(state.same_buffer(&clone));
        assert_eq!(state.buffer_identity(), clone.buffer_identity());
        assert_ne!(state.buffer_identity(), single("ab").buffer_identity());
        // 一个缓冲区只允许一个控件绑定：不同 owner 冲突、同 owner 幂等；非持有者不能解除。
        assert_eq!(state.bind_owner(7), Ok(()));
        assert_eq!(state.bound_owner(), Some(7));
        assert_eq!(clone.bound_owner(), Some(7));
        assert_eq!(
            state.bind_owner(8),
            Err(7),
            "第二个控件绑定同一缓冲区被拒绝"
        );
        assert_eq!(state.bind_owner(7), Ok(()));
        state.unbind_owner(8);
        assert_eq!(state.bound_owner(), Some(7));
        state.unbind_owner(7);
        assert_eq!(state.bound_owner(), None);
        assert_eq!(state.bind_owner(8), Ok(()));
        // 克隆共享内核状态：一方 set_text 另一方可见；set_text 清历史（单/多行归一化在集成测试覆盖）。
        clone.set_text("xy");
        assert_eq!(state.text(), "xy");
        // replace_text_with_history 是一次可撤销的用户级替换。
        state.replace_text_with_history("zz");
        assert_eq!(state.text(), "zz");
        let mut controller = TextInputController::new();
        let mut host = TestHost::new();
        press_key(
            &state,
            &mut controller,
            plain(),
            chord(Key::Character('z'), Modifiers::PRIMARY),
            &mut host,
        );
        assert_eq!(state.text(), "xy");
        // 锁中毒按恢复处理：panic 后仍可读写，不永久失效。
        let poisoned = state.clone();
        let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            poisoned.with_model(|_| panic!("测试：持锁期间 panic"));
        }));
        assert!(result.is_err());
        assert_eq!(state.text(), "xy", "中毒后仍能读取内核数据");
        state.set_text("after");
        assert_eq!(state.text(), "after");
    }
}
