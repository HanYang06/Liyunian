//! Arena 的页面数据与模型（一次性原型，不是产品数据结构）。

use gelv_theme::ThemeProfile;
use iced::widget::image;

use crate::theme::{ArenaTheme, to_rgba8};
use crate::tokens;

/// 虚拟列表的逻辑总项数。
pub const TOTAL_MAILS: usize = 10_000;
/// 视口外额外实现的行数（overscan）。
pub const OVERSCAN: usize = 4;
/// 侧栏宽度：结构常量（不是 token 角色；是窗口分栏的固定骨架宽度）。
pub const SIDEBAR_WIDTH: f32 = 208.0;
/// 快速捕获最多保留的条数。
pub const CAPTURE_MAX: usize = 5;

/// 静态截图用的场景。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Scene {
    /// 主工作区：三栏收件箱 + 阅读器 + 快速捕获，10000 项虚拟列表在顶部。
    Workspace,
    /// 主工作区，收件箱滚到第 9000 项附近。
    Scrolled,
    /// 命令面板打开。
    Palette,
    /// 删除确认模态打开。
    Modal,
    /// 阅读器上的“移动到”浮层打开（经 Float overlay 逃逸裁剪）。
    Popover,
    /// 排版/颜色/抬升/嵌入素材页。
    Typography,
}

impl Scene {
    /// 全部场景。
    pub const ALL: [Scene; 6] = [
        Scene::Workspace,
        Scene::Scrolled,
        Scene::Palette,
        Scene::Modal,
        Scene::Popover,
        Scene::Typography,
    ];

    /// 命令行/文件用短名。
    pub const fn key(self) -> &'static str {
        match self {
            Scene::Workspace => "workspace",
            Scene::Scrolled => "scrolled",
            Scene::Palette => "palette",
            Scene::Modal => "modal",
            Scene::Popover => "popover",
            Scene::Typography => "typography",
        }
    }

    /// 从短名解析。
    pub fn from_key(key: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|scene| scene.key() == key)
    }
}

/// 当前焦点所在的语义区域（arena 自建的简化焦点记录）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Focus {
    /// 无焦点。
    None,
    /// 快速捕获输入框。
    Capture,
    /// 回复输入框。
    Reply,
    /// 命令面板搜索框。
    PaletteQuery,
    /// 收件箱某一行。
    Row(usize),
    /// 模态的取消按钮。
    ModalCancel,
    /// 模态的删除按钮。
    ModalConfirm,
    /// 阅读器操作栏的“移动到”按钮。
    TagButton,
}

/// 哪个输入框是最近活动的（自建撤销栈的目标）。
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ActiveField {
    /// 快速捕获。
    Capture,
    /// 回复。
    Reply,
}

/// 一个受控文本值 + 自建撤销/重做栈。
///
/// iced 0.14 内置 text_input 没有历史；arena 在应用层为这两个输入框各留一列
/// 快照（每次文本变化压入上一值），Ctrl+Z / Ctrl+Y / Ctrl+Shift+Z 由订阅处理。
/// 这是原型的自建范围：不合并连续键入、不做容量上限、不覆盖 IME 组字中的事务。
#[derive(Debug, Clone, Default)]
pub struct EditField {
    /// 当前文本。
    pub value: String,
    undo: Vec<String>,
    redo: Vec<String>,
}

impl EditField {
    /// 创建带初值的输入字段。
    pub fn new(value: impl Into<String>) -> Self {
        Self {
            value: value.into(),
            undo: Vec::new(),
            redo: Vec::new(),
        }
    }

    /// 文本变化：记录上一值并清空重做栈。
    pub fn set(&mut self, next: String) {
        if next == self.value {
            return;
        }
        self.undo.push(std::mem::replace(&mut self.value, next));
        self.redo.clear();
    }

    /// 撤销一步；没有可撤销内容时返回 false。
    pub fn undo(&mut self) -> bool {
        let Some(previous) = self.undo.pop() else {
            return false;
        };
        self.redo.push(std::mem::replace(&mut self.value, previous));
        true
    }

    /// 重做一步；没有可重做内容时返回 false。
    pub fn redo(&mut self) -> bool {
        let Some(next) = self.redo.pop() else {
            return false;
        };
        self.undo.push(std::mem::replace(&mut self.value, next));
        true
    }

    /// 可撤销步数。
    pub fn undo_depth(&self) -> usize {
        self.undo.len()
    }

    /// 可重做步数。
    pub fn redo_depth(&self) -> usize {
        self.redo.len()
    }
}

