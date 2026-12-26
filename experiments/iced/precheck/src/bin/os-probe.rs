//! Windows 系统设置读取探针：减少动态效果的系统来源。
//!
//! iced 0.14 / winit 0.30 没有暴露“减少动态效果”设置；宿主需要自己读
//! SystemParametersInfoW(SPI_GETCLIENTAREAANIMATION) 并注入格律。
//! 这个探针验证该读取路径在当前机器上可用，并把结果写到 evidence/logs/os-motion.json。

#[cfg(windows)]
fn read_bool(action: u32) -> Option<bool> {
    use windows_sys::Win32::UI::WindowsAndMessaging::SystemParametersInfoW;

    let mut value: u32 = 0;
    // SAFETY: 向系统查询一个布尔值设置，传入的指针指向本栈帧内有效的 u32。
    let ok = unsafe { SystemParametersInfoW(action, 0, (&mut value as *mut u32).cast(), 0) };
    (ok != 0).then_some(value != 0)
}

#[cfg(windows)]
fn main() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        SPI_GETCLIENTAREAANIMATION, SPI_GETUIEFFECTS,
    };

    let animations_enabled = read_bool(SPI_GETCLIENTAREAANIMATION);
    let ui_effects_enabled = read_bool(SPI_GETUIEFFECTS);

    let report = serde_json::json!({
        "spi_getclientareaanimation": animations_enabled,
        "spi_getuieffects": ui_effects_enabled,
        "reduced_motion": animations_enabled.map(|enabled| !enabled),
        "meaning": "SPI_GETCLIENTAREAANIMATION=false 表示客户端区域动画关闭，可映射为 reduced-motion；SPI_GETUIEFFECTS 是 UI 效果总开关",
        "iced_0_14_provides_reduced_motion": false,
        "note": "iced/winit 没有该设置的 API；需宿主读取后通过自建 MotionPreference 注入，测试里用注入值而不是读系统",
    });
    iced_precheck::harness::write_json(
        &std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../evidence/logs/os-motion.json"),
        &report,
    )
    .expect("写入 os-motion.json");
    println!("{}", serde_json::to_string_pretty(&report).unwrap());
}

#[cfg(not(windows))]
fn main() {
    println!("{{\"error\": \"this probe is Windows-only\"}}");
}
