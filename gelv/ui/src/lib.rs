//! 理与念格律 UI 基座的公共原语入口（`gelv-ui`）。
//!
//! `gelv-ui` 是 M4 所有原语的共同地基：内部有一个**私有**的 GPUI 0.3.0 适配层
//! （`adapter`、`contract` 模块不对外），公共 API 只暴露平台无关的类型、类型化 token 句柄、
//! 已预热主题与测试环境；任何 GPUI 类型、原始样式字段与绘制接口都不会出现在页面可导入的
//! 名字里（由 `tests/api_surface.rs` 的导出清单与 `tests/compile_fail.rs` 的 compile-fail 守卫）。
//!
//! # 公开模块
//!
//! - [`tokens`]：106 个标准语义角色的类型化 `Token<T>` 句柄；
//! - [`theme`]：已预热主题的封口包装 [`Theme`]（显式传入，没有全局主题）；
//! - [`metrics`]：单一有效缩放 [`UiScale`]（系统 DPI × 应用缩放）与 DPI/应用缩放变化后的数值重算 [`UiScale::recompute`]；
//! - [`geometry`]：平台无关的 dp 几何值（[`Point`](geometry::Point)、[`Size`](geometry::Size)、[`Rect`](geometry::Rect)）；
//! - [`time`]：可注入的 [`Clock`] 抽象、[`SystemClock`] 与测试用 [`ManualClock`]；
//! - [`motion`]：动效运行时 [`TransitionRuntime`]（时间只来自注入时钟、时长/缓动只来自主题 token、
//!   中断重定向、完成事件拉取、减少动态效果）与标准过渡目录 [`StandardTransition`]；
//! - [`icons`]：图标管线——闭集图标标识 [`Icon`]（14 个 v0 名字，稳定顺序）、尺寸档 [`IconSize`]（只映射 `size.icon.sm/md/lg` token）与只读几何表（[`icon_geometry`](icons::icon_geometry)、[`IconShape`](icons::IconShape)、画布/描边/内容区常量）；几何在构建期由 `assets/icons` 的 14 个受限 SVG 源生成并校验（越界/关键线/非法元素/名字与登记一致），运行时矢量重画、不解析 SVG、不读图标文件，绘制入口在 crate 私有 `adapter::icon`（GPUI 路径绘制；`Icon`/`IconButton` 组件与运行时 `IconGlyph` 节点已接入）；
//! - [`image`]：图像资源子系统——不透明 [`ImageSource`](image::ImageSource) 句柄、后台光栅解码与受限静态 SVG 栅格化、
//!   请求合并与取消、每窗口内存缓存、失败记录、[`ImageState`](image::ImageState) 与 [`fit_image`](image::fit_image) 拟合几何；
//! - [`box_model`]：公开绘制原语 [`Box`] 与测量/排布协议（背景、边框、圆角、矩形裁剪、Hug/Fill/Fixed、
//!   min/max、margin、裁剪与命中、基线、出流，以及 [`LeafMeasure`](box_model::LeafMeasure) 叶测量扩展点）；
//! - [`typography`]：平台无关的排版核心——字体目录与覆盖、字体选择与 emoji 呈现路由、断行/测量/省略算法与 [`Text`] 原语；
//! - [`element`]：页面元素树 [`Element`]（不透明拥有型元素、`validate`/`diagnostic`、`From<Box>`/`From<Text>` 与 crate 内可扩展节点协议）；
//! - [`scroll`]：滚动与虚拟化的平台无关纯模型、公开句柄 [`ScrollState`]（滚动链、锚定、滚动条几何/交互/显隐）、[`VirtualListState`]（稳定 key、可变高度、实现/回收、按 key/index 定位与集合语义）与滚动视口原语 [`ScrollArea`]（`Element<M>` 元素节点，`kind = "scroll"`）；布局/几何/输入/`on_scroll`/虚拟化运行协议在 crate 私有 `scroll_wiring`，运行时挂载、GPUI 事件接入与滚动条绘制已接入；
//! - [`layout`]：布局原语 [`HStack`]、[`VStack`]、[`Grid`]、[`Spacer`]、[`Adaptive`] 与 [`SplitPane`]，带表面样式的行/列容器 [`Frame`]（背景/边框/圆角/阴影/padding/裁剪/子元素，供 `gelv_components` 的 `Surface`/`Button`/`IconButton`/`Badge` 等组件组合；不产生语义节点），共享闭集/句柄 [`MainAxis`]、[`CrossAxis`]、[`SizeClass`]、[`GridTrack`]、[`SplitDirection`]、[`SplitRatio`]、[`SplitState`]；
//! - [`AccessibleName`]：非空可访问名称（空/仅空白在构造期拒绝；模块私有、从根重导出）；
//! - [`interaction`]：交互原语——[`InteractionState`]（组件内容闭包的只读状态快照）、[`Pressable`]（可激活原语：语义角色/名称/状态/语义关系、`on_press`/`on_press_with`、`focus_radius` token 与按状态求值的视觉闭包）与 [`FocusScope`]（roving 配置/模态陷阱/组语义）；以及任意 [`Element`] 上的语义附着（`semantic_id`/`semantic_scope`/关系/`semantic_live`，相对 [`SemanticId`]）；
//! - [`overlays`]：浮层、锚定与层级——关闭原因/位置闭集（[`DismissReason`]、[`OverlayPlacement`]）、定位数学（`place_overlay`）、窗口级浮层宿主（`OverlayHost`）、Tooltip 显示模型（`TooltipState`）与 Toast 宿主模型（`ToastHostState`/`ToastHostModel`），以及冻结的公开原语 [`Popup`]/[`Modal`]/[`Tooltip`]/[`ToastHost`]；
//! - [`semantics`]：平台无关的无障碍语义树模型（稳定节点 ID、闭集角色/状态/动作、关系、模态与 inert、动作分发与确定性快照）；
//! - [`text_input`]：文本输入——纯逻辑编辑内核 [`TextInputModel`](text_input::TextInputModel)（grapheme 边界、选区、编辑命令、撤销重做、事务与输入法组字会话）、父层共享句柄 [`TextInputState`] 与输入原语 [`TextInput`]；键盘/IME/指针/选区/光标/滚入/textbox 语义的纯接线在 crate 私有 `text_input_wiring`（GPUI 键盘/IME/剪贴板事件、光标/选区/preedit 绘制与运行时命令分发已由运行时/适配层接线）；
//! - [`focus`]：平台无关的焦点/键盘/指针模型——窗口级焦点顺序与 roving/模态陷阱/归还回退、按键分发优先级与快捷键、指针捕获与拖拽状态机；
//! - [`runtime`]：视图宿主 [`ViewHost`] 与可克隆消息句柄 [`MessageSender`]（消息队列/批处理/帧步进、元素树根视图与真实输入事件归一化；挂载 Box/Text/Image 根、布局/交互/滚动/虚拟列表/浮层与文本输入等节点，未知类别以可读 `UiError` 结束）；
//! - `testing`（仅 `test-support` 特性；条件公开模块，故不作 intra-doc 链接）：真实窗口截图与几何读取、统一输入脚本、驻留测量；
//! - [`Host`]：宿主入口，把显式主题与场景放进真实窗口运行。
//!
//! 颜色值（带 alpha 的 sRGB）、sRGB 编码值上的 source-over 合成与 WCAG 相对亮度/对比度辅助封在
//! crate 私有的 `color` 模块里。页面与公共样式面仍然只接收 `Token<Color>`，不导出裸颜色或混合结果；
//! `Box` 的背景与边框在渲染上下文里经 `ThemeSnapshot` 解析成该值类型后交给适配层，半透明颜色由
//! GPUI 的 D3D11 路径在 sRGB 编码值上混合（像素探针见 `tests/color_blending.rs`）。
//! 抬升与阴影的解析同样封在 crate 私有的 `elevation` 模块里：页面只能经
//! [`Box::elevation`](box_model::Box::elevation) 选语义等级 token，不导出裸阴影、模糊或偏移；
//! 适配层把解析出的多层外阴影按逻辑单位交给 GPUI 的 `BoxShadow`（`blur_radius` 即高斯 σ）。
//!
//! 交互状态机与状态层着色封在 crate 私有的 `state` 模块里：`InteractionState` 把输入事件（悬停进入/离开、
//! 按下/松开、焦点/失焦、属性变化、窗口失焦、卸载）映射到 hover / pressed / selected / focus-visible /
//! disabled / loading / invalid 七个状态并立即成立；`StateLayer` 用 `motion` 的 `StandardTransition`
//! （Hover / Pressed / Selected / Disabled / FocusRing）把五个状态权重过渡到绘制值；`paint_state` 经 `color`
//! 的 sRGB source-over 合成可绘制颜色（中性表面用 `color.state.*` 共享状态层，强调/危险表面用各自语义组的
//! hover/pressed 角色，disabled 在中性表面用 `color.state.disabled`、在强调/危险表面用 `color.bg.disabled`，
//! 前景用 `color.text.disabled`，不做整控件乘 opacity）。
//! 页面不直接持有状态机或裸颜色；本模块不做 GPUI 绘制、焦点遍历或指针命中，事件来源与组件消费由运行时/适配层接线。公开的 [`interaction::InteractionState`] 是给组件内容闭包的只读状态快照（由 crate 私有
//! 状态机状态与父层属性换算），与这里的 crate 私有状态机同名但不同层。
//!
//! # 最小示例
//!
//! ```no_run
//! use std::sync::Arc;
//!
//! use gelv_theme::{ThemeBundle, ThemeProfile};
//! use gelv_token::{CssAdapter, KvAdapter};
//! use gelv_ui::{Box, Host, SizeRule, Theme, tokens};
//!
//! # fn main() -> Result<(), std::boxed::Box<dyn std::error::Error>> {
//! let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
//! let bundle = ThemeBundle::from_theme_dir("themes", &adapter);
//! let theme = Theme::prepare(&bundle, ThemeProfile::Light)?;
//! let scene = Box::new()
//!     .background(tokens::BG_CANVAS)
//!     .child(
//!         Box::new()
//!             .offset(tokens::SPACE_6, tokens::SPACE_6)
//!             .width(SizeRule::fixed(tokens::SPACE_10))
//!             .height(SizeRule::fixed(tokens::SPACE_10))
//!             .background(tokens::BG_SURFACE)
//!             .border(tokens::BORDER_DEFAULT, tokens::BORDER_1)
//!             .radius(tokens::RADIUS_5),
//!     );
//! Host::new(theme, scene).with_app_scale(1.0).run()?;
//! # Ok(())
//! # }
//! ```

