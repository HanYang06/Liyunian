//! `component_api_samples` 的 `batch4b` 部分（原文件机械拆分，纯移动）。

#[allow(clippy::wildcard_imports)]
use super::*;

/// 批 4b 摘要频率枚举（Select 的示例值类型；V: Clone + PartialEq + 'static，不需要 Debug）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]

enum Digest {
    Immediately,
    Daily,
    Weekly,
}

/// 批 4b 消息：Select 值变化与打开请求（契约样例五的形状）。
#[derive(Clone, Debug, PartialEq, Eq)]
enum SelectMsg {
    DigestChanged(Digest),
    DigestOpenChanged(bool),
}

/// 契约样例五（Select 部分）：设置页摘要频率；value 与 open 都是父层属性。
fn batch4b_select_sample(open: bool, disabled: bool, digest: Option<Digest>) -> Element<SelectMsg> {
    Select::new(
        "摘要频率",
        digest,
        [
            SelectOption::new(Digest::Immediately, "立即发送"),
            SelectOption::new(Digest::Daily, "每日汇总"),
            SelectOption::new(Digest::Weekly, "每周汇总").disabled(true),
        ],
    )
    .placeholder("请选择摘要频率")
    .description("选择摘要的发送节奏")
    .required(true)
    .size(ControlSize::Md)
    .show_label(true)
    .open(open)
    .disabled(disabled)
    .on_change(SelectMsg::DigestChanged)
    .on_open_change(SelectMsg::DigestOpenChanged)
    .into()
}

#[test]
fn batch4b_select_samples_compile_and_validate() {
    let closed: Element<SelectMsg> = batch4b_select_sample(false, false, Some(Digest::Daily));
    closed
        .validate()
        .expect("Select 样例（关闭/已选）必须通过静态校验");
    let open: Element<SelectMsg> = batch4b_select_sample(true, false, Some(Digest::Weekly));
    open.validate()
        .expect("Select 样例（打开/当前值禁用仍合法）必须通过静态校验");
    let none: Element<SelectMsg> = batch4b_select_sample(false, false, None);
    none.validate()
        .expect("Select 样例（value=None）必须通过静态校验");
    let disabled: Element<SelectMsg> = batch4b_select_sample(false, true, Some(Digest::Daily));
    disabled
        .validate()
        .expect("Select 禁用样例必须通过静态校验");
    // 全属性矩阵：全部尺寸/值是否在选项/只读/错误/隐藏标签。
    for size in ControlSize::ALL {
        for (value, error, read_only, show_label) in [
            (Some(1_u8), None, false, true),
            (Some(99_u8), Some("请选择有效频率".to_owned()), false, false),
            (None, None, true, true),
        ] {
            let view: Element<()> = Select::new(
                "频率",
                value,
                [
                    SelectOption::new(1_u8, "每天"),
                    SelectOption::new(2_u8, "每周").disabled(true),
                ],
            )
            .placeholder("请选择")
            .description("说明")
            .error(error)
            .required(true)
            .read_only(read_only)
            .disabled(false)
            .size(size)
            .show_label(show_label)
            .open(false)
            .on_change(|_| ())
            .on_open_change(|_| ())
            .into();
            view.validate().expect("Select 全属性合法");
        }
    }
    // 当前值不在选项中：显示 placeholder 而不是报错。
    let not_found: Element<()> =
        Select::new("频率", Some(3_u8), [SelectOption::new(1_u8, "每天")]).into();
    not_found.validate().expect("value 不在选项集合时仍合法");
}

/// 校验批 4b 组件作者错误并返回可读诊断文本。
fn select_error<T: Into<Element<()>>>(value: T) -> String {
    value
        .into()
        .validate()
        .expect_err("作者错误必须失败")
        .message()
        .to_owned()
}

