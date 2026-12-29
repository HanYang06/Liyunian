//! focus 的子模块（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 按可见标签列表做 typeahead 查找（与 [`typeahead_match`] 同一算法；虚拟列表只物化启用项标签时复用）。
pub(crate) fn typeahead_match_labels(
    labels: &[&str],
    current: Option<usize>,
    buffer: &str,
) -> Option<usize> {
    let count = labels.len();
    if count == 0 {
        return None;
    }
    let normalized: Vec<String> = labels
        .iter()
        .map(|label| label.trim_start().to_lowercase())
        .collect();
    let query = buffer.to_lowercase();
    if let Some(index) = current {
        if normalized
            .get(index)
            .is_some_and(|label| label.starts_with(&query))
        {
            return Some(index);
        }
    }
    let start = current.map_or(0, |index| (index + 1) % count);
    for offset in 0..count {
        let index = (start + offset) % count;
        if normalized[index].starts_with(&query) {
            return Some(index);
        }
    }
    let last_character = buffer.chars().last()?.to_lowercase().to_string();
    for offset in 0..count {
        let index = (start + offset) % count;
        if normalized[index].starts_with(&last_character) {
            return Some(index);
        }
    }
    None
}

/// 指针拖动启动阈值（dp）的默认值：按下后移动超过该距离才进入拖拽（SplitPane/滚动条等）。
pub const DRAG_THRESHOLD_DEFAULT: f64 = 4.0;

/// 指针模型的选项（拖拽阈值；纯值，不含样式 token）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PointerOptions {
    pub(super) drag_threshold: f64,
}

impl Default for PointerOptions {
    fn default() -> Self {
        Self {
            drag_threshold: DRAG_THRESHOLD_DEFAULT,
        }
    }
}

impl PointerOptions {
    /// 默认选项（阈值为 [`DRAG_THRESHOLD_DEFAULT`]）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 设置拖动阈值（dp）；非有限或负值按 0 处理。
    #[must_use]
    pub fn drag_threshold(mut self, dp: f64) -> Self {
        self.drag_threshold = if dp.is_finite() { dp.max(0.0) } else { 0.0 };
        self
    }

    /// 当前拖动阈值（dp）。
    #[must_use]
    pub fn drag_threshold_dp(&self) -> f64 {
        self.drag_threshold
    }
}

/// 指针按键（平台无关；适配层把左/右/中键归一化到这里）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PointerButton {
    /// 主键（Windows 左键）。
    Primary,
    /// 次键（Windows 右键）。
    Secondary,
    /// 中键。
    Middle,
}

/// 指针样式角色（闭集结果，由悬停/拖拽状态导出；不是唯一可交互信号）。
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum PointerStyle {
    /// 非交互区域（无命中）。
    #[default]
    Default,
    /// 可点击（按钮、链接、开关等 `activation` 目标）。
    Clickable,
    /// 文本输入（文本字段/区域）。
    TextInput,
    /// 拖动（拖拽事务进行中：SplitPane 分隔条、滚动条 thumb）。
    Drag,
    /// 禁用控件（不接收指针、不可命中）。
    Disabled,
}

/// 一次命中的解析结果：运行时用最终布局矩形与有效裁剪（[`LaidOutBox::hit_test`](crate::box_model::LaidOutBox::hit_test)）
/// 找到最深命中节点后，把它的运行时身份与属性填入这里；本模型不再另算命中盒。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointerHit {
    /// 命中目标的稳定身份。
    pub target: PointerTargetId,
    /// 目标是否接受指针（启用且可交互）；禁用/只读装饰目标为 false（模型按未命中处理）。
    pub accepts_pointer: bool,
    /// 按下是否请求焦点（指针点击可聚焦目标）。
    pub focusable: bool,
    /// 指针样式角色。
    pub style: PointerStyle,
    /// 是否为拖拽型目标（超过阈值产生 DragStart/DragMove/DragEnd；为 false 时只做按压事务）。
    pub draggable: bool,
    /// 是否在目标内释放时激活（按钮/选项/开关等）；false 表示按下不产生激活（如文本选择、拖拽条）。
    pub activation: bool,
}

