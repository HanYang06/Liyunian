//! 图标源生成器与校验的纯 CPU 测试：14 个真实源通过，构造的坏源被拒绝并给出可读错误。
#![allow(clippy::too_many_lines)]

use std::fs;
use std::path::{Path, PathBuf};

#[path = "../icon_gen.rs"]
mod icon_gen;

fn assets_dir() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets/icons")
}

/// 把真实资产目录复制到独立临时目录，返回目录路径（测试结束由调用方清理）。
fn copy_assets(test: &str) -> PathBuf {
    let dir = std::env::temp_dir().join(format!("gelv-icons-{}-{test}", std::process::id()));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(dir.join("src")).expect("创建临时资产目录");
    let source = assets_dir();
    fs::copy(source.join("registry.json"), dir.join("registry.json")).expect("复制 registry.json");
    for entry in fs::read_dir(source.join("src")).expect("读取源目录") {
        let entry = entry.expect("源目录项");
        let name = entry.file_name();
        fs::copy(entry.path(), dir.join("src").join(name)).expect("复制 SVG");
    }
    dir
}

fn cleanup(dir: &Path) {
    let _ = fs::remove_dir_all(dir);
}

/// 读取并修改 registry.json 的 JSON 值后写回。
fn edit_registry(dir: &Path, edit: impl FnOnce(&mut serde_json::Value)) {
    let path = dir.join("registry.json");
    let text = fs::read_to_string(&path).expect("读取 registry.json");
    let mut value: serde_json::Value =
        serde_json::from_str(&text).expect("registry.json 必须是合法 JSON");
    edit(&mut value);
    fs::write(
        &path,
        serde_json::to_string_pretty(&value).expect("序列化 registry.json"),
    )
    .expect("写回 registry.json");
}

fn replace_in_file(path: &Path, old: &str, new: &str) {
    let text = fs::read_to_string(path).expect("读取资产文件");
    assert!(text.contains(old), "夹具应包含 `{old}`");
    fs::write(path, text.replacen(old, new, 1)).expect("写回资产文件");
}

/// 运行生成器并断言失败，且错误集合里存在同时包含全部关键词的一条（可读错误带图标名与原因）。
fn expect_error(dir: &Path, keywords: &[&str]) {
    let result = icon_gen::generate(dir);
    let Err(errors) = result else {
        panic!("坏源必须被拒绝（期望错误含 {keywords:?}）");
    };
    assert!(
        errors
            .iter()
            .any(|error| keywords.iter().all(|keyword| error.contains(keyword))),
        "期望某条错误同时包含 {keywords:?}，实际错误：\n{}",
        errors.join("\n")
    );
}

#[test]
fn real_assets_pass_and_generation_is_deterministic() {
    let first = icon_gen::generate(&assets_dir()).expect("14 个真实图标源必须通过校验");
    let second = icon_gen::generate(&assets_dir()).expect("第二次生成也必须成功");
    assert_eq!(first, second, "生成结果必须确定");
    assert_eq!(
        first
            .icons
            .iter()
            .map(|icon| icon.name.as_str())
            .collect::<Vec<_>>(),
        icon_gen::EXPECTED_NAMES.to_vec()
    );
    assert_eq!(first.icons.len(), 14);
    let table = icon_gen::render_table(&first);
    assert!(table.contains("const ICON_GEOMETRIES: [IconGeometry; 14]"));
    assert!(table.contains("Icon::MoreHorizontal"));
    assert!(table.contains("IconShape::StrokeCircle { cx: 12.0, cy: 12.0, r: 9.0 }"));
    assert!(table.contains("IconShape::FilledCircle { cx: 19.0, cy: 12.0, r: 2.0 }"));
    assert_eq!(table, icon_gen::render_table(&second));
}

#[test]
fn out_of_bounds_ink_is_rejected() {
    let dir = copy_assets("bounds");
    replace_in_file(
        &dir.join("src/check.svg"),
        "M5 12L10 17L19 7",
        "M1 12L10 17L19 7",
    );
    expect_error(&dir, &["check", "越界"]);
    cleanup(&dir);
}

