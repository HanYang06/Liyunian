//! 陈列室基线/失败产物 harness（由各真实窗口测试经 `#[path = "support/gallery_harness.rs"]` 引入）。
//!
//! - 基线目录：`tests/baselines/{screenshots,geometry,semantics}/<case>.{png,json}` 与 `manifest.json`；
//! - 更新入口：`GELV_UPDATE_GALLERY_BASELINES=1`（重新写入截图/几何/语义基线，必须逐项审阅差异）；
//! - 比较口径：同机同配置逐像素零容差（`diff_pixels == 0` 且尺寸一致）；几何/语义 JSON 逐文本相等；
//!   仓库开启 `core.autocrlf=true`，全新 worktree 检出的基线 JSON 是 CRLF 而测试生成的是 LF，所以读取/写回前
//!   统一把 CRLF 归一为 LF 再比较（归一化后内容相同就不写回，避免 `git status` 误报 modified）；
//! - 失败产物：`target/gelv-gallery-failures/<case>/`（actual.png、diff.png、geometry.json、semantics.json、report.txt）。
#![allow(
    dead_code,
    clippy::cast_precision_loss,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    clippy::doc_markdown,
    clippy::needless_pass_by_value,
    clippy::too_many_lines
)]

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use gelv_gallery::scene::{GalleryScale, GalleryScene, SectionId, scene_matrix, section_scenes};
use gelv_gallery::state::{AppState, Msg, initial_state};
use gelv_gallery::theme_loader;
use gelv_gallery::view::view;
use gelv_theme::ThemeProfile;
use gelv_ui::ManualClock;
use gelv_ui::ReducedMotion;
use gelv_ui::UiScale;
use gelv_ui::semantics::{Role, Snapshot};
use gelv_ui::testing::{self, CapturedImage, ViewCapture, ViewSession};

/// 基线根目录：`gelv/gallery/tests/baselines`。
#[must_use]
pub(crate) fn baseline_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/baselines")
}

/// 失败产物根目录：`target/gelv-gallery-failures`（仓库根 target）。
#[must_use]
pub(crate) fn failure_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/gelv-gallery-failures")
}

/// 是否处于基线更新模式（`GELV_UPDATE_GALLERY_BASELINES=1`）。
#[must_use]
pub(crate) fn update_enabled() -> bool {
    std::env::var_os("GELV_UPDATE_GALLERY_BASELINES").is_some()
}

/// 把文本里的 CRLF 归一为 LF（只替换 `\r\n`，其余字符与已是 LF 的文本保持不变）。
///
/// 仓库的 `core.autocrlf=true` 会让全新 worktree 检出的基线 JSON 变成 CRLF，而测试生成的 JSON 是 LF；
/// 逐文本比较和写回都基于归一化文本，同一份基线就不会因检出换行不同而判为不一致。
fn normalize_line_endings(text: &str) -> String {
    text.replace("\r\n", "\n")
}

/// 读取基线/清单文本并把 CRLF 归一为 LF；文件缺失或读取失败时保留原始 `std::io::Error`。
fn read_normalized_text(path: &Path) -> std::io::Result<String> {
    fs::read_to_string(path).map(|text| normalize_line_endings(&text))
}

/// 仅当归一化文本与磁盘现状不同（或文件缺失）时写入归一化文本；返回是否真的写了文件。
///
/// 归一化内容相同时跳过写回：否则会把 `core.autocrlf=true` 检出为 CRLF 的工作文件改成 LF，
/// 即使内容完全一致，git 也会把它显示为 modified（刷新索引前）。
fn write_normalized_text_if_changed(path: &Path, text: &str) -> std::io::Result<bool> {
    match read_normalized_text(path) {
        Ok(existing) if existing == text => Ok(false),
        _ => {
            fs::write(path, text)?;
            Ok(true)
        }
    }
}

/// 打开一个真实窗口 `ViewSession`：主题由仓库 themes 准备，有效 UiScale = 缩放倍数，减少动态效果 = Reduced。
pub(crate) fn new_session(scene: GalleryScene) -> ViewSession<AppState, Msg> {
    let theme = theme_loader::load_theme(scene.profile)
        .unwrap_or_else(|error| panic!("准备主题 {:?} 失败：{error}", scene.profile));
    let state = initial_state(scene, ReducedMotion::Reduced)
        .unwrap_or_else(|error| panic!("初始化陈列室状态失败：{error}"));
    let ui_scale = UiScale::new(scene.scale.factor()).expect("缩放倍数合法");
    ViewSession::new(
        theme,
        ui_scale,
        ReducedMotion::Reduced,
        Arc::new(ManualClock::new()),
        state,
        view,
        gelv_gallery::update,
    )
    .expect("ViewSession 应打开真实窗口并稳定首帧")
}

