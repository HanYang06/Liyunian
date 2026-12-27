//! 真实窗口图像绘制脚本驱动（仅 test-support 特性）。
//!
//! 与 test_support::run_render_session 相同：一个测试二进制只启动一次真实 GPUI 应用与窗口，通过
//! UiRoot 的图像阶段（每窗口 ImageRuntime + 挂载项 + 纹理缓存）逐步执行 ImageRunStep：设置主题/
//! 缩放、装配图像场景（按索引对账挂载/卸载/切换来源）、等待后台解码落定、经 ImageDecodeGate
//! 关闭/释放解码闸门以捕获 Loading 占位、清空运行时缓存、截图并读回每项状态与物理像素几何。
//! 所有等待都有超时上限（防死锁，不是固定延时）。

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::rc::Rc;
use std::time::{Duration, Instant};

use gpui::{AnyWindowHandle, App, AppContext as _, AsyncApp, QuitMode, WindowHandle};
use gpui_platform::application;

use crate::UiError;
use crate::image::ImageDecodeGate;
use crate::metrics::UiScale;
use crate::testing::{
    CapturedImage, ImageItemReport, ImageRenderCapture, ImageRenderSession, ImageRunStep,
    PixelRect, build_image_scene,
};
use crate::theme::Theme;

use super::app::{UiRoot, logical_size, window_options};
use super::fonts::register_packaged_fonts;
use super::image::{ImageItemCapture, ImageStageCapture};

/// 等待下一帧回调，返回从 since 到回调时刻的毫秒数（与 test_support 同一实现口径）。
async fn wait_next_frame(
    cx: &mut AsyncApp,
    any: AnyWindowHandle,
    since: Instant,
) -> Result<f64, UiError> {
    let fired = Rc::new(Cell::new(false));
    let at = Rc::new(Cell::new(0.0_f64));
    let fired_in = Rc::clone(&fired);
    let at_in = Rc::clone(&at);
    any.update(cx, |_, window, _| {
        window.on_next_frame(move |_, _| {
            at_in.set(since.elapsed().as_secs_f64() * 1000.0);
            fired_in.set(true);
        });
        window.refresh();
    })
    .map_err(|error| UiError::new(format!("注册帧回调失败: {error:#}")))?;
    for tick in 0..8000_u32 {
        if fired.get() {
            return Ok(at.get());
        }
        cx.background_executor()
            .timer(Duration::from_millis(1))
            .await;
        if tick % 8 == 0 {
            cx.update(gpui::App::refresh_windows);
        }
    }
    Err(UiError::new("等待下一帧超时（约 8 秒）"))
}

/// 把适配层读回项转换成公开测试报告。
fn item_report(item: ImageItemCapture) -> ImageItemReport {
    let rect = |physical: crate::contract::PhysicalRect| PixelRect {
        x: physical.x,
        y: physical.y,
        width: physical.width,
        height: physical.height,
    };
    ImageItemReport {
        state: item.state,
        border_box: rect(item.border_box),
        content_box: item.content_box.map(rect),
        pixel_size: item.pixel_size,
        format: item.format,
        ever_loading: item.ever_loading,
    }
}

/// 把阶段读回转换成公开测试报告（含纹理/缓存计数）。
fn capture_info(
    info: ImageStageCapture,
    name: String,
    profile: String,
    ui_scale: UiScale,
    image: image::RgbaImage,
) -> ImageRenderCapture {
    ImageRenderCapture {
        name,
        profile,
        ui_scale,
        image: CapturedImage::from_rgba(image.width(), image.height(), image.into_raw()),
        items: info.items.into_iter().map(item_report).collect(),
        texture_count: info.texture_count,
        upload_count: info.upload_count,
        runtime_cache_entries: info.runtime_cache_entries,
        runtime_cache_bytes: info.runtime_cache_bytes,
    }
}

/// 在真实窗口运行一次图像绘制脚本。
pub(crate) fn run_image_script(steps: Vec<ImageRunStep>) -> Result<ImageRenderSession, UiError> {
    let started = Instant::now();
    let outcome: Rc<RefCell<Option<Result<ImageRenderSession, UiError>>>> =
        Rc::new(RefCell::new(None));
    let outcome_in_run = Rc::clone(&outcome);
    application()
        .with_quit_mode(QuitMode::Explicit)
        .run(move |cx: &mut App| {
            let outcome = Rc::clone(&outcome_in_run);
            if let Err(error) = register_packaged_fonts(cx) {
                *outcome.borrow_mut() = Some(Err(error));
                cx.quit();
                return;
            }
            let options = window_options(cx, "格律 — 图像测试窗口");
            let opening = cx.open_window(options, move |window, cx| {
                super::app::place_silent_window(window);
                cx.new(|cx| UiRoot::new(None, window, cx))
            });
            let outcome_task = Rc::clone(&outcome);
            cx.spawn(async move |cx| {
                let result = image_script_async(opening, started, steps, cx).await;
                *outcome_task.borrow_mut() = Some(result);
                cx.update(|cx| cx.quit());
            })
            .detach();
        });
    outcome
        .borrow_mut()
        .take()
        .unwrap_or_else(|| Err(UiError::new("事件循环退出但没有产出结果")))
}

