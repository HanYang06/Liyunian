//! 文本输入适配层：光标/选区/组字下划线的像素几何、语义颜色解析、GPUI 剪贴板与 IME/文本归一化辅助。
//!
//! 平台无关的接线（键/IME/指针/几何/消息）在 `crate::text_input_wiring`；运行时胶水在 `crate::text_input_runtime`（待
//! `m4-text-wiring-model` 合入后接入）。本文件只放适配层需要的纯逻辑与 GPUI 调用，GPUI 类型只在 adapter 内出现。
//!
//! # 状态（中间交付，2026-12-27）
//!
//! - 已完成且可独立测试：像素取整（与绘制同一规则：边分别 round）、光标/选区/组字下划线/候选框矩形、语义 token 颜色解析、
//!   剪贴板纯文本读写（`gpui::App::read_from_clipboard`/`write_to_clipboard`）、IME 替换事件分类与 UTF-16↔字节偏移换算、
//!   粘贴文本归一化。
//! - 待 `m4-text-wiring-model` 合入 main 后接入：`text_input_runtime.rs` 胶水（TextInputNode 挂载/绑定诊断/apply_key/apply_ime/
//!   pointer/结果→消息/SetValue/几何缓存）、`adapter/view.rs` 挂载绘制（文本 `TextLayout` 绘制 + 本文件几何叠加）与真实窗口
//!   `tests/text_wiring_window*.rs`。届时 `adapter::text_input` 的几何结构由 `text_input_wiring::{CaretGeometry, SelectionRect,
//!   TextInputDisplay}` 转换而来（见各函数文档）。
//!
//! # GPUI 0.3.0 事实（核对 registry 源码）
//!
//! - 剪贴板：`App::read_from_clipboard(&self) -> Option<ClipboardItem>`、`App::write_to_clipboard(&self, ClipboardItem)`；
//!   `ClipboardItem::new_string(String)` 构造纯文本条目，`entries` 里取 `ClipboardEntry::String(ClipboardString{ text, .. })`。
//! - IME/文本输入：`EntityInputHandler`（`gpui::input`）挂在 Entity 上，回调 `selected_text_range`/`marked_text_range`/
//!   `replace_text_in_range(Option<Range<usize>>, &str)`/`unmark_text`/`text_for_range`；`Window::handle_input` 供平台注入；
//!   平台同时提供 `InputHandler` trait（窗口级键盘/输入处理）。GPUI 0.3.0 不会把系统 IME 组字事件自动送给任意 GPUI 根视图：
//!   必须由 adapter 的视图 Entity 实现 `EntityInputHandler` 并调用 `cx.handle_input` 才进入 IME 路径（同时要维护 marked range/
//!   选区查询）。本任务在 adapter 侧提供归一化 helper；真实 IME 路由需在 `adapter/view.rs` 的 `ViewRoot` 上实现该 trait（等
//!   `m4-runtime-interaction` 合入后由运行时接线任务完成），真实中文输入法（微软拼音）人工门禁未做（见过程记录）。

#![allow(clippy::module_name_repetitions)]
#![allow(dead_code)] // 运行时接线（m4-runtime-interaction / m4-text-wiring-adapter 后续部分）随后调用；当前由单元测试覆盖。

use std::ops::Range;

use gpui::{App, ClipboardEntry, ClipboardItem};

use crate::color::{self, Srgb};
use crate::metrics::UiScale;
use crate::text_input_wiring::ImeEvent;
use crate::theme::Theme;
use crate::tokens;

/// 物理像素矩形（绘制层用；与 `PixelBounds` 相同的坐标系：窗口客户区左上角原点，y 向下）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct PaintRect {
    /// 左（物理像素）。
    pub(crate) x: f64,
    /// 上（物理像素）。
    pub(crate) y: f64,
    /// 宽（物理像素，非负）。
    pub(crate) width: f64,
    /// 高（物理像素，非负）。
    pub(crate) height: f64,
}

/// 光标输入（内容坐标 dp；对应 `text_input_wiring::CaretGeometry` 与显示光标可见性）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct CaretVisual {
    /// 光标 x（内容坐标；行内对齐偏移已计入）。
    pub(crate) x: f64,
    /// 所在行顶 y（内容坐标）。
    pub(crate) top: f64,
    /// 行高（dp）。
    pub(crate) height: f64,
    /// 是否可见（失焦或禁用不画；闪烁由调度层决定，本层不做）。
    pub(crate) visible: bool,
}

