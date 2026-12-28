"""SCIP 图谱构建与 HTML 报告测试（合成 SCIP 索引，不调用 rust-analyzer）。"""

from __future__ import annotations

import os
import tempfile
import unittest
from pathlib import Path

from tools.liyunian_review import scip_pb2
from tools.liyunian_review.dead_code import build_dead_code_report, collect_dead_code_candidates
from tools.liyunian_review.graph_report import render_graph_html_page
from tools.liyunian_review.rust_graph import build_graph_from_index
from tools.liyunian_review.scip_support import (
    is_scip_index_fresh,
    load_scip_index,
)

LIB_SOURCE = """pub mod foo;
use crate::foo::helper;

pub fn caller() -> u32 {
    helper()
}
"""

FOO_SOURCE = """pub fn helper() -> u32 { 1 }
fn dead() -> u32 { 2 }
fn recursive() -> u32 { recursive() }

#[allow(dead_code)]
fn allowed() -> u32 { 3 }

#[cfg(test)]
mod tests {
    #[test]
    fn uses_helper() { helper(); }
}
"""


def _symbol(package: str, path: str) -> str:
    """按 rust-analyzer SCIP 的符号格式拼出符号串。"""
    return f"rust-analyzer cargo {package} 0.1.0 {path}"


def _add_definition(
    document: scip_pb2.Document,
    symbol: str,
    kind_name: str,
    name: str,
    name_range: list[int],
    enclosing_range: list[int],
) -> None:
    """给文档加一个符号定义及其 definition occurrence。"""
    info = document.symbols.add(symbol=symbol, display_name=name)
    info.kind = getattr(scip_pb2.SymbolInformation.Kind, kind_name)
    occurrence = document.occurrences.add(symbol=symbol, symbol_roles=1)
    occurrence.range.extend(name_range)
    occurrence.enclosing_range.extend(enclosing_range)


def _add_reference(
    document: scip_pb2.Document,
    symbol: str,
    line_range: list[int],
) -> None:
    """给文档加一个引用出现（symbol_roles=0）。"""
    occurrence = document.occurrences.add(symbol=symbol, symbol_roles=0)
    occurrence.range.extend(line_range)


def build_fixture() -> tuple[tempfile.TemporaryDirectory[str], Path, scip_pb2.Index]:
    """建一个两文件的小仓库，并手写一份最小 SCIP 索引。"""
    temporary = tempfile.TemporaryDirectory()
    repo = Path(temporary.name)
    (repo / "src").mkdir()
    (repo / "src" / "lib.rs").write_text(LIB_SOURCE, encoding="utf-8")
    (repo / "src" / "foo.rs").write_text(FOO_SOURCE, encoding="utf-8")
    index = scip_pb2.Index()
    index.metadata.tool_info.name = "rust-analyzer"
    index.metadata.tool_info.version = "fixture"
    index.metadata.project_root = "file://" + str(repo).replace("\\", "/")
    library = index.documents.add(relative_path="src\\lib.rs", language="rust")
    foo = index.documents.add(relative_path="src\\foo.rs", language="rust")
    helper_symbol = _symbol("demo", "lib/foo/helper().")
    caller_symbol = _symbol("demo", "lib/caller().")
    dead_symbol = _symbol("demo", "lib/foo/dead().")
    recursive_symbol = _symbol("demo", "lib/foo/recursive().")
    allowed_symbol = _symbol("demo", "lib/foo/allowed().")
    test_symbol = _symbol("demo", "lib/foo/tests/uses_helper().")
    _add_definition(library, caller_symbol, "Function", "caller", [3, 7, 13], [3, 0, 5, 1])
    _add_definition(foo, helper_symbol, "Function", "helper", [0, 7, 13], [0, 0, 0, 31])
    _add_definition(foo, dead_symbol, "Function", "dead", [1, 3, 7], [1, 0, 1, 21])
    _add_definition(foo, recursive_symbol, "Function", "recursive", [2, 3, 12], [2, 0, 2, 37])
    _add_definition(foo, allowed_symbol, "Function", "allowed", [5, 3, 10], [5, 0, 5, 22])
    _add_definition(foo, test_symbol, "Function", "uses_helper", [10, 7, 18], [10, 0, 10, 37])
    _add_reference(library, helper_symbol, [1, 16, 22])
    _add_reference(library, helper_symbol, [4, 4, 10])
    _add_reference(foo, helper_symbol, [10, 24, 30])
    _add_reference(foo, recursive_symbol, [2, 24, 33])
    return temporary, repo, index


class BuildGraphTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        cls._temporary, cls.repo, cls.index = build_fixture()
        cls.graph = build_graph_from_index(
            cls.index, cls.repo, rust_files=["src/lib.rs", "src/foo.rs"]
        )
        cls.items = {item["name"]: item for item in cls.graph["items"]}
        cls.edges = {
            (edge["source"], edge["target"], edge["kind"]): edge["count"]
            for edge in cls.graph["edges"]
        }

    @classmethod
    def tearDownClass(cls) -> None:
        cls._temporary.cleanup()

    def test_files_and_summary(self) -> None:
        summary = self.graph["summary"]
        self.assertEqual(summary["file_count"], 2)
        self.assertEqual(summary["item_count"], 6)
        self.assertEqual(summary["reference_edge_count"], 2)
        self.assertEqual(summary["file_reference_edge_count"], 1)
        self.assertEqual(summary["reference_occurrence_count"], 3)
        files = {entry["path"]: entry for entry in self.graph["files"]}
        self.assertEqual(files["src/lib.rs"]["lines"], 6)
        self.assertEqual(files["src/foo.rs"]["item_count"], 5)
        self.assertEqual(files["src/foo.rs"]["crate"], "demo")
        self.assertEqual(self.graph["schema_version"], 2)

    def test_items_merge_scip_kinds_with_syntax_metadata(self) -> None:
        caller = self.items["caller"]
        self.assertEqual(caller["kind"], "fn")
        self.assertEqual(caller["visibility"], "pub")
        self.assertEqual((caller["line"], caller["end_line"]), (4, 6))
        self.assertEqual(self.items["helper"]["visibility"], "pub")
        self.assertEqual(self.items["dead"]["visibility"], "private")
        allowed = self.items["allowed"]
        self.assertIn("allow(dead_code)", allowed["attributes"])
        self.assertTrue(self.items["uses_helper"]["is_test"])
        self.assertEqual(self.items["uses_helper"]["crate"], "demo")

    def test_edges_contains_and_reference(self) -> None:
        file_lib = "file:src/lib.rs"
        file_foo = "file:src/foo.rs"
        helper = self.items["helper"]["id"]
        caller = self.items["caller"]["id"]
        test_item = self.items["uses_helper"]["id"]
        self.assertEqual(self.edges[(file_foo, helper, "contains")], 1)
        self.assertEqual(self.edges[(caller, helper, "reference")], 1)
        self.assertEqual(self.edges[(test_item, helper, "reference")], 1)
        self.assertEqual(self.edges[(file_lib, helper, "reference")], 1)
        self.assertEqual(self.edges[(file_lib, file_foo, "reference")], 2)
        self.assertNotIn((caller, caller, "reference"), self.edges)
        self.assertNotIn(
            (self.items["recursive"]["id"], self.items["recursive"]["id"], "reference"), self.edges
        )

    def test_self_reference_is_not_counted(self) -> None:
        self.assertEqual(self.items["recursive"]["reference_count"], 0)
        self.assertEqual(self.items["helper"]["reference_count"], 3)
        self.assertEqual(self.items["caller"]["reference_count"], 0)

    def test_dead_code_candidates_from_scip_graph(self) -> None:
        candidates, markers, excluded = collect_dead_code_candidates(self.graph)
        names = {entry["name"] for entry in candidates}
        self.assertEqual(names, {"caller", "dead", "recursive", "allowed"})
        self.assertEqual([entry["name"] for entry in markers], ["allowed"])
        self.assertEqual(excluded["test"], 1)
        self.assertEqual(excluded["referenced_by_other_item"], 1)
        report = build_dead_code_report(self.graph)
        self.assertEqual(report["summary"]["candidate_count"], 4)
        self.assertEqual(report["summary"]["allow_dead_code_count"], 1)

    def test_graph_html_is_self_contained_and_has_payload(self) -> None:
        page = render_graph_html_page(self.graph)
        self.assertIn("理与念项目代码关系图谱", page)
        self.assertIn('id="graph-data"', page)
        self.assertIn("src/foo.rs", page)
        self.assertNotIn("<script src", page)
        self.assertNotIn("https://", page)


class ScipSupportTest(unittest.TestCase):
    def test_index_round_trip(self) -> None:
        index = scip_pb2.Index()
        index.metadata.tool_info.name = "rust-analyzer"
        document = index.documents.add(relative_path="src/lib.rs", language="rust")
        document.symbols.add(
            symbol="s", display_name="f"
        ).kind = scip_pb2.SymbolInformation.Kind.Function
        with tempfile.TemporaryDirectory() as temporary:
            path = Path(temporary) / "index.scip"
            path.write_bytes(index.SerializeToString())
            loaded = load_scip_index(path)
        self.assertEqual(len(loaded.documents), 1)
        self.assertEqual(loaded.documents[0].relative_path, "src/lib.rs")
        self.assertEqual(loaded.metadata.tool_info.name, "rust-analyzer")

    def test_freshness_ignores_non_rust_toml(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)
            (repo / "src").mkdir()
            (repo / "src" / "lib.rs").write_text("fn f() {}", encoding="utf-8")
            (repo / "Cargo.toml").write_text('[package]\nname = "demo"\n', encoding="utf-8")
            subprocess_add = ["git", "init", "-q"]
            import subprocess

            subprocess.run(subprocess_add, cwd=repo, check=True)
            subprocess.run(["git", "add", "-A"], cwd=repo, check=True)
            index = repo / "index.scip"
            index.write_bytes(b"x")
            old = 1_000_000.0
            for source in (repo / "src" / "lib.rs", repo / "Cargo.toml"):
                os.utime(source, (old, old))
            os.utime(index, (old + 50, old + 50))
            self.assertTrue(is_scip_index_fresh(index, repo))
            pyproject = repo / "pyproject.toml"
            pyproject.write_text("[project]\n", encoding="utf-8")
            os.utime(pyproject, (old + 100, old + 100))
            self.assertTrue(is_scip_index_fresh(index, repo))
            os.utime(repo / "src" / "lib.rs", (old + 200, old + 200))
            self.assertFalse(is_scip_index_fresh(index, repo))


if __name__ == "__main__":
    unittest.main()