impl PointerHit {
    /// 可交互可激活目标的默认命中（`accepts_pointer=true`、`focusable=true`、`Clickable`、非拖拽、释放时激活）。
    #[must_use]
    pub fn new(target: impl Into<PointerTargetId>) -> Self {
        Self {
            target: target.into(),
            accepts_pointer: true,
            focusable: true,
            style: PointerStyle::Clickable,
            draggable: false,
            activation: true,
        }
    }

    /// 禁用/不接收指针的命中（模型按未命中处理，用于显式表达命中测试排除 disabled 目标）。
    #[must_use]
    pub fn disabled(target: impl Into<PointerTargetId>) -> Self {
        Self {
            target: target.into(),
            accepts_pointer: false,
            focusable: false,
            style: PointerStyle::Disabled,
            draggable: false,
            activation: false,
        }
    }
}

/// 指针输入事件（平台无关；位置是窗口 dp 坐标，命中已由运行时解析）。
#[derive(Clone, Debug, PartialEq)]
pub enum PointerEvent {
    /// 指针移动。
    Move {
        /// 窗口坐标（dp）。
        position: Point,
        /// 当前有效命中（未命中/不可交互为 None）。
        hit: Option<PointerHit>,
    },
    /// 按键按下。
    Down {
        /// 窗口坐标（dp）。
        position: Point,
        /// 按下的按键。
        button: PointerButton,
        /// 当前有效命中。
        hit: Option<PointerHit>,
    },
    /// 按键释放。
    Up {
        /// 窗口坐标（dp）。
        position: Point,
        /// 释放的按键。
        button: PointerButton,
        /// 当前有效命中。
        hit: Option<PointerHit>,
    },
    /// 指针离开窗口（清 hover；已取得的捕获与拖拽事务保留，仍把 move/up 送给原目标）。
    Leave,
    /// 窗口失焦（清 hover 并取消当前事务：释放捕获、不补发激活）。
    WindowBlur,
    /// 系统取消当前交互事务（释放捕获、不补发激活）。
    Cancel,
    /// 指针捕获丢失（按取消处理，不补发激活）。
    CaptureLost,
}

/// 指针捕获记录：一次按下事务的原目标与按键（release/cancel/丢失时释放）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PointerCapture {
    /// 捕获目标。
    pub target: PointerTargetId,
    /// 发起事务的按键。
    pub button: PointerButton,
}

/// 进行中的拖拽会话（超过阈值后开始；位置为窗口 dp 坐标）。
#[derive(Clone, Debug, PartialEq)]
pub struct DragState {
    /// 拖拽目标。
    pub target: PointerTargetId,
    /// 发起事务的按键。
    pub button: PointerButton,
    /// 按下/拖拽起点。
    pub origin: Point,
    /// 最新指针位置。
    pub position: Point,
}

