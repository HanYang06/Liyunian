#![allow(
    clippy::doc_markdown,
    clippy::doc_lazy_continuation,
    clippy::assert_is_empty,
    clippy::float_cmp,
    clippy::cast_precision_loss,
    clippy::items_after_statements
)]
//! 排版层算法测试：确定性 mock shaper 下的断行、省略、对齐、基线与测量。
//!
//! MockShaper 的度量规则（与真实字体无关、纯确定性）：
//! - ASCII 与省略号 U+2026 每个码点 0.5em；CJK/全角/emoji 基码点（码位 >= 0x2000）1em；
//! - 其余非 ASCII 码点 0.75em；VS15/VS16/ZWJ/keycap 组合符与肤色修饰符 0em；
//! - 每个 run 的 height = 1.2em、baseline = 0.9em（空串也返回这组 strut 度量）。
//! 排版核心在每个 grapheme cluster 的推进宽度上再加 tracking（dp）。

use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

use gelv_theme::{ThemeBundle, ThemeProfile, ThemeSource};
use gelv_token::{CssAdapter, KvAdapter};
use gelv_ui::typography::{
    FontCatalog, ShapeRequest, ShapeResult, Shaper, TextLayout, TextLayoutRequest, TextRole,
    TextTone, TypographyError, layout_text, resolve_text_style, segment_text,
};
use gelv_ui::{Text, TextAlign, TextOverflow, Theme, WrapStrategy};

fn repo_root() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("..")
}

fn catalog() -> &'static FontCatalog {
    static CATALOG: OnceLock<FontCatalog> = OnceLock::new();
    CATALOG.get_or_init(|| {
        FontCatalog::from_bundled_dir(repo_root().join("assets").join("fonts"))
            .expect("real assets catalog")
    })
}

fn theme() -> &'static Theme {
    static THEME: OnceLock<Theme> = OnceLock::new();
    THEME.get_or_init(|| {
        let adapter: Arc<dyn KvAdapter> = Arc::new(CssAdapter);
        let bundle = ThemeBundle::from_theme_dir(repo_root().join("themes"), &adapter);
        Theme::prepare(&bundle, ThemeProfile::Light).expect("real theme prepares")
    })
}

/// 用真实 themes/ 文本构造一份改了 tracking 的主题（验证字距参与宽度与断行）。
fn theme_with_tracking(tracking: &str) -> Theme {
    let root = repo_root();
    let base = std::fs::read_to_string(root.join("themes/base.css")).expect("base.css");
    assert!(
        base.contains("tracking: 0dp"),
        "base.css 应包含 type.* 的跟踪字距"
    );
    let base = base.replace("tracking: 0dp", &format!("tracking: {tracking}"));
    let mut bundle = ThemeBundle::new(ThemeSource::css_inline("base", "base.css", base));
    for profile in ThemeProfile::ALL {
        let path = root.join("themes").join(format!("{}.css", profile.name()));
        let text = std::fs::read_to_string(&path).expect("profile css");
        bundle = bundle.with_profile(
            profile,
            ThemeSource::css_inline(profile.name(), path.display().to_string(), text),
        );
    }
    Theme::prepare(&bundle, ThemeProfile::Light).expect("tracking theme prepares")
}

#[derive(Clone, Debug)]
struct Call {
    text: String,
    family: String,
    weight: u16,
}

#[derive(Default)]
struct MockShaper {
    calls: Vec<Call>,
}

fn char_width(code: char, size: f64) -> f64 {
    let value = code as u32;
    if matches!(code, '\u{FE0F}' | '\u{FE0E}' | '\u{200D}' | '\u{20E3}')
        || (0x1F3FB..=0x1F3FF).contains(&value)
        || matches!(value, 0x0300..=0x036F | 0x1AB0..=0x1AFF | 0x1DC0..=0x1DFF | 0x20D0..=0x20FF)
    {
        0.0
    } else if code == '…' || value < 0x80 {
        0.5 * size
    } else if value >= 0x2000 {
        size
    } else {
        0.75 * size
    }
}

