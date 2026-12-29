//! 浮层关闭原因、方向/对齐/位置闭集与定位数学（[`place_overlay`]）。

use std::fmt;

use crate::geometry::{Rect, Size};
use crate::theme::Theme;
use crate::tokens;

/// 关闭浮层的原因（overlays.md `6.2；契约 `4 冻结全部六个变体，含 [`CloseButton`]）。
///
/// 组件在关闭回调中把原因交给上层，业务逻辑按原因决定提交/取消；页面匹配时保留 `_` 分支以容许以后扩展。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum DismissReason {
    /// 按下 Esc（当前焦点所在浮层或顶层模态）。
    Escape,
    /// 点击浮层内容之外（按策略；模态为点击遮罩）。
    OutsidePress,
    /// 再次点击锚点/触发者（切换关闭；模态下背景锚点不可达，按遮罩点击处理）。
    TriggerActivated,
    /// 锚点被卸载或隐藏（按策略，默认关闭）。
    AnchorLost,
    /// 组件自己的关闭按钮（Dialog 的关闭按钮、Toast 的「关闭通知」等）。
    CloseButton,
    /// 程序化关闭（父层状态变化、父浮层关闭连带子浮层、Tab 离开非模态浮层等）。
    Programmatic,
}

impl DismissReason {
    /// 全部六个关闭原因（顺序与设计文档一致）。
    pub const ALL: [Self; 6] = [
        Self::Escape,
        Self::OutsidePress,
        Self::TriggerActivated,
        Self::AnchorLost,
        Self::CloseButton,
        Self::Programmatic,
    ];

    /// 快照/测试/日志用的稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Escape => "escape",
            Self::OutsidePress => "outside-press",
            Self::TriggerActivated => "trigger-activated",
            Self::AnchorLost => "anchor-lost",
            Self::CloseButton => "close-button",
            Self::Programmatic => "programmatic",
        }
    }
}

impl fmt::Display for DismissReason {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// 浮层相对锚点的主边方向（非模态/模态浮层的首选位置，overlays.md `4）。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OverlaySide {
    /// 锚点上方（浮层底边贴着锚点顶边减间距）。
    Top,
    /// 锚点下方（浮层顶边贴着锚点底边加间距）。
    Bottom,
    /// 锚点左侧（浮层右边贴着锚点左边减间距）。
    Left,
    /// 锚点右侧（浮层左边贴着锚点右边加间距）。
    Right,
}

impl OverlaySide {
    /// 四个主边方向。
    pub const ALL: [Self; 4] = [Self::Top, Self::Bottom, Self::Left, Self::Right];

    /// 对侧方向（翻转候选）。
    #[must_use]
    pub const fn opposite(self) -> Self {
        match self {
            Self::Top => Self::Bottom,
            Self::Bottom => Self::Top,
            Self::Left => Self::Right,
            Self::Right => Self::Left,
        }
    }

    /// 稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Top => "top",
            Self::Bottom => "bottom",
            Self::Left => "left",
            Self::Right => "right",
        }
    }

    /// 该方向上是否沿水平轴放置（Top/Bottom 的交叉轴是水平轴）。
    #[must_use]
    pub const fn is_vertical(self) -> bool {
        matches!(self, Self::Top | Self::Bottom)
    }
}

impl fmt::Display for OverlaySide {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// 浮层沿交叉轴的对齐方式。
#[non_exhaustive]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum OverlayAlign {
    /// 与锚点起始边对齐（Top/Bottom 为左边，Left/Right 为上边）。
    Start,
    /// 与锚点中心对齐。
    Center,
    /// 与锚点结束边对齐（Top/Bottom 为右边，Left/Right 为下边）。
    End,
}

impl OverlayAlign {
    /// 三种交叉轴对齐。
    pub const ALL: [Self; 3] = [Self::Start, Self::Center, Self::End];

    /// 稳定字符串名。
    #[must_use]
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Center => "center",
            Self::End => "end",
        }
    }
}

impl fmt::Display for OverlayAlign {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(self.as_str())
    }
}

