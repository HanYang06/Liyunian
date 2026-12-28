"""gelv-review 命令行入口与顶层汇总页测试。"""

from __future__ import annotations

import io
import subprocess
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from pathlib import Path

from tools.gelv_review.cli import main, render_index_html


def _write(path: Path, text: str) -> None:
    """以 UTF-8 写入文本并创建父目录。"""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8", newline="")


class RenderIndexHtmlTest(unittest.TestCase):
    def test_cards_links_and_no_errors(self) -> None:
        summaries = {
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
            "graph": {"file_count": 4, "item_count": 10, "edge_count": 12},
            "dead-code": {"candidate_count": 2, "candidate_lines": 30},
            "clones": {"clone_group_count": 1, "token_duplication_ratio": 0.25},
        }
        text = render_index_html(summaries, "HEAD", "2026-12-28 14:00:00 +0800", {})
        self.assertIn("格律仓库代码治理报告", text)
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
        self.assertNotIn("失败", text)

    def test_failed_stage_is_escaped(self) -> None:
        text = render_index_html({}, "HEAD", "t", {"graph": "boom <x>"})
        self.assertIn("Rust 代码关系图谱（失败）", text)
        self.assertIn("boom &lt;x&gt;", text)


class MainTest(unittest.TestCase):
    def test_directory_that_is_not_a_repository_returns_2(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            stdout = io.StringIO()
            stderr = io.StringIO()
            with redirect_stdout(stdout), redirect_stderr(stderr):
                code = main(["history", "--repo", temporary])
            self.assertEqual(code, 2)
            self.assertIn("不是仓库根目录", stderr.getvalue())

    def test_all_stages_run_on_small_git_repository(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)
            subprocess.run(["git", "init", "-q"], cwd=repo, check=True)
            subprocess.run(["git", "config", "user.name", "Fixture"], cwd=repo, check=True)
            subprocess.run(
                ["git", "config", "user.email", "fixture@example.com"], cwd=repo, check=True
            )
            _write(
                repo / "src" / "lib.rs",
                "pub fn used() -> i32 { 1 }\n",
            )
            _write(
                repo / "src" / "main.rs",
                "fn run() -> i32 { lib::used() }\nfn main() { let _ = run(); }\n",
            )
            _write(repo / "README.md", "# fixture\n")
            subprocess.run(["git", "add", "-A"], cwd=repo, check=True)
            subprocess.run(["git", "commit", "-qm", "fixture"], cwd=repo, check=True)
            output = repo / "reports"
            stdout = io.StringIO()
            stderr = io.StringIO()
            with redirect_stdout(stdout), redirect_stderr(stderr):
                code = main(["all", "--repo", str(repo), "--out", str(output)])
            self.assertEqual(code, 0, stderr.getvalue())
            for relative in (
                "index.html",
                "index_summary.json",
                "history/metrics.csv",
                "history/summary.json",
                "history/index.html",
                "graph/graph.json",
                "graph/index.html",
                "dead-code/report.json",
                "dead-code/index.html",
                "clones/report.json",
                "clones/index.html",
            ):
                self.assertTrue((output / relative).is_file(), relative)
            self.assertIn(
                "格律仓库代码治理报告", (output / "index.html").read_text(encoding="utf-8")
            )


if __name__ == "__main__":
    unittest.main()