/// 切换到指定分节并捕获基线帧：先捕获一次让通知重绘/图像叶状态落定，再取第二次结果。
/// 媒体分节额外让出 120ms 让非法来源的后台解码失败进入 Error 占位（确定性）。
pub(crate) fn capture_section(
    session: &mut ViewSession<AppState, Msg>,
    section: SectionId,
) -> ViewCapture {
    if session.state().section != section {
        session.sender().send(Msg::Show(section));
    }
    let _settle = session.capture().expect("切换分节后的首次捕获");
    if section == SectionId::Media {
        std::thread::sleep(Duration::from_millis(120));
    }
    session.capture().expect("切换分节后的基线捕获")
}

/// 写入失败产物目录（actual/diff/geometry/semantics/report）。
fn write_failure(
    case: &str,
    capture: &ViewCapture,
    expected: Option<&CapturedImage>,
    details: &str,
    log: &[String],
) {
    let dir = failure_root().join(case);
    let _ = fs::create_dir_all(&dir);
    let _ = testing::save_png(dir.join("actual.png"), &capture.image);
    if let Some(expected) = expected {
        let diff = testing::diff_images(expected, &capture.image);
        let _ = testing::save_png(dir.join("diff.png"), &diff.diff_image);
    }
    let _ = fs::write(dir.join("geometry.json"), capture.geometry.to_json_string());
    let semantics = capture
        .semantics
        .as_ref()
        .map_or_else(|| "null".to_owned(), Snapshot::to_json_string);
    let _ = fs::write(dir.join("semantics.json"), semantics);
    let mut report = format!("case: {case}\n{details}\n--- 事件/脚本日志 ---\n");
    for line in log {
        report.push_str(line);
        report.push('\n');
    }
    let _ = fs::write(dir.join("report.txt"), report);
}

/// 比较（或更新）截图/几何/语义基线；不一致时写失败产物并返回错误说明。
///
/// # Errors
///
/// 任一基线缺失/不一致且不在更新模式时返回可读中文错误（含差异摘要）。
pub(crate) fn check_or_update(
    case: &str,
    capture: &ViewCapture,
    log: &[String],
) -> Result<(), String> {
    let root = baseline_root();
    let png_path = root.join("screenshots").join(format!("{case}.png"));
    let geometry_path = root.join("geometry").join(format!("{case}.json"));
    let semantics_path = root.join("semantics").join(format!("{case}.json"));
    let actual_geometry = normalize_line_endings(&capture.geometry.to_json_string());
    let actual_semantics = normalize_line_endings(
        &capture
            .semantics
            .as_ref()
            .ok_or_else(|| format!("{case}: 语义快照缺失（ViewCapture.semantics 应为 Some）"))?
            .to_json_string(),
    );
    if update_enabled() {
        for dir in [
            root.join("screenshots"),
            root.join("geometry"),
            root.join("semantics"),
        ] {
            fs::create_dir_all(&dir)
                .map_err(|error| format!("{case}: 创建基线目录失败 {}：{error}", dir.display()))?;
        }
        testing::save_png(&png_path, &capture.image)
            .map_err(|error| format!("{case}: 写截图基线失败：{error}"))?;
        // 几何/语义基线写成归一化（LF）文本；归一化后内容没变就不写回，保持工作区干净。
        write_normalized_text_if_changed(&geometry_path, &actual_geometry)
            .map_err(|error| format!("{case}: 写几何基线失败：{error}"))?;
        write_normalized_text_if_changed(&semantics_path, &actual_semantics)
            .map_err(|error| format!("{case}: 写语义基线失败：{error}"))?;
        return Ok(());
    }
    let mut problems: Vec<String> = Vec::new();
    let mut expected_image: Option<CapturedImage> = None;
    match testing::load_png(&png_path) {
        Ok(expected) => {
            let diff = testing::diff_images(&expected, &capture.image);
            if !diff.same_size || diff.diff_pixels != 0 {
                problems.push(format!(
                    "截图与基线不一致：diff_pixels={} max_channel_diff={}（基线 {}×{}，实际 {}×{}）",
                    diff.diff_pixels,
                    diff.max_channel_diff,
                    expected.width(),
                    expected.height(),
                    capture.image.width(),
                    capture.image.height()
                ));
            }
            expected_image = Some(expected);
        }
        Err(error) => problems.push(format!(
            "缺少截图基线 {}（{error}）；用 GELV_UPDATE_GALLERY_BASELINES=1 生成",
            png_path.display()
        )),
    }
    match read_normalized_text(&geometry_path) {
        Ok(expected) => {
            if expected != actual_geometry {
                problems.push(format!(
                    "几何快照与基线不一致（基线 {} 字节，实际 {} 字节）",
                    expected.len(),
                    actual_geometry.len()
                ));
            }
        }
        Err(error) => problems.push(format!(
            "缺少几何基线 {}（{error}）；用 GELV_UPDATE_GALLERY_BASELINES=1 生成",
            geometry_path.display()
        )),
    }
    match read_normalized_text(&semantics_path) {
        Ok(expected) => {
            if expected != actual_semantics {
                problems.push(format!(
                    "语义快照与基线不一致（基线 {} 字节，实际 {} 字节）",
                    expected.len(),
                    actual_semantics.len()
                ));
            }
        }
        Err(error) => problems.push(format!(
            "缺少语义基线 {}（{error}）；用 GELV_UPDATE_GALLERY_BASELINES=1 生成",
            semantics_path.display()
        )),
    }
    if problems.is_empty() {
        return Ok(());
    }
    let details = problems.join("\n");
    write_failure(case, capture, expected_image.as_ref(), &details, log);
    Err(format!(
        "{case} 基线核对失败：\n{details}\n失败产物：{}\n（同机同配置更新基线用 GELV_UPDATE_GALLERY_BASELINES=1，必须逐项审阅差异）",
        failure_root().join(case).display()
    ))
}