/// 浮层首选位置：主边 + 交叉轴对齐（字段私有，只能经 [`OverlayPlacement::new`] 构造）。
///
/// 默认（[`Default`]）为底部起始对齐（Bottom/Start），适合下拉菜单/选择列表的常见形态。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OverlayPlacement {
    /// 主边方向。
    side: OverlaySide,
    /// 交叉轴对齐。
    align: OverlayAlign,
}

impl OverlayPlacement {
    /// 用主边与交叉轴对齐构造首选位置。
    #[must_use]
    pub const fn new(side: OverlaySide, align: OverlayAlign) -> Self {
        Self { side, align }
    }

    /// 主边方向。
    #[must_use]
    pub const fn side(self) -> OverlaySide {
        self.side
    }

    /// 交叉轴对齐。
    #[must_use]
    pub const fn align(self) -> OverlayAlign {
        self.align
    }
}

impl Default for OverlayPlacement {
    fn default() -> Self {
        Self::new(OverlaySide::Bottom, OverlayAlign::Start)
    }
}

impl fmt::Display for OverlayPlacement {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{}/{}", self.side.as_str(), self.align.as_str())
    }
}

/// 视口四周的安全边距（dp；非负；[`Default`] 为全 0，表示调用方自行给出）。
///
/// 设计文档要求"视口四周留 token 定义的安全边距"：本模块把安全边距的角色固定为 `space.5`（16dp），
/// 锚点间距固定为 `space.2`（4dp）；[`OverlayInsets::from_theme`] 与 [`PositionRequest::with_theme`]
/// 从已预热主题快照读出这两个值。计算前任何非有限或负值都按 0 处理；边距之和超过视口尺寸时安全区退化为
/// 空（宽或高为 0），不会产生负尺寸。
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct OverlayInsets {
    /// 上边距（dp）。
    pub top: f64,
    /// 右边距（dp）。
    pub right: f64,
    /// 下边距（dp）。
    pub bottom: f64,
    /// 左边距（dp）。
    pub left: f64,
}

impl OverlayInsets {
    /// 四边分别给出边距（dp）。
    #[must_use]
    pub const fn new(top: f64, right: f64, bottom: f64, left: f64) -> Self {
        Self {
            top,
            right,
            bottom,
            left,
        }
    }

    /// 四边等宽边距（dp）。
    #[must_use]
    pub const fn all(inset: f64) -> Self {
        Self::new(inset, inset, inset, inset)
    }

    /// 从主题快照解析安全边距：四边都取 `space.5`（base.css 为 16dp）。
    #[must_use]
    pub fn from_theme(theme: &Theme) -> Self {
        Self::all(theme.snapshot().get(tokens::SPACE_5).dp())
    }

    /// 把非有限与负值归零后的安全边距（纯函数；不改自身）。
    #[must_use]
    pub fn sanitized(self) -> Self {
        Self::new(
            sanitize_non_negative(self.top),
            sanitize_non_negative(self.right),
            sanitize_non_negative(self.bottom),
            sanitize_non_negative(self.left),
        )
    }
}

/// 把非有限与负值归零：几何输入（尺寸、间距、边距）的统一净化规则。
fn sanitize_non_negative(value: f64) -> f64 {
    if value.is_finite() {
        value.max(0.0)
    } else {
        0.0
    }
}

/// 锚点矩形净化：坐标非有限按 0，宽高非有限或负按 0；锚点允许位于视口外（负坐标或超出边界）。
fn sanitize_anchor(rect: Rect) -> Rect {
    let x = if rect.origin.x.is_finite() {
        rect.origin.x
    } else {
        0.0
    };
    let y = if rect.origin.y.is_finite() {
        rect.origin.y
    } else {
        0.0
    };
    Rect::new(
        x,
        y,
        sanitize_non_negative(rect.size.width),
        sanitize_non_negative(rect.size.height),
    )
}