/// 行高亮输入（内容坐标 dp；对应 `text_input_wiring::SelectionRect`，选区与组字下划线共用）。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct LineBandVisual {
    /// 可视行号（0 起）。
    pub(crate) line: usize,
    /// 左 x（内容坐标）。
    pub(crate) x: f64,
    /// 行顶 y（内容坐标）。
    pub(crate) top: f64,
    /// 宽（dp；空行/行尾选区可能为 0）。
    pub(crate) width: f64,
    /// 行高（dp）。
    pub(crate) height: f64,
}

/// 一条边按绘制规则取整（dp × effective 后 round）。
fn snap(origin: f64, offset: f64, scale: f64) -> f64 {
    ((origin + offset) * scale).round()
}

/// 光标矩形（物理像素）：`x` 处 1 物理像素竖线，y/高按行盒边分别取整；不可见返回 `None`。
///
/// 闪烁不在此层实现：由状态/帧调度决定 `CaretVisual.visible`（减少动态效果时恒显示）。
#[must_use]
pub(crate) fn caret_rect(
    caret: &CaretVisual,
    origin: (f64, f64),
    ui_scale: UiScale,
) -> Option<PaintRect> {
    if !caret.visible {
        return None;
    }
    let scale = f64::from(ui_scale.effective());
    let x = snap(origin.0, caret.x, scale);
    let top = snap(origin.1, caret.top, scale);
    let bottom = snap(origin.1, caret.top + caret.height, scale);
    Some(PaintRect {
        x,
        y: top,
        width: 1.0,
        height: (bottom - top).max(1.0),
    })
}

/// 选区逐行矩形（物理像素）：x/宽按左右边分别取整（与 `PixelBounds::from_dp` 同规则），行顶/行底分别取整；
/// 宽为 0 的行（空行或行尾）保证至少 1 物理像素可见。
#[must_use]
pub(crate) fn selection_rects(
    bands: &[LineBandVisual],
    origin: (f64, f64),
    ui_scale: UiScale,
) -> Vec<PaintRect> {
    let scale = f64::from(ui_scale.effective());
    bands
        .iter()
        .map(|band| {
            let left = snap(origin.0, band.x, scale);
            let right = snap(origin.0, band.x + band.width, scale);
            let top = snap(origin.1, band.top, scale);
            let bottom = snap(origin.1, band.top + band.height, scale);
            PaintRect {
                x: left,
                y: top,
                width: if band.width <= 0.0 {
                    1.0
                } else {
                    (right - left).max(0.0)
                },
                height: (bottom - top).max(1.0),
            }
        })
        .collect()
}

/// 组字/拼写下划线矩形（物理像素）：沿每行底部画 `thickness_px` 高一笔（至少 1 物理像素），宽按选区行宽规则。
#[must_use]
pub(crate) fn underline_rects(
    bands: &[LineBandVisual],
    origin: (f64, f64),
    ui_scale: UiScale,
    thickness_px: f64,
) -> Vec<PaintRect> {
    let thickness = thickness_px.max(1.0);
    selection_rects(bands, origin, ui_scale)
        .into_iter()
        .map(|rect| PaintRect {
            x: rect.x,
            y: rect.y + (rect.height - thickness).max(0.0),
            width: rect.width,
            height: thickness.min(rect.height),
        })
        .collect()
}

/// IME 候选框锚定矩形（物理像素）：光标底下方偏移 2px、宽 2px、高等于行高的矩形（平台据此定位候选窗；
/// 与 `Window::ime_candidate_bounds` 的注入接点对应）。光标不可见时返回 `None`。
#[must_use]
pub(crate) fn candidate_box(caret: &PaintRect) -> PaintRect {
    PaintRect {
        x: caret.x,
        y: caret.y + caret.height + 2.0,
        width: 2.0,
        height: caret.height,
    }
}

