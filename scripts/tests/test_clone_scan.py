"""clone_scan 的归一化、克隆检测、报告与 HTML 页面测试。"""

from __future__ import annotations

import json
import subprocess
import tempfile
import unittest
from pathlib import Path

from tools.gelv_review.clone_scan import (
    CHARACTER_PLACEHOLDER,
    IDENTIFIER_PLACEHOLDER,
    LIFETIME_PLACEHOLDER,
    NUMBER_PLACEHOLDER,
    RUST_KEYWORDS,
    STRING_PLACEHOLDER,
    list_tracked_rust_files,
    normalize_rust_token,
    run_clone_scan,
)
from tools.gelv_review.rust_tokens import Token, tokenize_rust

# 一段超过 60 token 的函数，作为跨文件克隆的基准。
LONG_FUNCTION = """pub fn summarize_measurements<'data>(values: &'data [u32], scale: u32) -> u32 {
    let mut total = 0u32;
    let label = "measurement";
    let initial = 'm';
    let threshold = 42u32;
    for index in 0..values.len() {
        let current = values[index] * scale;
        if current > threshold {
            total += current;
        } else {
            total += current / 2u32;
        }
    }
    let adjusted = total + 17u32;
    if adjusted > 100u32 {
        adjusted - threshold
    } else {
        adjusted + 3u32
    }
}
"""

# 与 LONG_FUNCTION 结构相同，但标识符、数字、字符串、字符与生命周期都换了名字。
RENAMED_LONG_FUNCTION = """pub fn collect_totals<'input>(entries: &'input [u64], factor: u64) -> u64 {
    let mut accumulator = 0u64;
    let caption = "records";
    let seed = 'z';
    let limit = 99u64;
    for position in 0..entries.len() {
        let amount = entries[position] * factor;
        if amount > limit {
            accumulator += amount;
        } else {
            accumulator += amount / 5u64;
        }
    }
    let result_value = accumulator + 23u64;
    if result_value > 200u64 {
        result_value - limit
    } else {
        result_value + 7u64
    }
}
"""

# 只有 22 个 token 的短片段：默认阈值 50 下不应被报告，降低阈值后才出现。
SHORT_FUNCTION = """fn tiny_guard(x: u32) -> bool {
    if x > 3 {
        true
    } else {
        false
    }
}
"""

# 一段 60 token 的独立函数：用于同文件克隆、排序与“被包含克隆”测试。
SMALL_FUNCTION = """pub fn blend_colors(primary: u32, accent: u32, weight: u32) -> u32 {
    let mixed = primary * weight + accent * (100 - weight);
    let rounded = mixed / 100;
    let bounded = if rounded > 255 { 255 } else { rounded };
    bounded + 1
}
"""

# 与任何克隆都无关的独立文件内容。
UNIQUE_SOURCE = """pub struct DistinctRecord {
    identifier: u64,
    label: &'static str,
}

impl DistinctRecord {
    pub fn build(identifier: u64, label: &'static str) -> Self {
        Self { identifier, label }
    }

    pub fn describe(&self) -> String {
        format!("{}:{}", self.label, self.identifier)
    }
}
"""

ALPHA_PATH = "gelv/ui/src/alpha.rs"
BETA_PATH = "gelv/ui/src/beta.rs"
SHORT_A_PATH = "gelv/ui/src/short_a.rs"
SHORT_B_PATH = "gelv/ui/src/short_b.rs"
UNIQUE_PATH = "gelv/ui/src/unique.rs"


def write_text(path: Path, text: str) -> None:
    """以 UTF-8 和原样换行写文件，父目录不存在时创建。"""
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="") as stream:
        stream.write(text)


def run_git(repository: Path, *arguments: str) -> None:
    """在临时仓库里执行 git 命令；测试只用它来 init 与 add，不提交。"""
    subprocess.run(
        ["git", *arguments],
        cwd=str(repository),
        check=True,
        capture_output=True,
    )


