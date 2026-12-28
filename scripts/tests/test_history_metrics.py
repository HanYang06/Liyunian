"""history_metrics 的提交级行数统计、汇总与报告测试。

每个用例都在 tempfile 创建的临时目录中初始化一个真实的小 git 仓库（配置 user.name 与
user.email、关闭自动换行转换、固定作者与提交日期），不访问网络，也不依赖当前工作区的
提交历史。测试覆盖行数口径、百分位、阈值计数、重命名与删除、合并提交、汇总字段、
CSV/JSON/HTML 产物、ref 参数与非法 ref 的清晰报错。
"""

from __future__ import annotations

import csv
import dataclasses
import json
import os
import subprocess
import tempfile
import unittest
from pathlib import Path
from typing import cast

from tools.liyunian_review.history_metrics import (
    CommitMetrics,
    HistoryMetricsError,
    collect_commit_metrics,
    run_history,
    summarize_metrics,
)


def file_with_line_count(line_count: int) -> bytes:
    """生成恰好 line_count 行且以换行符结尾的文件内容；0 行是空文件。"""
    return b"".join(f"line {index}\n".encode("ascii") for index in range(1, line_count + 1))


def extract_panel(html_text: str, heading: str) -> str:
    """按标题截取报告里的一个面板（从标题到下一个 section 结束），便于断言表格内容。"""
    heading_text = f"<h2>{heading}</h2>"
    heading_index = html_text.find(heading_text)
    if heading_index < 0:
        raise AssertionError(f"报告缺少标题：{heading}")
    section_end = html_text.find("</section>", heading_index)
    if section_end < 0:
        raise AssertionError(f"标题 {heading} 之后缺少 </section>")
    return html_text[heading_index:section_end]


class TemporaryGitRepositoryTestCase(unittest.TestCase):
    """为每个测试准备临时 git 仓库：关闭自动换行转换，固定提交身份与提交日期。"""

    repository: Path

    def setUp(self) -> None:
        temporary_directory = tempfile.TemporaryDirectory(prefix="history-metrics-")
        self.addCleanup(temporary_directory.cleanup)
        self.repository = Path(temporary_directory.name)
        self.run_git("init", "-q", "-b", "main")
        self.run_git("config", "user.name", "History Metrics Test")
        self.run_git("config", "user.email", "history-metrics@example.invalid")
        self.run_git("config", "commit.gpgsign", "false")
        self.run_git("config", "core.autocrlf", "false")
        self.run_git("config", "core.safecrlf", "false")
        self.run_git("config", "core.filemode", "false")

    def run_git(self, *arguments: str, environment: dict[str, str] | None = None) -> str:
        """在临时仓库中执行 git 并返回标准输出；失败时让测试立即失败并展示 stderr。"""
        completed = subprocess.run(
            ["git", "-C", str(self.repository), *arguments],
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            env=environment,
        )
        if completed.returncode != 0:
            raise AssertionError(
                f"git {' '.join(arguments)} 失败（退出码 {completed.returncode}）："
                f"{completed.stderr.strip()}"
            )
        return completed.stdout

    def write_file(self, relative_path: str, content: str | bytes) -> None:
        """在临时仓库中写入文件（自动创建父目录），按字节原样写入以保留换行风格。"""
        path = self.repository / relative_path
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_bytes(content.encode("utf-8") if isinstance(content, str) else content)

    def commit(self, message: str, *, authored_at: str = "2026-01-01T10:00:00+08:00") -> str:
        """暂存全部改动并提交，作者与提交日期都用 authored_at 固定，返回新提交的 sha。"""
        git_environment = os.environ.copy()
        git_environment["GIT_AUTHOR_DATE"] = authored_at
        git_environment["GIT_COMMITTER_DATE"] = authored_at
        self.run_git("add", "--all")
        self.run_git("commit", "-q", "-m", message, environment=git_environment)
        return self.run_git("rev-parse", "HEAD").strip()

    def merge_branch(self, branch: str, message: str, *, authored_at: str) -> str:
        """以 --no-ff 合并分支，固定合并提交的作者与提交日期，返回合并提交的 sha。"""
        git_environment = os.environ.copy()
        git_environment["GIT_AUTHOR_DATE"] = authored_at
        git_environment["GIT_COMMITTER_DATE"] = authored_at
        self.run_git("merge", "--no-ff", "-q", "-m", message, branch, environment=git_environment)
        return self.run_git("rev-parse", "HEAD").strip()

    def short_commit(self, commit: str) -> str:
        """返回 git 自己计算的短 sha（%h），用于与 CommitMetrics.short_commit 对比。"""
        return self.run_git("show", "-s", "--format=%h", commit).strip()