#![warn(missing_docs)]
// 文档大量中英混排专有名词（GPUI、UiScale、字体族名、token key 等），中文语境下逐处加反引号
// 只会把可读说明变成标记噪音；文档质量由 README 与测试守卫保证。
#![allow(clippy::doc_markdown)]
// 布局与几何在 dp（f64）、窗口逻辑像素（f32）与设备像素（i32）之间换算；每处转换都伴随
// 显式 round/clamp，f64→f32/i32 的精度损失是有意且可测试的（见 contract::RenderContext）。
#![allow(
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss
)]

mod accessible_name;
mod adapter;
mod color;
mod contract;
mod elevation;
mod error;
mod host;
pub mod icons;
mod overlays_wiring;
mod runtime_scroll;
mod runtime_semantics;
mod scroll_wiring;
mod semantics_runtime;
mod state;
mod svg;
mod text_input_runtime;
mod text_input_wiring;
mod virtual_list;

pub mod box_model;
pub mod element;
pub mod focus;
pub mod geometry;
pub mod image;
pub mod interaction;
pub mod layout;
pub mod metrics;
pub mod motion;
pub mod overlays;
pub mod runtime;
pub mod scroll;
pub mod semantics;
#[cfg(feature = "test-support")]
pub mod testing;
pub mod text_input;
pub mod theme;
pub mod time;
pub mod tokens;
pub mod typography;

