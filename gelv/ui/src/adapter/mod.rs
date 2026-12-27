//! 私有 GPUI 0.3.0 适配层。
//!
//! 这是整个 `gelv-ui` crate 里**唯一**允许出现 `gpui` / `gpui_platform` 类型与函数的地方。
//! 公共模块（`box_model`、`theme`、`metrics`、`geometry`、`time`、`tokens`、`host`）与
//! 条件公开的 `testing` 都只通过这里的 crate 私有函数间接使用底座；API 封口守卫会检查公共代码
//! 里不出现底座标识符。
//!
//! 模块分工：
//! - [`app`]：宿主窗口入口、根视图 `UiRoot`、逐帧布局与渲染、读回截图；
//! - [`fonts`]：从仓库 `assets/fonts/` 注册 13 个打包字体（开窗前完成）；
//! - [`icon`]：图标矢量绘制（GPUI `PathBuilder`/`paint_path` 按物理像素吸附重画，不预栅格化、不缓存纹理）
//!   与仅 `test-support` 的真实窗口图标渲染探针；
//! - [`paint`]：把排布后的 Box 子树画成 GPUI 元素（绝对定位、物理像素吸附、边框圆角、矩形裁剪）；
//! - [`text`]：按显式 font family / weight / 字号对 run 塑形、测量（宽/高/首行基线）并生成可绘制字形运行；
//!   提供打包字体族/覆盖查询的私有入口（不做字体选择、回退路由或断行——那是排版层的职责）；
//! - [`image`]：每窗口图像阶段（ImageRuntime + 挂载对账 + 纹理缓存）、RGBA→BGRA 纹理上传、
//!   fit_image 内容矩形与圆角/祖先裁剪绘制、Loading/Error 占位表面；
//! - [`image_test_support`]（仅 `test-support` 特性）：真实窗口图像绘制脚本（装配/等待/闸门/截图读回）；
//! - [`test_support`]（仅 `test-support` 特性）：真实窗口测试会话、帧等待、输入事件派发与持续刷新驱动；
//! - [`view_session`]（仅 `test-support` 特性）：ViewSession 的独立 UI 线程驱动（多次脚本/时钟/捕获复用真实窗口）。

pub(crate) mod a11y;
pub(crate) mod app;
pub(crate) mod fonts;
pub(crate) mod image;
#[cfg(feature = "test-support")]
pub(crate) mod image_test_support;
// 图标矢量绘制（GPUI PathBuilder/paint_path）与真实窗口探针；运行时/M5 Icon 节点接线后消费。
pub(crate) mod icon;
#[allow(dead_code)] // A 阶段先落地浮层绘制模块；批次 2 合入后由 view/runtime 挂接消费并移除此豁免。
pub(crate) mod overlays;
pub(crate) mod paint;
pub(crate) mod scroll;
#[cfg(feature = "test-support")]
pub(crate) mod test_support;
pub(crate) mod text;
pub(crate) mod text_input;
pub(crate) mod view;
#[cfg(feature = "test-support")]
pub(crate) mod view_session;