/// 文本输入的语义颜色集合（全部来自主题 token；不出现裸颜色）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct TextInputColors {
    /// 已提交文本与光标（`color.text.primary`）。
    pub(crate) text: Srgb,
    /// 光标竖线（同 `text`，光标是文本插入点的一部分）。
    pub(crate) caret: Srgb,
    /// 选区背景（`color.selection.background`；半透明时叠在文本下方、文字仍按 `selection_text` 或 `text` 画）。
    pub(crate) selection_background: Srgb,
    /// 选区文字（`color.selection.text`）。
    pub(crate) selection_text: Srgb,
    /// 占位符与禁用前景（`color.text.disabled`）。
    pub(crate) placeholder: Srgb,
    /// 组字 preedit 文本与下划线（`color.text.primary`；下划线用 `color.selection.background` 的同色系）。
    pub(crate) preedit: Srgb,
    /// 组字下划线（`color.selection.background`）。
    pub(crate) composition_underline: Srgb,
    /// 禁用文本（`color.text.disabled`）。
    pub(crate) disabled: Srgb,
    /// 无效状态强调（`color.danger.default`；字段框架/边框叠加用）。
    pub(crate) invalid: Srgb,
}

/// 按已预热主题解析文本输入的颜色 token（每个 token 经 `color::resolve` 取 `Srgb`，保留 alpha）。
#[must_use]
pub(crate) fn text_input_colors(theme: &Theme) -> TextInputColors {
    let snapshot = theme.snapshot();
    let text = color::resolve(snapshot, tokens::TEXT_PRIMARY);
    let selection_background = color::resolve(snapshot, tokens::SELECTION_BACKGROUND);
    let selection_text = color::resolve(snapshot, tokens::SELECTION_TEXT);
    let disabled = color::resolve(snapshot, tokens::TEXT_DISABLED);
    TextInputColors {
        text,
        caret: text,
        selection_background,
        selection_text,
        placeholder: disabled,
        preedit: text,
        composition_underline: selection_background,
        disabled,
        invalid: color::resolve(snapshot, tokens::DANGER_DEFAULT),
    }
}

/// 占位符是否显示：仅当已提交文本为空且没有活动组字会话（组字时显示 preedit）。
#[must_use]
pub(crate) fn placeholder_visible(committed_empty: bool, composing: bool) -> bool {
    committed_empty && !composing
}

/// 读取系统剪贴板纯文本（GPUI 内置剪贴板；没有文本条目时返回 `None`）。
#[must_use]
pub(crate) fn clipboard_read(cx: &App) -> Option<String> {
    cx.read_from_clipboard().and_then(|item| {
        item.entries.into_iter().find_map(|entry| match entry {
            ClipboardEntry::String(string) => Some(string.text),
            _ => None,
        })
    })
}

/// 写入系统剪贴板纯文本（GPUI 内置剪贴板）。
pub(crate) fn clipboard_write(cx: &App, text: &str) {
    cx.write_to_clipboard(ClipboardItem::new_string(text.to_owned()));
}

/// 粘贴文本归一化：换行统一为 LF（CRLF/CR→LF）；单行把换行替换为空格；NUL 丢弃、其余 C0 控制字符（保留 `\t`/`\n`）丢弃；
/// `\t` 在单行转空格。与 `TextInputState::set_text` 的规范化一致，避免粘入控制字符污染缓冲区。
#[must_use]
pub(crate) fn normalize_pasted_text(text: &str, multiline: bool) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(ch) = chars.next() {
        match ch {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push(if multiline { '\n' } else { ' ' });
            }
            '\n' => out.push(if multiline { '\n' } else { ' ' }),
            '\t' => out.push(if multiline { '\t' } else { ' ' }),
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

/// 适配层 IME 替换事件的归一化分类（由 `EntityInputHandler::replace_text_in_range` 的入参得到）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum ImeEdit {
    /// GPUI 标记文本（preedit）更新：`replacement_range == None` 且文本非空 → 映射到 `ImeEvent::Start/Update`。
    Preedit {
        /// 新 preedit 文本。
        text: String,
    },
    /// 提交文本：`replacement_range == Some(range)` → 映射到 `ImeEvent::Commit { text: Some(..) }`；
    /// `range` 是平台给出的 UTF-16 替换范围（当前组字/选区上下文），模型按整体提交写入。
    Commit {
        /// 平台替换范围（UTF-16 偏移；仅诊断/桥接用，模型提交按当前组字会话/选区处理）。
        range_utf16: Option<Range<usize>>,
        /// 提交文本。
        text: String,
    },
    /// 清除标记文本（`unmark_text` / 空替换）：映射到 `ImeEvent::Cancel`（无会话时无效果）。
    Unmark,
}