/// 页面模型（view 的唯一数据来源）。
#[derive(Debug, Clone)]
pub struct Model {
    /// 当前场景（截图用；交互应用里保持 Workspace，靠开关字段控制浮层）。
    pub scene: Scene,
    /// 当前 profile。
    pub profile: ThemeProfile,
    /// 快速捕获输入。
    pub capture: EditField,
    /// 回复输入。
    pub reply: EditField,
    /// 最近活动的输入框。
    pub active_field: ActiveField,
    /// 当前选中的邮件下标。
    pub selected_mail: usize,
    /// 收件箱虚拟列表的逻辑偏移（dp）。
    pub inbox_offset: f32,
    /// 命令面板是否打开。
    pub palette_open: bool,
    /// 命令面板搜索文本。
    pub palette_query: String,
    /// 命令面板当前选中项。
    pub palette_selected: usize,
    /// 删除确认模态是否打开。
    pub modal_open: bool,
    /// “移动到”浮层是否打开。
    pub popover_open: bool,
    /// 简化焦点记录。
    pub focus: Focus,
    /// 已记下的念头。
    pub thoughts: Vec<String>,
    /// 阅读器里嵌入的邮件正文图像（离屏 RGBA 路线）。
    pub banner: image::Handle,
}

impl Model {
    /// 由主题构造默认模型（主题用于生成嵌入图像的颜色）。
    pub fn new(theme: &ArenaTheme) -> Self {
        Self {
            scene: Scene::Workspace,
            profile: theme.profile,
            capture: EditField::new(""),
            reply: EditField::new(""),
            active_field: ActiveField::Capture,
            selected_mail: 0,
            inbox_offset: 0.0,
            palette_open: false,
            palette_query: String::new(),
            palette_selected: 0,
            modal_open: false,
            popover_open: false,
            focus: Focus::Capture,
            thoughts: Vec::new(),
            banner: make_banner(theme),
        }
    }

    /// 按静态场景构造模型。
    pub fn for_scene(theme: &ArenaTheme, scene: Scene) -> Self {
        let mut model = Self::new(theme);
        model.scene = scene;
        match scene {
            Scene::Workspace => {
                model.capture = EditField::new("整理 M3 擂台记录");
                model.reply = EditField::new("");
            }
            Scene::Scrolled => {
                // 与 page::Metrics 的行高公式一致：control.lg + space.6 + space.1。
                let row_height = theme.dp(tokens::CONTROL_LG)
                    + theme.dp(tokens::SPACE_6)
                    + theme.dp(tokens::SPACE_1);
                model.inbox_offset = 9000.0 * row_height;
                model.selected_mail = 9002;
                model.capture = EditField::new("整理 M3 擂台记录");
            }
            Scene::Palette => {
                model.palette_open = true;
                model.palette_query = "主题".to_owned();
                model.palette_selected = 1;
                model.focus = Focus::PaletteQuery;
            }
            Scene::Modal => {
                model.modal_open = true;
                model.focus = Focus::ModalCancel;
            }
            Scene::Popover => {
                model.popover_open = true;
                model.focus = Focus::TagButton;
            }
            Scene::Typography => {
                model.focus = Focus::None;
            }
        }
        model
    }

    /// 刷新 profile（切换主题时重建嵌入图像的颜色）。
    pub fn set_profile(&mut self, theme: &ArenaTheme) {
        self.profile = theme.profile;
        self.banner = make_banner(theme);
    }
}

/// 邮件发件人（名字 + 首字母）。
pub fn mail_sender(index: usize) -> (&'static str, &'static str) {
    const SENDERS: [(&str, &str); 8] = [
        ("格律设计组", "格"),
        ("林知远", "林"),
        ("周予安", "周"),
        ("产品运营", "运"),
        ("沈听澜", "沈"),
        ("工程基座", "工"),
        ("许清和", "许"),
        ("阅读周刊", "阅"),
    ];
    SENDERS[index % SENDERS.len()]
}

/// 邮件主题。
pub fn mail_subject(index: usize) -> String {
    const SUBJECTS: [&str; 8] = [
        "主题快照 v1 已冻结，M4 基座可以开工",
        "关于格律排版角色命名与回退链的复核",
        "本周读书笔记：把注意力还给阅读",
        "M3 擂台：iced 与 GPUI 的模拟页面清单",
        "设计评审记录：浮层、阴影与圆角裁剪",
        "构建通知：themes 四份 profile 已落盘",
        "回复：邮件正文渲染的降级方案",
        "下周计划与需要确认的三件事",
    ];
    format!("{} · #{}", SUBJECTS[index % SUBJECTS.len()], index)
}

/// 邮件预览（短文本；截断是数据层预截，不是排版层省略号）。
pub fn mail_preview(index: usize) -> &'static str {
    const PREVIEWS: [&str; 8] = [
        "四个 profile 全部通过 prepare，106 个角色完整，对比度矩阵通过……",
        "字体选型记录附上了许可与覆盖统计，请重点看小字号数字与全角标点……",
        "这一周读完了两本旧书，关于长文本排版与注意力的一些零散想法……",
        "同一张模拟页面要同时覆盖收件箱、阅读器、快速捕获与命令面板……",
        "阴影模型目前有两种选择：接受底座的近似，或者自己画真实模糊……",
        "base.css 与四份配色已就位，font.* 三个字体角色回退链已落盘……",
        "短期先接受静态图片或纯文本降级，交互式正文渲染留到上层……",
        "请确认字体资产许可证、未读角标的语义以及 200% 缩放下的小窗口布局……",
    ];
    PREVIEWS[index % PREVIEWS.len()]
}