/// 定位请求：锚点最终矩形（窗口坐标 dp）、浮层测量尺寸、可用视口、安全边距、锚点间距与首选位置。
///
/// [`PositionRequest::new`] 给出零安全边距、零间距与默认位置（Bottom/Start）；生产调用用
/// [`PositionRequest::with_theme`] 或显式 [`PositionRequest::insets`]/[`PositionRequest::gap`] 设定。
/// 定位不读时钟、不修改任何浮层内部状态；锚点/视口/DPI 变化时重新调用即可。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionRequest {
    /// 锚点最终 border box 的窗口坐标矩形（与命中测试使用同一矩形）。
    pub anchor: Rect,
    /// 浮层自然测量尺寸（按可用视口测量，不受普通父容器裁剪限制）。
    pub overlay: Size,
    /// 可用视口尺寸（dp；不含系统安全区时由调用方把系统安全区并进 [`insets`](Self::insets)）。
    pub viewport: Size,
    /// 视口四周安全边距（dp）。
    pub insets: OverlayInsets,
    /// 浮层与锚点之间的间距（dp；非有限或负值按 0）。
    pub gap: f64,
    /// 首选位置（主边 + 交叉轴对齐）。
    pub placement: OverlayPlacement,
}

impl PositionRequest {
    /// 以锚点、浮层尺寸与视口创建请求（安全边距 0、间距 0、默认位置 Bottom/Start）。
    #[must_use]
    pub fn new(anchor: Rect, overlay: Size, viewport: Size) -> Self {
        Self {
            anchor,
            overlay,
            viewport,
            insets: OverlayInsets::default(),
            gap: 0.0,
            placement: OverlayPlacement::default(),
        }
    }

    /// 设置视口安全边距。
    #[must_use]
    pub const fn insets(mut self, insets: OverlayInsets) -> Self {
        self.insets = insets;
        self
    }

    /// 设置锚点间距（dp；计算时净化）。
    #[must_use]
    pub const fn gap(mut self, gap: f64) -> Self {
        self.gap = gap;
        self
    }

    /// 设置首选位置。
    #[must_use]
    pub const fn placement(mut self, placement: OverlayPlacement) -> Self {
        self.placement = placement;
        self
    }

    /// 用主题 token 设定安全边距（`space.5` = 16dp）与锚点间距（`space.2` = 4dp）。
    #[must_use]
    pub fn with_theme(mut self, theme: &Theme) -> Self {
        self.insets = OverlayInsets::from_theme(theme);
        self.gap = theme.snapshot().get(tokens::SPACE_2).dp();
        self
    }

    /// 以本请求计算定位（等价于 [`place_overlay`]）。
    #[must_use]
    pub fn place(&self) -> PositionResult {
        place_overlay(self)
    }
}

/// 定位结果：最终矩形与诊断信息（纯值）。
///
/// [`rect`](Self::rect) 已与安全区求交，绝不会画到安全区之外；[`max_size`](Self::max_size) 是安全区尺寸，
/// 运行时应在测量阶段把浮层自然尺寸限制到它（超出部分由内容内部滚动，交给 ScrollArea，不挤压变形）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PositionResult {
    /// 最终矩形（窗口坐标 dp，已与安全区求交；与安全区无交集时是位于安全区原点的零尺寸矩形）。
    pub rect: Rect,
    /// 实际采用的主边方向（翻转后为对侧）。
    pub side: OverlaySide,
    /// 采用的交叉轴对齐（始终是请求的对齐；平移只改位置不改对齐）。
    pub align: OverlayAlign,
    /// 是否使用了首选边的对侧（翻转）。
    pub flipped: bool,
    /// 是否沿交叉轴平移过（仅当平移确实改变了交叉轴坐标时为真）。
    pub shifted: bool,
    /// 安全区尺寸：浮层允许的最大宽高（dp）。
    pub max_size: Size,
    /// 所选候选与安全区的可见交叠面积（dp^2；用来比较"可见面积最大"）。
    pub visible_area: f64,
}

/// 判定"放得下"时容忍的浮点误差（dp）。
const FIT_EPSILON: f64 = 1e-9;

/// 视口安全区：视口缩进安全边距后的矩形；边距之和超过视口时安全区退化为空矩形。
fn safe_area(viewport: Size, insets: OverlayInsets) -> Rect {
    let width = sanitize_non_negative(viewport.width);
    let height = sanitize_non_negative(viewport.height);
    let left = sanitize_non_negative(insets.left).min(width);
    let right = sanitize_non_negative(insets.right).min(width - left);
    let top = sanitize_non_negative(insets.top).min(height);
    let bottom = sanitize_non_negative(insets.bottom).min(height - top);
    Rect::new(left, top, width - left - right, height - top - bottom)
}