impl Shaper for MockShaper {
    fn shape(&mut self, request: &ShapeRequest<'_>) -> ShapeResult {
        self.calls.push(Call {
            text: request.text.to_owned(),
            family: request.family.to_owned(),
            weight: request.weight,
        });
        let width: f64 = request
            .text
            .chars()
            .map(|code| char_width(code, request.size_dp))
            .sum();
        ShapeResult {
            width,
            height: request.size_dp * 1.2,
            baseline: request.size_dp * 0.9,
        }
    }
}

fn body(text: &str) -> TextLayoutRequest {
    TextLayoutRequest::new(TextRole::Body, text)
}

fn measure(request: &TextLayoutRequest, shaper: &mut MockShaper) -> TextLayout {
    layout_text(shaper, catalog(), theme(), request).expect("layout must succeed")
}

fn measure_plain(request: &TextLayoutRequest) -> TextLayout {
    let mut shaper = MockShaper::default();
    measure(request, &mut shaper)
}

fn line_baseline(line_height: f64, size: f64) -> f64 {
    (line_height - 1.2 * size) / 2.0 + 0.9 * size
}

#[test]
fn word_wrap_breaks_at_spaces_and_keeps_punctuation_with_previous_text() {
    let request = body("hello world").max_width(45.0);
    let layout = measure_plain(&request);
    assert_eq!(layout.lines.len(), 2, "{:?}", layout.lines);
    assert_eq!(layout.lines[0].text, "hello ");
    assert_eq!(
        layout.lines[0].width, 42.0,
        "hello + space = 6 * 0.5em * 14 + 0"
    );
    assert_eq!(layout.lines[1].text, "world");
    assert_eq!(layout.lines[1].width, 35.0);
    assert_eq!(layout.content_width, 42.0);
    assert_eq!(layout.size.width, 45.0);
    assert_eq!(layout.size.height, 44.0);
    assert!(!layout.truncated);

    // CJK：逗号不落行首，句号跟随前文；不允许在“好”和“，”之间断。
    let cjk = body("你好，世界。").max_width(50.0);
    let layout = measure_plain(&cjk);
    assert_eq!(layout.lines.len(), 2, "{:?}", layout.lines);
    assert_eq!(layout.lines[0].text, "你好，");
    assert_eq!(layout.lines[1].text, "世界。");
    assert_eq!(layout.content_width, 42.0);

    // 常见禁则：任意宽度下，行首不出现收尾标点，行尾不出现起始标点，且不丢字。
    let text = "今天天气很好，我们去公园吧！（真的吗？）“是”的。";
    let closing = [
        '，', '。', '！', '？', '、', '；', '：', '）', '》', '”', '’',
    ];
    let opening = ['（', '《', '“', '‘'];
    for width in 14..=220 {
        let request = body(text).max_width(f64::from(width));
        let mut shaper = MockShaper::default();
        let layout = layout_text(&mut shaper, catalog(), theme(), &request).expect("layout");
        let joined: String = layout.lines.iter().map(|line| line.text.as_str()).collect();
        assert_eq!(joined, text, "width {width}: 换行不得修改或丢字");
        for (index, line) in layout.lines.iter().enumerate() {
            assert!(!line.text.is_empty(), "width {width}: 不应产生空行");
            let first = line.text.chars().next().expect("non-empty");
            let last = line.text.chars().last().expect("non-empty");
            assert!(
                !closing.contains(&first),
                "width {width}: line {index} 以收尾标点 {:?} 开头 ({:?})",
                first,
                line.text
            );
            assert!(
                !opening.contains(&last),
                "width {width}: line {index} 以起始标点 {:?} 结尾 ({:?})",
                last,
                line.text
            );
        }
    }
}

