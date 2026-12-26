//! M3 擂台 GPUI 侧：真实 `gelv-token` + 真实 `themes/` 的模拟页面与测量。
//!
//! 这是一次性选型原型：`page` 是模拟页面，`app` 负责启动/截图/基准/UIA 模式，
//! `tokens_smoke` 做 token 系统冒烟，`bench` 放基准辅助。

pub mod app;
pub mod bench;
pub mod fonts_probe;
pub mod input;
pub mod page;
pub mod theme;
pub mod tokens;
pub mod tokens_smoke;