/// 交叉轴对齐后的 x 坐标（Top/Bottom 的交叉轴是水平轴）。
fn cross_x(anchor: Rect, width: f64, align: OverlayAlign) -> f64 {
    match align {
        OverlayAlign::Start => anchor.origin.x,
        OverlayAlign::Center => anchor.origin.x + (anchor.size.width - width) / 2.0,
        OverlayAlign::End => anchor.right() - width,
    }
}

/// 交叉轴对齐后的 y 坐标（Left/Right 的交叉轴是垂直轴）。
fn cross_y(anchor: Rect, height: f64, align: OverlayAlign) -> f64 {
    match align {
        OverlayAlign::Start => anchor.origin.y,
        OverlayAlign::Center => anchor.origin.y + (anchor.size.height - height) / 2.0,
        OverlayAlign::End => anchor.bottom() - height,
    }
}

/// 把浮层放在锚点的某一侧并按交叉轴对齐（尚未检查视口/安全区）。
fn raw_candidate(
    anchor: Rect,
    overlay: Size,
    side: OverlaySide,
    align: OverlayAlign,
    gap: f64,
) -> Rect {
    let (x, y) = match side {
        OverlaySide::Top => (
            cross_x(anchor, overlay.width, align),
            anchor.origin.y - gap - overlay.height,
        ),
        OverlaySide::Bottom => (cross_x(anchor, overlay.width, align), anchor.bottom() + gap),
        OverlaySide::Left => (
            anchor.origin.x - gap - overlay.width,
            cross_y(anchor, overlay.height, align),
        ),
        OverlaySide::Right => (anchor.right() + gap, cross_y(anchor, overlay.height, align)),
    };
    Rect::new(x, y, overlay.width, overlay.height)
}

/// 沿交叉轴平移候选使其留在安全区内：浮层交叉轴尺寸大于安全区时贴住安全区起始边（不缩小尺寸，
/// 后续与安全区求交后由 [`PositionResult::max_size`] 交运行时限宽限高）。返回平移后的矩形与
/// "是否确实发生了平移"。
fn shift_cross_axis(rect: Rect, side: OverlaySide, safe: Rect) -> (Rect, bool) {
    match side {
        OverlaySide::Top | OverlaySide::Bottom => {
            let max_x = safe.right() - rect.size.width;
            let next_x = if max_x < safe.origin.x {
                safe.origin.x
            } else {
                rect.origin.x.clamp(safe.origin.x, max_x)
            };
            (
                Rect::new(next_x, rect.origin.y, rect.size.width, rect.size.height),
                (next_x - rect.origin.x).abs() > FIT_EPSILON,
            )
        }
        OverlaySide::Left | OverlaySide::Right => {
            let max_y = safe.bottom() - rect.size.height;
            let next_y = if max_y < safe.origin.y {
                safe.origin.y
            } else {
                rect.origin.y.clamp(safe.origin.y, max_y)
            };
            (
                Rect::new(rect.origin.x, next_y, rect.size.width, rect.size.height),
                (next_y - rect.origin.y).abs() > FIT_EPSILON,
            )
        }
    }
}

/// 候选是否完整落在安全区内（容忍 [`FIT_EPSILON`] 浮点误差）。
fn fits_safe(rect: Rect, safe: Rect) -> bool {
    rect.origin.x >= safe.origin.x - FIT_EPSILON
        && rect.origin.y >= safe.origin.y - FIT_EPSILON
        && rect.right() <= safe.right() + FIT_EPSILON
        && rect.bottom() <= safe.bottom() + FIT_EPSILON
}

/// 候选与安全区的可见交叠面积（无交集为 0）。
fn visible_area(rect: Rect, safe: Rect) -> f64 {
    match rect.intersect(&safe) {
        Some(intersection) => intersection.size.width * intersection.size.height,
        None => 0.0,
    }
}