/// 指针状态机的输出事件（运行时映射到状态层/焦点/消息；不直接调用回调）。
#[derive(Clone, Debug, PartialEq)]
pub enum PointerEventOut {
    /// 指针进入交互目标。
    HoverEnter {
        /// 新 hover 目标。
        target: PointerTargetId,
    },
    /// 指针离开交互目标（同时清除该目标的 pressed 视觉）。
    HoverLeave {
        /// 离开的 hover 目标。
        target: PointerTargetId,
    },
    /// 在交互目标上按下（或在捕获中重新进入原目标）：pressed 开始。
    Press {
        /// 目标。
        target: PointerTargetId,
        /// 按键。
        button: PointerButton,
    },
    /// 释放按键并结束按压视觉（是否激活由 Activate 事件另行表达）。
    Release {
        /// 目标。
        target: PointerTargetId,
        /// 按键。
        button: PointerButton,
    },
    /// 事务被取消/捕获丢失（清 pressed 视觉，不产生激活）。
    CancelInteraction {
        /// 目标。
        target: PointerTargetId,
        /// 按键。
        button: PointerButton,
    },
    /// 在目标内释放且未开始拖拽：激活目标。
    Activate {
        /// 目标。
        target: PointerTargetId,
        /// 按键。
        button: PointerButton,
    },
    /// 按下可聚焦目标：请求把焦点移到这里（运行时以 [`FocusCause::Pointer`] 调 [`FocusModel::focus`]）。
    FocusRequest {
        /// 目标。
        target: PointerTargetId,
    },
    /// 按下后取得指针捕获（同一交互事务）。
    CaptureAcquired {
        /// 捕获目标。
        target: PointerTargetId,
        /// 按键。
        button: PointerButton,
    },
    /// 捕获已释放（release/cancel/丢失/禁用卸载）。
    CaptureReleased {
        /// 原捕获目标。
        target: PointerTargetId,
        /// 按键。
        button: PointerButton,
    },
    /// 拖拽超过阈值开始。
    DragStart {
        /// 拖拽目标。
        target: PointerTargetId,
        /// 起点。
        origin: Point,
        /// 当前位置。
        position: Point,
    },
    /// 拖拽进行中的移动。
    DragMove {
        /// 拖拽目标。
        target: PointerTargetId,
        /// 起点。
        origin: Point,
        /// 当前位置。
        position: Point,
        /// 相对起点的位移。
        delta: Point,
    },
    /// 拖拽结束（release 为 cancelled=false；cancel/丢失/禁用卸载为 true）。
    DragEnd {
        /// 拖拽目标。
        target: PointerTargetId,
        /// 起点。
        origin: Point,
        /// 结束位置。
        position: Point,
        /// 是否被取消（取消不补发激活）。
        cancelled: bool,
    },
    /// 指针样式变化。
    StyleChanged(PointerStyle),
}

/// 一次指针处理的结果：输出事件与处理后指针样式。
#[derive(Clone, Debug, PartialEq)]
pub struct PointerOutcome {
    /// 按发生顺序排列的输出事件。
    pub events: Vec<PointerEventOut>,
    /// 处理后的指针样式。
    pub pointer_style: PointerStyle,
}

/// 指针状态机：hover、pressed、指针捕获、拖拽与指针样式；纯逻辑、无 GPUI、不直接调用消息回调。
#[derive(Clone, Debug)]
pub struct PointerModel {
    pub(super) options: PointerOptions,
    pub(super) hover: Option<PointerHit>,
    pub(super) transaction: Option<PointerTransaction>,
    pub(super) capture: Option<PointerCapture>,
    pub(super) drag: Option<DragState>,
    pub(super) style: PointerStyle,
    pub(super) last_position: Option<Point>,
}

impl Default for PointerModel {
    fn default() -> Self {
        Self {
            options: PointerOptions::default(),
            hover: None,
            transaction: None,
            capture: None,
            drag: None,
            style: PointerStyle::Default,
            last_position: None,
        }
    }
}

impl PointerModel {
    /// 新建指针模型（默认选项）。
    #[must_use]
    pub fn new() -> Self {
        Self::default()
    }

    /// 使用指定选项新建指针模型。
    #[must_use]
    pub fn with_options(options: PointerOptions) -> Self {
        Self {
            options,
            ..Self::default()
        }
    }

    /// 当前选项。
    #[must_use]
    pub fn options(&self) -> PointerOptions {
        self.options
    }

    /// 当前 hover 目标（仅在有效命中上）。
    #[must_use]
    pub fn hovered(&self) -> Option<&PointerTargetId> {
        self.hover.as_ref().map(|hit| &hit.target)
    }

    /// 当前 pressed 视觉目标：捕获目标且指针仍在其命中区内（与 hover 独立；拖出后为 None）。
    #[must_use]
    pub fn pressed(&self) -> Option<&PointerTargetId> {
        let capture = self.capture.as_ref()?;
        let hover_target = self.hover.as_ref().map(|hit| &hit.target)?;
        if hover_target == &capture.target {
            Some(&capture.target)
        } else {
            None
        }
    }

    /// 当前指针捕获（按下事务期间存在）。
    #[must_use]
    pub fn captured(&self) -> Option<&PointerCapture> {
        self.capture.as_ref()
    }

