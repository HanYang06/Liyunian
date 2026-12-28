"""dead_code 死代码启发式候选报告的夹具测试。"""

from __future__ import annotations

import json
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

from tools.gelv_review.dead_code import (
    build_dead_code_report,
    collect_dead_code_candidates,
    render_dead_code_html_page,
    run_dead_code,
)
from tools.gelv_review.rust_graph import build_repository_graph

REPO_ROOT = Path(__file__).resolve().parents[2]

MAIN_FIXTURE = {
    "Cargo.toml": '[workspace]\nmembers = ["alpha"]\nresolver = "2"\n',
    "alpha/Cargo.toml": '[package]\nname = "alpha"\nversion = "0.1.0"\nedition = "2021"\n',
    "alpha/src/lib.rs": (
        "pub mod foo;\n"
        "use crate::foo::call_bar;\n"
        "pub fn lib_entry() -> u32 {\n"
        "    call_bar()\n"
        "}\n"
        "#[cfg(test)]\n"
        "mod tests {\n"
        "    use super::*;\n"
        "    #[test]\n"
        "    fn lib_test() {\n"
        "        assert_eq!(lib_entry(), 1);\n"
        "    }\n"
        "}\n"
    ),
    "alpha/src/foo.rs": (
        "pub mod bar;\n"
        "use crate::foo::bar::bar_value;\n"
        "\n"
        "#[allow(dead_code)]\n"
        "pub fn call_bar() -> u32 {\n"
        "    called_helper() + bar_value()\n"
        "}\n"
        "\n"
        "fn called_helper() -> u32 {\n"
        "    1\n"
        "}\n"
        "\n"
        "fn orphaned_helper() -> u32 {\n"
        "    2\n"
        "}\n"
        "\n"
        "#[cfg(test)]\n"
        "mod tests {\n"
        "    use super::*;\n"
        "    #[test]\n"
        "    fn foo_test() {\n"
        "        assert_eq!(called_helper(), 1);\n"
        "    }\n"
        "}\n"
    ),
    "alpha/src/foo/bar.rs": "pub fn bar_value() -> u32 {\n    3\n}\n",
}

ATTRIBUTE_FIXTURE = {
    "Cargo.toml": '[workspace]\nmembers = ["gamma"]\nresolver = "2"\n',
    "gamma/Cargo.toml": '[package]\nname = "gamma"\nversion = "0.1.0"\nedition = "2021"\n',
    "gamma/src/lib.rs": (
        "pub mod traits;\n"
        "pub fn main() {}\n"
        "\n"
        "#[no_mangle]\n"
        'pub extern "C" fn exported_symbol() {}\n'
        "\n"
        "#[unsafe(no_mangle)]\n"
        "pub fn exported_symbol_2024() {}\n"
        "\n"
        '#[export_name = "custom_export"]\n'
        "pub fn exported_name() {}\n"
        "\n"
        "#[used]\n"
        "pub static USED_VALUE: u32 = 1;\n"
        "\n"
        "#[allow(dead_code)]\n"
        "fn allowed_orphan() -> u32 {\n"
        "    1\n"
        "}\n"
        "\n"
        "pub fn use_person() -> traits::Person {\n"
        "    traits::Person\n"
        "}\n"
        "\n"
        "pub trait Outer {\n"
        "    fn outer_method(&self) -> u32;\n"
        "}\n"
        "\n"
        "struct LocalType;\n"
        "\n"
        "impl Outer for LocalType {\n"
        "    fn outer_method(&self) -> u32 {\n"
        "        1\n"
        "    }\n"
        "}\n"
        "\n"
        "impl LocalType {\n"
        "    fn unused_inherent_method(&self) -> u32 {\n"
        "        2\n"
        "    }\n"
        "}\n"
    ),
    "gamma/src/traits.rs": "pub struct Person;\n",
}


def _line_number(source: str, needle: str) -> int:
    """返回 needle 首次出现时的 1 起始行号。"""
    position = source.find(needle)
    if position < 0:
        raise AssertionError(f"源码里找不到 {needle!r}")
    return source[:position].count("\n") + 1


