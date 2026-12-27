// 批 4b 公开组件调用形状（页面只依赖 gelv_components）：契约样例五的设置页摘要频率 Select。
use gelv_components::{ControlSize, Element, Select, SelectOption};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Digest {
    Immediately,
    Daily,
    Weekly,
}

#[derive(Clone)]
enum Msg {
    DigestChanged(Digest),
    DigestOpenChanged(bool),
}

struct SettingsState {
    digest: Option<Digest>,
    digest_open: bool,
    saving: bool,
}

fn main() {
    let state = SettingsState {
        digest: Some(Digest::Daily),
        digest_open: false,
        saving: false,
    };
    let view: Element<Msg> = Select::new(
        "摘要频率",
        state.digest,
        [
            SelectOption::new(Digest::Immediately, "立即发送"),
            SelectOption::new(Digest::Daily, "每日汇总"),
            SelectOption::new(Digest::Weekly, "每周汇总"),
        ],
    )
    .placeholder("请选择摘要频率")
    .description("选择摘要发送频率")
    .error(None::<String>)
    .required(true)
    .read_only(false)
    .disabled(state.saving)
    .size(ControlSize::Md)
    .show_label(true)
    .open(state.digest_open)
    .on_change(Msg::DigestChanged)
    .on_open_change(Msg::DigestOpenChanged)
    .into();
    assert!(view.validate().is_ok());
}