    /// 当前进行中的拖拽会话（超过阈值后才存在）。
    #[must_use]
    pub fn dragging(&self) -> Option<&DragState> {
        self.drag.as_ref()
    }

    /// 当前指针样式角色。
    #[must_use]
    pub fn pointer_style(&self) -> PointerStyle {
        self.style
    }

    /// 最近一次指针位置（窗口 dp 坐标；捕获事务越过窗口后仍会更新）。
    #[must_use]
    pub fn last_position(&self) -> Option<Point> {
        self.last_position
    }

    /// 处理一次指针事件并返回输出事件与样式。
    pub fn handle(&mut self, event: PointerEvent) -> PointerOutcome {
        let mut events = Vec::new();
        match event {
            PointerEvent::Move { position, hit } => {
                self.last_position = Some(position);
                self.update_hover(valid_hit(hit), &mut events);
                self.advance_capture(position, &mut events);
            }
            PointerEvent::Down {
                position,
                button,
                hit,
            } => {
                self.last_position = Some(position);
                self.update_hover(valid_hit(hit.clone()), &mut events);
                if self.capture.is_none() {
                    if let Some(valid) = valid_hit(hit) {
                        let target = valid.target.clone();
                        self.capture = Some(PointerCapture {
                            target: target.clone(),
                            button,
                        });
                        self.transaction = Some(PointerTransaction {
                            target: target.clone(),
                            button,
                            origin: position,
                            draggable: valid.draggable,
                            activation: valid.activation,
                        });
                        events.push(PointerEventOut::Press {
                            target: target.clone(),
                            button,
                        });
                        events.push(PointerEventOut::CaptureAcquired {
                            target: target.clone(),
                            button,
                        });
                        if valid.focusable {
                            events.push(PointerEventOut::FocusRequest { target });
                        }
                    }
                }
            }
            PointerEvent::Up {
                position,
                button,
                hit,
            } => {
                self.last_position = Some(position);
                self.update_hover(valid_hit(hit), &mut events);
                self.finish_release(position, button, &mut events);
            }
            PointerEvent::Leave => {
                self.update_hover(None, &mut events);
            }
            PointerEvent::WindowBlur => {
                self.update_hover(None, &mut events);
                self.cancel_transaction(&mut events);
            }
            PointerEvent::Cancel | PointerEvent::CaptureLost => {
                self.cancel_transaction(&mut events);
            }
        }
        self.refresh_style(&mut events);
        PointerOutcome {
            events,
            pointer_style: self.style,
        }
    }

    /// 目标被禁用/卸载/移出命中树：清 hover 与相关按下/捕获/拖拽事务（不补发激活）。
    pub fn invalidate_target(&mut self, target: &PointerTargetId) -> PointerOutcome {
        let mut events = Vec::new();
        if self.hover.as_ref().is_some_and(|hit| &hit.target == target) {
            self.hover = None;
            events.push(PointerEventOut::HoverLeave {
                target: target.clone(),
            });
        }
        if self
            .capture
            .as_ref()
            .is_some_and(|capture| &capture.target == target)
        {
            self.cancel_transaction(&mut events);
        } else if self
            .transaction
            .as_ref()
            .is_some_and(|transaction| &transaction.target == target)
        {
            self.transaction = None;
        }
        self.refresh_style(&mut events);
        PointerOutcome {
            events,
            pointer_style: self.style,
        }
    }

    /// 更新 hover 目标；捕获期间指针重新进入原捕获目标时补发 Press 以恢复 pressed 视觉。
    pub(super) fn update_hover(
        &mut self,
        hit: Option<PointerHit>,
        events: &mut Vec<PointerEventOut>,
    ) {
        let new_target = hit.as_ref().map(|h| h.target.clone());
        let old_target = self.hover.as_ref().map(|h| h.target.clone());
        if old_target != new_target {
            if let Some(old) = &old_target {
                events.push(PointerEventOut::HoverLeave {
                    target: old.clone(),
                });
            }
            if let Some(new) = &new_target {
                events.push(PointerEventOut::HoverEnter {
                    target: new.clone(),
                });
                if let Some(capture) = &self.capture {
                    if &capture.target == new {
                        events.push(PointerEventOut::Press {
                            target: new.clone(),
                            button: capture.button,
                        });
                    }
                }
            }
        }
        self.hover = hit;
    }