/// 把 GPUI `replace_text_in_range(replacement_range, text)` 的入参归一化为 [`ImeEdit`]。
#[must_use]
pub(crate) fn normalize_ime_replacement(
    replacement_range_utf16: Option<Range<usize>>,
    text: &str,
) -> ImeEdit {
    match replacement_range_utf16 {
        Some(range) => ImeEdit::Commit {
            range_utf16: Some(range),
            text: text.to_owned(),
        },
        None if text.is_empty() => ImeEdit::Unmark,
        None => ImeEdit::Preedit {
            text: text.to_owned(),
        },
    }
}

/// UTF-16 偏移（GPUI 平台 IME 偏移）→ UTF-8 字节偏移（模型偏移），落在字符边界上；越界夹到末尾，落在代理对中间时向后取到该字符之后。
#[must_use]
pub(crate) fn utf16_offset_to_byte(text: &str, utf16_offset: usize) -> usize {
    if utf16_offset == 0 {
        return 0;
    }
    let mut units = 0usize;
    for (byte, ch) in text.char_indices() {
        if units >= utf16_offset {
            return byte;
        }
        units += ch.len_utf16();
    }
    text.len()
}

/// UTF-8 字节偏移（模型偏移）→ UTF-16 偏移（GPUI 平台 IME 查询用）；越界夹到末尾，非字符边界向后取整。
#[must_use]
pub(crate) fn byte_to_utf16_offset(text: &str, byte: usize) -> usize {
    let mut units = 0usize;
    for (position, ch) in text.char_indices() {
        if position >= byte {
            return units;
        }
        units += ch.len_utf16();
    }
    units
}

/// 文本输入叠加绘制帧（物理像素）：文本本身由 `TextLayout` 绘制，本结构给出光标/选区/组字下划线与候选框锚定的矩形与语义颜色。
///
/// 由运行时/view 的挂接层在每帧把 `text_input_wiring::{CaretGeometry, SelectionRect, composition_geometry}` 的 dp 几何与显示状态
/// 转成 `CaretVisual`/`LineBandVisual` 后调用；隐藏光标（失焦/闪烁熄灭）、空选区、未组字时对应字段为 `None`/空；
/// 候选框只在活动组字（`composition_bands` 非空且光标可见）时给出。颜色全部来自主题 token（`text_input_colors`）。
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct TextInputOverlay {
    /// 语义颜色集合（文本/光标/选区/占位/禁用/invalid/组字下划线）。
    pub(crate) colors: TextInputColors,
    /// 光标矩形（1 物理像素竖线）；光标不可见或未聚焦时为 `None`。
    pub(crate) caret: Option<PaintRect>,
    /// 选区逐行高亮矩形（物理像素）；无选区时为空。
    pub(crate) selection: Vec<PaintRect>,
    /// 活动 preedit 的逐行下划线矩形（物理像素）；未组字时为空。
    pub(crate) composition_underline: Vec<PaintRect>,
    /// IME 候选框锚定矩形（物理像素）；仅在组字且光标可见时给出。
    pub(crate) candidate: Option<PaintRect>,
}

/// 由光标/选区/组字行带与语义颜色生成一帧叠加绘制几何（纯 CPU；GPUI 绘制在 view 挂接层按本结构叠画）。
#[must_use]
pub(crate) fn text_input_overlay(
    theme: &Theme,
    caret: Option<&CaretVisual>,
    selection_bands: &[LineBandVisual],
    composition_bands: &[LineBandVisual],
    origin: (f64, f64),
    ui_scale: UiScale,
) -> TextInputOverlay {
    let colors = text_input_colors(theme);
    let caret_rect = caret.and_then(|caret| caret_rect(caret, origin, ui_scale));
    let selection = selection_rects(selection_bands, origin, ui_scale);
    let composition_underline = underline_rects(composition_bands, origin, ui_scale, 1.0);
    let candidate = if composition_bands.is_empty() {
        None
    } else {
        caret_rect.as_ref().map(candidate_box)
    };
    TextInputOverlay {
        colors,
        caret: caret_rect,
        selection,
        composition_underline,
        candidate,
    }
}

