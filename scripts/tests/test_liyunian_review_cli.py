"""liyunian-review 命令行入口与顶层汇总页测试（阶段函数用 mock 替换）。"""

from __future__ import annotations

import io
import json
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path
from unittest.mock import patch

from tools.liyunian_review.cli import (
    _compact_summary,
    main,
    render_index_html,
)


def sample_summaries() -> dict[str, dict[str, object]]:
    """四个阶段的典型汇总字典。"""
    return {
        "history": {
            "commit_count": 3,
            "last": {
                "total_lines": 1200,
                "total_files": 4,
                "mean_lines_per_file": 300.0,
                "median_lines_per_file": 250.0,
            },
            "mean_peak": {"value": 310.5, "short_commit": "abc1234"},
        },
        "graph": {
            "file_count": 4,
            "item_count": 10,
            "edge_count": 12,
            "scip_tool": "rust-analyzer",
        },
        "dead-code": {"candidate_count": 2, "candidate_lines": 30},
        "clones": {"clone_group_count": 1, "token_duplication_ratio": 0.25},
    }


class RenderIndexHtmlTest(unittest.TestCase):
    def test_cards_links_and_no_errors(self) -> None:
        text = render_index_html(sample_summaries(), "HEAD", "2026-12-28 14:00:00 +0800", {})
        self.assertIn("理与念项目代码治理报告", text)
        for link in (
            "history/index.html",
            "graph/index.html",
            "dead-code/index.html",
            "clones/index.html",
        ):
            self.assertIn(link, text)
        self.assertIn(">300<", text)
        self.assertIn("310.5", text)
        self.assertIn("abc1234", text)
        self.assertIn("rust-analyzer SCIP + tree-sitter-rust", text)
        self.assertNotIn("失败", text)

    def test_failed_stage_is_escaped(self) -> None:
        text = render_index_html({}, "HEAD", "t", {"graph": "boom <x>"})
        self.assertIn("Rust 代码关系图谱（失败）", text)
        self.assertIn("boom &lt;x&gt;", text)


class CompactSummaryTest(unittest.TestCase):
    def test_large_lists_are_replaced(self) -> None:
        summary = {"small": 1, "huge": list(range(100))}
        compact = _compact_summary(summary, size_limit=50)
        self.assertEqual(compact["small"], 1)
        self.assertTrue(compact["huge"]["omitted"])
        self.assertEqual(compact["huge"]["count"], 100)


class MainTest(unittest.TestCase):
    def test_directory_that_is_not_a_repository_returns_2(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            stdout = io.StringIO()
            stderr = io.StringIO()
            with redirect_stdout(stdout), redirect_stderr(stderr):
                code = main(["history", "--repo", temporary])
            self.assertEqual(code, 2)
            self.assertIn("不是仓库根目录", stderr.getvalue())

    def test_all_stages_write_top_level_reports_with_mocked_stages(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary) / "repo"
            (repo / ".git").mkdir(parents=True)
            output = Path(temporary) / "reports"
            stdout = io.StringIO()
            stderr = io.StringIO()
            with patch("tools.liyunian_review.cli.run_stage", return_value={"ok": 1}) as stage:
                with redirect_stdout(stdout), redirect_stderr(stderr):
                    code = main(["all", "--repo", str(repo), "--out", str(output)])
            self.assertEqual(code, 0, stderr.getvalue())
            self.assertEqual(stage.call_count, 4)
            self.assertTrue((output / "index.html").is_file())
            summary_path = output / "index_summary.json"
            self.assertTrue(summary_path.is_file())
            data = json.loads(summary_path.read_text(encoding="utf-8"))
            self.assertEqual(set(data["summaries"]), {"history", "graph", "dead-code", "clones"})
            self.assertEqual(data["errors"], {})
            self.assertIn(
                "理与念项目代码治理报告", (output / "index.html").read_text(encoding="utf-8")
            )

    def test_failed_stage_sets_exit_code_and_records_error(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary) / "repo"
            (repo / ".git").mkdir(parents=True)
            output = Path(temporary) / "reports"
            stdout = io.StringIO()
            stderr = io.StringIO()

            def fake_stage(stage: str, *args: object, **kwargs: object) -> dict[str, object]:
                if stage == "graph":
                    raise RuntimeError("scip failed")
                return {"ok": 1}

            with patch("tools.liyunian_review.cli.run_stage", side_effect=fake_stage):
                with redirect_stdout(stdout), redirect_stderr(stderr):
                    code = main(["all", "--repo", str(repo), "--out", str(output)])
            self.assertEqual(code, 1)
            data = json.loads((output / "index_summary.json").read_text(encoding="utf-8"))
            self.assertIn("scip failed", data["errors"]["graph"])
            self.assertIn(
                "Rust 代码关系图谱（失败）", (output / "index.html").read_text(encoding="utf-8")
            )


if __name__ == "__main__":
    unittest.main()