pub use accessible_name::AccessibleName;
pub use box_model::{Box, SizeRule};
pub use element::Element;
pub use error::UiError;
pub use focus::{RovingActivation, RovingAxis, RovingFocus};
pub use host::Host;
pub use icons::{Icon, IconSize};
pub use interaction::{FocusScope, InteractionState, Pressable};
pub use layout::{Adaptive, CrossAxis, Frame, Grid, GridTrack, HStack, MainAxis};
pub use layout::{SizeClass, Spacer, SplitDirection, SplitPane, SplitRatio, SplitState, VStack};
pub use metrics::UiScale;
pub use motion::Activity;
pub use motion::{CompletedTransition, DurationRole, EasingCurve, EasingRole, Interpolate};
pub use motion::{ReducedMotion, StandardTransition, Track, TransitionRuntime};
pub use motion::{TransitionStatus, TransitionTiming, TransitionTokens, TransitionView};
pub use overlays::{DismissReason, Modal, OverlayAlign, OverlayPlacement, OverlaySide};
pub use overlays::{Popup, ToastEndReason, ToastHost, ToastHostState};
pub use overlays::{ToastId, ToastSpec, ToastTone, Tooltip};
pub use runtime::{MessageSender, ViewHost};
pub use scroll::ScrollArea;
pub use scroll::{ScrollAlign, ScrollAxis, ScrollBarVisibility, ScrollState};
pub use scroll::{VirtualItemHeight, VirtualListState};
pub use semantics::SemanticId;
pub use text_input::{TextInput, TextInputState};
pub use theme::Theme;
pub use time::{Clock, ManualClock, SystemClock};
pub use typography::{Text, TextAlign, TextOverflow, TextRole, TextTone, TextWrap};
pub use virtual_list::VirtualList;
