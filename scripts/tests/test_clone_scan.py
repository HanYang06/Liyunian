"""clone_scan 的 jscpd 报告映射、HTML 渲染、命令构造与真实 jscpd 集成测试。"""

from __future__ import annotations

import json
import os
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path
from unittest import mock

from tools.liyunian_review.clone_scan import (
    JSCPD_IGNORE_PATTERNS,
    JSCPD_TIMEOUT_ENV_VAR,
    JSCPD_VERSION,
    build_jscpd_command,
    find_npx_executable,
    map_jscpd_report,
    render_clone_report_html,
    run_clone_scan,
)

RUN_EXTERNAL_TOOLS = os.environ.get("LIYUNIAN_REVIEW_RUN_EXTERNAL_TOOLS") == "1"
NPX_AVAILABLE = shutil.which("npx") is not None

# 超过 60 个 token 的函数：jscpd 在 --min-tokens 50 下应当报告它的跨文件重复。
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

# 只有 22 个 token 的短片段：默认阈值 50 下不应被 jscpd 报告。
SHORT_FUNCTION = """fn tiny_guard(x: u32) -> bool {
    if x > 3 {
        true
    } else {
        false
    }
}
"""

LONG_FUNCTION_LINE_COUNT = len(LONG_FUNCTION.rstrip("\n").splitlines())


def _side(name: str, start: int, end: int) -> dict:
    """构造 jscpd 原始报告里的 firstFile/secondFile 结构。"""
    return {
        "name": name,
        "start": start,
        "end": end,
        "startLoc": {"line": start, "column": 0},
        "endLoc": {"line": end, "column": 1},
    }


def _duplicate(
    first_name: str,
    first_start: int,
    first_end: int,
    second_name: str,
    second_start: int,
    second_end: int,
    tokens: int,
    *,
    kind: str = "exact",
    fragment: str = "fn duplicated() {}",
    lines: int | None = None,
) -> dict:
    """构造一条 jscpd duplicate；lines 默认取参考实例的行跨度。"""
    return {
        "firstFile": _side(first_name, first_start, first_end),
        "secondFile": _side(second_name, second_start, second_end),
        "format": "rust",
        "kind": kind,
        "tokens": tokens,
        "lines": first_end - first_start + 1 if lines is None else lines,
        "fragment": fragment,
    }


def _sample_raw_report() -> dict:
    """两条重复对 + statistics 的合成 jscpd 报告：foo 涉及两组、路径含 Windows 反斜杠。"""
    return {
        "duplicates": [
            _duplicate(
                "gelv\\ui\\src\\foo.rs",
                10,
                18,
                "gelv\\ui\\src\\bar.rs",
                20,
                28,
                54,
                fragment="fn foo_pair() {}",
            ),
            _duplicate(
                "gelv\\token\\src\\baz.rs",
                1,
                12,
                "gelv\\ui\\src\\foo.rs",
                40,
                51,
                80,
                kind="renamed",
                fragment="fn baz_pair() {}",
            ),
        ],
        "statistics": {
            "total": {
                "sources": 5,
                "tokens": 1000,
                "lines": 200,
                "clones": 2,
                "duplicatedTokens": 134,
                "duplicatedLines": 21,
                "percentage": 10.5,
                "percentageTokens": 13.4,
            }
        },
    }


def _write(path: Path, text: str) -> None:
    """以 UTF-8 写入文本并创建父目录。"""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="\n")


def _function_file(header_name: str, header_value: int) -> str:
    """两行互不相同的前缀 + LONG_FUNCTION：函数从第 3 行开始，其余 token 完全相同。"""
    return (
        f"const {header_name}: u32 = {header_value};\n"
        f"const {header_name}_EXTRA: u32 = {header_value + 10};\n"
    ) + LONG_FUNCTION


