//! 格律 M6 集成样例 crate（`gelv-samples`）。
//!
//! 五个薄样例按 engineering-foundation.md §4.5 验证原语组合与公开 API 是否成立：
//! 邮箱式多栏 + 虚拟列表、工作区三栏与面板、设置/表单页、删除确认模态流、大文本与中文编辑场景。
//! 样例只组合 `gelv_components` / `gelv_ui` 的公开 API，不新增节点、不碰 GPUI 类型、
//! 不引入业务存储或网络；每个样例一个模块（`samples::<name>`）加对应的真实窗口测试。

/// 五个集成样例（各自一个模块文件；由对应 lane 按队列任务各自添加并注册）。
pub mod samples {
}