def create_clone_repository(root: Path) -> None:
    """建一份小仓库：长克隆（改名的两份）、短片段（两份）、无关文件，并全部加入索引。"""
    root.mkdir(parents=True, exist_ok=True)
    write_text(
        root / ALPHA_PATH,
        "// alpha long function with original identifiers\n" + LONG_FUNCTION,
    )
    write_text(
        root / BETA_PATH,
        "// beta long function\n"
        "// renamed identifiers, numbers, strings, chars and lifetimes\n"
        "// normalized tokens must still match alpha\n" + RENAMED_LONG_FUNCTION,
    )
    write_text(root / SHORT_A_PATH, SHORT_FUNCTION)
    write_text(root / SHORT_B_PATH, SHORT_FUNCTION)
    write_text(root / UNIQUE_PATH, UNIQUE_SOURCE)
    run_git(root, "init", "-q")
    run_git(
        root,
        "add",
        "--",
        ALPHA_PATH,
        BETA_PATH,
        SHORT_A_PATH,
        SHORT_B_PATH,
        UNIQUE_PATH,
    )


def load_generated_outputs(output_directory: Path) -> tuple[dict, str]:
    """读取 run_clone_scan 写出的 report.json 与 index.html。"""
    clones_directory = output_directory / "clones"
    report = json.loads((clones_directory / "report.json").read_text(encoding="utf-8"))
    html_document = (clones_directory / "index.html").read_text(encoding="utf-8")
    return report, html_document


def reported_files(result: dict) -> set[str]:
    """取出扫描结果里所有克隆实例涉及的文件路径。"""
    return {instance["file"] for clone in result["clones"] for instance in clone["instances"]}


def source_line_span(source: str) -> int:
    """统计源码文本占用的行数（不含末尾空行）。"""
    return len(source.rstrip("\n").splitlines())


class NormalizeRustTokenTest(unittest.TestCase):
    def test_keywords_and_punctuation_are_preserved(self) -> None:
        source = "pub fn sample<'a>(value: &'a str) -> u32 { let other = 42; 'c'; \"text\"; other }"
        normalized = [normalize_rust_token(token) for token in tokenize_rust(source)]
        self.assertEqual(
            normalized,
            [
                "pub",
                "fn",
                IDENTIFIER_PLACEHOLDER,
                "<",
                LIFETIME_PLACEHOLDER,
                ">",
                "(",
                IDENTIFIER_PLACEHOLDER,
                ":",
                "&",
                LIFETIME_PLACEHOLDER,
                IDENTIFIER_PLACEHOLDER,
                ")",
                "->",
                IDENTIFIER_PLACEHOLDER,
                "{",
                "let",
                IDENTIFIER_PLACEHOLDER,
                "=",
                NUMBER_PLACEHOLDER,
                ";",
                CHARACTER_PLACEHOLDER,
                ";",
                STRING_PLACEHOLDER,
                ";",
                IDENTIFIER_PLACEHOLDER,
                "}",
            ],
        )

    def test_keyword_set_covers_rust_keywords_and_keeps_them_verbatim(self) -> None:
        required_keywords = (
            "as async await break const continue crate dyn else enum extern false fn "
            "for if impl in let loop match mod move mut pub ref return self Self static "
            "struct super trait true type unsafe use where while abstract become box do "
            "final macro override priv try typeof unsized virtual yield"
        ).split()
        for keyword in required_keywords:
            self.assertIn(keyword, RUST_KEYWORDS)
            token = Token("ident", keyword, 1, 1)
            self.assertEqual(normalize_rust_token(token), keyword)
        self.assertEqual(normalize_rust_token(Token("ident", "gen", 1, 1)), "gen")
        self.assertEqual(
            normalize_rust_token(Token("ident", "r#match", 1, 1)),
            IDENTIFIER_PLACEHOLDER,
        )
        self.assertEqual(normalize_rust_token(Token("punct", "->", 1, 1)), "->")

    def test_literal_and_lifetime_kinds_fold_to_their_placeholders(self) -> None:
        self.assertEqual(
            normalize_rust_token(Token("number", "42u32", 1, 1)),
            NUMBER_PLACEHOLDER,
        )
        self.assertEqual(
            normalize_rust_token(Token("string", '"text"', 1, 1)),
            STRING_PLACEHOLDER,
        )
        self.assertEqual(
            normalize_rust_token(Token("char", "'c'", 1, 1)),
            CHARACTER_PLACEHOLDER,
        )
        self.assertEqual(
            normalize_rust_token(Token("lifetime", "'a", 1, 1)),
            LIFETIME_PLACEHOLDER,
        )

    def test_renamed_function_has_identical_normalized_token_stream(self) -> None:
        original = [normalize_rust_token(token) for token in tokenize_rust(LONG_FUNCTION)]
        renamed = [normalize_rust_token(token) for token in tokenize_rust(RENAMED_LONG_FUNCTION)]
        self.assertEqual(original, renamed)
        self.assertGreaterEqual(len(original), 60)