/// 把 GPUI 系统剪贴板包成接线层 `Clipboard`（纯文本；没有文本条目时 `read_text` 返回 `None`）。
pub(crate) struct GpuiClipboard<'a> {
    app: &'a App,
}

impl<'a> GpuiClipboard<'a> {
    /// 以当前 `App`（`Context<Self>` 可解引用为 `&App`）构造系统剪贴板适配。
    pub(crate) fn new(app: &'a App) -> Self {
        Self { app }
    }
}

impl crate::text_input_wiring::Clipboard for GpuiClipboard<'_> {
    fn read_text(&mut self) -> Option<String> {
        clipboard_read(self.app)
    }

    fn write_text(&mut self, text: &str) {
        clipboard_write(self.app, text);
    }
}

/// 把 GPUI 标记文本（preedit）更新归一化为 `ImeEvent`：`replace_and_mark_text_in_range(range, new_text, new_selected_range)`。
///
/// Windows 平台的组字串经 `replace_and_mark_text_in_range` 送入（`GCS_COMPSTR`）；`new_selected_range` 是 preedit 内
/// 光标的 UTF-16 范围，模型按字节偏移工作，这里换算为 preedit 内字节光标（缺省末尾）。
#[must_use]
pub(crate) fn ime_mark_event(new_text: &str, new_selected_range: Option<Range<usize>>) -> ImeEvent {
    let caret =
        new_selected_range.map(|range| utf16_offset_to_byte(new_text, range.start.min(range.end)));
    ImeEvent::Update {
        preedit: new_text.to_owned(),
        caret,
    }
}

/// 把 GPUI `replace_text_in_range(replacement_range, text)` 归一化为 `ImeEvent`（Windows 优先口径）。
///
/// Windows 平台把 IME 结果串经 `replace_text_in_range(None, result)` 送入，直接键入的文本也走同一路径；因此非空
/// 文本都映射为一次整体提交（`ImeEvent::Commit { text: Some(..) }`：组字中有活动会话时以结果串作为最终提交内容，
/// 无会话时自动以当前选区开始并提交），空串/清除标记映射为取消。`replacement_range` 是平台给出的 UTF-16 上下文
/// 范围，模型按当前组字/选区处理，不直接使用。
#[must_use]
pub(crate) fn ime_replace_event(_replacement_range: Option<Range<usize>>, text: &str) -> ImeEvent {
    if text.is_empty() {
        ImeEvent::Cancel
    } else {
        ImeEvent::Commit {
            text: Some(text.to_owned()),
        }
    }
}

#[cfg(test)]
mod tests {
    #![allow(clippy::assert_is_empty)]

    #[allow(clippy::wildcard_imports)]
    use super::*;

    fn scale(effective: f32) -> UiScale {
        UiScale::new(effective).expect("有效缩放")
    }

    #[test]
    fn caret_rect_snaps_edges_and_respects_visibility() {
        let caret = CaretVisual {
            x: 10.4,
            top: 3.2,
            height: 18.0,
            visible: true,
        };
        let rect = caret_rect(&caret, (2.0, 4.0), scale(2.0)).expect("可见光标");
        assert_eq!(rect.x, 25.0, "(10.4+2)*2=24.8 → round 25");
        assert_eq!(rect.width, 1.0);
        assert_eq!(rect.y, 14.0, "(3.2+4)*2=14.4 → 14");
        assert!(
            caret_rect(
                &CaretVisual {
                    visible: false,
                    ..caret
                },
                (2.0, 4.0),
                scale(2.0)
            )
            .is_none()
        );
        let at_one = caret_rect(&caret, (0.0, 0.0), scale(1.0)).expect("可见");
        assert_eq!((at_one.x, at_one.y, at_one.height), (10.0, 3.0, 18.0));
    }