/// 候选：矩形、主边、是否对侧、是否为平移变体。
#[derive(Clone, Copy)]
struct Candidate {
    /// 候选矩形（平移变体已做交叉轴平移）。
    rect: Rect,
    /// 对应主边。
    side: OverlaySide,
    /// 是否为对侧（翻转）。
    flipped: bool,
    /// 是否使用了平移变体。
    shifted_variant: bool,
    /// 平移是否确实改变了坐标。
    did_shift: bool,
}

/// 计算浮层的最终定位（overlays.md `4；纯函数）。
///
/// 候选顺序固定为：首选边与对齐（不平移）→ 对侧与对齐（不平移）→ 首选边交叉轴平移 → 对侧交叉轴平移。
/// 第一个完整落在安全区内的候选胜出；四个都放不下时取与安全区可见交叠面积最大的候选（并列时按候选顺序
/// 稳定取先者）。最终矩形再与安全区求交，绝不越出安全区；[`PositionResult::max_size`] 给出安全区尺寸，
/// 供运行时限宽限高并让内容内部滚动。
///
/// 输入净化：视口宽高、浮层宽高、间距、安全边距中非有限或负值按 0；锚点坐标非有限按 0、宽高非有限或负
/// 按 0；锚点允许位于视口外（外推后放不下会翻转/平移/取最大可见面积）。单位为 dp，与 DPI 无关，调用方
/// 负责把物理像素/窗口逻辑像素换算成 dp。
#[must_use]
pub fn place_overlay(request: &PositionRequest) -> PositionResult {
    let safe = safe_area(request.viewport, request.insets.sanitized());
    let anchor = sanitize_anchor(request.anchor);
    let overlay = Size::new(
        sanitize_non_negative(request.overlay.width),
        sanitize_non_negative(request.overlay.height),
    );
    let gap = sanitize_non_negative(request.gap);
    let primary_side = request.placement.side();
    let align = request.placement.align();
    let opposite_side = primary_side.opposite();

    let primary_raw = raw_candidate(anchor, overlay, primary_side, align, gap);
    let opposite_raw = raw_candidate(anchor, overlay, opposite_side, align, gap);
    let (primary_shifted, primary_did_shift) = shift_cross_axis(primary_raw, primary_side, safe);
    let (opposite_shifted, opposite_did_shift) =
        shift_cross_axis(opposite_raw, opposite_side, safe);
    let candidates = [
        Candidate {
            rect: primary_raw,
            side: primary_side,
            flipped: false,
            shifted_variant: false,
            did_shift: false,
        },
        Candidate {
            rect: opposite_raw,
            side: opposite_side,
            flipped: true,
            shifted_variant: false,
            did_shift: false,
        },
        Candidate {
            rect: primary_shifted,
            side: primary_side,
            flipped: false,
            shifted_variant: true,
            did_shift: primary_did_shift,
        },
        Candidate {
            rect: opposite_shifted,
            side: opposite_side,
            flipped: true,
            shifted_variant: true,
            did_shift: opposite_did_shift,
        },
    ];

    let mut chosen = candidates
        .iter()
        .copied()
        .find(|candidate| fits_safe(candidate.rect, safe));
    if chosen.is_none() {
        // 都不完整放得下：选可见面积最大的候选；面积并列时按候选顺序稳定取先者。
        let mut best = candidates[0];
        let mut best_area = visible_area(best.rect, safe);
        for candidate in &candidates[1..] {
            let area = visible_area(candidate.rect, safe);
            if area > best_area + FIT_EPSILON {
                best = *candidate;
                best_area = area;
            }
        }
        chosen = Some(best);
    }
    let chosen = chosen.unwrap_or(candidates[0]);
    let rect = if fits_safe(chosen.rect, safe) {
        // 放得下的候选完整位于安全区内；零尺寸候选也能保留自己的原点（intersect 会把零面积视为无交集）。
        chosen.rect
    } else {
        chosen
            .rect
            .intersect(&safe)
            .unwrap_or_else(|| Rect::new(safe.origin.x, safe.origin.y, 0.0, 0.0))
    };
    PositionResult {
        rect,
        side: chosen.side,
        align,
        flipped: chosen.flipped,
        shifted: chosen.shifted_variant && chosen.did_shift,
        max_size: safe.size,
        visible_area: visible_area(chosen.rect, safe),
    }
}