def _create_git_repository(files: dict[str, str]) -> tuple[tempfile.TemporaryDirectory, Path]:
    """在临时目录写入文件并 git init + add；返回 (临时目录对象, 根路径)。"""
    temp = tempfile.TemporaryDirectory()
    root = Path(temp.name)
    for relative, text in files.items():
        path = root / relative
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    subprocess.run(["git", "init", "-q"], cwd=root, check=True)
    subprocess.run(["git", "add", "-A"], cwd=root, check=True)
    return temp, root


class DeadCodeFixtureTest(unittest.TestCase):
    """主夹具：恰好一个孤立私有函数，一个 allow(dead_code) 标记，测试与被调用者都被排除。"""

    @classmethod
    def setUpClass(cls) -> None:
        if shutil.which("git") is None:
            raise unittest.SkipTest("需要 git 可执行文件")
        cls._temp, cls.root = _create_git_repository(MAIN_FIXTURE)
        cls.output_dir = cls.root / "artifacts"
        cls.summary = run_dead_code(cls.root, cls.output_dir)
        cls.report = json.loads(
            (cls.output_dir / "dead-code" / "report.json").read_text(encoding="utf-8")
        )
        cls.html = (cls.output_dir / "dead-code" / "index.html").read_text(encoding="utf-8")
        cls.graph = build_repository_graph(cls.root)
        cls.candidates = cls.report["candidates"]
        cls.candidate_ids = {entry["id"] for entry in cls.candidates}

    @classmethod
    def tearDownClass(cls) -> None:
        cls._temp.cleanup()

    def test_candidates_contain_only_the_orphaned_private_function(self) -> None:
        """候选恰好是孤立私有函数，不包含被调用函数、测试函数、allow 标记的已引用函数。"""
        self.assertEqual(self.candidate_ids, {"item:alpha::foo::orphaned_helper"})
        self.assertEqual(len(self.candidates), 1)
        candidate = self.candidates[0]
        self.assertEqual(candidate["qualified_name"], "alpha::foo::orphaned_helper")
        self.assertEqual(candidate["kind"], "fn")
        self.assertEqual(candidate["visibility"], "private")
        self.assertEqual(candidate["file"], "alpha/src/foo.rs")
        self.assertEqual(
            candidate["line"],
            _line_number(MAIN_FIXTURE["alpha/src/foo.rs"], "fn orphaned_helper"),
        )
        self.assertEqual(candidate["end_line"], candidate["line"] + 2)
        self.assertEqual(candidate["lines"], 3)
        self.assertEqual(candidate["crate"], "alpha")
        self.assertFalse(candidate["has_allow_dead_code"])
        for excluded in (
            "item:alpha::foo::called_helper",
            "item:alpha::foo::call_bar",
            "item:alpha::foo::bar::bar_value",
            "item:alpha::lib_entry",
            "item:alpha::tests::lib_test",
            "item:alpha::foo::tests::foo_test",
            "item:alpha::foo::tests",
        ):
            self.assertNotIn(excluded, self.candidate_ids)

    def test_summary_counts(self) -> None:
        """汇总：候选数、候选行数、by_kind、by_visibility、allow 标记数与排除计数。"""
        summary = self.summary
        self.assertEqual(summary["candidate_count"], 1)
        self.assertEqual(summary["candidate_lines"], 3)
        self.assertEqual(summary["candidate_files"], 1)
        self.assertEqual(summary["by_kind"], {"fn": 1})
        self.assertEqual(summary["by_visibility"], {"private": 1})
        self.assertEqual(summary["allow_dead_code_count"], 1)
        self.assertEqual(summary["scanned_file_count"], len(self.graph["files"]))
        self.assertEqual(summary["scanned_item_count"], len(self.graph["items"]))
        self.assertGreater(summary["excluded_counts"]["test"], 0)
        self.assertGreater(summary["excluded_counts"]["referenced_by_other_item"], 0)
        self.assertEqual(summary["excluded_counts"]["main"], 0)
        self.assertEqual(
            self.report["summary"],
            {k: v for k, v in summary.items() if k in self.report["summary"]},
        )

    def test_allow_dead_code_markers_are_listed_separately(self) -> None:
        """#[allow(dead_code)] 条目单独列出（文件、行、条目），且仍按引用关系不进入候选。"""
        markers = self.report["allow_dead_code_markers"]
        self.assertEqual(len(markers), 1)
        marker = markers[0]
        self.assertEqual(marker["id"], "item:alpha::foo::call_bar")
        self.assertEqual(marker["item"], "alpha::foo::call_bar")
        self.assertEqual(marker["file"], "alpha/src/foo.rs")
        self.assertEqual(
            marker["line"], _line_number(MAIN_FIXTURE["alpha/src/foo.rs"], "pub fn call_bar")
        )
        self.assertEqual(marker["kind"], "fn")
        self.assertEqual(marker["lines"], 3)
        self.assertNotIn("item:alpha::foo::call_bar", self.candidate_ids)
        self.assertEqual(self.report["summary"]["allow_dead_code_count"], 1)

    def test_report_has_parameters_heuristics_and_limitations(self) -> None:
        """report.json 包含生成参数、启发式说明与局限文本，候选按 lines 降序。"""
        report = self.report
        self.assertEqual(report["tool"], "gelv-review/dead-code")
        self.assertIn("scan_scope", report["parameters"])
        self.assertIn("git ls-files", report["parameters"]["scan_scope"])
        self.assertIn("fn", report["parameters"]["candidate_kinds"])
        self.assertTrue(report["heuristics"])
        self.assertTrue(report["limitations"])
        self.assertTrue(all(isinstance(note, str) and note for note in report["heuristics"]))
        self.assertTrue(all(isinstance(note, str) and note for note in report["limitations"]))
        self.assertIn("启发式", " ".join(report["heuristics"]))
        lines = [entry["lines"] for entry in self.candidates]
        self.assertEqual(lines, sorted(lines, reverse=True))
        self.assertEqual(
            self.candidates,
            sorted(
                self.candidates,
                key=lambda entry: (
                    -entry["lines"],
                    entry["file"],
                    entry["line"],
                    entry["qualified_name"],
                ),
            ),
        )

    def test_html_report_is_chinese_self_contained_and_has_required_text(self) -> None:
        """死代码 HTML：中文提示、卡片、候选表、allow 表与局限，自包含无外部资源。"""
        page = self.html
        for text in (
            "死代码候选报告",
            "启发式候选，需人工确认",
            "候选条目数",
            "allow(dead_code)",
            "已知局限",
            "candidate-head",
            "marker-body",
            "window.__DEAD_CODE_DATA__",
            "../graph/index.html",
        ):
            self.assertIn(text, page)
        self.assertIn("<style>", page)
        self.assertNotIn("<link", page)
        self.assertNotIn("http://", page)
        self.assertNotIn("https://", page)
        self.assertNotIn("<script src", page)
        self.assertIn("orphaned_helper", page)
        self.assertIn("call_bar", page)
        self.assertEqual(render_dead_code_html_page(self.report), page)

    def test_run_dead_code_returns_paths_and_writes_files(self) -> None:
        """run_dead_code 返回汇总与相对产物路径，并实际写出两个文件。"""
        self.assertTrue((self.output_dir / "dead-code" / "report.json").is_file())
        self.assertTrue((self.output_dir / "dead-code" / "index.html").is_file())
        self.assertEqual(self.summary["report_json"], "dead-code/report.json")
        self.assertEqual(self.summary["report_html"], "dead-code/index.html")

    def test_collect_and_report_functions_match_run_dead_code(self) -> None:
        """collect_dead_code_candidates / build_dead_code_report 与 run_dead_code 使用同一套规则。"""
        candidates, markers, excluded = collect_dead_code_candidates(self.graph)
        self.assertEqual({entry["id"] for entry in candidates}, self.candidate_ids)
        self.assertEqual(len(markers), len(self.report["allow_dead_code_markers"]))
        self.assertEqual(excluded, self.report["summary"]["excluded_counts"])
        report = build_dead_code_report(self.graph)
        self.assertEqual(
            report["summary"]["candidate_count"], self.report["summary"]["candidate_count"]
        )
        self.assertEqual(report["summary"]["candidate_lines"], 3)


