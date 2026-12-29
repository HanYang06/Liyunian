//! M5 批 1/批 2/批 3/批 4/批 4b 纯 CPU 样例：只用公开组件名字构造 `Element<M>` 并 `validate()`；覆盖展示与操作组件
//! （Text 重导出、Icon/IconName、Surface、Divider、Badge、Button、IconButton、ControlSize、IconSize）、
//! 批 2 输入组件（TextField/TextArea/Checkbox/Switch/RadioGroup 与字段框架）、批 3 组织与集合组件
//! （ListRow、Tabs/TabItem、ScrollArea/ScrollState/ScrollAxis/ScrollBarVisibility/ScrollAlign、
//! VirtualListState/VirtualItemHeight 重导出、SplitPane/SplitDirection/SplitRatio/SplitState 重导出）、
//! 批 4 浮层与反馈组件（Tooltip/Popover/Menu/MenuItem/MenuEntry/Dialog/DialogSize/Toast/ToastHost/
//! Spinner/Progress，含契约样例三删除确认框）、批 4b 输入组件 Select/SelectOption（契约样例五的设置页摘要频率形状）
//! 与错误表的作者错误。不启动 GPUI 应用、不开窗口。
#![allow(clippy::doc_markdown, clippy::too_many_lines)]

use std::panic::{AssertUnwindSafe, catch_unwind};

use gelv_components::box_model::FillWeight;
use gelv_components::{
    AccessibleName, Badge, Box, Button, Checkbox, ControlSize, CrossAxis, Dialog, DialogSize,
    DismissReason, Divider, Element, HStack, Icon, IconButton, IconName, IconSize, Image, ImageFit,
    ImageSource, ListRow, MainAxis, Menu, MenuEntry, MenuItem, OverlayAlign, OverlayPlacement,
    OverlaySide, Popover, Progress, RadioGroup, RadioGroupDirection, RadioOption, ScrollAlign,
    ScrollArea, ScrollAxis, ScrollBarVisibility, ScrollState, Select, SelectOption, SizeRule,
    Spinner, SplitDirection, SplitPane, SplitRatio, SplitState, StatusTone, Surface, Switch,
    TabItem, Tabs, Text, TextArea, TextAreaHeight, TextField, TextInputState, TextTone, Toast,
    ToastEndReason, ToastHost, ToastHostState, ToastId, Tooltip, VStack, VirtualItemHeight,
    VirtualList, VirtualListState, tokens,
};
use gelv_ui::icons::IconGlyph;
use gelv_ui::{Icon as ClosedIcon, tokens as raw_tokens};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Msg {
    Compose,
    Send,
    CloseNotice,
}

/// 测试来源：纯 CPU 只校验形状，不解码（字节内容无关；行为像素由真实窗口测试用 `from_decoded`）。
fn sample_source(id: &str) -> ImageSource {
    ImageSource::from_bytes(id, 1, vec![0u8; 8]).expect("合法来源 id")
}

/// 批 1 组件组合视图：Surface + 布局 + Text/Icon/Divider/Badge + Button/IconButton + Image（邮件收件人
/// 头像与附件缩略图式用法；信息性头像带 alt、附件缩略图装饰性）。
#[path = "component_api_samples/batch1.rs"]
mod batch1;
#[path = "component_api_samples/batch2.rs"]
mod batch2;
#[path = "component_api_samples/batch3.rs"]
mod batch3;
#[path = "component_api_samples/batch4.rs"]
mod batch4;
#[path = "component_api_samples/batch4b.rs"]
mod batch4b;
#[path = "component_api_samples/samples.rs"]
mod samples;
