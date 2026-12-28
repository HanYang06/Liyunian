//! 虚拟列表组件壳（`VirtualList<K, M>`；`docs/notes/2026-12-26/2026-12-26-component-api-contract.md` §5.3）。
//!
//! 页面可见的 `VirtualList<K, M>` 构造器（`new`/`item`/`state`/`item_height`/`selected_key`/`overscan`/`width`/`height`，`Into<Element<M>>`）、
//! 静态校验（缺 item/state 的精确诊断）、运行时惰性实现/回收、列表 roving 焦点与集合语义都由 `gelv_ui` 的
//! 虚拟列表原语（`gelv_ui::VirtualList`，节点协议与运行时 lowering 在 `gelv_ui` crate 私有）提供；本文件只做
//! 根重导出，与 `VirtualListState`/`VirtualItemHeight`/`ScrollArea`/`SplitPane` 同一先例：`gelv_components` 不定义
//! 第二套类型、不扩展节点种类。组件级文档（默认值、键盘/指针行为、已知缺口）见 `gelv/components/README.md`。

pub use gelv_ui::VirtualList;