class AttributeFixtureTest(unittest.TestCase):
    """trait impl 方法、外部可见属性、main 与未使用固有方法的排除规则。"""

    @classmethod
    def setUpClass(cls) -> None:
        if shutil.which("git") is None:
            raise unittest.SkipTest("需要 git 可执行文件")
        cls._temp, cls.root = _create_git_repository(ATTRIBUTE_FIXTURE)
        cls.output_dir = cls.root / "artifacts"
        cls.summary = run_dead_code(cls.root, cls.output_dir)
        cls.report = json.loads(
            (cls.output_dir / "dead-code" / "report.json").read_text(encoding="utf-8")
        )
        cls.candidate_ids = {entry["id"] for entry in cls.report["candidates"]}

    @classmethod
    def tearDownClass(cls) -> None:
        cls._temp.cleanup()

    def test_trait_impl_members_are_excluded_but_trait_declarations_are_candidates(self) -> None:
        """trait impl 的 outer_method 被排除；trait 声明的方法与未使用固有方法仍是候选。"""
        self.assertNotIn("item:gamma::LocalType::outer_method", self.candidate_ids)
        self.assertIn("item:gamma::Outer::outer_method", self.candidate_ids)
        self.assertIn("item:gamma::LocalType::unused_inherent_method", self.candidate_ids)
        self.assertNotIn("item:gamma::Outer", self.candidate_ids)

    def test_external_visibility_attributes_and_main_are_excluded(self) -> None:
        """no_mangle / unsafe(no_mangle) / export_name / used 与 main 都不进入候选。"""
        for excluded in (
            "item:gamma::main",
            "item:gamma::exported_symbol",
            "item:gamma::exported_symbol_2024",
            "item:gamma::exported_name",
            "item:gamma::USED_VALUE",
        ):
            self.assertNotIn(excluded, self.candidate_ids)
        excluded_counts = self.summary["excluded_counts"]
        self.assertGreaterEqual(excluded_counts["external_visibility_attribute"], 4)
        self.assertGreaterEqual(excluded_counts["main"], 1)

    def test_allow_marked_orphan_is_both_candidate_and_marker(self) -> None:
        """#[allow(dead_code)] 的孤立函数仍是候选，同时出现在 markers 列表。"""
        self.assertIn("item:gamma::allowed_orphan", self.candidate_ids)
        marker_ids = {entry["id"] for entry in self.report["allow_dead_code_markers"]}
        self.assertIn("item:gamma::allowed_orphan", marker_ids)
        self.assertEqual(
            self.summary["allow_dead_code_count"], len(self.report["allow_dead_code_markers"])
        )

    def test_candidates_sorted_by_lines_desc(self) -> None:
        """候选按 lines 降序，再按 file、line、qualified_name 升序。"""
        candidates = self.report["candidates"]
        self.assertTrue(candidates)
        keys = [
            (-entry["lines"], entry["file"], entry["line"], entry["qualified_name"])
            for entry in candidates
        ]
        self.assertEqual(keys, sorted(keys))
        self.assertEqual(
            self.summary["candidate_lines"], sum(entry["lines"] for entry in candidates)
        )
        self.assertEqual(
            self.summary["by_kind"],
            {
                kind: sum(1 for c in candidates if c["kind"] == kind)
                for kind in sorted({c["kind"] for c in candidates})
            },
        )