/// 写基线清单 `tests/baselines/manifest.json`（更新模式或文件缺失时；内容不含时间戳，确定性）。
/// 读取现有清单时同样归一化换行，归一化内容一致就不写回：这样 `core.autocrlf=true` 的全新检出
/// 不会仅因 manifest 被重写成 LF 而显示 modified。
pub(crate) fn write_manifest(capture: &ViewCapture) {
    let path = baseline_root().join("manifest.json");
    let geometry = &capture.geometry;
    let matrix: Vec<String> = scene_matrix()
        .iter()
        .map(|scene| format!("\"{}\"", scene.cell_name()))
        .collect();
    let sections: Vec<String> = section_scenes()
        .iter()
        .map(|scene| format!("\"{}\"", scene.section_case_name()))
        .collect();
    let manifest = format!(
        concat!(
            "{{\n",
            "  \"suite\": \"gelv-gallery\",\n",
            "  \"generator\": \"tests/support/gallery_harness.rs\",\n",
            "  \"update_env\": \"GELV_UPDATE_GALLERY_BASELINES=1\",\n",
            "  \"system_scale\": {},\n",
            "  \"viewport_logical\": [{}, {}],\n",
            "  \"image_size\": [{}, {}],\n",
            "  \"profiles\": [\"light\", \"dark\", \"light-high\", \"dark-high\"],\n",
            "  \"scales\": [\"100\", \"125\", \"150\", \"200\"],\n",
            "  \"matrix_cases\": [{}],\n",
            "  \"section_cases\": [{}],\n",
            "  \"comparison\": \"screenshot: same size + diff_pixels == 0（逐像素零容差）；geometry/semantics: 逐文本相等\",\n",
            "  \"failure_artifacts\": \"target/gelv-gallery-failures/<case>/\",\n",
            "  \"reduced_motion\": \"Reduced（确定性基线；完整动态效果用 --reduced-motion full 运行应用）\"\n",
            "}}\n"
        ),
        geometry.system_scale(),
        geometry.viewport_logical().width,
        geometry.viewport_logical().height,
        capture.image.width(),
        capture.image.height(),
        matrix.join(", "),
        sections.join(", ")
    );
    let existing = read_normalized_text(&path).ok();
    if existing.as_deref() != Some(manifest.as_str()) {
        let _ = fs::create_dir_all(baseline_root());
        let _ = fs::write(&path, &manifest);
    }
}