    /// 捕获事务中的移动：超过阈值开始拖拽，拖拽中持续发 DragMove（离开控件/窗口仍送原目标）。
    pub(super) fn advance_capture(&mut self, position: Point, events: &mut Vec<PointerEventOut>) {
        if self.capture.is_none() {
            return;
        }
        let Some(transaction) = self.transaction.as_ref().cloned() else {
            return;
        };
        if let Some(drag) = &mut self.drag {
            drag.position = position;
            events.push(PointerEventOut::DragMove {
                target: drag.target.clone(),
                origin: drag.origin,
                position,
                delta: Point::new(position.x - drag.origin.x, position.y - drag.origin.y),
            });
            return;
        }
        if !transaction.draggable {
            return;
        }
        let dx = position.x - transaction.origin.x;
        let dy = position.y - transaction.origin.y;
        let distance = (dx * dx + dy * dy).sqrt();
        if distance >= self.options.drag_threshold {
            let drag = DragState {
                target: transaction.target.clone(),
                button: transaction.button,
                origin: transaction.origin,
                position,
            };
            events.push(PointerEventOut::DragStart {
                target: drag.target.clone(),
                origin: drag.origin,
                position,
            });
            self.drag = Some(drag);
        }
    }

    /// 释放按键：仅与捕获按键一致时结束事务；目标内释放且未开始拖拽才激活，目标外释放取消。
    pub(super) fn finish_release(
        &mut self,
        position: Point,
        button: PointerButton,
        events: &mut Vec<PointerEventOut>,
    ) {
        let Some(capture) = self.capture.clone() else {
            return;
        };
        if capture.button != button {
            return;
        }
        let Some(transaction) = self.transaction.take() else {
            self.capture = None;
            self.drag = None;
            return;
        };
        let target = capture.target.clone();
        let hovered = self
            .hover
            .as_ref()
            .filter(|hit| hit.target == target)
            .cloned();
        events.push(PointerEventOut::Release {
            target: target.clone(),
            button,
        });
        if let Some(drag) = self.drag.take() {
            events.push(PointerEventOut::DragEnd {
                target: target.clone(),
                origin: drag.origin,
                position,
                cancelled: false,
            });
        } else if let Some(hit) = hovered {
            if hit.activation && hit.accepts_pointer && transaction.activation {
                events.push(PointerEventOut::Activate {
                    target: target.clone(),
                    button,
                });
            }
        }
        events.push(PointerEventOut::CaptureReleased { target, button });
        self.capture = None;
    }

    /// 取消/丢失/失焦/目标失效：释放捕获、结束拖拽（cancelled），不补发激活。
    pub(super) fn cancel_transaction(&mut self, events: &mut Vec<PointerEventOut>) {
        let Some(capture) = self.capture.take() else {
            self.transaction = None;
            self.drag = None;
            return;
        };
        let target = capture.target.clone();
        events.push(PointerEventOut::CancelInteraction {
            target: target.clone(),
            button: capture.button,
        });
        if let Some(drag) = self.drag.take() {
            events.push(PointerEventOut::DragEnd {
                target: target.clone(),
                origin: drag.origin,
                position: drag.position,
                cancelled: true,
            });
        }
        events.push(PointerEventOut::CaptureReleased {
            target,
            button: capture.button,
        });
        self.transaction = None;
    }

    /// 重算指针样式：拖拽中为 Drag，否则取 hover 命中的样式（无 hover 为 Default）。
    pub(super) fn refresh_style(&mut self, events: &mut Vec<PointerEventOut>) {
        let next = if self.drag.is_some() {
            PointerStyle::Drag
        } else {
            self.hover
                .as_ref()
                .map_or(PointerStyle::Default, |hit| hit.style)
        };
        if next != self.style {
            self.style = next;
            events.push(PointerEventOut::StyleChanged(next));
        }
    }
}
