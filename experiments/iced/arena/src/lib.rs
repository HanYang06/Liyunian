//! M3 擂台 iced 侧：真实 gelv-token / gelv-theme 与 iced 0.14 的模拟页面。
//!
//! 这是一次性选型原型，不是产品架构：页面（page）、模型（model）、主题换算（theme）、
//! token 句柄（tokens）、无头渲染与测量（harness / probes）都在 arena 下。

pub mod app;
pub mod harness;
pub mod model;
pub mod page;
pub mod probes;
pub mod theme;
pub mod tokens;