#[test]
fn illegal_element_is_rejected() {
    let dir = copy_assets("element");
    replace_in_file(
        &dir.join("src/plus.svg"),
        "</svg>",
        "  <rect x=\"4\" y=\"4\" width=\"16\" height=\"16\"/>\n</svg>",
    );
    expect_error(&dir, &["plus", "非法元素", "rect"]);
    cleanup(&dir);
}

#[test]
fn illegal_attributes_style_transform_and_events_are_rejected() {
    let dir = copy_assets("attrs");
    replace_in_file(
        &dir.join("src/minus.svg"),
        "<path d=\"M5 12H19\"/>",
        "<path d=\"M5 12H19\" style=\"stroke:red\"/>",
    );
    expect_error(&dir, &["minus", "不允许属性", "style"]);
    cleanup(&dir);
    let dir = copy_assets("transform");
    replace_in_file(
        &dir.join("src/plus.svg"),
        "<path d=\"M5 12H19\"/>",
        "<path d=\"M5 12H19\" transform=\"rotate(90 12 12)\"/>",
    );
    expect_error(&dir, &["plus", "transform"]);
    cleanup(&dir);
    let dir = copy_assets("event");
    replace_in_file(
        &dir.join("src/close.svg"),
        "<path d=\"M6 6L18 18\"/>",
        "<path d=\"M6 6L18 18\" onclick=\"alert(1)\"/>",
    );
    expect_error(&dir, &["close", "onclick"]);
    cleanup(&dir);
}

#[test]
fn root_stroke_convention_and_canvas_are_validated() {
    let dir = copy_assets("stroke");
    replace_in_file(
        &dir.join("src/plus.svg"),
        "stroke-width=\"2\"",
        "stroke-width=\"3\"",
    );
    expect_error(&dir, &["plus", "stroke-width", "2"]);
    cleanup(&dir);
    let dir = copy_assets("viewbox");
    replace_in_file(
        &dir.join("src/plus.svg"),
        "viewBox=\"0 0 24 24\"",
        "viewBox=\"0 0 20 20\"",
    );
    expect_error(&dir, &["plus", "viewBox"]);
    cleanup(&dir);
    let dir = copy_assets("rootattr");
    replace_in_file(
        &dir.join("src/plus.svg"),
        "stroke-linejoin=\"round\">",
        "stroke-linejoin=\"round\" style=\"color:red\">",
    );
    expect_error(&dir, &["plus", "根元素不允许属性", "style"]);
    cleanup(&dir);
}

#[test]
fn invalid_path_data_and_filled_path_are_rejected() {
    let dir = copy_assets("command");
    replace_in_file(
        &dir.join("src/check.svg"),
        "M5 12L10 17L19 7",
        "M5 12C10 17 19 7 19 7",
    );
    expect_error(&dir, &["check", "不支持的路径命令", "C"]);
    cleanup(&dir);
    let dir = copy_assets("filledpath");
    replace_in_file(
        &dir.join("src/check.svg"),
        "<path d=\"M5 12L10 17L19 7\"/>",
        "<path d=\"M5 12L10 17L19 7\" fill=\"currentColor\"/>",
    );
    expect_error(&dir, &["check", "path", "fill=none"]);
    cleanup(&dir);
    let dir = copy_assets("fillvalue");
    replace_in_file(
        &dir.join("src/plus.svg"),
        "<path d=\"M5 12H19\"/>",
        "<path d=\"M5 12H19\" fill=\"red\"/>",
    );
    expect_error(&dir, &["plus", "fill", "none", "currentColor"]);
    cleanup(&dir);
}

#[test]
fn solid_dot_diameter_and_integer_stems_are_validated() {
    let dir = copy_assets("dot");
    replace_in_file(
        &dir.join("src/more-horizontal.svg"),
        "<circle cx=\"19\" cy=\"12\" r=\"2\" fill=\"currentColor\" stroke=\"none\"/>",
        "<circle cx=\"19\" cy=\"12\" r=\"3\" fill=\"currentColor\" stroke=\"none\"/>",
    );
    expect_error(&dir, &["more-horizontal", "实心点直径", "3–4"]);
    cleanup(&dir);
    let dir = copy_assets("stem");
    replace_in_file(&dir.join("src/minus.svg"), "M5 12H19", "M5 11.5H19");
    expect_error(&dir, &["minus", "水平主干", "整数坐标"]);
    cleanup(&dir);
    let dir = copy_assets("strokecircle");
    replace_in_file(&dir.join("src/search.svg"), "r=\"7\"", "r=\"7.5\"");
    expect_error(&dir, &["search", "描边圆", "整数坐标"]);
    cleanup(&dir);
}