class CloneScanFixtureTest(unittest.TestCase):
    def setUp(self) -> None:
        self.temporary_directory = tempfile.TemporaryDirectory()
        self.addCleanup(self.temporary_directory.cleanup)
        self.root = Path(self.temporary_directory.name) / "repository"
        self.output_directory = Path(self.temporary_directory.name) / "artifacts" / "gelv-review"
        create_clone_repository(self.root)

    def test_detects_renamed_clone_and_writes_report_and_html(self) -> None:
        expected_tokens = len(tokenize_rust(LONG_FUNCTION))
        expected_line_span = source_line_span(LONG_FUNCTION)
        result = run_clone_scan(self.root, self.output_directory)

        self.assertEqual(result["clone_group_count"], 1)
        self.assertEqual(result["cloned_instance_count"], 2)
        self.assertEqual(result["skipped_window_count"], 0)
        self.assertGreater(result["total_tokens"], expected_tokens * 2)
        self.assertEqual(result["parameters"]["min_tokens"], 50)
        self.assertEqual(result["parameters"]["max_window_occurrences"], 64)

        self.assertEqual(len(result["clones"]), 1)
        clone = result["clones"][0]
        self.assertEqual(clone["id"], "clone-1")
        self.assertEqual(clone["token_count"], expected_tokens)
        self.assertEqual(clone["instance_count"], 2)
        self.assertEqual(len(clone["instances"]), 2)
        self.assertEqual(clone["duplicated_tokens"], expected_tokens * 2)
        self.assertEqual(clone["duplicated_lines"], expected_line_span * 2)
        self.assertIsInstance(clone["normalized_hash"], str)
        self.assertEqual(len(clone["normalized_hash"]), 16)

        instances_by_file = {instance["file"]: instance for instance in clone["instances"]}
        self.assertEqual(set(instances_by_file), {ALPHA_PATH, BETA_PATH})
        alpha_instance = instances_by_file[ALPHA_PATH]
        beta_instance = instances_by_file[BETA_PATH]
        self.assertEqual(alpha_instance["start_line"], 2)
        self.assertEqual(alpha_instance["end_line"], 2 + expected_line_span - 1)
        self.assertEqual(beta_instance["start_line"], 4)
        self.assertEqual(beta_instance["end_line"], 4 + expected_line_span - 1)
        self.assertEqual(alpha_instance["token_count"], expected_tokens)
        self.assertEqual(alpha_instance["start_column"], 1)
        self.assertEqual(
            alpha_instance["end_line"] - alpha_instance["start_line"] + 1,
            expected_line_span,
        )

        files_in_result = reported_files(result)
        self.assertEqual(files_in_result, {ALPHA_PATH, BETA_PATH})
        self.assertNotIn(SHORT_A_PATH, files_in_result)
        self.assertNotIn(SHORT_B_PATH, files_in_result)
        self.assertNotIn(UNIQUE_PATH, files_in_result)

        report, html_document = load_generated_outputs(self.output_directory)
        self.assertEqual(set(report), {"parameters", "summary", "clones", "skipped_window_count"})
        self.assertEqual(report["parameters"]["min_tokens"], 50)
        self.assertEqual(report["skipped_window_count"], 0)
        self.assertEqual(report["clones"], result["clones"])
        summary = report["summary"]
        self.assertEqual(summary["clone_group_count"], 1)
        self.assertEqual(summary["total_tokens"], result["total_tokens"])
        self.assertEqual(summary["total_lines"], result["total_lines"])
        self.assertEqual(summary["duplicated_token_occurrences"], expected_tokens * 2)
        self.assertEqual(summary["duplicated_line_occurrences"], expected_line_span * 2)
        self.assertAlmostEqual(
            summary["token_duplication_ratio"],
            expected_tokens * 2 / summary["total_tokens"],
        )
        self.assertAlmostEqual(
            summary["line_duplication_ratio"],
            expected_line_span * 2 / summary["total_lines"],
        )
        self.assertEqual(summary["involved_file_count"], 2)
        self.assertEqual(summary["scanned_file_count"], 5)
        self.assertEqual(summary["tracked_file_count"], 5)
        self.assertEqual(summary["largest_clone_group"]["id"], "clone-1")
        self.assertEqual(summary["largest_clone_group"]["token_count"], expected_tokens)
        self.assertEqual(
            [entry["file"] for entry in summary["top_files"]],
            [ALPHA_PATH, BETA_PATH],
        )
        self.assertEqual(summary["top_files"][0]["duplicated_tokens"], expected_tokens)
        self.assertEqual(summary["top_files"][0]["clone_group_count"], 1)
        self.assertAlmostEqual(
            result["token_duplication_ratio"],
            summary["token_duplication_ratio"],
        )
        self.assertAlmostEqual(result["line_duplication_ratio"], summary["line_duplication_ratio"])

        for expected_text in (
            "Rust 重复代码检查报告",
            "克隆组数",
            "重复 token 占比",
            "重复行占比",
            "最大克隆组",
            "参与文件数",
            "按文件过滤",
            "clone-1",
            ALPHA_PATH,
            BETA_PATH,
            "<details",
            "<style>",
            "<script>",
        ):
            self.assertIn(expected_text, html_document)
        self.assertIn('data-files="gelv/ui/src/alpha.rs|gelv/ui/src/beta.rs"', html_document)
        self.assertIn('<option value="gelv/ui/src/alpha.rs">', html_document)
        self.assertNotIn(SHORT_A_PATH, html_document)
        self.assertNotIn(UNIQUE_PATH, html_document)
        lower_html = html_document.lower()
        for forbidden in (
            "http://",
            "https://",
            "<script src",
            "<link ",
            "@import",
            "fetch(",
        ):
            self.assertNotIn(forbidden, lower_html)

    def test_min_tokens_changes_which_clones_are_reported(self) -> None:
        short_tokens = len(tokenize_rust(SHORT_FUNCTION))
        self.assertLess(short_tokens, 50)

        default_result = run_clone_scan(self.root, self.output_directory)
        default_files = reported_files(default_result)
        self.assertNotIn(SHORT_A_PATH, default_files)
        self.assertNotIn(SHORT_B_PATH, default_files)
        self.assertEqual(default_result["clone_group_count"], 1)

        low_threshold_result = run_clone_scan(self.root, self.output_directory, min_tokens=20)
        self.assertEqual(low_threshold_result["clone_group_count"], 2)
        low_threshold_files = reported_files(low_threshold_result)
        self.assertIn(SHORT_A_PATH, low_threshold_files)
        self.assertIn(SHORT_B_PATH, low_threshold_files)
        short_clone = next(
            clone
            for clone in low_threshold_result["clones"]
            if any(instance["file"] == SHORT_A_PATH for instance in clone["instances"])
        )
        self.assertEqual(short_clone["token_count"], short_tokens)
        self.assertEqual(
            {instance["file"] for instance in short_clone["instances"]},
            {SHORT_A_PATH, SHORT_B_PATH},
        )
        self.assertEqual(short_clone["instances"][0]["start_line"], 1)
        self.assertEqual(
            short_clone["instances"][0]["end_line"],
            source_line_span(SHORT_FUNCTION),
        )
        report, _ = load_generated_outputs(self.output_directory)
        self.assertEqual(report["parameters"]["min_tokens"], 20)
        self.assertEqual(report["summary"]["clone_group_count"], 2)

        high_threshold_result = run_clone_scan(self.root, self.output_directory, min_tokens=300)
        self.assertEqual(high_threshold_result["clone_group_count"], 0)
        self.assertEqual(high_threshold_result["cloned_instance_count"], 0)
        self.assertEqual(high_threshold_result["duplicated_token_occurrences"], 0)
        self.assertEqual(high_threshold_result["token_duplication_ratio"], 0.0)
        self.assertIsNone(high_threshold_result["largest_clone_group"])
        report, html_document = load_generated_outputs(self.output_directory)
        self.assertEqual(report["parameters"]["min_tokens"], 300)
        self.assertEqual(report["clones"], [])
        self.assertEqual(report["summary"]["clone_group_count"], 0)
        self.assertIn("没有发现达到阈值的重复代码块", html_document)