    #[test]
    fn selection_rects_and_underlines_are_snapped_per_line() {
        let bands = [
            LineBandVisual {
                line: 0,
                x: 4.0,
                top: 0.0,
                width: 20.0,
                height: 20.0,
            },
            LineBandVisual {
                line: 1,
                x: 4.0,
                top: 20.0,
                width: 0.0,
                height: 20.0,
            },
        ];
        let rects = selection_rects(&bands, (0.0, 0.0), scale(1.0));
        assert_eq!(rects.len(), 2);
        assert_eq!(
            rects[0],
            PaintRect {
                x: 4.0,
                y: 0.0,
                width: 20.0,
                height: 20.0
            }
        );
        assert_eq!(rects[1].width, 1.0, "空行选区至少 1 物理像素");
        let underlines = underline_rects(&bands, (0.0, 0.0), scale(2.0), 1.0);
        assert_eq!(underlines[0].x, 8.0);
        assert_eq!(underlines[0].width, 40.0);
        assert_eq!(underlines[0].height, 1.0);
        assert_eq!(underlines[0].y, 40.0 - 1.0, "下划线贴行底");
        assert!(underline_rects(&[], (0.0, 0.0), scale(1.0), 1.0).is_empty());
    }

    #[test]
    fn candidate_box_sits_below_caret() {
        let caret = PaintRect {
            x: 10.0,
            y: 20.0,
            width: 1.0,
            height: 16.0,
        };
        let candidate = candidate_box(&caret);
        assert_eq!(
            candidate,
            PaintRect {
                x: 10.0,
                y: 38.0,
                width: 2.0,
                height: 16.0
            }
        );
    }

    #[test]
    fn ime_replacement_classification_and_utf16_offsets() {
        assert_eq!(
            normalize_ime_replacement(None, "ni"),
            ImeEdit::Preedit {
                text: "ni".to_owned()
            }
        );
        assert_eq!(normalize_ime_replacement(None, ""), ImeEdit::Unmark);
        assert_eq!(
            normalize_ime_replacement(Some(1..3), "你好"),
            ImeEdit::Commit {
                range_utf16: Some(1..3),
                text: "你好".to_owned()
            }
        );
        let text = "a中😀b";
        // "a"=1 unit, "中"=1, "😀"=2, "b"=1 → UTF-16 长度 5，字节边界 0,1,4,8,9。
        for (byte, utf16) in [(0usize, 0usize), (1, 1), (4, 2), (8, 4), (9, 5)] {
            assert_eq!(byte_to_utf16_offset(text, byte), utf16, "byte {byte}");
            assert_eq!(utf16_offset_to_byte(text, utf16), byte, "utf16 {utf16}");
        }
        assert_eq!(utf16_offset_to_byte(text, 99), text.len(), "越界夹到末尾");
        assert_eq!(
            utf16_offset_to_byte(text, 3),
            8,
            "落在代理对中间时向后取到该字符之后"
        );
        assert_eq!(byte_to_utf16_offset(text, 999), 5);
        let empty = "";
        assert_eq!(utf16_offset_to_byte(empty, 0), 0);
        assert_eq!(utf16_offset_to_byte(empty, 5), 0);
        assert_eq!(byte_to_utf16_offset(empty, 0), 0);
    }