#[test]
fn batch4b_select_error_table_is_readable() {
    // 空/空白字段标签。
    assert_eq!(
        select_error(Select::<u8, ()>::new(
            "",
            None,
            [SelectOption::new(1_u8, "每天")]
        )),
        "Select 缺少标签（可访问名称来源）"
    );
    assert_eq!(
        select_error(Select::<u8, ()>::new(
            "   ",
            None,
            [SelectOption::new(1_u8, "每天")]
        )),
        "Select 缺少标签（可访问名称来源）"
    );
    // 空选项集。
    assert_eq!(
        select_error(Select::<u8, ()>::new(
            "频率",
            None,
            Vec::<SelectOption<u8>>::new()
        )),
        "Select 缺少选项"
    );
    // 空/空白选项标签。
    assert_eq!(
        select_error(Select::<u8, ()>::new(
            "频率",
            None,
            [
                SelectOption::new(1_u8, "每天"),
                SelectOption::new(2_u8, "  "),
            ]
        )),
        "Select 选项标签不能为空（可访问名称来源）"
    );
    // 重复值（V 无 Debug 约束：用序号定位，与 RadioGroup 同口径）。
    assert_eq!(
        select_error(Select::<u8, ()>::new(
            "频率",
            None,
            [
                SelectOption::new(1_u8, "甲"),
                SelectOption::new(2_u8, "乙"),
                SelectOption::new(1_u8, "丙"),
            ]
        )),
        "Select 选项值重复：第 1 项与第 3 项"
    );
    // 重复标签（去空白后相同；标签是字符串，消息带标签文本与序号）。
    assert_eq!(
        select_error(Select::<u8, ()>::new(
            "频率",
            None,
            [
                SelectOption::new(1_u8, "每日汇总"),
                SelectOption::new(2_u8, "每周汇总"),
                SelectOption::new(3_u8, " 每日汇总 "),
            ]
        )),
        "Select 选项标签重复：第 1 项与第 3 项（每日汇总）"
    );
    // 禁用状态下 error 被字段框架抑制（不是作者错误），仍合法。
    let disabled_error: Element<()> = Select::new("频率", None, [SelectOption::new(1_u8, "每天")])
        .error(Some("禁用时不显示".to_owned()))
        .disabled(true)
        .into();
    disabled_error.validate().expect("禁用组件状态合法");
    // read_only + disabled 同时：静态合法；行为由组件（两者都强制不展开）决定。
    let both: Element<()> = Select::new("频率", None, [SelectOption::new(1_u8, "每天")])
        .read_only(true)
        .disabled(true)
        .into();
    both.validate().expect("read_only+disabled 合法");
}

/// 批 3b 样例：VirtualList 的精确构造形状、默认值与静态校验错误文本（纯 CPU，不开窗口）。
#[test]
fn batch3b_virtual_list_samples_and_error_table() {
    let keys: Vec<u32> = (0..10).collect();
    let state: VirtualListState<u32> = VirtualListState::new();
    let list: Element<Msg> = VirtualList::new(keys.len(), move |index| keys[index])
        .item(move |index| {
            ListRow::new(format!("第 {index} 项"))
                .selected(index == 0)
                .on_press(Msg::Compose)
                .into()
        })
        .state(state.clone())
        .item_height(VirtualItemHeight::estimated(tokens::SPACE_10))
        .selected_key(Some(0))
        .overscan(4)
        .width(SizeRule::fill(FillWeight::ONE))
        .height(SizeRule::fill(FillWeight::ONE))
        .into();
    list.validate()
        .expect("批 3b VirtualList 样例必须通过静态校验");
    let same_keys: Vec<u32> = (0..10).collect();
    let same: gelv_ui::VirtualList<u32, Msg> =
        VirtualList::new(same_keys.len(), move |index| same_keys[index]);
    let _: Element<Msg> = same
        .item(|index| Text::body(format!("第 {index} 项")).into())
        .state(state.clone())
        .into();
    let missing_item: Element<Msg> =
        VirtualList::<u32, Msg>::new(3, |index| u32::try_from(index).unwrap_or_default())
            .state(state.clone())
            .into();
    assert_eq!(
        missing_item
            .validate()
            .expect_err("缺 item 必须报错")
            .message(),
        "VirtualList 缺少 item 构建器"
    );
    let missing_both: Element<Msg> =
        VirtualList::<u32, Msg>::new(3, |index| u32::try_from(index).unwrap_or_default()).into();
    assert_eq!(
        missing_both
            .validate()
            .expect_err("缺 item/state 先报 item")
            .message(),
        "VirtualList 缺少 item 构建器"
    );
    let missing_state: Element<Msg> =
        VirtualList::<u32, Msg>::new(3, |index| u32::try_from(index).unwrap_or_default())
            .item(|index| Text::body(format!("第 {index} 项")).into())
            .into();
    assert_eq!(
        missing_state
            .validate()
            .expect_err("缺 state 必须报错")
            .message(),
        "VirtualList 缺少 VirtualListState"
    );
    let empty: Element<Msg> =
        VirtualList::<u32, Msg>::new(0, |index| u32::try_from(index).unwrap_or_default())
            .item(|index| Text::body(format!("第 {index} 项")).into())
            .state(state)
            .into();
    empty.validate().expect("空虚拟列表静态合法");
}