/// 图像脚本的异步主体：逐步骤驱动根视图并收集截图读回。
#[allow(clippy::too_many_lines)]
async fn image_script_async<F>(
    opening: F,
    started: Instant,
    steps: Vec<ImageRunStep>,
    cx: &mut AsyncApp,
) -> Result<ImageRenderSession, UiError>
where
    F: Future<Output = Result<WindowHandle<UiRoot>, anyhow::Error>>,
{
    let window = opening
        .await
        .map_err(|error| UiError::new(format!("打开窗口失败: {error:#}")))?;
    let any = AnyWindowHandle::from(window);
    let first_frame_ms = wait_next_frame(cx, any, started).await?;
    let (system_scale, viewport_logical) = window
        .update(cx, |_, window, _| {
            (window.scale_factor(), logical_size(window.viewport_size()))
        })
        .map_err(|error| UiError::new(format!("读取窗口信息失败: {error:#}")))?;
    // 测试脚本总是安装可控闸门；默认放行，CloseGate/ReleaseGate 步骤控制 Loading 帧。
    let gate = ImageDecodeGate::new();
    gate.release();
    let gate_for_root = gate.clone();
    window
        .update(cx, |root, _, _| {
            root.install_image_gate(gate_for_root);
        })
        .map_err(|error| UiError::new(format!("安装图像解码闸门失败: {error:#}")))?;
    let mut theme: Option<Theme> = None;
    let mut profile = String::new();
    let mut ui_scale = UiScale::ONE;
    let mut captures = Vec::new();
    for step in steps {
        match step {
            ImageRunStep::Theme {
                theme: next_theme,
                ui_scale: next_scale,
            } => {
                profile = next_theme.profile().name().to_string();
                theme = Some(next_theme);
                ui_scale = next_scale;
            }
            ImageRunStep::Show { scene, items } => {
                let Some(current_theme) = theme.clone() else {
                    return Err(UiError::new(
                        "图像脚本在 Show 之前必须先用 Theme 设置主题与 UiScale",
                    ));
                };
                let image_scene = build_image_scene(&items)?;
                window
                    .update(cx, move |root, window, cx| {
                        root.set_state(current_theme, ui_scale, scene, window, cx);
                        root.set_image_scene(Some(image_scene), window, cx)
                    })
                    .map_err(|error| UiError::new(format!("更新图像场景失败: {error:#}")))??;
            }
            ImageRunStep::WaitSettled => {
                let deadline = Instant::now() + Duration::from_secs(15);
                loop {
                    let settled = window
                        .update(cx, |root, _, _| root.image_all_settled())
                        .map_err(|error| UiError::new(format!("读取图像状态失败: {error:#}")))?;
                    if settled {
                        break;
                    }
                    if Instant::now() >= deadline {
                        return Err(UiError::new(
                            "等待图像加载超时：场景内仍有 Loading 项（闸门是否仍关闭？）",
                        ));
                    }
                    wait_next_frame(cx, any, Instant::now()).await?;
                }
            }
            ImageRunStep::NextFrame => {
                wait_next_frame(cx, any, Instant::now()).await?;
            }
            ImageRunStep::CloseGate => gate.close(),
            ImageRunStep::ReleaseGate => gate.release(),
            ImageRunStep::ClearCache => {
                window
                    .update(cx, |root, _, _| {
                        root.clear_image_cache();
                    })
                    .map_err(|error| UiError::new(format!("清空图像缓存失败: {error:#}")))?;
            }
            ImageRunStep::Capture(name) => {
                // 先等一帧，保证根视图渲染并 poll 过最新状态后再读回。
                wait_next_frame(cx, any, Instant::now()).await?;
                let readback = window
                    .update(cx, |root, window, _| {
                        let image = window.render_to_image().map_err(|error| {
                            UiError::new(format!("render_to_image 失败: {error:#}"))
                        })?;
                        let info = root.capture_image_info(window)?;
                        Ok::<_, UiError>((image, info))
                    })
                    .map_err(|error| UiError::new(format!("读回图像截图失败: {error:#}")))??;
                let (image, info) = readback;
                let Some(info) = info else {
                    return Err(UiError::new("尚未设置图像场景，无法读回图像信息"));
                };
                captures.push(capture_info(info, name, profile.clone(), ui_scale, image));
            }
        }
    }
    Ok(ImageRenderSession {
        system_scale,
        viewport_logical,
        first_frame_ms,
        captures,
    })
}