#[test]
fn word_wrap_does_not_hard_cut_unbreakable_runs() {
    let long = "abcdefghijklmnopqrstuvwxyz0123456789";
    let request = body(long).max_width(60.0);
    let layout = measure_plain(&request);
    assert_eq!(layout.lines.len(), 1, "Word 不对不可断的长串硬切");
    assert_eq!(layout.lines[0].text, long);
    assert_eq!(layout.lines[0].width, 36.0 * 7.0);
    assert!(layout.content_width > 60.0);
    assert_eq!(layout.size.width, 60.0);
    assert!(!layout.truncated);
    assert!(!layout.lines[0].ellipsized);

    // 同一长串 + Ellipsis：在预算内截断并放真正的省略号。
    let ellipsis = body(long).max_width(60.0).overflow(TextOverflow::Ellipsis);
    let layout = measure_plain(&ellipsis);
    assert_eq!(layout.lines.len(), 1);
    let line = &layout.lines[0];
    assert!(line.ellipsized);
    assert!(layout.truncated);
    assert_eq!(line.text, "abcdefg…");
    assert_eq!(line.width, 56.0, "7 个字母 49 + 省略号 7");
    assert!(line.width <= 60.0);
    assert_eq!((line.source_start, line.source_end), (0, 7));
    assert_eq!(line.runs.len(), 2);
    assert_eq!(line.runs[0].text, "abcdefg");
    assert_eq!(line.runs[0].width, 49.0);
    let ellipsis_run = &line.runs[1];
    assert!(ellipsis_run.ellipsis);
    assert_eq!(ellipsis_run.text, "…");
    assert_eq!(ellipsis_run.width, 7.0);
    assert_eq!(ellipsis_run.family, "Inter");
    assert_eq!(ellipsis_run.kind, gelv_ui::typography::RunKind::Text);
    assert_eq!(ellipsis_run.start, 7);
    assert_eq!(ellipsis_run.end, 7);
}

#[test]
fn anywhere_breaks_between_graphemes_and_never_inside_them() {
    // 组合音标：e + U+0301 是一个簇，Anywhere 也不能拆开。
    let request = body("e\u{301}e\u{301}e\u{301}")
        .wrap(WrapStrategy::Anywhere)
        .max_width(10.0);
    let layout = measure_plain(&request);
    assert_eq!(layout.lines.len(), 3, "{:?}", layout.lines);
    for line in &layout.lines {
        assert_eq!(line.text, "e\u{301}");
        assert_eq!(line.width, 7.0);
    }
    assert_eq!(layout.size.height, 66.0);

    // ZWJ 序列是一个簇：两枚家庭 emoji 在 max_width 60 下各占一行，绝不拆开。
    let z = "👨‍👩‍👧‍👦";
    let text = format!("{z}{z}");
    let request = body(&text).wrap(WrapStrategy::Anywhere).max_width(60.0);
    let layout = measure_plain(&request);
    assert_eq!(layout.lines.len(), 2);
    assert_eq!(layout.lines[0].text, z);
    assert_eq!(layout.lines[1].text, z);
    assert_eq!(layout.lines[0].width, 56.0, "4 个 emoji 基码点各 1em");
    assert_eq!(layout.content_width, 56.0);

    // 单簇比预算宽：仍然独自成行，不切簇、不丢字。
    let request = body("中").wrap(WrapStrategy::Anywhere).max_width(5.0);
    let layout = measure_plain(&request);
    assert_eq!(layout.lines.len(), 1);
    assert_eq!(layout.lines[0].text, "中");
    assert_eq!(layout.lines[0].width, 14.0);
    assert_eq!(layout.size.width, 5.0);
    assert_eq!(layout.content_width, 14.0);

    let request = body("abcdefghij")
        .wrap(WrapStrategy::Anywhere)
        .max_width(15.0);
    let layout = measure_plain(&request);
    let texts: Vec<&str> = layout.lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, vec!["ab", "cd", "ef", "gh", "ij"]);
    assert!(layout.lines.iter().all(|line| line.width == 14.0));
}