class CloneScanRepositoryVariationTest(unittest.TestCase):
    def make_repository(self, files: dict[str, str]) -> tuple[Path, Path]:
        """在临时目录里建 git 仓库并写入全部文件、全部加入索引，返回仓库与输出目录。"""
        temporary_directory = tempfile.TemporaryDirectory()
        self.addCleanup(temporary_directory.cleanup)
        root = Path(temporary_directory.name) / "repository"
        root.mkdir(parents=True, exist_ok=True)
        for relative_path, text in files.items():
            write_text(root / relative_path, text)
        run_git(root, "init", "-q")
        run_git(root, "add", "--", *files.keys())
        output_directory = Path(temporary_directory.name) / "artifacts" / "gelv-review"
        return root, output_directory

    def test_same_file_clone_is_detected_and_groups_are_ordered_by_duplication(
        self,
    ) -> None:
        large_source = LONG_FUNCTION
        small_source = SMALL_FUNCTION
        large_tokens = len(tokenize_rust(large_source))
        small_tokens = len(tokenize_rust(small_source))
        self.assertGreaterEqual(large_tokens, 60)
        self.assertGreaterEqual(small_tokens, 50)
        self.assertGreater(large_tokens, small_tokens)
        large_span = source_line_span(large_source)
        small_span = source_line_span(small_source)
        root, output_directory = self.make_repository(
            {
                "gelv/ui/src/repeated_large.rs": (
                    large_source + "const LARGE_SEPARATOR_MARKER: u8 = 1;\n" + large_source
                ),
                "gelv/ui/src/repeated_small.rs": (
                    small_source + "struct SmallSeparatorMarker;\n" + small_source
                ),
            }
        )
        result = run_clone_scan(root, output_directory)
        self.assertEqual(result["clone_group_count"], 2)
        self.assertEqual(result["cloned_instance_count"], 4)
        large_clone, small_clone = result["clones"]
        self.assertEqual(large_clone["id"], "clone-1")
        self.assertEqual(small_clone["id"], "clone-2")
        self.assertEqual(large_clone["token_count"], large_tokens)
        self.assertEqual(small_clone["token_count"], small_tokens)
        self.assertGreater(large_clone["duplicated_tokens"], small_clone["duplicated_tokens"])
        self.assertEqual(len(large_clone["instances"]), 2)
        self.assertEqual(
            {instance["file"] for instance in large_clone["instances"]},
            {"gelv/ui/src/repeated_large.rs"},
        )
        large_instances = sorted(
            large_clone["instances"], key=lambda instance: instance["start_line"]
        )
        self.assertEqual(large_instances[0]["start_line"], 1)
        self.assertEqual(large_instances[0]["end_line"], large_span)
        self.assertEqual(large_instances[1]["start_line"], large_span + 2)
        self.assertEqual(large_instances[1]["end_line"], large_span + 2 + large_span - 1)
        small_instances = sorted(
            small_clone["instances"], key=lambda instance: instance["start_line"]
        )
        self.assertEqual(small_instances[0]["start_line"], 1)
        self.assertEqual(small_instances[0]["end_line"], small_span)
        self.assertEqual(small_instances[1]["start_line"], small_span + 2)
        self.assertEqual(small_instances[1]["end_line"], small_span + 2 + small_span - 1)

    def test_high_frequency_windows_are_skipped(self) -> None:
        root, output_directory = self.make_repository(
            {"gelv/ui/src/boilerplate.rs": LONG_FUNCTION * 70}
        )
        result = run_clone_scan(root, output_directory)
        self.assertEqual(result["clone_group_count"], 0)
        self.assertGreater(result["skipped_window_count"], 0)
        self.assertEqual(result["cloned_instance_count"], 0)
        report, html_document = load_generated_outputs(output_directory)
        self.assertEqual(report["skipped_window_count"], result["skipped_window_count"])
        self.assertEqual(
            report["summary"]["skipped_window_count"],
            result["skipped_window_count"],
        )
        self.assertEqual(report["clones"], [])
        self.assertIn("跳过高频窗口", html_document)

    def test_contained_clone_instances_are_removed(self) -> None:
        prefix_source = (
            "pub fn compute_prefix_baseline(input: u32, step: u32) -> u32 {\n"
            "    let mut value = input + step;\n"
            "    value = value * 3;\n"
            "    value += 5;\n"
            "    value\n"
            "}\n"
        )
        long_source = prefix_source + SMALL_FUNCTION
        long_tokens = len(tokenize_rust(long_source))
        self.assertGreater(long_tokens, len(tokenize_rust(SMALL_FUNCTION)))
        short_only_source = (
            "fn unique_leader() {\n    let marker = 12345;\n    let other = 67890;\n}\n"
        ) + SMALL_FUNCTION
        root, output_directory = self.make_repository(
            {
                "gelv/ui/src/long_one.rs": long_source,
                "gelv/ui/src/long_two.rs": long_source,
                "gelv/ui/src/short_only.rs": short_only_source,
            }
        )
        result = run_clone_scan(root, output_directory)
        self.assertEqual(result["clone_group_count"], 1)
        clone = result["clones"][0]
        self.assertEqual(clone["token_count"], long_tokens)
        self.assertEqual(
            {instance["file"] for instance in clone["instances"]},
            {"gelv/ui/src/long_one.rs", "gelv/ui/src/long_two.rs"},
        )
        self.assertNotIn("gelv/ui/src/short_only.rs", reported_files(result))

    def test_untracked_rust_file_is_ignored(self) -> None:
        temporary_directory = tempfile.TemporaryDirectory()
        self.addCleanup(temporary_directory.cleanup)
        root = Path(temporary_directory.name) / "repository"
        root.mkdir(parents=True, exist_ok=True)
        tracked_alpha = "gelv/ui/src/tracked_alpha.rs"
        tracked_beta = "gelv/ui/src/tracked_beta.rs"
        untracked_gamma = "gelv/ui/src/untracked_gamma.rs"
        write_text(root / tracked_alpha, LONG_FUNCTION)
        write_text(root / tracked_beta, RENAMED_LONG_FUNCTION)
        write_text(root / untracked_gamma, LONG_FUNCTION)
        run_git(root, "init", "-q")
        run_git(root, "add", "--", tracked_alpha, tracked_beta)

        self.assertEqual(list_tracked_rust_files(root), [tracked_alpha, tracked_beta])
        output_directory = Path(temporary_directory.name) / "artifacts" / "gelv-review"
        result = run_clone_scan(root, output_directory)
        self.assertEqual(result["clone_group_count"], 1)
        self.assertEqual(reported_files(result), {tracked_alpha, tracked_beta})
        self.assertNotIn(untracked_gamma, reported_files(result))

    def test_empty_repository_and_invalid_min_tokens(self) -> None:
        temporary_directory = tempfile.TemporaryDirectory()
        self.addCleanup(temporary_directory.cleanup)
        root = Path(temporary_directory.name) / "repository"
        root.mkdir(parents=True, exist_ok=True)
        write_text(root / "README.md", "# empty\n")
        run_git(root, "init", "-q")
        run_git(root, "add", "--", "README.md")
        output_directory = Path(temporary_directory.name) / "artifacts" / "gelv-review"
        result = run_clone_scan(root, output_directory)
        self.assertEqual(result["clone_group_count"], 0)
        self.assertEqual(result["total_tokens"], 0)
        self.assertEqual(result["total_lines"], 0)
        self.assertEqual(result["token_duplication_ratio"], 0.0)
        self.assertEqual(result["line_duplication_ratio"], 0.0)
        self.assertIsNone(result["largest_clone_group"])
        self.assertEqual(result["top_files"], [])
        self.assertEqual(result["involved_file_count"], 0)
        self.assertEqual(result["skipped_window_count"], 0)
        self.assertEqual(result["scanned_file_count"], 0)
        report, html_document = load_generated_outputs(output_directory)
        self.assertEqual(report["clones"], [])
        self.assertIn("克隆组数", html_document)
        self.assertIn("没有发现达到阈值的重复代码块", html_document)

        with self.assertRaises(ValueError):
            run_clone_scan(root, output_directory, min_tokens=0)


if __name__ == "__main__":
    unittest.main()