class CollectCommitMetricsTest(TemporaryGitRepositoryTestCase):
    def test_line_counting_history_order_and_file_filtering(self) -> None:
        self.write_file("src/main.rs", file_with_line_count(10))
        self.write_file("src/lib.rs", b"fn a() {}\r\nfn b() {}\r\n")
        self.write_file("empty.rs", b"")
        self.write_file("README.md", file_with_line_count(4))
        self.write_file("docs/guide.md", file_with_line_count(6))
        self.write_file("no_newline.md", b"alpha\nbeta")
        self.write_file("data.md", b"\xff\xfe\n")
        self.write_file("notes.txt", file_with_line_count(100))
        self.write_file("Cargo.toml", b"[package]\nname = 'x'\n")
        self.write_file("UPPER.RS", file_with_line_count(50))
        first_commit = self.commit(
            "feat: 初始导入 .rs 与 .md", authored_at="2026-01-01T10:00:00+08:00"
        )

        self.write_file("src/main.rs", file_with_line_count(600))
        self.write_file("src/large.rs", file_with_line_count(5001))
        self.write_file("big.md", file_with_line_count(1001))
        self.run_git("mv", "README.md", "docs/HANDBOOK.md")
        self.write_file("docs/HANDBOOK.md", file_with_line_count(700))
        self.run_git("rm", "-q", "docs/guide.md")
        self.run_git("rm", "-q", "empty.rs")
        self.write_file("no_newline.md", b"only")
        second_commit = self.commit(
            "refactor: 改名、删除并新增超大文件", authored_at="2026-01-02T09:00:00+08:00"
        )

        rows = collect_commit_metrics(self.repository)
        self.assertEqual([row.commit for row in rows], [first_commit, second_commit])
        self.assertEqual(
            [row.commit for row in rows],
            self.run_git("rev-list", "--reverse", "--topo-order", "HEAD").split(),
        )
        first_row, second_row = rows

        self.assertEqual(first_row.short_commit, self.short_commit(first_commit))
        self.assertEqual(first_row.authored_at, "2026-01-01T10:00:00+08:00")
        self.assertEqual(
            first_row.committed_at,
            self.run_git("show", "-s", "--format=%cI", first_commit).strip(),
        )
        self.assertEqual(first_row.subject, "feat: 初始导入 .rs 与 .md")
        self.assertEqual(
            (
                first_row.rust_files,
                first_row.rust_lines,
                first_row.markdown_files,
                first_row.markdown_lines,
            ),
            (3, 12, 4, 13),
        )
        self.assertEqual((first_row.total_files, first_row.total_lines), (7, 25))
        self.assertAlmostEqual(first_row.mean_lines_per_file, 25 / 7)
        self.assertEqual(first_row.median_lines_per_file, 2.0)
        self.assertAlmostEqual(first_row.p90_lines_per_file, 7.6)
        self.assertEqual(
            (first_row.max_lines_in_file, first_row.max_file_path), (10, "src/main.rs")
        )
        self.assertEqual(
            (
                first_row.files_over_500,
                first_row.files_over_1000,
                first_row.files_over_2000,
                first_row.files_over_5000,
            ),
            (0, 0, 0, 0),
        )

        self.assertEqual(second_row.short_commit, self.short_commit(second_commit))
        self.assertEqual(second_row.authored_at, "2026-01-02T09:00:00+08:00")
        self.assertEqual(second_row.subject, "refactor: 改名、删除并新增超大文件")
        self.assertEqual(
            (
                second_row.rust_files,
                second_row.rust_lines,
                second_row.markdown_files,
                second_row.markdown_lines,
            ),
            (3, 5603, 4, 1703),
        )
        self.assertEqual((second_row.total_files, second_row.total_lines), (7, 7306))
        self.assertAlmostEqual(second_row.mean_lines_per_file, 7306 / 7)
        self.assertEqual(second_row.median_lines_per_file, 600.0)
        self.assertAlmostEqual(second_row.p90_lines_per_file, 2601.0)
        self.assertEqual(
            (second_row.max_lines_in_file, second_row.max_file_path),
            (5001, "src/large.rs"),
        )
        self.assertEqual(
            (
                second_row.files_over_500,
                second_row.files_over_1000,
                second_row.files_over_2000,
                second_row.files_over_5000,
            ),
            (4, 2, 1, 1),
        )

        summary = summarize_metrics(rows, "HEAD", repo_root=self.repository)
        largest_files = cast(list[dict[str, object]], summary["largest_files"])
        paths = {str(entry["path"]) for entry in largest_files}
        self.assertIn("docs/HANDBOOK.md", paths)
        self.assertNotIn("README.md", paths)
        self.assertNotIn("docs/guide.md", paths)
        self.assertNotIn("empty.rs", paths)
        self.assertNotIn("UPPER.RS", paths)
        self.assertNotIn("notes.txt", paths)

        with self.assertRaises(dataclasses.FrozenInstanceError):
            setattr(second_row, "subject", "changed")

    def test_threshold_counts_boundaries_and_percentiles(self) -> None:
        for relative_path, line_count in (
            ("exact/500.md", 500),
            ("exact/1000.md", 1000),
            ("exact/2000.md", 2000),
            ("exact/5000.md", 5000),
            ("over/501.rs", 501),
            ("over/1001.rs", 1001),
            ("over/2001.rs", 2001),
            ("over/5001.rs", 5001),
        ):
            self.write_file(relative_path, file_with_line_count(line_count))
        self.commit("test: 阈值边界")

        row = collect_commit_metrics(self.repository)[-1]
        self.assertEqual(row.total_files, 8)
        self.assertEqual(row.rust_files, 4)
        self.assertEqual(row.rust_lines, 501 + 1001 + 2001 + 5001)
        self.assertEqual(row.markdown_files, 4)
        self.assertEqual(row.markdown_lines, 500 + 1000 + 2000 + 5000)
        self.assertEqual(row.total_lines, 17004)
        self.assertAlmostEqual(row.mean_lines_per_file, 17004 / 8)
        self.assertAlmostEqual(row.median_lines_per_file, (1001 + 2000) / 2)
        self.assertAlmostEqual(row.p90_lines_per_file, 5000.3)
        self.assertEqual((row.max_lines_in_file, row.max_file_path), (5001, "over/5001.rs"))
        self.assertEqual(
            (
                row.files_over_500,
                row.files_over_1000,
                row.files_over_2000,
                row.files_over_5000,
            ),
            (7, 5, 3, 1),
        )

    def test_empty_source_set_and_tie_break_for_max_file(self) -> None:
        self.write_file("Cargo.toml", b"[package]\nname = 'x'\n")
        self.write_file("notes.txt", b"not source\n")
        self.commit("chore: 只有非目标文件")

        empty_row = collect_commit_metrics(self.repository)[-1]
        self.assertEqual(
            (
                empty_row.total_files,
                empty_row.total_lines,
                empty_row.rust_files,
                empty_row.markdown_files,
            ),
            (0, 0, 0, 0),
        )
        self.assertEqual(empty_row.mean_lines_per_file, 0.0)
        self.assertEqual(empty_row.median_lines_per_file, 0.0)
        self.assertEqual(empty_row.p90_lines_per_file, 0.0)
        self.assertEqual((empty_row.max_lines_in_file, empty_row.max_file_path), (0, ""))
        self.assertEqual(
            (
                empty_row.files_over_500,
                empty_row.files_over_1000,
                empty_row.files_over_2000,
                empty_row.files_over_5000,
            ),
            (0, 0, 0, 0),
        )

        self.write_file("z.md", file_with_line_count(5))
        self.write_file("a.md", file_with_line_count(5))
        self.write_file("deep/a.md", file_with_line_count(5))
        self.write_file("nested/b.rs", file_with_line_count(3))
        self.commit("feat: 并列最大文件")

        row = collect_commit_metrics(self.repository)[-1]
        self.assertEqual((row.total_files, row.total_lines), (4, 18))
        self.assertEqual((row.markdown_files, row.rust_files), (3, 1))
        self.assertAlmostEqual(row.mean_lines_per_file, 18 / 4)
        self.assertEqual(row.median_lines_per_file, 5.0)
        self.assertAlmostEqual(row.p90_lines_per_file, 5.0)
        self.assertEqual((row.max_lines_in_file, row.max_file_path), (5, "a.md"))

    def test_commit_with_many_files_reads_all_blobs_without_blocking(self) -> None:
        # 旧实现把整批请求一次写入 stdin；文件多时请求会超过管道缓冲区，与 stdout 响应互相等待。
        for number in range(1, 201):
            self.write_file(f"split/file{number:03d}.md", b"first\nsecond\n")
        self.write_file("src/only.rs", b"fn main() {}\n")
        first_commit = self.commit(
            "feat: 200 个 Markdown 文件", authored_at="2026-01-01T10:00:00+08:00"
        )
        self.write_file("split/file001.md", b"first\n")
        second_commit = self.commit("chore: 修改一个文件", authored_at="2026-01-02T10:00:00+08:00")

        rows = collect_commit_metrics(self.repository)
        self.assertEqual([row.commit for row in rows], [first_commit, second_commit])
        self.assertEqual((rows[0].total_files, rows[0].total_lines), (201, 401))
        self.assertEqual((rows[0].rust_files, rows[0].markdown_files), (1, 200))
        self.assertEqual((rows[1].total_files, rows[1].total_lines), (201, 400))
        self.assertEqual(rows[1].median_lines_per_file, 2.0)
        self.assertEqual(rows[1].max_lines_in_file, 2)
        self.assertEqual(rows[1].max_file_path, "split/file002.md")

    def test_merge_commit_and_branch_commits_are_included(self) -> None:
        self.write_file("base.rs", file_with_line_count(10))
        self.write_file("base.md", file_with_line_count(2))
        base_commit = self.commit("feat: 基础文件", authored_at="2026-01-01T10:00:00+08:00")

        self.run_git("switch", "-q", "-c", "feature")
        self.write_file("feature.rs", file_with_line_count(20))
        feature_commit = self.commit("feat: 分支功能", authored_at="2026-01-03T10:00:00+08:00")

        self.run_git("switch", "-q", "main")
        self.write_file("base.rs", file_with_line_count(30))
        main_commit = self.commit("feat: 主干修改", authored_at="2026-01-04T10:00:00+08:00")

        merge_commit = self.merge_branch(
            "feature", "merge: 合并 feature 分支", authored_at="2026-01-05T10:00:00+08:00"
        )

        rows = collect_commit_metrics(self.repository)
        expected_order = self.run_git("rev-list", "--reverse", "--topo-order", "HEAD").split()
        self.assertEqual([row.commit for row in rows], expected_order)
        self.assertEqual(len(rows), 4)
        self.assertEqual(
            {row.commit for row in rows},
            {base_commit, feature_commit, main_commit, merge_commit},
        )
        commit_order = [row.commit for row in rows]
        self.assertEqual(commit_order[0], base_commit)
        self.assertEqual(commit_order[-1], merge_commit)
        self.assertLess(commit_order.index(feature_commit), commit_order.index(merge_commit))
        self.assertLess(commit_order.index(main_commit), commit_order.index(merge_commit))

        rows_by_commit = {row.commit: row for row in rows}
        feature_row = rows_by_commit[feature_commit]
        self.assertEqual((feature_row.total_files, feature_row.total_lines), (3, 32))
        self.assertEqual(feature_row.max_file_path, "feature.rs")

        main_row = rows_by_commit[main_commit]
        self.assertEqual((main_row.total_files, main_row.total_lines), (2, 32))
        self.assertEqual((main_row.max_lines_in_file, main_row.max_file_path), (30, "base.rs"))

        merge_row = rows_by_commit[merge_commit]
        self.assertEqual(merge_row.authored_at, "2026-01-05T10:00:00+08:00")
        self.assertEqual(merge_row.committed_at, "2026-01-05T10:00:00+08:00")
        self.assertEqual(merge_row.subject, "merge: 合并 feature 分支")
        self.assertEqual((merge_row.rust_files, merge_row.rust_lines), (2, 30 + 20))
        self.assertEqual((merge_row.markdown_files, merge_row.markdown_lines), (1, 2))
        self.assertEqual((merge_row.total_files, merge_row.total_lines), (3, 52))
        self.assertAlmostEqual(merge_row.mean_lines_per_file, 52 / 3)
        self.assertEqual(merge_row.median_lines_per_file, 20.0)
        self.assertEqual((merge_row.max_lines_in_file, merge_row.max_file_path), (30, "base.rs"))
        self.assertTrue(merge_row.short_commit)

    def test_ref_parameter_and_invalid_ref_error(self) -> None:
        self.write_file("a.rs", file_with_line_count(2))
        first_commit = self.commit("c1", authored_at="2026-01-01T10:00:00+08:00")
        self.write_file("a.rs", file_with_line_count(4))
        self.write_file("b.md", file_with_line_count(3))
        second_commit = self.commit("c2", authored_at="2026-01-02T10:00:00+08:00")
        self.write_file("c.md", b"# c\n")
        self.commit("c3", authored_at="2026-01-03T10:00:00+08:00")

        rows = collect_commit_metrics(self.repository, "HEAD~1")
        self.assertEqual([row.commit for row in rows], [first_commit, second_commit])
        self.assertEqual(rows[-1].total_files, 2)
        self.assertEqual(rows[-1].total_lines, 7)

        summary = summarize_metrics(rows, "HEAD~1", repo_root=self.repository)
        self.assertEqual(summary["ref"], "HEAD~1")
        self.assertEqual(summary["commit_count"], 2)
        last = cast(dict[str, object], summary["last"])
        self.assertEqual(last["commit"], second_commit)

        with self.assertRaises(HistoryMetricsError) as raised:
            collect_commit_metrics(self.repository, "no-such-reference")
        message = str(raised.exception)
        self.assertIn("no-such-reference", message)
        self.assertIn("无法解析 git 引用", message)

        with self.assertRaises(HistoryMetricsError) as raised_summary:
            summarize_metrics(rows, "no-such-reference", repo_root=self.repository)
        self.assertIn("no-such-reference", str(raised_summary.exception))

        missing_repository = self.repository / "missing-directory"
        with self.assertRaises(HistoryMetricsError) as raised_missing:
            collect_commit_metrics(missing_repository)
        self.assertIn("仓库目录不存在", str(raised_missing.exception))

    def test_single_commit_repository_renders_without_division_errors(self) -> None:
        self.write_file("only.rs", b"one\ntwo\n")
        only_commit = self.commit("chore: 唯一提交", authored_at="2026-04-01T10:00:00+08:00")

        rows = collect_commit_metrics(self.repository)
        self.assertEqual(len(rows), 1)
        row = rows[0]
        self.assertEqual(row.commit, only_commit)
        self.assertEqual(
            (row.total_files, row.total_lines, row.rust_files, row.rust_lines), (1, 2, 1, 2)
        )
        self.assertEqual(row.mean_lines_per_file, 2.0)
        self.assertEqual(row.median_lines_per_file, 2.0)
        self.assertEqual(row.p90_lines_per_file, 2.0)
        self.assertEqual((row.max_lines_in_file, row.max_file_path), (2, "only.rs"))

        output_directory = self.repository / "out"
        summary = run_history(self.repository, output_directory, "HEAD")
        self.assertEqual(summary["commit_count"], 1)
        html_text = (output_directory / "history" / "index.html").read_text(encoding="utf-8")
        self.assertEqual(html_text.count('class="chart-svg"'), 4)
        self.assertIn("only.rs", html_text)