#[test]
fn nowrap_clip_and_ellipsis_combinations() {
    // NoWrap + Clip：单行超出预算，内容不裁剪，汇报宽度取预算、内容宽度取实际。
    let request = body("abcdefghij")
        .wrap(WrapStrategy::NoWrap)
        .max_width(35.0);
    let layout = measure_plain(&request);
    assert_eq!(layout.lines.len(), 1);
    assert_eq!(layout.lines[0].text, "abcdefghij");
    assert_eq!(layout.lines[0].width, 70.0);
    assert_eq!(layout.content_width, 70.0);
    assert_eq!(layout.size.width, 35.0);
    assert_eq!(layout.size.height, 22.0);
    assert!(!layout.truncated);
    assert!(!layout.lines[0].ellipsized);
    assert_eq!(layout.lines[0].runs.len(), 1);
    assert_eq!(layout.lines[0].runs[0].text, "abcdefghij");

    // NoWrap + Ellipsis：恰好把省略号放进预算（4 字母 28 + 7 = 35）。
    let request = body("abcdefghij")
        .wrap(WrapStrategy::NoWrap)
        .max_width(35.0)
        .overflow(TextOverflow::Ellipsis);
    let layout = measure_plain(&request);
    let line = &layout.lines[0];
    assert!(line.ellipsized && layout.truncated);
    assert_eq!(line.text, "abcd…");
    assert_eq!(line.width, 35.0);
    assert!(line.width <= 35.0);
    assert_eq!(line.runs.len(), 2);
    assert_eq!(line.runs[0].text, "abcd");
    assert!(line.runs[1].ellipsis);
    assert_eq!(line.runs[1].text, "…");
    assert_eq!(line.source_end, 4);
    assert_eq!(layout.size.width, 35.0);

    // 预算连省略号都放不下：不画省略号、整行清空，仍标记截断。
    let request = body("abc")
        .wrap(WrapStrategy::NoWrap)
        .max_width(5.0)
        .overflow(TextOverflow::Ellipsis);
    let layout = measure_plain(&request);
    let line = &layout.lines[0];
    assert_eq!(line.text, "");
    assert_eq!(line.width, 0.0);
    assert!(!line.ellipsized);
    assert!(line.runs.is_empty());
    assert!(layout.truncated);
    assert_eq!(layout.size.width, 5.0);
    assert_eq!(layout.size.height, 22.0);
}

#[test]
fn newline_preservation_switch_and_paragraph_behavior() {
    // 保留换行（Word 默认通过 Text 推导为 true）：硬换行成行。
    let layout = measure_plain(&body("ab\ncd"));
    let texts: Vec<&str> = layout.lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, vec!["ab", "cd"]);
    assert_eq!(layout.size.height, 44.0);
    assert_eq!(layout.content_width, 14.0);

    // 不保留换行：换行被丢弃，只在需要时作为可选断点。
    let request = body("ab\ncd").preserve_newlines(false);
    let layout = measure_plain(&request);
    assert_eq!(layout.lines.len(), 1);
    assert_eq!(layout.lines[0].text, "abcd");
    assert_eq!(layout.lines[0].width, 28.0);

    let request = body("ab\ncd").preserve_newlines(false).max_width(14.0);
    let layout = measure_plain(&request);
    let texts: Vec<&str> = layout.lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(
        texts,
        vec!["ab", "cd"],
        "丢弃的换行位置可成为断点，但不会渲染出换行或空格"
    );
    assert_eq!(layout.lines[0].width, 14.0);
    assert_eq!(layout.lines[1].width, 14.0);

    // Text 的 wrap 决定 preserve_newlines：NoWrap 单行标签丢弃换行，Word/Anywhere 保留。
    let no_wrap = Text::body("ab\ncd").wrap(WrapStrategy::NoWrap);
    assert!(!no_wrap.request(None).preserve_newlines);
    let mut shaper = MockShaper::default();
    let layout = no_wrap
        .layout(&mut shaper, catalog(), theme(), None)
        .expect("layout");
    assert_eq!(layout.lines.len(), 1);
    assert_eq!(layout.lines[0].text, "abcd");

    // 保留换行时空段成空行：a\n\nb → 3 行，中间是空行（行高不变、无运行、基线取 strut）。
    let layout = measure_plain(&body("a\n\nb"));
    let texts: Vec<&str> = layout.lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, vec!["a", "", "b"]);
    assert_eq!(layout.lines.len(), 3);
    assert_eq!(layout.size.height, 66.0);
    assert_eq!(layout.content_width, 7.0);
    assert_eq!(layout.size.width, 7.0);
    let empty = &layout.lines[1];
    assert!(empty.runs.is_empty());
    assert_eq!(empty.width, 0.0);
    assert_eq!(empty.height, 22.0);
    assert_eq!(empty.baseline, line_baseline(22.0, 14.0));
    assert_eq!((empty.source_start, empty.source_end), (2, 2));
    assert_eq!(empty.top, 22.0);

    // 换行符本身也是段落边界；尾随换行产生尾随空行。
    let layout = measure_plain(&body("a\n"));
    let texts: Vec<&str> = layout.lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, vec!["a", ""]);
}

