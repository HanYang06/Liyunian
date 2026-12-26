//! GPUI 0.3.0 能力预检的共用工具。
//!
//! 预检是一次性实验，不是生产代码：这里只放固定字体加载、证据目录、像素采样等探针助手。

use std::borrow::Cow;
use std::path::PathBuf;

use anyhow::Context as _;
use gpui::App;

pub mod arena;
pub mod input_example;

/// 预检使用的固定字体文件（Noto Sans SC 可变字体，OFL 许可，本机 Windows 自带）。
/// 预检不把系统字体复制进仓库；`scripts/run-all.ps1` 会先核对该文件的 SHA-256。
pub const FIXED_FONT_PATH: &str = "C:/Windows/Fonts/NotoSansSC-VF.ttf";
/// 固定字体加载后在 DirectWrite 中的家族名。
pub const FIXED_FONT_FAMILY: &str = "Noto Sans SC";
/// 系统自带的中文回退字体家族（DirectWrite 系统字体集合）。
pub const SYSTEM_CJK_FAMILY: &str = "Microsoft YaHei";

/// 证据目录：`experiments/gpui/evidence/<sub>`，不存在则创建。
pub fn evidence_dir(sub: &str) -> PathBuf {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../evidence")
        .join(sub);
    std::fs::create_dir_all(&dir).expect("创建证据目录失败");
    dir
}

/// 把固定字体以字节形式装进文本系统（不安装到系统，只进当前进程的自定义字体集合）。
pub fn load_fixed_font(app: &App) -> anyhow::Result<()> {
    let bytes = std::fs::read(FIXED_FONT_PATH)
        .with_context(|| format!("读取固定字体失败: {FIXED_FONT_PATH}"))?;
    app.text_system()
        .add_fonts(vec![Cow::Owned(bytes)])
        .context("向 GPUI TextSystem 注册固定字体失败")?;
    Ok(())
}

/// 取图像上某物理像素的 RGBA。
pub fn rgba_at(img: &image::RgbaImage, x: u32, y: u32) -> [u8; 4] {
    let p = img.get_pixel(x, y);
    [p[0], p[1], p[2], p[3]]
}

/// 把逻辑坐标按缩放因子换算为物理像素坐标（四舍五入）。
pub fn phys(logical: f32, scale: f32) -> u32 {
    (logical * scale).round().max(0.0) as u32
}

/// 简单断言记录：把一条检查结果收集进 JSON 数组。
pub fn push_check(
    checks: &mut Vec<serde_json::Value>,
    name: &str,
    pass: bool,
    detail: impl serde::Serialize,
) {
    checks.push(serde_json::json!({ "name": name, "pass": pass, "detail": detail }));
}
