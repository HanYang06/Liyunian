//! 格律组件陈列室（`gelv-gallery`，M5 验收设施）：组件矩阵、四主题 × 四缩放场景、token 浏览与
//! 键盘操作说明；由 `ViewHost`/`ViewSession` 的真实窗口运行与捕获。
//!
//! 设计依据：[engineering-foundation.md](../../../docs/design/liyunian-gelv/engineering-foundation.md)
//! §2（陈列室）、§3（确定性测试环境）、§4（测试层次）、§6（API 封口）、§7（组件完成定义）；
//! [component-runtime.md](../../../docs/design/liyunian-gelv/component-runtime.md) §5/§6.7（陈列室运行在
//! `ViewHost` 上；主题是宿主创建时注入的已预热快照，四主题矩阵用分场会话）。
//!
//! 结构：
//! - [`catalog`]：展示用 token 清单（42 个颜色角色）；
//! - [`scene`]：`SectionId`（11 个分节）、`GalleryScale`（100/125/150/200）、`GalleryScene` 与 4×4
//!   场景矩阵（`scene_matrix`）、Light@100% 分节场景（`section_scenes`）；
//! - [`state`]：`AppState`/`Msg`/`update`（分节导航与交互演示状态、最近事件日志、度量刻度文本）；
//! - [`view`]：根视图（页头 + `Tabs` 分节导航 + `ScrollArea` 内容面板）；
//! - `pages`（私有）：概览/颜色/排版/操作/展示/输入/集合/媒体/反馈/指南/待补页面，只用 `gelv_components`
//!   根导出与 `gelv_ui` 公开原语构造 `Element<Msg>`；
//! - [`theme_loader`]：从仓库 `themes/` 准备真实主题（四 profile）；
//! - [`cli`]：应用入口参数与场景清单文本；`src/bin/gelv-gallery.rs` 是独立的开发期可执行入口
//!   （不接入 `Liyunian` 产品包，发布构建不包含画廊入口）。
//!
//! 验收设施（`tests/`）：`support/gallery_harness.rs` 提供基线比较/更新（`GELV_UPDATE_GALLERY_BASELINES=1`）
//! 与失败产物（`target/gelv-gallery-failures/<case>/`）；`tests/matrix_<profile>_<scale>.rs` 覆盖 16 个
//! 矩阵 cell（概览页的截图/几何/语义快照）；`tests/sections_light_100.rs` 覆盖全部分节；
//! `tests/keyboard_light_100.rs` 覆盖真实窗口键盘/指针脚本；`tests/contrast.rs` 与
//! `tests/gallery_structure.rs` 为纯 CPU 检查。基线与用例说明见 `gelv/gallery/README.md` 与
//! `docs/notes/2026-12-27/2026-12-27-gallery.md`。

#![warn(missing_docs)]
#![allow(
    clippy::assigning_clones,
    clippy::cast_possible_truncation,
    clippy::cast_precision_loss,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::items_after_statements,
    clippy::needless_pass_by_value,
    clippy::redundant_closure_for_method_calls,
    clippy::similar_names,
    clippy::struct_excessive_bools,
    clippy::too_many_lines,
    clippy::uninlined_format_args,
    clippy::unnecessary_wraps
)]

pub mod catalog;
pub mod cli;
mod pages;
pub mod scene;
pub mod state;
pub mod theme_loader;
pub mod view;

pub use state::{AppState, Msg, apply_message, initial_state, update};
pub use view::view;