class MapJscpdReportTest(unittest.TestCase):
    def test_maps_duplicates_statistics_and_posix_paths(self) -> None:
        report = map_jscpd_report(_sample_raw_report(), Path("repo-fixture"), 50)
        parameters = report["parameters"]
        self.assertEqual(parameters["tool"], "jscpd")
        self.assertEqual(parameters["tool_version"], JSCPD_VERSION)
        self.assertEqual(parameters["min_tokens"], 50)
        self.assertEqual(parameters["min_lines"], 1)
        self.assertEqual(parameters["format"], "rust")
        self.assertIn("percentageTokens", parameters["ratio_source"])
        self.assertIn("percentage", parameters["ratio_source"])
        self.assertEqual(report["skipped_window_count"], 0)

        clones = report["clones"]
        self.assertEqual([clone["id"] for clone in clones], ["clone-1", "clone-2"])
        self.assertEqual([clone["kind"] for clone in clones], ["renamed", "exact"])
        self.assertEqual([clone["token_count"] for clone in clones], [80, 54])

        first, second = clones
        self.assertEqual(first["instance_count"], 2)
        self.assertEqual(first["duplicated_tokens"], 160)
        self.assertEqual(first["duplicated_lines"], 24)
        self.assertEqual(
            [instance["file"] for instance in first["instances"]],
            ["gelv/token/src/baz.rs", "gelv/ui/src/foo.rs"],
        )
        self.assertEqual(
            [(instance["start_line"], instance["end_line"]) for instance in first["instances"]],
            [(1, 12), (40, 51)],
        )
        self.assertEqual([instance["token_count"] for instance in first["instances"]], [80, 80])
        self.assertEqual(first["fragment"], "fn baz_pair() {}")
        self.assertEqual(second["instance_count"], 2)
        self.assertEqual(second["duplicated_tokens"], 108)
        self.assertEqual(second["duplicated_lines"], 18)
        self.assertEqual(
            [(instance["start_line"], instance["end_line"]) for instance in second["instances"]],
            [(10, 18), (20, 28)],
        )
        for clone in clones:
            for instance in clone["instances"]:
                self.assertNotIn("\\", instance["file"])

        summary = report["summary"]
        self.assertEqual(summary["clone_group_count"], 2)
        self.assertEqual(summary["clone_pair_count"], 2)
        self.assertEqual(summary["cloned_instance_count"], 4)
        self.assertEqual(summary["duplicated_token_occurrences"], 268)
        self.assertEqual(summary["duplicated_line_occurrences"], 42)
        self.assertEqual(summary["jscpd_duplicated_tokens"], 134)
        self.assertEqual(summary["jscpd_duplicated_lines"], 21)
        self.assertEqual(summary["total_tokens"], 1000)
        self.assertEqual(summary["total_lines"], 200)
        self.assertEqual(summary["scanned_file_count"], 5)
        self.assertEqual(summary["involved_file_count"], 3)
        self.assertEqual(summary["token_duplication_ratio"], 0.134)
        self.assertEqual(summary["line_duplication_ratio"], 0.105)
        self.assertEqual(summary["kind_counts"], {"exact": 1, "renamed": 1})
        self.assertEqual(summary["skipped_window_count"], 0)
        self.assertEqual(
            summary["largest_clone_group"],
            {
                "id": "clone-1",
                "token_count": 80,
                "instance_count": 2,
                "duplicated_tokens": 160,
                "duplicated_lines": 24,
            },
        )
        self.assertEqual(
            [entry["file"] for entry in summary["top_files"]],
            ["gelv/ui/src/foo.rs", "gelv/token/src/baz.rs", "gelv/ui/src/bar.rs"],
        )
        self.assertEqual(
            summary["top_files"][0],
            {
                "file": "gelv/ui/src/foo.rs",
                "clone_instance_count": 2,
                "clone_group_count": 2,
                "duplicated_tokens": 134,
                "duplicated_lines": 21,
            },
        )
        self.assertEqual(
            summary["top_files"][1],
            {
                "file": "gelv/token/src/baz.rs",
                "clone_instance_count": 1,
                "clone_group_count": 1,
                "duplicated_tokens": 80,
                "duplicated_lines": 12,
            },
        )

    def test_groups_pairs_sharing_reference_and_keeps_stable_tie_order(self) -> None:
        raw_report = {
            "duplicates": [
                _duplicate("src\\a.rs", 1, 10, "src\\b.rs", 20, 29, 10, fragment="shared fragment"),
                _duplicate("src\\a.rs", 1, 10, "src\\c.rs", 30, 39, 10, fragment="shared fragment"),
                _duplicate("src\\d.rs", 1, 15, "src\\e.rs", 16, 30, 15, fragment="other fragment"),
            ],
            "statistics": {
                "total": {
                    "sources": 5,
                    "tokens": 500,
                    "lines": 100,
                    "percentage": 0.0,
                    "percentageTokens": 0.0,
                }
            },
        }
        report = map_jscpd_report(raw_report, Path("repo-fixture"), 50)
        clones = report["clones"]
        # 两组 duplicated_tokens 同为 30：稳定排序保留 a.rs 组在前。
        self.assertEqual(len(clones), 2)
        self.assertEqual([clone["duplicated_tokens"] for clone in clones], [30, 30])
        self.assertEqual([clone["token_count"] for clone in clones], [10, 15])
        first, second = clones
        self.assertEqual(first["instance_count"], 3)
        self.assertEqual(first["duplicated_tokens"], 30)
        self.assertEqual(first["duplicated_lines"], 30)
        self.assertEqual(
            [instance["file"] for instance in first["instances"]],
            ["src/a.rs", "src/b.rs", "src/c.rs"],
        )
        self.assertEqual(first["fragment"], "shared fragment")
        self.assertEqual(second["instance_count"], 2)
        self.assertEqual(
            [instance["file"] for instance in second["instances"]], ["src/d.rs", "src/e.rs"]
        )
        self.assertEqual(second["fragment"], "other fragment")
        summary = report["summary"]
        self.assertEqual(summary["clone_group_count"], 2)
        self.assertEqual(summary["clone_pair_count"], 3)
        self.assertEqual(summary["cloned_instance_count"], 5)
        self.assertEqual(summary["duplicated_token_occurrences"], 60)
        self.assertEqual(summary["duplicated_line_occurrences"], 60)
        self.assertEqual(summary["involved_file_count"], 5)

    def test_ratios_fall_back_when_percentages_are_missing(self) -> None:
        raw_report = {
            "duplicates": [_duplicate("src\\a.rs", 1, 10, "src\\b.rs", 1, 10, 50)],
            "statistics": {
                "total": {
                    "duplicatedTokens": 50,
                    "tokens": 200,
                    "duplicatedLines": 20,
                    "lines": 100,
                }
            },
        }
        report = map_jscpd_report(raw_report, Path("repo-fixture"), 50)
        summary = report["summary"]
        self.assertEqual(summary["token_duplication_ratio"], 0.25)
        self.assertEqual(summary["line_duplication_ratio"], 0.2)
        ratio_source = report["parameters"]["ratio_source"]
        self.assertIn("duplicatedTokens/tokens", ratio_source)
        self.assertIn("duplicatedLines/lines", ratio_source)

    def test_missing_statistics_are_tolerated(self) -> None:
        raw_report = {
            "duplicates": [
                "not a mapping",
                {},
                _duplicate("src\\a.rs", 1, 10, "src\\b.rs", 1, 10, 50),
            ]
        }
        report = map_jscpd_report(raw_report, Path("repo-fixture"), 50)
        summary = report["summary"]
        self.assertEqual(len(report["clones"]), 1)
        self.assertEqual(summary["clone_group_count"], 1)
        self.assertEqual(summary["clone_pair_count"], 1)
        self.assertEqual(summary["total_tokens"], 0)
        self.assertEqual(summary["total_lines"], 0)
        self.assertEqual(summary["scanned_file_count"], 0)
        self.assertEqual(summary["token_duplication_ratio"], 0.0)
        self.assertEqual(summary["line_duplication_ratio"], 0.0)
        self.assertIn("unavailable", report["parameters"]["ratio_source"])
        self.assertEqual(summary["jscpd_duplicated_tokens"], 50)
        self.assertEqual(summary["jscpd_duplicated_lines"], 10)

    def test_absolute_paths_under_repo_root_become_relative(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo_root = Path(temporary)
            raw_report = {
                "duplicates": [
                    _duplicate(
                        str(repo_root / "src" / "a.rs"),
                        1,
                        4,
                        str(repo_root / "src" / "b.rs"),
                        1,
                        4,
                        10,
                    )
                ]
            }
            report = map_jscpd_report(raw_report, repo_root, 50)
            self.assertEqual(
                [instance["file"] for instance in report["clones"][0]["instances"]],
                ["src/a.rs", "src/b.rs"],
            )


class RenderCloneReportHtmlTest(unittest.TestCase):
    def test_renders_chinese_self_contained_page(self) -> None:
        report = map_jscpd_report(_sample_raw_report(), Path("repo-fixture"), 50)
        document = render_clone_report_html(report, Path("repo-fixture"))
        self.assertTrue(document.startswith("<!DOCTYPE html>"))
        self.assertIn('lang="zh-CN"', document)
        for expected_text in (
            "Rust 重复代码检查报告",
            "克隆组",
            "重复 token 占比",
            "重复行占比",
            "最大克隆组",
            "参与文件数",
            "jscpd 版本与参数",
            "jscpd 5.5.0",
            "clone-1",
            "clone-2",
            "gelv/ui/src/foo.rs",
            "gelv/ui/src/bar.rs",
            "gelv/token/src/baz.rs",
            "exact",
            "renamed",
            "fn baz_pair()",
            "不是语义等价证明",
            "按文件过滤",
            "显示 0 / 0 组",
            "13.40%",
            "10.50%",
        ):
            self.assertIn(expected_text, document)
        self.assertIn('<option value="gelv/ui/src/foo.rs">', document)
        self.assertIn("<style>", document)
        self.assertIn("<script>", document)
        for forbidden in (
            "<link",
            "<script src",
            " src=",
            "@import",
            "url(",
            "http://",
            "https://",
            "<iframe",
            "<img",
        ):
            self.assertNotIn(forbidden, document)

    def test_escapes_fragment_html(self) -> None:
        raw_report = {
            "duplicates": [
                _duplicate(
                    "src/a.rs",
                    1,
                    3,
                    "src/b.rs",
                    1,
                    3,
                    12,
                    fragment='fn x() { println!("<b>hi</b>"); }',
                )
            ]
        }
        report = map_jscpd_report(raw_report, Path("repo-fixture"), 50)
        document = render_clone_report_html(report, Path("repo-fixture"))
        self.assertIn("&lt;b&gt;hi&lt;/b&gt;", document)
        self.assertNotIn("<b>hi</b>", document)

    def test_embeds_fragments_only_for_first_hundred_groups(self) -> None:
        duplicates = [
            _duplicate(
                f"src/a{index:03d}.rs",
                1,
                5,
                f"src/b{index:03d}.rs",
                1,
                5,
                1000 - index,
                fragment=f"fragment-marker-{index:03d}",
            )
            for index in range(101)
        ]
        raw_report = {
            "duplicates": duplicates,
            "statistics": {
                "total": {
                    "sources": 202,
                    "tokens": 500000,
                    "lines": 100000,
                    "percentage": 1.0,
                    "percentageTokens": 1.0,
                }
            },
        }
        report = map_jscpd_report(raw_report, Path("repo-fixture"), 50)
        self.assertEqual(len(report["clones"]), 101)
        self.assertEqual(report["clones"][100]["fragment"], "fragment-marker-100")
        document = render_clone_report_html(report, Path("repo-fixture"))
        self.assertIn("fragment-marker-000", document)
        self.assertIn("fragment-marker-099", document)
        self.assertNotIn("fragment-marker-100", document)
        self.assertIn("超出嵌入上限", document)
        self.assertEqual(document.count('class="clone-group"'), 101)


class JscpdCommandTest(unittest.TestCase):
    def test_find_npx_uses_which_or_raises(self) -> None:
        with mock.patch(
            "tools.liyunian_review.clone_scan.shutil.which", return_value="/tools/npx"
        ) as which:
            self.assertEqual(find_npx_executable(), "/tools/npx")
            which.assert_called_once_with("npx")
        with mock.patch("tools.liyunian_review.clone_scan.shutil.which", return_value=None):
            with self.assertRaises(RuntimeError) as context:
                find_npx_executable()
        self.assertIn("npx", str(context.exception))

    def test_build_command_pins_jscpd_and_arguments(self) -> None:
        repo_root = Path("repo root") / "sample"
        clones_directory = Path("out dir") / "clones"
        command = build_jscpd_command(repo_root, clones_directory, 80, "npx")
        self.assertEqual(command[0], "npx")
        start = command.index("--yes")
        self.assertEqual(
            command[start:],
            [
                "--yes",
                f"jscpd@{JSCPD_VERSION}",
                "--format",
                "rust",
                "--min-tokens",
                "80",
                "--min-lines",
                "1",
                "--reporters",
                "json",
                "--output",
                str(clones_directory),
                "--report-name",
                "jscpd-report",
                "--silent",
                "--ignore",
                ",".join(JSCPD_IGNORE_PATTERNS),
                str(repo_root),
            ],
        )
        self.assertEqual(JSCPD_VERSION, "5.5.0")
        for pattern in (
            "**/target/**",
            "**/node_modules/**",
            "**/.git/**",
            "**/artifacts/**",
            "**/site/**",
            "**/.venv/**",
        ):
            self.assertIn(pattern, JSCPD_IGNORE_PATTERNS)
        self.assertNotIn("experiments", ",".join(JSCPD_IGNORE_PATTERNS))
        if os.name == "nt":
            expected_comspec = os.environ.get("COMSPEC") or shutil.which("cmd.exe") or "cmd.exe"
            wrapped = build_jscpd_command(repo_root, clones_directory, 80, r"C:\tools\npx.cmd")
            self.assertEqual(wrapped[0], expected_comspec)
            self.assertEqual(wrapped[1:4], ["/d", "/s", "/c"])
            self.assertEqual(wrapped[4], r"C:\tools\npx.cmd")
            self.assertEqual(wrapped.index("--yes"), start + 4)
        else:
            direct = build_jscpd_command(repo_root, clones_directory, 80, "/usr/bin/npx")
            self.assertEqual(direct[0], "/usr/bin/npx")

    def test_run_scan_writes_outputs_and_applies_timeout_env(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo_root = Path(temporary) / "repo"
            repo_root.mkdir()
            output_dir = Path(temporary) / "out"
            captured: dict = {}

            def fake_run(command: list[str], **kwargs: object) -> subprocess.CompletedProcess:
                captured["command"] = command
                captured["timeout"] = kwargs.get("timeout")
                raw_output = Path(command[command.index("--output") + 1])
                raw_output.mkdir(parents=True, exist_ok=True)
                (raw_output / "jscpd-report.json").write_text(
                    json.dumps(_sample_raw_report()), encoding="utf-8"
                )
                return subprocess.CompletedProcess(command, 0, stdout="", stderr="")

            with (
                mock.patch(
                    "tools.liyunian_review.clone_scan.find_npx_executable",
                    return_value="npx",
                ),
                mock.patch("tools.liyunian_review.clone_scan.subprocess.run", side_effect=fake_run),
                mock.patch.dict(os.environ, {JSCPD_TIMEOUT_ENV_VAR: "42"}),
            ):
                result = run_clone_scan(repo_root, output_dir, min_tokens=50)
            self.assertEqual(captured["timeout"], 42.0)
            command = captured["command"]
            self.assertIn(f"jscpd@{JSCPD_VERSION}", command)
            for relative in (
                "clones/jscpd-report.json",
                "clones/report.json",
                "clones/index.html",
            ):
                self.assertTrue((output_dir / relative).is_file(), relative)
            report = json.loads((output_dir / "clones" / "report.json").read_text(encoding="utf-8"))
            self.assertEqual(report["parameters"]["tool"], "jscpd")
            self.assertEqual(report["summary"]["clone_group_count"], 2)
            self.assertEqual(
                report["summary"]["elapsed_seconds"], result["summary"]["elapsed_seconds"]
            )
            self.assertEqual(result["clone_group_count"], 2)
            self.assertEqual(result["cloned_instance_count"], 4)
            self.assertEqual(result["largest_clone_group"]["id"], "clone-1")
            self.assertIn("parameters", result)
            self.assertIn("skipped_window_count", result)
            html_document = (output_dir / "clones" / "index.html").read_text(encoding="utf-8")
            self.assertIn("Rust 重复代码检查报告", html_document)
            self.assertIn("耗时", html_document)

    def test_nonzero_exit_raises_with_stderr(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo_root = Path(temporary) / "repo"
            repo_root.mkdir()
            completed = subprocess.CompletedProcess(
                args=[], returncode=7, stdout="stdout text", stderr="jscpd exploded on stderr"
            )
            with (
                mock.patch(
                    "tools.liyunian_review.clone_scan.find_npx_executable",
                    return_value="npx",
                ),
                mock.patch(
                    "tools.liyunian_review.clone_scan.subprocess.run", return_value=completed
                ),
            ):
                with self.assertRaises(RuntimeError) as context:
                    run_clone_scan(repo_root, Path(temporary) / "out")
            message = str(context.exception)
            self.assertIn("jscpd", message)
            self.assertIn("7", message)
            self.assertIn("jscpd exploded on stderr", message)

    def test_timeout_raises_runtime_error(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo_root = Path(temporary) / "repo"
            repo_root.mkdir()
            with (
                mock.patch(
                    "tools.liyunian_review.clone_scan.find_npx_executable",
                    return_value="npx",
                ),
                mock.patch(
                    "tools.liyunian_review.clone_scan.subprocess.run",
                    side_effect=subprocess.TimeoutExpired(cmd=["npx"], timeout=300),
                ),
            ):
                with self.assertRaises(RuntimeError) as context:
                    run_clone_scan(repo_root, Path(temporary) / "out")
            message = str(context.exception)
            self.assertIn("超时", message)
            self.assertIn(JSCPD_TIMEOUT_ENV_VAR, message)

    def test_missing_report_after_zero_exit_raises(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo_root = Path(temporary) / "repo"
            repo_root.mkdir()
            completed = subprocess.CompletedProcess(
                args=[], returncode=0, stdout="", stderr="warning text"
            )
            with (
                mock.patch(
                    "tools.liyunian_review.clone_scan.find_npx_executable",
                    return_value="npx",
                ),
                mock.patch(
                    "tools.liyunian_review.clone_scan.subprocess.run", return_value=completed
                ),
            ):
                with self.assertRaises(RuntimeError) as context:
                    run_clone_scan(repo_root, Path(temporary) / "out")
            self.assertIn("未写出报告文件", str(context.exception))

    def test_min_tokens_must_be_positive(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo_root = Path(temporary) / "repo"
            repo_root.mkdir()
            with self.assertRaises(ValueError):
                run_clone_scan(repo_root, Path(temporary) / "out", min_tokens=0)


@unittest.skipUnless(
    RUN_EXTERNAL_TOOLS and NPX_AVAILABLE,
    "需要设置 LIYUNIAN_REVIEW_RUN_EXTERNAL_TOOLS=1 且 PATH 中存在 npx",
)
class RealJscpdCloneScanTest(unittest.TestCase):
    """真实调用 npx --yes jscpd@5.5.0 的小仓库集成测试；外部工具开关关闭时跳过。"""

    def test_scan_writes_raw_and_unified_reports(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo_root = Path(temporary) / "repo"
            repo_root.mkdir()
            # 两个文件都有互不相同的两行前缀，第二行末尾 token 不同，克隆从第 3 行开始。
            _write(
                repo_root / "src" / "alpha.rs",
                "const ALPHA_HEADER: u32 = 1;\nstruct AlphaMarker { value: u8 }\n" + LONG_FUNCTION,
            )
            _write(
                repo_root / "src" / "beta.rs",
                "const BETA_HEADER: u32 = 2;\nconst BETA_MARKER: u8 = 12;\n" + LONG_FUNCTION,
            )
            _write(repo_root / "src" / "short_one.rs", SHORT_FUNCTION)
            _write(repo_root / "src" / "short_two.rs", SHORT_FUNCTION)
            _write(
                repo_root / "src" / "unrelated.rs",
                "pub fn unique_unrelated(value: u32) -> u32 {\n"
                "    value.wrapping_mul(31).wrapping_add(7)\n"
                "}\n",
            )
            output_dir = repo_root / "artifacts" / "liyunian-review"
            result = run_clone_scan(repo_root, output_dir, min_tokens=50)
            raw_report_path = output_dir / "clones" / "jscpd-report.json"
            report_path = output_dir / "clones" / "report.json"
            html_path = output_dir / "clones" / "index.html"
            for report_file in (raw_report_path, report_path, html_path):
                self.assertTrue(report_file.is_file(), str(report_file))
            raw_report = json.loads(raw_report_path.read_text(encoding="utf-8"))
            self.assertIn("duplicates", raw_report)
            self.assertIn("statistics", raw_report)
            self.assertEqual(len(raw_report["duplicates"]), 1)
            report = json.loads(report_path.read_text(encoding="utf-8"))
            self.assertEqual(report["parameters"]["tool"], "jscpd")
            self.assertEqual(report["parameters"]["tool_version"], "5.5.0")
            self.assertEqual(report["parameters"]["min_tokens"], 50)
            self.assertEqual(report["parameters"]["min_lines"], 1)
            self.assertEqual(report["skipped_window_count"], 0)
            self.assertEqual(report["summary"]["clone_group_count"], 1)
            self.assertEqual(result["clone_group_count"], 1)
            self.assertEqual(result["cloned_instance_count"], 2)
            self.assertEqual(len(report["clones"]), 1)
            clone = report["clones"][0]
            self.assertEqual(clone["id"], "clone-1")
            self.assertEqual(clone["kind"], "exact")
            self.assertEqual(clone["instance_count"], 2)
            self.assertGreaterEqual(clone["token_count"], 60)
            self.assertEqual(clone["duplicated_tokens"], clone["token_count"] * 2)
            self.assertEqual(
                [instance["file"] for instance in clone["instances"]],
                ["src/alpha.rs", "src/beta.rs"],
            )
            expected_start_line = 3
            expected_end_line = 2 + LONG_FUNCTION_LINE_COUNT
            for instance in clone["instances"]:
                self.assertEqual(instance["start_line"], expected_start_line)
                self.assertEqual(instance["end_line"], expected_end_line)
                self.assertEqual(instance["token_count"], clone["token_count"])
                self.assertNotIn("\\", instance["file"])
            self.assertEqual(clone["duplicated_lines"], 2 * LONG_FUNCTION_LINE_COUNT)
            self.assertIn("total + 17u32", clone["fragment"])
            self.assertEqual(clone["fragment"], raw_report["duplicates"][0]["fragment"])
            self.assertEqual(result["largest_clone_group"]["id"], "clone-1")
            self.assertEqual(
                [entry["file"] for entry in result["top_files"]],
                ["src/alpha.rs", "src/beta.rs"],
            )
            self.assertEqual(result["top_files"][0]["clone_instance_count"], 1)
            self.assertEqual(result["top_files"][0]["clone_group_count"], 1)
            self.assertEqual(result["top_files"][0]["duplicated_tokens"], clone["token_count"])
            self.assertEqual(result["duplicated_line_occurrences"], 2 * LONG_FUNCTION_LINE_COUNT)
            self.assertGreater(result["token_duplication_ratio"], 0.0)
            self.assertLessEqual(result["token_duplication_ratio"], 1.0)
            self.assertEqual(result["parameters"]["tool"], "jscpd")
            self.assertIn("skipped_window_count", result)

            html_document = html_path.read_text(encoding="utf-8")
            for expected_text in (
                "Rust 重复代码检查报告",
                "克隆组",
                "重复 token 占比",
                "最大克隆组",
                "jscpd 5.5.0",
                "src/alpha.rs",
                "src/beta.rs",
                "不是语义等价证明",
                "耗时",
            ):
                self.assertIn(expected_text, html_document)
            for forbidden in ("<link", "<script src", " src=", "@import", "url(", "<iframe"):
                self.assertNotIn(forbidden, html_document)
            report_text = report_path.read_text(encoding="utf-8")
            for unreported in ("short_one.rs", "short_two.rs", "unrelated.rs"):
                self.assertNotIn(unreported, report_text)
                self.assertNotIn(unreported, html_document)
            self.assertEqual(result["clones"], report["clones"])

    def test_ignored_directories_are_skipped_and_experiments_are_scanned(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo_root = Path(temporary) / "repo"
            repo_root.mkdir()
            for relative in (
                "src/alpha.rs",
                "src/beta.rs",
                "experiments/copy.rs",
                "target/target_only.rs",
                "node_modules/pkg/node_modules_only.rs",
                "site/site_only.rs",
                "artifacts/artifacts_only.rs",
                ".venv/venv_only.rs",
                "dist/dist_only.rs",
            ):
                _write(repo_root / relative, LONG_FUNCTION)
            output_dir = Path(temporary) / "report-output"
            result = run_clone_scan(repo_root, output_dir, min_tokens=50)
            raw_report = json.loads(
                (output_dir / "clones" / "jscpd-report.json").read_text(encoding="utf-8")
            )
            self.assertEqual(raw_report["statistics"]["total"]["sources"], 3)
            self.assertEqual(result["clone_group_count"], 1)
            self.assertEqual(result["clone_pair_count"], 2)
            self.assertEqual(result["cloned_instance_count"], 3)
            clone = result["clones"][0]
            self.assertEqual(clone["instance_count"], 3)
            self.assertEqual(
                sorted(instance["file"] for instance in clone["instances"]),
                ["experiments/copy.rs", "src/alpha.rs", "src/beta.rs"],
            )
            self.assertEqual(clone["duplicated_tokens"], clone["token_count"] * 3)
            self.assertEqual(clone["duplicated_lines"], 3 * LONG_FUNCTION_LINE_COUNT)
            for instance in clone["instances"]:
                self.assertEqual(instance["start_line"], 1)
                self.assertEqual(instance["end_line"], LONG_FUNCTION_LINE_COUNT)
            self.assertIn("experiments/copy.rs", [entry["file"] for entry in result["top_files"]])
            report_text = (output_dir / "clones" / "report.json").read_text(encoding="utf-8")
            html_document = (output_dir / "clones" / "index.html").read_text(encoding="utf-8")
            for excluded_name in (
                "target_only.rs",
                "node_modules_only.rs",
                "site_only.rs",
                "artifacts_only.rs",
                "venv_only.rs",
                "dist_only.rs",
            ):
                self.assertNotIn(excluded_name, report_text)
                self.assertNotIn(excluded_name, html_document)


if __name__ == "__main__":
    unittest.main()