/// 邮件时间（固定的确定性样例）。
pub fn mail_time(index: usize) -> String {
    const TIMES: [&str; 8] = [
        "10:24", "09:12", "昨天", "周二", "周一", "12-22", "12-20", "12-18",
    ];
    TIMES[index % TIMES.len()].to_owned()
}

/// 是否未读。
pub fn mail_unread(index: usize) -> bool {
    index % 4 == 0
}

/// 邮件正文段落（长中文 + 混排；多封邮件共用，正文随主题/发件人变化一小段）。
pub fn mail_body(index: usize) -> Vec<String> {
    let (sender, _) = mail_sender(index);
    let subject = mail_subject(index);
    vec![
        format!(
            "这封邮件来自 {sender}，主题是《{subject}》。格律是只属于理与念的闭集 UI 基座：token 是句柄，不是值；主题是整套已预热的快照，切换时整份替换。下面的正文用来观察长中文排版、标点断行与阅读节奏。"
        ),
        "在有限的宽度里，中文标点与字词断行应当遵守 Unicode 断行规则；句读尽量随前文，标点不落在不该落的位置。英语单词、数字 1,280 dp 与全角标点混排时，基线保持一致，不出现缺字方框或异常的字距。".to_owned(),
        "阅读器的正文使用真实主题里的 type.body：14dp 字号、22dp 行高、400 字重。不同 profile 只改变颜色与对比度，不改变字号、行高与布局几何。高对比主题下正文更黑或更白，但换行位置不变。".to_owned(),
        "iced 0.14 的 Text 组件没有省略号、最大行数与字距 API，中文回退依赖 cosmic-text 的平台回退表；长文、截断与显式回退链都要由格律的排版层自建。这条记录写进 M3 报告，避免在业务页面里临时补丁。".to_owned(),
    ]
}

/// 命令面板的命令（标签、提示、动作代号）。
pub const COMMANDS: [(&str, &str, &str); 7] = [
    ("跳转到收件箱", "Ctrl+1", "jump-inbox"),
    ("聚焦快速捕获", "Ctrl+Enter", "focus-capture"),
    ("切换主题到下一个 profile", "Ctrl+T", "next-profile"),
    ("打开删除确认", "Delete", "open-modal"),
    ("跳到第 9000 封邮件", "Ctrl+End", "jump-9000"),
    ("打开“移动到”浮层", "M", "toggle-popover"),
    ("关闭命令面板", "Esc", "close-palette"),
];

/// 命令面板里当前选中项对应的动作代号。
pub fn command_action(index: usize) -> &'static str {
    COMMANDS[index % COMMANDS.len()].2
}

/// 生成阅读器里嵌入的“外部渲染邮件正文”RGBA 缓冲（离屏路线）。
///
/// 这里只证明外部像素缓冲可以贴进 iced 页面；真实 HTML 引擎渲染没有纳入。
pub fn make_banner(theme: &ArenaTheme) -> image::Handle {
    let width = 480u32;
    let height = 96u32;
    let accent = to_rgba8(theme.c(tokens::ACCENT_DEFAULT));
    let accent_hover = to_rgba8(theme.c(tokens::ACCENT_HOVER));
    let on_accent = to_rgba8(theme.c(tokens::ACCENT_ONACCENT));
    let mut pixels = Vec::with_capacity((width * height * 4) as usize);
    for y in 0..height {
        for x in 0..width {
            let t = x as f32 / width as f32;
            let mut channel = [0u8; 3];
            for c in 0..3 {
                channel[c] = (accent[c] as f32 * (1.0 - t) + accent_hover[c] as f32 * t) as u8;
            }
            // 三条横带模拟“外部 HTML 邮件”的标题条与两行正文。
            let band = (y >= 20 && y < 30 && x >= 24 && x < 300)
                || (y >= 44 && y < 50 && x >= 24 && x < 430)
                || (y >= 58 && y < 64 && x >= 24 && x < 360);
            if band {
                channel = [on_accent[0], on_accent[1], on_accent[2]];
            }
            // 右侧徽标方块。
            if x >= 420 && x < 452 && y >= 28 && y < 60 {
                channel = [on_accent[0], on_accent[1], on_accent[2]];
            }
            pixels.extend_from_slice(&[channel[0], channel[1], channel[2], 255]);
        }
    }
    image::Handle::from_rgba(width, height, pixels)
}
