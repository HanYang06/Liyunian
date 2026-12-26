//! 生成预检截图与证据 JSON。
//!
//! 用法（在 experiments/iced 下）：
//!   cargo run -p iced-precheck --bin screenshots -- tiny-skia evidence
//! 也接受 wgpu 作为后端名。主后端渲染后，会额外尝试另一后端做像素差异对比。

use std::collections::BTreeMap;
use std::path::PathBuf;

use iced_precheck::harness;
use iced_precheck::pages::Page;
use serde_json::{Value, json};

fn p(shot: &iced::window::Screenshot, x: f32, y: f32) -> Value {
    json!(harness::pixel(shot, x, y))
}

fn main() {
    let backend = std::env::args()
        .nth(1)
        .unwrap_or_else(|| "tiny-skia".to_owned());
    let out_dir = PathBuf::from(
        std::env::args()
            .nth(2)
            .unwrap_or_else(|| "evidence".to_owned()),
    );
    let shot_dir = out_dir.join("screenshots");
    let log_dir = out_dir.join("logs");

    let scales = [1.0_f32, 1.25, 1.5, 2.0];
    let mut pages_json = serde_json::Map::new();
    let mut first_shots: BTreeMap<String, iced::window::Screenshot> = BTreeMap::new();

    for page in Page::ALL {
        let mut page_json = serde_json::Map::new();
        for scale in scales {
            let shot = harness::render(page, 0.0, scale, Some(&backend));
            let key = format!("{}", scale);
            let hash = harness::sha256_hex(&shot.rgba);
            page_json.insert(
                key,
                json!({
                    "sha256": hash,
                    "width": shot.size.width,
                    "height": shot.size.height,
                    "scale": shot.scale_factor,
                }),
            );

            // 1x 与 2x 保存 PNG 作为证据；1.25/1.5 只记哈希，控制仓库体积。
            if scale == 1.0 || scale == 2.0 {
                let file = shot_dir.join(format!(
                    "{}-{}-{}.png",
                    page.name(),
                    match scale {
                        1.0 => "1x",
                        _ => "2x",
                    },
                    backend
                ));
                harness::save_png(&file, &shot).expect("保存 PNG");
            }
            if scale == 1.0 {
                first_shots.insert(page.name().to_owned(), shot);
            }
        }
        pages_json.insert(page.name().to_owned(), Value::Object(page_json));
    }

    // 同进程重复渲染的确定性：同一页面、同一缩放连续渲染三次比较哈希。
    let mut determinism = serde_json::Map::new();
    for page in [
        Page::Typography,
        Page::Shadows,
        Page::Overlay,
        Page::RoundedClip,
    ] {
        let mut hashes = Vec::new();
        for _ in 0..3 {
            let shot = harness::render(page, 0.0, 1.0, Some(&backend));
            hashes.push(harness::sha256_hex(&shot.rgba));
        }
        let consistent = hashes.iter().all(|hash| hash == &hashes[0]);
        determinism.insert(
            page.name().to_owned(),
            json!({ "runs": hashes, "consistent": consistent }),
        );
    }

    // 像素探针：记录关键逻辑坐标处的 RGBA，判定留给文档与读者。
    let mut probes = serde_json::Map::new();
    if let Some(shot) = first_shots.get("rounded-clip") {
        probes.insert(
            "rounded-clip".to_owned(),
            json!({
                "rounded_corner_22_22": p(shot, 22.0, 22.0),
                "rounded_corner_32_32": p(shot, 32.0, 32.0),
                "rounded_center_140_90": p(shot, 140.0, 90.0),
                "square_corner_22_186": p(shot, 22.0, 186.0),
                "square_child_60_230": p(shot, 60.0, 230.0),
                "overflow_inside_60_370": p(shot, 60.0, 370.0),
                "overflow_outside_150_370": p(shot, 150.0, 370.0),
                "overflow_outside_150_420": p(shot, 150.0, 420.0),
            }),
        );
    }
    if let Some(shot) = first_shots.get("shadows") {
        probes.insert(
            "shadows".to_owned(),
            json!({
                "canvas_700_300": p(shot, 700.0, 300.0),
                "single_inside_120_60": p(shot, 120.0, 60.0),
                "single_below_120_102": p(shot, 120.0, 102.0),
                "single_below_120_112": p(shot, 120.0, 112.0),
                "single_below_120_120": p(shot, 120.0, 120.0),
                "single_below_120_134": p(shot, 120.0, 134.0),
                "layered_below_380_102": p(shot, 380.0, 102.0),
                "layered_below_380_112": p(shot, 380.0, 112.0),
                "layered_below_380_130": p(shot, 380.0, 130.0),
                "layered_below_380_150": p(shot, 380.0, 150.0),
                "clip_inside_80_130": p(shot, 80.0, 130.0),
                "clip_shadow_80_190": p(shot, 80.0, 190.0),
                "clip_below_clip_80_208": p(shot, 80.0, 208.0),
            }),
        );
    }
    if let Some(shot) = first_shots.get("overlay") {
        probes.insert(
            "overlay".to_owned(),
            json!({
                "base_red_100_50": p(shot, 100.0, 50.0),
                "a_band_186_100": p(shot, 186.0, 100.0),
                "b_band_300_48": p(shot, 300.0, 48.0),
                "overlap_300_75": p(shot, 300.0, 75.0),
                "overlap_300_105": p(shot, 300.0, 105.0),
                "outside_400_130": p(shot, 400.0, 130.0),
            }),
        );
    }
    if let Some(shot) = first_shots.get("embed") {
        probes.insert(
            "embed".to_owned(),
            json!({
                "red_84_68": p(shot, 84.0, 68.0),
                "green_212_68": p(shot, 212.0, 68.0),
                "blue_84_164": p(shot, 84.0, 164.0),
                "white_212_164": p(shot, 212.0, 164.0),
                "canvas_286_70": p(shot, 286.0, 70.0),
            }),
        );
    }
    if let Some(shot) = first_shots.get("layout") {
        probes.insert(
            "layout".to_owned(),
            json!({
                "row_red_70_40": p(shot, 70.0, 40.0),
                "row_green_180_40": p(shot, 180.0, 40.0),
                "row_blue_330_40": p(shot, 330.0, 40.0),
                "row_orange_480_40": p(shot, 480.0, 40.0),
                "pad_border_20_100": p(shot, 20.0, 100.0),
                "pad_inner_50_110": p(shot, 50.0, 110.0),
            }),
        );
    }

    // 字体系统摘要：证明主字体与系统回退字体都在 iced 的全局字体系统里。
    let families = harness::font_families();
    let mut wanted = serde_json::Map::new();
    for needle in [
        "Fira Sans",
        "Iced-Icons",
        "Microsoft YaHei UI",
        "Microsoft YaHei",
        "Segoe UI",
        "Segoe UI Emoji",
        "Segoe UI Symbol",
        "SimSun",
    ] {
        let count: usize = families
            .iter()
            .filter(|(name, _)| name == needle)
            .map(|(_, count)| *count)
            .sum();
        wanted.insert(needle.to_owned(), json!(count));
    }

    // 另一后端对比（尽力而为）：wgpu 无头不可用时记为 null。
    let other = if backend == "tiny-skia" {
        "wgpu"
    } else {
        "tiny-skia"
    };
    let mut compare = serde_json::Map::new();
    for page in [
        Page::Typography,
        Page::RoundedClip,
        Page::Shadows,
        Page::Overlay,
        Page::Embed,
    ] {
        if let Some(other_shot) = harness::try_render(page, 0.0, 1.0, Some(other)) {
            let owned = harness::render(page, 0.0, 1.0, Some(&backend));
            let same_size = owned.size == other_shot.size;
            let (different, total, max) = if same_size {
                harness::diff_stats(&owned.rgba, &other_shot.rgba)
            } else {
                (0, 0, 0)
            };
            let file = shot_dir.join(format!("{}-1x-compare-{}.png", page.name(), other));
            let _ = harness::save_png(&file, &other_shot);
            compare.insert(
                page.name().to_owned(),
                json!({
                    "other_backend": other,
                    "same_size": same_size,
                    "different_pixels": different,
                    "total_abs_diff": total,
                    "max_channel_diff": max,
                }),
            );
        } else {
            compare.insert(
                page.name().to_owned(),
                json!({ "other_backend": other, "available": false }),
            );
        }
    }

    let report = json!({
        "backend": backend,
        "pages": Value::Object(pages_json),
        "determinism": Value::Object(determinism),
        "pixel_probes": Value::Object(probes),
        "fonts": {
            "total_family_names": families.len(),
            "wanted": Value::Object(wanted),
        },
        "backend_compare": Value::Object(compare),
    });

    let log_file = log_dir.join(format!("screenshots-{backend}.json"));
    harness::write_json(&log_file, &report).expect("写入证据 JSON");
    println!(
        "{}",
        serde_json::to_string_pretty(&report).expect("序列化证据")
    );
    eprintln!("wrote {}", log_file.display());
}
