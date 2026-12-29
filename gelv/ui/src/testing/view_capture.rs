//! 视图捕获值对象与失败产物写出（ViewCapture）。
#[allow(clippy::wildcard_imports)]
use super::*;

use std::path::Path;

use crate::UiError;
use crate::semantics::Snapshot;

use super::image_files::{CapturedImage, diff_images, save_png};
use super::view_geometry::ViewGeometry;

/// 一次视图捕获：当前帧图像、元素几何与语义树快照。
#[derive(Clone, Debug, PartialEq)]
pub struct ViewCapture {
    /// 当前帧的真实窗口截图。
    pub image: CapturedImage,
    /// 按元素身份路径报告的几何。
    pub geometry: ViewGeometry,
    /// 运行时每帧构建的确定性语义树快照（Box/Text 根也有最小语义树：Window 根 + 静态 Text 节点）。
    pub semantics: Option<Snapshot>,
}

impl ViewCapture {
    /// 与期望图像比较，并把失败诊断写成文件（父目录自动创建）。
    ///
    /// 写入：actual.png（实际图）、diff.png（差异图）、geometry.json（元素几何）、
    /// semantics.json（语义快照；不可得时为 null）、report.txt（差异统计、几何/语义可用性
    /// 与调用方提供的消息/事件日志）。返回 ImageDiff 供调用方断言。
    ///
    /// # Errors
    ///
    /// 目录创建、PNG 写盘或 JSON 写盘失败时返回 UiError。
    pub fn write_failure_artifacts(
        &self,
        dir: impl AsRef<Path>,
        expected: &CapturedImage,
        log: &[String],
    ) -> Result<ImageDiff, UiError> {
        use std::fmt::Write as _;

        let dir = dir.as_ref();
        std::fs::create_dir_all(dir).map_err(|error| {
            UiError::new(format!("创建失败产物目录失败 {}: {error}", dir.display()))
        })?;
        let diff = diff_images(expected, &self.image);
        save_png(dir.join("actual.png"), &self.image)?;
        save_png(dir.join("diff.png"), &diff.diff_image)?;
        std::fs::write(dir.join("geometry.json"), self.geometry.to_json_string())
            .map_err(|error| UiError::new(format!("写入 geometry.json 失败: {error}")))?;
        let semantics = self
            .semantics
            .as_ref()
            .map_or_else(|| "null".to_owned(), Snapshot::to_json_string);
        std::fs::write(dir.join("semantics.json"), semantics)
            .map_err(|error| UiError::new(format!("写入 semantics.json 失败: {error}")))?;
        let mut report = String::new();
        let _ = writeln!(
            report,
            "expected: {}x{}",
            expected.width(),
            expected.height()
        );
        let _ = writeln!(
            report,
            "actual: {}x{}",
            self.image.width(),
            self.image.height()
        );
        let _ = writeln!(report, "same_size: {}", diff.same_size);
        let _ = writeln!(report, "diff_pixels: {}", diff.diff_pixels);
        let _ = writeln!(report, "max_channel_diff: {}", diff.max_channel_diff);
        let _ = writeln!(report, "geometry_nodes: {}", self.geometry.nodes.len());
        let _ = writeln!(
            report,
            "semantics: {}",
            if self.semantics.is_some() {
                "present"
            } else {
                "unavailable"
            }
        );
        let _ = writeln!(report, "log:");
        for line in log {
            let _ = writeln!(report, "- {line}");
        }
        std::fs::write(dir.join("report.txt"), report)
            .map_err(|error| UiError::new(format!("写入 report.txt 失败: {error}")))?;
        Ok(diff)
    }
}