class RealRepositoryDeadCodeTest(unittest.TestCase):
    """真实 Liyunian 仓库上的死代码报告冒烟测试。"""

    def test_real_repository_dead_code_report_runs(self) -> None:
        """在真实仓库上运行并生成报告，不崩溃且字段齐全。"""
        if shutil.which("git") is None or not (REPO_ROOT / ".git").exists():
            self.skipTest("当前目录不是 git 仓库")
        with tempfile.TemporaryDirectory() as temp_dir:
            summary = run_dead_code(REPO_ROOT, Path(temp_dir))
            self.assertGreater(summary["candidate_count"], 0)
            self.assertGreater(summary["candidate_lines"], 0)
            self.assertGreater(summary["scanned_file_count"], 100)
            self.assertGreater(summary["scanned_item_count"], 1000)
            self.assertGreater(summary["allow_dead_code_count"], 0)
            report = json.loads(
                (Path(temp_dir) / "dead-code" / "report.json").read_text(encoding="utf-8")
            )
            self.assertEqual(report["summary"]["candidate_count"], summary["candidate_count"])
            candidates = report["candidates"]
            self.assertTrue(candidates)
            lines = [entry["lines"] for entry in candidates]
            self.assertEqual(lines, sorted(lines, reverse=True))
            page = (Path(temp_dir) / "dead-code" / "index.html").read_text(encoding="utf-8")
            self.assertIn("启发式候选，需人工确认", page)


if __name__ == "__main__":
    unittest.main()