/// 矩阵 cell 用例：`<profile>-<scale>` 的概览页截图/几何/语义基线（16 个 cell 各一个测试二进制）。
pub(crate) fn run_overview_case(profile: ThemeProfile, scale: GalleryScale) {
    let scene = GalleryScene::new(profile, scale, SectionId::Overview);
    let mut session = new_session(scene);
    let _settle = session.capture().expect("概览首次捕获");
    let capture = session.capture().expect("概览基线捕获");
    let snapshot = capture
        .semantics
        .as_ref()
        .expect("ViewCapture.semantics 应由运行时语义构建填好");
    assert!(
        snapshot.nodes().iter().any(|node| {
            node.role == Role::Image && node.name.as_deref() == Some("示例图片：格律渐变色块")
        }),
        "{profile:?}@{scale:?} 概览应含信息性示例图片的 Role::Image 节点（名称取 alt）"
    );
    assert!(
        snapshot
            .nodes()
            .iter()
            .any(|node| node.role == Role::Button),
        "概览应含按钮 Button 语义节点"
    );
    assert!(capture.image.width() > 0 && capture.image.height() > 0);
    write_manifest(&capture);
    let case = scene.cell_name();
    if let Err(error) = check_or_update(&case, &capture, session.event_log()) {
        panic!("{error}");
    }
}

/// 分节用例：Light@100% 依次切换全部分节并核对截图/几何/语义基线。
pub(crate) fn run_sections_case(profile: ThemeProfile, scale: GalleryScale) {
    let mut session = new_session(GalleryScene::new(profile, scale, SectionId::Overview));
    for section in SectionId::ALL {
        let capture = capture_section(&mut session, section);
        let scene = GalleryScene::new(profile, scale, section);
        if section == SectionId::Media {
            let snapshot = capture.semantics.as_ref().expect("语义快照");
            let names: Vec<&str> = snapshot
                .nodes()
                .iter()
                .filter(|node| node.role == Role::Image)
                .filter_map(|node| node.name.as_deref())
                .collect();
            for expected in [
                "示例图片：Cover 适合",
                "示例图片：Contain 适合",
                "示例图片：Original 适合",
                "无法加载的示例图片：请检查来源",
                "示例图片：信息性名称",
            ] {
                assert!(
                    names.contains(&expected),
                    "媒体分节语义应含信息性 Image 节点「{expected}」：{names:?}"
                );
            }
            assert_eq!(
                names.len(),
                5,
                "媒体分节应有 5 个信息性 Image 节点（decorative 圆形示例不建节点）：{names:?}"
            );
        }
        write_manifest(&capture);
        if let Err(error) =
            check_or_update(&scene.section_case_name(), &capture, session.event_log())
        {
            panic!("{error}");
        }
    }
}

#[cfg(test)]
mod tests {
    #[allow(clippy::wildcard_imports)]
    use super::*;

    /// CRLF 基线归一化成 LF 后与 LF 文本相等；已经是 LF 的文本保持不变。
    #[test]
    fn line_endings_normalize_crlf_to_lf() {
        assert_eq!(
            normalize_line_endings("{\r\n  \"a\": 1\r\n}\r\n"),
            "{\n  \"a\": 1\n}\n"
        );
        assert_eq!(
            normalize_line_endings("{\n  \"a\": 1\n}\n"),
            "{\n  \"a\": 1\n}\n"
        );
    }

    /// 归一化内容一致时不改写 CRLF 基线文件（保留其换行，避免 git 误报 modified）；
    /// 内容变化时写入 LF 归一化文本。
    #[test]
    fn unchanged_crlf_baseline_stays_untouched_and_changed_content_is_written_as_lf() {
        let dir =
            std::env::temp_dir().join(format!("gelv-gallery-harness-eol-{}", std::process::id()));
        fs::create_dir_all(&dir).expect("创建临时目录");
        let path = dir.join("baseline.json");
        fs::write(&path, "{\r\n  \"a\": 1\r\n}\r\n").expect("写 CRLF 基线");

        let wrote =
            write_normalized_text_if_changed(&path, "{\n  \"a\": 1\n}\n").expect("比较归一化内容");
        assert!(!wrote, "归一化内容一致时不应改写基线文件");
        assert_eq!(
            fs::read_to_string(&path).expect("读回基线"),
            "{\r\n  \"a\": 1\r\n}\r\n",
            "一致的 CRLF 基线应原样保留"
        );

        let wrote =
            write_normalized_text_if_changed(&path, "{\n  \"a\": 2\n}\n").expect("写入新基线");
        assert!(wrote, "内容变化时应写入新基线");
        assert_eq!(
            fs::read_to_string(&path).expect("读回新基线"),
            "{\n  \"a\": 2\n}\n",
            "新基线应写为 LF 归一化文本"
        );
        let _ = fs::remove_dir_all(&dir);
    }
}