    #[test]
    fn overlay_combines_caret_selection_composition_and_candidate_with_tokens() {
        use gelv_theme::{ThemeBundle, ThemeProfile};
        use gelv_token::{CssAdapter, KvAdapter};

        let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../themes");
        let adapter: std::sync::Arc<dyn KvAdapter> = std::sync::Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(dir, &adapter);
        let theme = Theme::prepare(&bundle, ThemeProfile::Light).expect("主题");
        let caret = CaretVisual {
            x: 10.0,
            top: 0.0,
            height: 20.0,
            visible: true,
        };
        let selection = [LineBandVisual {
            line: 0,
            x: 0.0,
            top: 0.0,
            width: 30.0,
            height: 20.0,
        }];
        let composition = [LineBandVisual {
            line: 0,
            x: 0.0,
            top: 0.0,
            width: 16.0,
            height: 20.0,
        }];
        let overlay = text_input_overlay(
            &theme,
            Some(&caret),
            &selection,
            &composition,
            (100.0, 50.0),
            scale(2.0),
        );
        assert_eq!(
            overlay.caret,
            Some(PaintRect {
                x: 220.0,
                y: 100.0,
                width: 1.0,
                height: 40.0
            })
        );
        assert_eq!(
            overlay.selection,
            vec![PaintRect {
                x: 200.0,
                y: 100.0,
                width: 60.0,
                height: 40.0
            }]
        );
        assert_eq!(overlay.composition_underline.len(), 1);
        assert_eq!(overlay.composition_underline[0].height, 1.0);
        assert_eq!(overlay.composition_underline[0].y, 139.0, "下划线贴行底");
        let candidate = overlay.candidate.expect("组字时有候选框锚点");
        assert_eq!(
            candidate,
            PaintRect {
                x: 220.0,
                y: 142.0,
                width: 2.0,
                height: 40.0
            }
        );
        // 颜色来自语义 token：文本与光标同色、占位/禁用同色、invalid 用 danger。
        let colors = &overlay.colors;
        assert_eq!(colors.caret, colors.text);
        assert_eq!(colors.placeholder, colors.disabled);
        assert_eq!(
            colors.selection_background,
            color::resolve(theme.snapshot(), tokens::SELECTION_BACKGROUND)
        );
        assert_eq!(
            colors.invalid,
            color::resolve(theme.snapshot(), tokens::DANGER_DEFAULT)
        );
        // 无组字：无候选框、无下划线；不可见光标：caret/candidate 均 None。
        let idle = text_input_overlay(
            &theme,
            Some(&CaretVisual {
                visible: false,
                ..caret
            }),
            &[],
            &[],
            (0.0, 0.0),
            scale(1.0),
        );
        assert!(idle.caret.is_none());
        assert!(idle.selection.is_empty());
        assert!(idle.composition_underline.is_empty());
        assert!(idle.candidate.is_none());
        let composing_hidden =
            text_input_overlay(&theme, None, &[], &composition, (0.0, 0.0), scale(1.0));
        assert!(
            composing_hidden.candidate.is_none(),
            "光标不可见不锚定候选框"
        );
        assert_eq!(composing_hidden.composition_underline.len(), 1);
    }

    #[test]
    fn pasted_text_is_normalized_and_placeholder_rule() {
        assert_eq!(normalize_pasted_text("a\r\nb\rc\nd", false), "a b c d");
        assert_eq!(normalize_pasted_text("a\r\nb\rc\nd", true), "a\nb\nc\nd");
        assert_eq!(normalize_pasted_text("x\u{0}y\u{7}z\tq", false), "xyz q");
        assert_eq!(normalize_pasted_text("x\tq", true), "x\tq");
        assert_eq!(normalize_pasted_text("中文😀", false), "中文😀");
        assert!(placeholder_visible(true, false));
        assert!(
            !placeholder_visible(true, true),
            "组字时显示 preedit 不显示占位符"
        );
        assert!(!placeholder_visible(false, false));
    }

    #[test]
    fn gpui_ime_callbacks_map_to_mark_and_replace_events() {
        // Windows 口径：replace_and_mark_text_in_range 是 preedit 更新（光标为 preedit 内 UTF-16 范围）。
        assert_eq!(
            ime_mark_event("nihao", Some(5..5)),
            ImeEvent::Update {
                preedit: "nihao".to_owned(),
                caret: Some(5),
            }
        );
        assert_eq!(
            ime_mark_event("你好", Some(1..1)),
            ImeEvent::Update {
                preedit: "你好".to_owned(),
                caret: Some(3),
            },
            "UTF-16 偏移 1 → 第二个汉字的字节偏移 3"
        );
        assert_eq!(
            ime_mark_event("ni", None),
            ImeEvent::Update {
                preedit: "ni".to_owned(),
                caret: None,
            }
        );
        // replace_text_in_range(None, 结果串) 是整体提交；空串/清除标记是取消。
        assert_eq!(
            ime_replace_event(None, "你"),
            ImeEvent::Commit {
                text: Some("你".to_owned())
            }
        );
        assert_eq!(
            ime_replace_event(Some(0..2), "ab"),
            ImeEvent::Commit {
                text: Some("ab".to_owned())
            }
        );
        assert_eq!(ime_replace_event(None, ""), ImeEvent::Cancel);
    }
}