#[test]
fn max_lines_clip_and_ellipsis() {
    let text = "aaaa\nbbbb\ncccc\ndddd";
    // Clip：只保留前 max_lines 行，不改文字，不画省略号。
    let request = body(text).max_lines(2);
    let layout = measure_plain(&request);
    let texts: Vec<&str> = layout.lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, vec!["aaaa", "bbbb"]);
    assert!(layout.truncated);
    assert_eq!(layout.size.height, 44.0);
    assert_eq!(layout.content_width, 28.0);
    assert_eq!(layout.size.width, 28.0);
    assert!(layout.lines.iter().all(|line| !line.ellipsized));

    // Ellipsis + max_lines（无宽度约束）：末行追加省略号，语义文本不变。
    let request = body(text).max_lines(2).overflow(TextOverflow::Ellipsis);
    let layout = measure_plain(&request);
    let texts: Vec<&str> = layout.lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, vec!["aaaa", "bbbb…"]);
    assert!(layout.truncated);
    assert!(!layout.lines[0].ellipsized);
    let last = &layout.lines[1];
    assert!(last.ellipsized);
    assert_eq!(last.width, 35.0);
    assert_eq!(layout.content_width, 35.0);
    assert_eq!(layout.size.width, 35.0);
    assert_eq!(layout.size.height, 44.0);
    assert_eq!(last.runs.len(), 2);
    assert_eq!(last.runs[0].text, "bbbb");
    assert!(last.runs[1].ellipsis);
    assert_eq!(last.runs[1].text, "…");
    assert_eq!(last.source_start, 5);
    assert_eq!(last.source_end, 9, "省略号不计入语义来源范围");

    // Ellipsis + max_lines + 宽度预算：为省略号腾出预算（bbbb 28 + 7 > 30 → bbb 21 + 7 = 28）。
    let request = body(text)
        .max_lines(2)
        .max_width(30.0)
        .overflow(TextOverflow::Ellipsis);
    let layout = measure_plain(&request);
    let texts: Vec<&str> = layout.lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, vec!["aaaa", "bbb…"]);
    assert!(layout.lines[1].ellipsized);
    assert_eq!(layout.lines[1].width, 28.0);
    assert!(layout.lines.iter().all(|line| line.width <= 30.0));
    assert_eq!(layout.size.width, 30.0);
    assert_eq!(layout.size.height, 44.0);
    assert_eq!(layout.lines[1].source_end, 8);

    // Clip + max_lines + 宽度：行内都放得下，只丢行不改字。
    let request = body(text)
        .max_lines(2)
        .max_width(30.0)
        .overflow(TextOverflow::Clip);
    let layout = measure_plain(&request);
    let texts: Vec<&str> = layout.lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(texts, vec!["aaaa", "bbbb"]);
    assert!(layout.truncated);
    assert!(layout.lines.iter().all(|line| !line.ellipsized));
}

#[test]
fn ellipsis_trims_every_over_budget_line_even_before_the_last() {
    // 第一行是不可断的长串（超预算），第二行是短词；Ellipsis 下两行都在预算内。
    let request = body("abcdefghij klm")
        .max_width(40.0)
        .overflow(TextOverflow::Ellipsis);
    let layout = measure_plain(&request);
    assert_eq!(layout.lines.len(), 2, "{:?}", layout.lines);
    let first = &layout.lines[0];
    let second = &layout.lines[1];
    assert!(first.ellipsized, "第一行超出预算也要省略号收尾");
    assert!(!second.ellipsized, "第二行放得下，不加省略号");
    assert_eq!(second.text, "klm");
    assert!(first.width <= 40.0 && second.width <= 40.0);
    assert_eq!(first.text, "abcd…");
    assert_eq!(first.width, 35.0);
    assert!(layout.truncated);
    // 省略号只出现一次，且在行尾。
    assert_eq!(first.text.matches('…').count(), 1);
    assert!(first.text.ends_with('…'));
}

