"""死代码候选筛选与报告测试（合成图字典，不调用 rust-analyzer）。"""

from __future__ import annotations

import unittest
from typing import Any

from tools.liyunian_review.dead_code import (
    build_dead_code_report,
    collect_dead_code_candidates,
    render_dead_code_html_page,
)


def make_item(
    name: str,
    *,
    kind: str = "fn",
    visibility: str = "private",
    attributes: tuple[str, ...] = (),
    is_test: bool = False,
    is_trait_impl_member: bool = False,
    lines: int = 5,
    line: int = 1,
) -> dict[str, Any]:
    """构造一个图谱条目字典，字段与 rust_graph 的输出保持一致。"""
    return {
        "id": f"item:{name}",
        "symbol": f"symbol:{name}",
        "name": name,
        "qualified_name": f"demo::{name}",
        "kind": kind,
        "file": "src/lib.rs",
        "line": line,
        "end_line": line + lines - 1,
        "lines": lines,
        "visibility": visibility,
        "attributes": list(attributes),
        "is_test": is_test,
        "is_trait_impl_member": is_trait_impl_member,
        "crate": "demo",
        "module": "demo",
        "reference_count": 0,
    }


def make_graph() -> dict[str, Any]:
    """构造覆盖各种排除原因与两个 allow 标记的测试图。"""
    items = [
        make_item("caller", visibility="pub"),
        make_item("used", lines=7),
        make_item("dead", lines=9, line=10),
        make_item("allowed", attributes=("allow(dead_code)",), line=20),
        make_item("pub_fn", visibility="pub", line=30),
        make_item("test_fn", is_test=True, line=40),
        make_item("main", visibility="pub", line=50),
        make_item("trait_impl", kind="method", is_trait_impl_member=True, line=60),
        make_item("external", attributes=("unsafe(no_mangle)",), line=70),
        make_item("generated", visibility="unknown", line=80),
        make_item("expect_dead", attributes=("expect(dead_code)",), line=90),
        make_item("module_item", kind="mod", line=100),
    ]
    edges = [
        {"source": "item:caller", "target": "item:used", "kind": "reference", "count": 2},
        {"source": "file:src/lib.rs", "target": "item:caller", "kind": "reference", "count": 1},
        {"source": "file:src/lib.rs", "target": "item:used", "kind": "contains", "count": 1},
    ]
    return {
        "summary": {"file_count": 1, "item_count": len(items), "reference_edge_count": 1},
        "files": [{"id": "file:src/lib.rs", "path": "src/lib.rs", "lines": 100}],
        "items": items,
        "edges": edges,
    }


class DeadCodeTest(unittest.TestCase):
    def setUp(self) -> None:
        self.graph = make_graph()
        self.candidates, self.markers, self.excluded = collect_dead_code_candidates(self.graph)

    def test_candidates_and_markers(self) -> None:
        names = {entry["name"] for entry in self.candidates}
        self.assertEqual(names, {"dead", "allowed", "pub_fn", "expect_dead"})
        self.assertEqual(
            [entry["name"] for entry in self.markers],
            ["allowed", "expect_dead"],
        )
        sorted_keys = [(-entry["lines"], entry["file"], entry["line"]) for entry in self.candidates]
        self.assertEqual(sorted_keys, sorted(sorted_keys))
        self.assertEqual(self.candidates[0]["name"], "dead")

    def test_exclusion_reasons(self) -> None:
        self.assertEqual(self.excluded["not_candidate_kind"], 1)
        self.assertEqual(self.excluded["unknown_visibility"], 1)
        self.assertEqual(self.excluded["test"], 1)
        self.assertEqual(self.excluded["main"], 1)
        self.assertEqual(self.excluded["trait_impl_member"], 1)
        self.assertEqual(self.excluded["external_visibility_attribute"], 1)
        self.assertEqual(self.excluded["referenced_by_other_item"], 2)

    def test_report_shape_and_html(self) -> None:
        report = build_dead_code_report(self.graph)
        summary = report["summary"]
        self.assertEqual(summary["candidate_count"], 4)
        self.assertEqual(summary["candidate_lines"], 9 + 5 + 5 + 5)
        self.assertEqual(summary["candidate_files"], 1)
        self.assertEqual(summary["allow_dead_code_count"], 2)
        self.assertEqual(summary["by_kind"]["fn"], 4)
        self.assertEqual(summary["scanned_file_count"], 1)
        self.assertEqual(summary["reference_edge_count"], 1)
        self.assertIn("rust-analyzer SCIP", report["parameters"]["scan_scope"])
        self.assertTrue(any("SCIP" in note for note in report["heuristics"]))
        page = render_dead_code_html_page(report)
        self.assertIn("死代码候选报告", page)
        self.assertIn("理与念", page)
        self.assertIn("window.__DEAD_CODE_DATA__", page)
        self.assertIn("expect_dead", page)
        self.assertNotIn("<script src", page)
        self.assertNotIn("https://", page)


if __name__ == "__main__":
    unittest.main()