class SummarizeMetricsTest(TemporaryGitRepositoryTestCase):
    def test_summary_fields_peaks_largest_files_and_per_day(self) -> None:
        for number in range(1, 36):
            self.write_file(f"docs/page{number:02d}.md", file_with_line_count(number))
        first_commit = self.commit("docs: 添加 35 个页面", authored_at="2026-02-01T08:00:00+08:00")

        self.write_file("src/main.rs", file_with_line_count(100))
        self.write_file("docs/page01.md", file_with_line_count(40))
        self.run_git("rm", "-q", "docs/page02.md")
        second_commit = self.commit(
            "feat: 添加主程序并调整页面", authored_at="2026-02-01T12:00:00+08:00"
        )

        self.write_file("big.rs", file_with_line_count(600))
        self.write_file("huge.md", file_with_line_count(1001))
        third_commit = self.commit("feat: 添加大文件", authored_at="2026-02-02T09:00:00+08:00")

        rows = collect_commit_metrics(self.repository)
        summary = summarize_metrics(rows, "HEAD", repo_root=self.repository)
        json.dumps(summary, ensure_ascii=False)

        self.assertEqual(summary["ref"], "HEAD")
        self.assertEqual(summary["commit_count"], 3)
        first = cast(dict[str, object], summary["first"])
        last = cast(dict[str, object], summary["last"])

        self.assertEqual(first["commit"], first_commit)
        self.assertEqual(first["short_commit"], self.short_commit(first_commit))
        self.assertEqual(first["date"], "2026-02-01T08:00:00+08:00")
        self.assertEqual(first["total_files"], 35)
        self.assertEqual(first["total_lines"], 630)
        self.assertAlmostEqual(float(cast(float, first["mean_lines_per_file"])), 18.0)
        self.assertAlmostEqual(float(cast(float, first["median"])), 18.0)
        self.assertAlmostEqual(float(cast(float, first["p90"])), 31.6)
        self.assertEqual(first["max"], 35)
        self.assertEqual(
            [first["mean"], first["median"], first["p90"], first["max"]],
            [
                first["mean_lines_per_file"],
                first["median_lines_per_file"],
                first["p90_lines_per_file"],
                first["max_lines_in_file"],
            ],
        )

        self.assertEqual(last["commit"], third_commit)
        self.assertEqual(last["short_commit"], self.short_commit(third_commit))
        self.assertEqual(last["date"], "2026-02-02T09:00:00+08:00")
        self.assertEqual(last["total_files"], 37)
        self.assertEqual(last["total_lines"], 2368)
        self.assertAlmostEqual(float(cast(float, last["mean_lines_per_file"])), 64.0)
        self.assertAlmostEqual(float(cast(float, last["median_lines_per_file"])), 21.0)
        self.assertAlmostEqual(float(cast(float, last["p90_lines_per_file"])), 37.0)
        self.assertEqual(last["max_lines_in_file"], 1001)
        self.assertEqual(last["max_file_path"], "huge.md")

        mean_peak = cast(dict[str, object], summary["mean_peak"])
        self.assertEqual(mean_peak["commit"], third_commit)
        self.assertEqual(mean_peak["short_commit"], self.short_commit(third_commit))
        self.assertEqual(mean_peak["metric"], "mean_lines_per_file")
        self.assertAlmostEqual(float(cast(float, mean_peak["value"])), 64.0)
        self.assertAlmostEqual(float(cast(float, mean_peak["mean_lines_per_file"])), 64.0)

        max_file_peak = cast(dict[str, object], summary["max_file_peak"])
        self.assertEqual(max_file_peak["commit"], third_commit)
        self.assertEqual(max_file_peak["metric"], "max_lines_in_file")
        self.assertEqual(max_file_peak["value"], 1001)
        self.assertEqual(max_file_peak["max_lines_in_file"], 1001)
        self.assertEqual(max_file_peak["max_file_path"], "huge.md")

        largest_files = cast(list[dict[str, object]], summary["largest_files"])
        self.assertEqual(len(largest_files), 30)
        self.assertEqual(largest_files[0], {"path": "huge.md", "lines": 1001, "kind": "markdown"})
        self.assertEqual(largest_files[1], {"path": "big.rs", "lines": 600, "kind": "rust"})
        self.assertEqual(largest_files[2], {"path": "src/main.rs", "lines": 100, "kind": "rust"})
        self.assertEqual(
            largest_files[3],
            {"path": "docs/page01.md", "lines": 40, "kind": "markdown"},
        )
        self.assertEqual(
            largest_files[-1],
            {"path": "docs/page10.md", "lines": 10, "kind": "markdown"},
        )
        line_values = [int(cast(int, entry["lines"])) for entry in largest_files]
        self.assertEqual(line_values, sorted(line_values, reverse=True))
        largest_paths = {str(entry["path"]) for entry in largest_files}
        self.assertNotIn("docs/page02.md", largest_paths)
        self.assertNotIn("docs/page09.md", largest_paths)
        self.assertIn("docs/page10.md", largest_paths)

        per_day = cast(list[dict[str, object]], summary["per_day"])
        self.assertEqual([day["date"] for day in per_day], ["2026-02-01", "2026-02-02"])
        self.assertEqual(per_day[0]["commits"], 2)
        self.assertEqual(per_day[0]["last_short_commit"], self.short_commit(second_commit))
        self.assertEqual(per_day[0]["last_total_files"], 35)
        self.assertEqual(per_day[0]["last_total_lines"], 767)
        self.assertAlmostEqual(float(cast(float, per_day[0]["last_mean_lines_per_file"])), 767 / 35)
        self.assertEqual(per_day[0]["last_max_lines_in_file"], 100)
        self.assertEqual(per_day[1]["commits"], 1)
        self.assertEqual(per_day[1]["last_total_lines"], 2368)
        self.assertAlmostEqual(float(cast(float, per_day[1]["last_mean_lines_per_file"])), 64.0)
        self.assertEqual(per_day[1]["last_max_lines_in_file"], 1001)

        previous_directory = Path.cwd()
        try:
            os.chdir(self.repository)
            summary_with_current_directory = summarize_metrics(rows, "HEAD")
        finally:
            os.chdir(previous_directory)
        self.assertEqual(summary_with_current_directory["largest_files"], summary["largest_files"])

        empty_summary = summarize_metrics([])
        self.assertEqual(empty_summary["commit_count"], 0)
        self.assertIsNone(empty_summary["first"])
        self.assertIsNone(empty_summary["last"])
        self.assertIsNone(empty_summary["mean_peak"])
        self.assertIsNone(empty_summary["max_file_peak"])
        self.assertEqual(empty_summary["largest_files"], [])
        self.assertEqual(empty_summary["per_day"], [])