#[test]
fn alignment_offsets_use_max_width_or_widest_line() {
    for (align, expected) in [
        (TextAlign::Start, 0.0),
        (TextAlign::Center, (100.0 - 21.0) / 2.0),
        (TextAlign::End, 100.0 - 21.0),
    ] {
        let request = body("abc").align(align).max_width(100.0);
        let layout = measure_plain(&request);
        assert_eq!(layout.lines.len(), 1);
        assert_eq!(layout.lines[0].offset_x, expected, "{align:?}");
        assert_eq!(layout.lines[0].width, 21.0);
        assert_eq!(layout.size.width, 100.0);
        assert_eq!(layout.content_width, 21.0);
    }
    // 没有 max_width：参考宽度是最宽行（abcd 28），短行相对它对齐。
    for (align, expected_second) in [
        (TextAlign::Start, 0.0),
        (TextAlign::Center, (28.0 - 14.0) / 2.0),
        (TextAlign::End, 28.0 - 14.0),
    ] {
        let request = body("abcd\nab").align(align);
        let layout = measure_plain(&request);
        assert_eq!(layout.size.width, 28.0);
        assert_eq!(layout.lines[0].offset_x, 0.0, "{align:?} 最长行");
        assert_eq!(layout.lines[1].offset_x, expected_second, "{align:?} 短行");
    }
    // 居中对齐的溢出时不裁剪，偏移为负（绘制在左侧溢出，不改变行宽）。
    let request = body("abcdefghij")
        .wrap(WrapStrategy::NoWrap)
        .align(TextAlign::Center)
        .max_width(35.0);
    let layout = measure_plain(&request);
    assert_eq!(layout.lines[0].offset_x, (35.0 - 70.0) / 2.0);
    assert_eq!(layout.lines[0].width, 70.0);
}

#[test]
fn baselines_measurements_and_strut_follow_style_line_height() {
    // Body 14/22：mock ascent=12.6、descent=4.2；半行距 (22-16.8)/2=2.6；基线 15.2。
    let layout = measure_plain(&body("a\n\nb"));
    assert_eq!(layout.lines[0].top, 0.0);
    assert_eq!(layout.lines[1].top, 22.0);
    assert_eq!(layout.lines[2].top, 44.0);
    for line in &layout.lines {
        assert_eq!(line.height, 22.0);
        assert_eq!(line.baseline, 15.2, "半行距 + 最大基线");
    }
    assert_eq!(layout.first_baseline, Some(15.2));
    assert_eq!(layout.size.height, 66.0);

    // Heading 22/32：mock ascent=19.8、descent=6.6；半行距 (32-26.4)/2=2.8；基线 22.6。
    let request = TextLayoutRequest::new(TextRole::Heading, "a");
    let mut shaper = MockShaper::default();
    let layout = measure(&request, &mut shaper);
    assert_eq!(layout.lines[0].height, 32.0);
    assert_eq!(layout.lines[0].baseline, line_baseline(32.0, 22.0));
    assert_eq!(layout.lines[0].baseline, 22.6);
    assert_eq!(layout.first_baseline, Some(22.6));
    assert_eq!(layout.lines[0].runs[0].size, 22.0);
    assert_eq!(layout.lines[0].runs[0].line_height, 32.0);
    // strut 用角色字体栈第一个打包族与请求字重塑形空串。
    assert!(
        shaper
            .calls
            .iter()
            .any(|call| call.text.is_empty() && call.family == "Inter" && call.weight == 600),
        "应有 Inter/600 的空串 strut 调用: {:?}",
        shaper.calls
    );
    // Code 角色 13/20：strut 用 Mono 栈第一个打包族 JetBrains Mono，412 字重？(400)。
    let request = TextLayoutRequest::new(TextRole::Code, "ab");
    let mut shaper = MockShaper::default();
    let layout = measure(&request, &mut shaper);
    assert_eq!(layout.lines[0].height, 20.0);
    assert_eq!(layout.lines[0].width, 2.0 * 13.0 * 0.5);
    assert!(
        shaper.calls.iter().any(|call| call.text.is_empty()
            && call.family == "JetBrains Mono"
            && call.weight == 400),
        "Code 角色的 strut 应走 JetBrains Mono: {:?}",
        shaper.calls
    );
    assert!(
        layout.lines[0]
            .runs
            .iter()
            .all(|run| run.family == "JetBrains Mono"
                && run.size == 13.0
                && run.line_height == 20.0)
    );
}