#[test]
fn keyline_shapes_are_validated() {
    // info 的圆形关键线必须是 r=9（外缘直径 20）。
    let dir = copy_assets("keyline-circle");
    replace_in_file(
        &dir.join("src/info.svg"),
        "<circle cx=\"12\" cy=\"12\" r=\"9\"/>",
        "<circle cx=\"12\" cy=\"12\" r=\"8\"/>",
    );
    expect_error(&dir, &["info", "关键线", "直径 20"]);
    cleanup(&dir);
    // warning 的三角形关键线必须落在 20×20 内容区内（外缘 [2,22]×[2,22]）。
    let dir = copy_assets("keyline-warning");
    replace_in_file(
        &dir.join("src/warning.svg"),
        "M12 3L21 21H3Z",
        "M12 4L20 20H4Z",
    );
    expect_error(&dir, &["warning", "关键线", "三角形"]);
    cleanup(&dir);
    // 普通图标的墨迹外接范围必须居中于画布中心。
    let dir = copy_assets("center");
    replace_in_file(&dir.join("src/minus.svg"), "M5 12H19", "M7 12H19");
    expect_error(&dir, &["minus", "中心"]);
    cleanup(&dir);
}

#[test]
fn names_format_uniqueness_and_registry_sync_are_validated() {
    // 坏名字（大写）与 source 不一致。
    let dir = copy_assets("badname");
    edit_registry(&dir, |value| {
        value["icons"][0]["name"] = serde_json::Value::from("Check");
    });
    expect_error(&dir, &["Check", "图标名", "非法"]);
    cleanup(&dir);
    // 重复名字。
    let dir = copy_assets("duplicate");
    edit_registry(&dir, |value| {
        value["icons"][1]["name"] = serde_json::Value::from("check");
    });
    expect_error(&dir, &["check", "重复"]);
    cleanup(&dir);
    // 登记项缺失（删掉 minus）。
    let dir = copy_assets("missing-entry");
    edit_registry(&dir, |value| {
        let list = value["icons"].as_array_mut().expect("icons 数组");
        list.remove(1);
    });
    expect_error(&dir, &["缺少图标", "minus"]);
    cleanup(&dir);
    // 登记项字段缺失。
    let dir = copy_assets("missing-field");
    edit_registry(&dir, |value| {
        value["icons"][2]
            .as_object_mut()
            .expect("对象")
            .remove("description");
    });
    expect_error(&dir, &["close", "缺少非空字段", "description"]);
    cleanup(&dir);
    // 登记表包含规格外名字。
    let dir = copy_assets("extra-name");
    edit_registry(&dir, |value| {
        value["icons"][13]["name"] = serde_json::Value::from("alert");
    });
    expect_error(&dir, &["alert", "规格外名字"]);
    cleanup(&dir);
}

#[test]
fn missing_and_unregistered_files_are_rejected() {
    let dir = copy_assets("missing-file");
    fs::remove_file(dir.join("src/close.svg")).expect("删除 close.svg");
    expect_error(&dir, &["缺少图标源文件", "src/close.svg"]);
    cleanup(&dir);
    let dir = copy_assets("extra-file");
    fs::copy(dir.join("src/check.svg"), dir.join("src/extra.svg")).expect("复制为未登记 SVG");
    expect_error(&dir, &["未登记的 SVG", "extra.svg"]);
    cleanup(&dir);
    let dir = copy_assets("corrupt-xml");
    fs::write(
        dir.join("src/plus.svg"),
        "<svg viewBox=\"0 0 24 24\"><path d=\"M5 12H19\"></svg>",
    )
    .expect("写入损坏 SVG");
    expect_error(&dir, &["plus", "XML"]);
    cleanup(&dir);
}