class RunHistoryTest(TemporaryGitRepositoryTestCase):
    def test_run_history_writes_csv_json_and_self_contained_html(self) -> None:
        commit_messages: list[str] = []
        for index in range(1, 13):
            day = 1 if index <= 6 else 2
            hour = 8 + (index if index <= 6 else index - 6)
            authored_at = f"2026-03-0{day}T{hour:02d}:00:00+08:00"
            message = f"feat: 第 {index} 个提交 <tag> & 中文"
            self.write_file("src/module.rs", file_with_line_count(index * 10))
            self.write_file(f"docs/note{index:02d}.md", file_with_line_count(index))
            commit_messages.append(self.commit(message, authored_at=authored_at))

        rows = collect_commit_metrics(self.repository)
        output_directory = self.repository / "artifacts" / "liyunian-review"
        summary = run_history(self.repository, output_directory, "HEAD")
        history_directory = output_directory / "history"
        metrics_path = history_directory / "metrics.csv"
        summary_path = history_directory / "summary.json"
        html_path = history_directory / "index.html"
        for output_path in (metrics_path, summary_path, html_path):
            self.assertTrue(output_path.is_file(), f"缺少输出文件：{output_path}")

        expected_summary = summarize_metrics(rows, "HEAD", repo_root=self.repository)
        self.assertEqual(summary, expected_summary)
        self.assertEqual(json.loads(summary_path.read_text(encoding="utf-8")), summary)
        self.assertEqual(summary["commit_count"], 12)

        with metrics_path.open("r", encoding="utf-8", newline="") as handle:
            csv_rows = list(csv.reader(handle))
        expected_field_names = [field.name for field in dataclasses.fields(CommitMetrics)]
        self.assertEqual(
            expected_field_names,
            [
                "commit",
                "short_commit",
                "authored_at",
                "committed_at",
                "subject",
                "rust_files",
                "rust_lines",
                "markdown_files",
                "markdown_lines",
                "total_files",
                "total_lines",
                "mean_lines_per_file",
                "median_lines_per_file",
                "p90_lines_per_file",
                "max_lines_in_file",
                "max_file_path",
                "files_over_500",
                "files_over_1000",
                "files_over_2000",
                "files_over_5000",
            ],
        )
        self.assertEqual(csv_rows[0], expected_field_names)
        self.assertEqual(len(csv_rows), 13)
        last_csv_row = dict(zip(expected_field_names, csv_rows[-1], strict=True))
        self.assertEqual(last_csv_row["commit"], commit_messages[-1])
        self.assertEqual(last_csv_row["total_files"], "13")
        self.assertEqual(last_csv_row["total_lines"], "198")
        self.assertEqual(last_csv_row["max_lines_in_file"], "120")
        self.assertEqual(last_csv_row["max_file_path"], "src/module.rs")
        self.assertEqual(last_csv_row["rust_files"], "1")
        self.assertEqual(last_csv_row["markdown_files"], "12")
        self.assertEqual(last_csv_row["files_over_500"], "0")

        html_text = html_path.read_text(encoding="utf-8")
        self.assertTrue(html_text.startswith("<!DOCTYPE html>"))
        self.assertIn('<meta charset="utf-8">', html_text)
        self.assertIn('lang="zh-CN"', html_text)
        for heading in (
            "提交级行数曲线报告",
            "① 每文件平均行数曲线",
            "② 总行数与文件数",
            "③ 单文件最大行数",
            "④ 超过阈值的文件数",
            "按天聚合",
            "最大文件前 30",
            "最近 10 个提交的指标",
        ):
            self.assertIn(heading, html_text)
        for card_label in (
            "提交数",
            "当前平均行数",
            "当前单文件最大",
            "当前总行数 / 文件数",
            "峰值平均行数",
            "峰值单文件最大",
        ):
            self.assertIn(card_label, html_text)
        self.assertEqual(html_text.count('class="chart-svg"'), 4)
        self.assertEqual(html_text.count("<svg"), 4)
        for forbidden_resource in ("http://", "https://", "<link", "<script src", "<img"):
            self.assertNotIn(forbidden_resource, html_text)
        self.assertIn("&lt;tag&gt; &amp; 中文", html_text)
        self.assertNotIn("<tag>", html_text)
        last_row = rows[-1]
        self.assertIn(
            f"<title>{last_row.short_commit} · 2026-03-02 · "
            "feat: 第 12 个提交 &lt;tag&gt; &amp; 中文 · 每文件平均行数：15.23</title>",
            html_text,
        )
        self.assertIn("198", html_text)

        data_marker = '<script type="application/json" id="history-report-data">'
        data_start = html_text.index(data_marker) + len(data_marker)
        data_end = html_text.index("</script>", data_start)
        payload = json.loads(html_text[data_start:data_end])
        self.assertEqual(len(payload), 12)
        self.assertEqual(payload[-1]["short"], last_row.short_commit)
        self.assertEqual(payload[-1]["maxFile"], "src/module.rs")

        recent_panel = extract_panel(html_text, "最近 10 个提交的指标")
        self.assertEqual(recent_panel.count("<tr>"), 11)
        self.assertIn(last_row.short_commit, recent_panel)
        self.assertNotIn(rows[0].short_commit, recent_panel)
        self.assertNotIn(rows[1].short_commit, recent_panel)
        self.assertLess(
            recent_panel.index(last_row.short_commit),
            recent_panel.index(rows[-10].short_commit),
        )

        day_panel = extract_panel(html_text, "按天聚合")
        self.assertEqual(day_panel.count("<tr>"), 3)
        self.assertIn("2026-03-01", day_panel)
        self.assertIn("2026-03-02", day_panel)

        largest_panel = extract_panel(html_text, "HEAD 处最大文件前 30")
        self.assertEqual(largest_panel.count("<tr>"), 14)
        self.assertIn("src/module.rs", largest_panel)
        self.assertIn("docs/note12.md", largest_panel)
        self.assertIn("Rust（.rs）", largest_panel)
        self.assertIn("Markdown（.md）", largest_panel)


if __name__ == "__main__":
    unittest.main()