#[test]
fn empty_string_and_dropped_newlines_measure_zero() {
    for max_width in [None, Some(100.0)] {
        let mut shaper = MockShaper::default();
        let request = body("");
        let request = TextLayoutRequest {
            max_width,
            ..request
        };
        let layout = measure(&request, &mut shaper);
        assert!(layout.lines.is_empty());
        assert!(layout.is_empty());
        assert_eq!(layout.line_count(), 0);
        assert_eq!(layout.size.width, 0.0);
        assert_eq!(layout.size.height, 0.0);
        assert_eq!(layout.content_width, 0.0);
        assert_eq!(layout.first_baseline, None);
        assert!(!layout.truncated);
        assert!(shaper.calls.is_empty(), "空文本不调用 Shaper");
    }
    // NoWrap（Text 推导 preserve_newlines=false）且只有换行：没有可见字符 → 0 行 0×0。
    let mut shaper = MockShaper::default();
    let layout = Text::body("\n")
        .wrap(WrapStrategy::NoWrap)
        .layout(&mut shaper, catalog(), theme(), None)
        .expect("layout");
    assert!(layout.lines.is_empty());
    assert_eq!(layout.size, gelv_ui::geometry::Size::new(0.0, 0.0));
    assert_eq!(layout.first_baseline, None);
}

#[test]
fn tracking_is_added_per_cluster_and_can_be_negative() {
    let positive = theme_with_tracking("2dp");
    assert_eq!(
        resolve_text_style(&positive, TextRole::Body, TextTone::Primary).tracking,
        2.0
    );
    let request = body("abc").wrap(WrapStrategy::Anywhere).max_width(20.0);
    let mut shaper = MockShaper::default();
    let layout = layout_text(&mut shaper, catalog(), &positive, &request).expect("layout");
    let texts: Vec<&str> = layout.lines.iter().map(|line| line.text.as_str()).collect();
    assert_eq!(
        texts,
        vec!["ab", "c"],
        "每簇 7 + 2 = 9；ab=18 放得下，第三簇 27 超 20"
    );
    assert_eq!(layout.lines[0].width, 18.0);
    assert_eq!(layout.lines[1].width, 9.0);
    assert!(layout.lines[0].runs.iter().all(|run| run.tracking == 2.0));

    let negative = theme_with_tracking("-1dp");
    assert_eq!(
        resolve_text_style(&negative, TextRole::Body, TextTone::Primary).tracking,
        -1.0
    );
    let request = body("abc");
    let mut shaper = MockShaper::default();
    let layout = layout_text(&mut shaper, catalog(), &negative, &request).expect("layout");
    assert_eq!(layout.lines.len(), 1);
    assert_eq!(layout.lines[0].width, 3.0 * 6.0, "每簇 7 - 1 = 6");
    assert_eq!(layout.lines[0].runs[0].tracking, -1.0);
}

