//! 基准辅助：分位数统计与把测量写到 `evidence/arena/analysis/`。

use std::path::PathBuf;

use serde_json::Value;

/// 统计一组毫秒样本：count / avg / p50 / p95 / max / min。
pub fn summarize_ms(samples: &[f64]) -> Value {
    if samples.is_empty() {
        return serde_json::json!({ "count": 0, "avg": null, "p50": null, "p95": null, "max": null, "min": null });
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(|a, b| a.total_cmp(b));
    let n = sorted.len();
    let avg = sorted.iter().sum::<f64>() / n as f64;
    let pct = |p: f64| -> f64 {
        let rank = ((n as f64 - 1.0) * p).round() as usize;
        sorted[rank.min(n - 1)]
    };
    serde_json::json!({
        "count": n,
        "avg": avg,
        "p50": pct(0.50),
        "p95": pct(0.95),
        "max": sorted[n - 1],
        "min": sorted[0],
    })
}

/// 写到 `evidence/arena/analysis/<name>`，返回路径。
pub fn write_arena_json(name: &str, value: &Value) -> PathBuf {
    let dir = crate::evidence_dir("arena").join("analysis");
    std::fs::create_dir_all(&dir).expect("创建 arena analysis 目录失败");
    let path = dir.join(name);
    std::fs::write(
        &path,
        serde_json::to_string_pretty(value).expect("序列化 JSON 失败"),
    )
    .expect("写 arena JSON 失败");
    path
}