#[test]
fn all_emoji_fixtures_layout_without_empty_ink_and_preserve_source_text() {
    let combined = "❤️ ⚠️ ☀️ 1️⃣ 🇨🇳 👍🏽 👨‍👩‍👧‍👦 🧑‍💻 ⭐ ✅ ❌ ｜ ✓ ❤";
    // 宽松宽度：全部一行，行内运行齐全，emoji 运行都非零宽。
    let request = body(combined).max_width(1000.0);
    let layout = measure_plain(&request);
    assert_eq!(layout.lines.len(), 1);
    let line = &layout.lines[0];
    assert_eq!(line.text, combined);
    assert_eq!(line.width, layout.content_width);
    let families: Vec<&str> = line.runs.iter().map(|run| run.family.as_str()).collect();
    assert!(families.contains(&"Twemoji Mozilla"));
    assert!(families.contains(&"Noto Emoji"), "1️⃣ 回退 Noto Emoji");
    assert!(families.contains(&"Noto Sans SC"), "全角竖线 ｜ 走中文回退");
    assert!(families.contains(&"Inter"), "空格与 ✓ ❤ 走 UI 字体");
    for run in &line.runs {
        assert!(run.width > 0.0, "运行不应零宽: {run:?}");
        assert!(!run.text.is_empty());
        if run.kind == gelv_ui::typography::RunKind::Emoji {
            assert_eq!(run.weight, 400);
        }
    }
    // 指定宽度下 Word 换行：不丢字、不拆簇（每行来源边界都在簇边界上）。
    let clusters = segment_text(combined);
    let cluster_starts: Vec<usize> = clusters.iter().map(|cluster| cluster.start).collect();
    for wrap in [WrapStrategy::Word, WrapStrategy::Anywhere] {
        for width in [20.0, 45.0, 90.0, 180.0] {
            let request = body(combined).wrap(wrap).max_width(width);
            let layout = measure_plain(&request);
            let joined: String = layout.lines.iter().map(|line| line.text.as_str()).collect();
            assert_eq!(joined, combined, "{wrap:?} width {width}: 不丢字不改字");
            for line in &layout.lines {
                assert!(!line.text.is_empty(), "{wrap:?} width {width}: 不应有空行");
                assert!(line.width > 0.0);
                assert!(
                    cluster_starts.contains(&line.source_start),
                    "{wrap:?} width {width}: 行首必须在簇边界上 ({})",
                    line.source_start
                );
                let end = line.source_end;
                assert!(
                    clusters.iter().any(|cluster| cluster.end == end),
                    "{wrap:?} width {width}: 行尾必须在簇边界上 ({end})"
                );
                // 同一行内不拆 emoji 簇：把行内运行文本拼起来等于行文本。
                let run_text: String = line.runs.iter().map(|run| run.text.as_str()).collect();
                assert_eq!(run_text, line.text, "{wrap:?} width {width}");
                let emoji_runs: Vec<_> = line
                    .runs
                    .iter()
                    .filter(|run| run.kind == gelv_ui::typography::RunKind::Emoji)
                    .collect();
                for run in emoji_runs {
                    assert!(
                        run.width > 0.0,
                        "{wrap:?} width {width}: emoji 不空白: {run:?}"
                    );
                    assert!(
                        clusters
                            .iter()
                            .any(|cluster| cluster.start == run.start && cluster.emoji)
                    );
                }
            }
            // 高度与行数一致，行高固定 22。
            assert_eq!(layout.size.height, layout.lines.len() as f64 * 22.0);
            assert_eq!(layout.first_baseline, Some(layout.lines[0].baseline));
        }
    }
}

#[test]
fn invalid_constraints_and_invalid_shaper_metrics_are_errors() {
    let mut shaper = MockShaper::default();
    for bad in [-1.0, f64::NAN, f64::INFINITY] {
        let request = body("a").max_width(bad);
        let error = layout_text(&mut shaper, catalog(), theme(), &request).expect_err("bad width");
        assert!(
            matches!(error, TypographyError::InvalidConstraint { .. }),
            "{bad}: {error}"
        );
        assert!(!error.to_string().is_empty());
    }
    struct BadShaper;
    impl Shaper for BadShaper {
        fn shape(&mut self, _request: &ShapeRequest<'_>) -> ShapeResult {
            ShapeResult {
                width: f64::NAN,
                height: 1.0,
                baseline: 0.5,
            }
        }
    }
    let error = layout_text(&mut BadShaper, catalog(), theme(), &body("a")).expect_err("nan shape");
    match &error {
        TypographyError::InvalidShape { family, reason } => {
            assert_eq!(family, "Inter");
            assert!(reason.contains("width"), "{reason}");
        }
        other => panic!("expected InvalidShape, got {other:?}"),
    }
    // 错误可用作 std::error::Error。
    let _: &dyn std::error::Error = &error;
    struct NegativeShaper;
    impl Shaper for NegativeShaper {
        fn shape(&mut self, _request: &ShapeRequest<'_>) -> ShapeResult {
            ShapeResult {
                width: -1.0,
                height: 1.0,
                baseline: 0.5,
            }
        }
    }
    let error =
        layout_text(&mut NegativeShaper, catalog(), theme(), &body("a")).expect_err("neg shape");
    assert!(matches!(error, TypographyError::InvalidShape { .. }));
}
