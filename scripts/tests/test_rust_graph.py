"""rust_graph 关系图谱扫描的夹具测试。"""

from __future__ import annotations

import json
import shutil
import subprocess
import tempfile
import unittest
from pathlib import Path

from tools.gelv_review.rust_graph import (
    build_repository_graph,
    render_graph_html_page,
    run_graph,
)

REPO_ROOT = Path(__file__).resolve().parents[2]

FIXTURE_FILES = {
    "Cargo.toml": '[workspace]\nmembers = ["alpha", "beta"]\nresolver = "2"\n',
    "alpha/Cargo.toml": '[package]\nname = "alpha"\nversion = "0.1.0"\nedition = "2021"\n',
    "alpha/src/lib.rs": (
        "pub mod foo;\n"
        "pub mod bar;\n"
        "mod inline_scope {\n"
        "    pub mod nested;\n"
        "}\n"
        '#[path = "custom_location.rs"]\n'
        "mod custom;\n"
        "use crate::foo::Widget;\n"
        "pub use foo::Widget as ExportedWidget;\n"
        "pub fn root_entry() -> u32 {\n"
        "    let widget = ExportedWidget::new(1);\n"
        "    widget.read()\n"
        "        + foo::call_bar()\n"
        "        + inline_scope::nested::inner_value()\n"
        "        + custom::custom_value()\n"
        "}\n"
        "#[cfg(test)]\n"
        "mod tests {\n"
        "    use super::*;\n"
        "    #[test]\n"
        "    fn root_test() {\n"
        "        assert_eq!(root_entry(), 4);\n"
        "    }\n"
        "}\n"
    ),
    "alpha/src/foo.rs": (
        "pub mod helper;\n"
        "use crate::bar::make_bar;\n"
        "\n"
        "pub trait Greeter {\n"
        "    fn greet(&self) -> u32;\n"
        "}\n"
        "\n"
        "pub struct Widget {\n"
        "    pub value: u32,\n"
        "}\n"
        "\n"
        "impl Widget {\n"
        "    pub fn new(value: u32) -> Self {\n"
        "        Self { value }\n"
        "    }\n"
        "\n"
        "    pub fn read(&self) -> u32 {\n"
        "        self.value\n"
        "    }\n"
        "}\n"
        "\n"
        "impl Greeter for Widget {\n"
        "    fn greet(&self) -> u32 {\n"
        "        self.value\n"
        "    }\n"
        "}\n"
        "\n"
        "#[allow(dead_code)]\n"
        "pub fn call_bar() -> u32 {\n"
        "    make_bar() + helper::helper_value()\n"
        "}\n"
        "\n"
        "pub fn orphaned_helper() -> u32 {\n"
        "    9\n"
        "}\n"
        "\n"
        "pub enum Mode {\n"
        "    Alpha,\n"
        "    Beta(u32),\n"
        "}\n"
        "\n"
        "pub union Bits {\n"
        "    pub int: u32,\n"
        "}\n"
        "\n"
        "pub type Alias = u32;\n"
        "pub const LIMIT: u32 = 3;\n"
        'pub static NAME: &str = "x";\n'
        "\n"
        "macro_rules! double {\n"
        "    ($value:expr) => {\n"
        "        $value * 2\n"
        "    };\n"
        "}\n"
        "\n"
        "pub fn use_macro() -> u32 {\n"
        "    double!(2)\n"
        "}\n"
        "\n"
        "#[cfg(test)]\n"
        "mod tests {\n"
        "    use super::*;\n"
        "    #[test]\n"
        "    fn widget_test() {\n"
        "        assert_eq!(Widget::new(1).read(), 1);\n"
        "        assert_eq!(Greeter::greet(&Widget { value: 2 }), 2);\n"
        "    }\n"
        "}\n"
    ),
    "alpha/src/foo/helper.rs": "pub fn helper_value() -> u32 {\n    5\n}\n",
    "alpha/src/bar/mod.rs": (
        "pub mod deep;\npub fn make_bar() -> u32 {\n    deep::deep_value()\n}\n"
    ),
    "alpha/src/bar/deep.rs": "pub fn deep_value() -> u32 {\n    6\n}\n",
    "alpha/src/inline_scope/nested.rs": "pub fn inner_value() -> u32 {\n    3\n}\n",
    "alpha/src/custom_location.rs": "pub fn custom_value() -> u32 {\n    4\n}\n",
    "alpha/tests/first.rs": (
        '#[path = "../shared/shared_helper.rs"]\n'
        "mod shared_helper;\n"
        "#[test]\n"
        "fn first_test() {\n"
        "    assert_eq!(shared_helper::shared_value(), 1);\n"
        "}\n"
    ),
    "alpha/tests/second.rs": (
        '#[path = "../shared/shared_helper.rs"]\n'
        "mod shared_helper;\n"
        "#[test]\n"
        "fn second_test() {\n"
        "    assert_eq!(shared_helper::shared_value(), 1);\n"
        "}\n"
    ),
    "alpha/shared/shared_helper.rs": "pub fn shared_value() -> u32 {\n    1\n}\n",
    "beta/Cargo.toml": '[package]\nname = "beta"\nversion = "0.1.0"\nedition = "2021"\n',
    "beta/src/lib.rs": (
        "pub mod thing;\npub fn beta_entry() -> u32 {\n    thing::deep::beta_deep()\n}\n"
    ),
    "beta/src/thing/mod.rs": "pub mod deep;\n",
    "beta/src/thing/deep.rs": "pub fn beta_deep() -> u32 {\n    8\n}\n",
}


def _line_number(source: str, needle: str, occurrence: int = 0) -> int:
    """返回 needle 在源码里第 occurrence 次出现时的 1 起始行号。"""
    position = -1
    start = 0
    for _ in range(occurrence + 1):
        position = source.find(needle, start)
        if position < 0:
            raise AssertionError(f"源码里找不到 {needle!r}")
        start = position + 1
    return source[:position].count("\n") + 1


class GraphFixtureTest(unittest.TestCase):
    """在临时 git 仓库上验证模块、条目、边与页面。"""

    @classmethod
    def setUpClass(cls) -> None:
        if shutil.which("git") is None:
            raise unittest.SkipTest("需要 git 可执行文件")
        cls._temp_dir = tempfile.TemporaryDirectory()
        root = Path(cls._temp_dir.name)
        for relative, text in FIXTURE_FILES.items():
            path = root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        subprocess.run(["git", "init", "-q"], cwd=root, check=True)
        subprocess.run(["git", "add", "-A"], cwd=root, check=True)
        cls.root = root
        cls.output_dir = root / "artifacts"
        cls.summary = run_graph(root, cls.output_dir)
        cls.graph = json.loads(
            (cls.output_dir / "graph" / "graph.json").read_text(encoding="utf-8")
        )
        cls.html = (cls.output_dir / "graph" / "index.html").read_text(encoding="utf-8")
        cls.files_by_path = {entry["path"]: entry for entry in cls.graph["files"]}
        cls.items_by_id = {entry["id"]: entry for entry in cls.graph["items"]}

    @classmethod
    def tearDownClass(cls) -> None:
        cls._temp_dir.cleanup()

    def _file_field(self, path: str, field: str):
        """取文件节点的字段；文件不存在时直接失败。"""
        self.assertIn(path, self.files_by_path)
        return self.files_by_path[path][field]

    def _edge(self, source: str, target: str, kind: str) -> dict | None:
        """查找一条边。"""
        for edge in self.graph["edges"]:
            if edge["source"] == source and edge["target"] == target and edge["kind"] == kind:
                return edge
        return None

    def test_git_ignored_and_untracked_files_are_not_scanned(self) -> None:
        """只扫描 git 跟踪的 .rs 文件。"""
        root = Path(self._temp_dir.name) / "extra"
        root.mkdir()
        for relative, text in FIXTURE_FILES.items():
            path = root / relative
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text, encoding="utf-8")
        subprocess.run(["git", "init", "-q"], cwd=root, check=True)
        subprocess.run(["git", "add", "-A"], cwd=root, check=True)
        (root / "alpha" / "src" / "untracked.rs").write_text(
            "pub fn untracked_function() {}\n", encoding="utf-8"
        )
        summary = run_graph(root, root / "out")
        graph = json.loads((root / "out" / "graph" / "graph.json").read_text(encoding="utf-8"))
        tracked_paths = {entry["path"] for entry in graph["files"]}
        self.assertNotIn("alpha/src/untracked.rs", tracked_paths)
        self.assertEqual(summary["file_count"], len(graph["files"]))

    def test_module_tree_and_file_nodes(self) -> None:
        """模块树：foo.rs、foo/helper.rs、mod.rs、inline mod、#[path] 与 workspaces 包名。"""
        self.assertEqual(self._file_field("alpha/src/foo.rs", "module"), "alpha::foo")
        self.assertEqual(
            self._file_field("alpha/src/foo/helper.rs", "module"), "alpha::foo::helper"
        )
        self.assertEqual(self._file_field("alpha/src/bar/mod.rs", "module"), "alpha::bar")
        self.assertEqual(self._file_field("alpha/src/bar/deep.rs", "module"), "alpha::bar::deep")
        self.assertEqual(
            self._file_field("alpha/src/inline_scope/nested.rs", "module"),
            "alpha::inline_scope::nested",
        )
        self.assertEqual(
            self._file_field("alpha/src/custom_location.rs", "module"), "alpha::custom"
        )
        self.assertEqual(self._file_field("beta/src/thing/deep.rs", "module"), "beta::thing::deep")
        self.assertEqual(self._file_field("alpha/src/lib.rs", "crate"), "alpha")
        self.assertEqual(self._file_field("beta/src/lib.rs", "crate"), "beta")
        self.assertEqual(self._file_field("alpha/src/lib.rs", "module"), "alpha")
        self.assertEqual(self._file_field("alpha/src/foo.rs", "crate"), "alpha")
        self.assertFalse(self._file_field("alpha/src/foo.rs", "is_test_file"))
        self.assertTrue(self._file_field("alpha/tests/first.rs", "is_test_file"))
        self.assertTrue(self._file_field("alpha/shared/shared_helper.rs", "is_test_file"))
        self.assertEqual(
            self._file_field("alpha/src/foo.rs", "lines"),
            len(FIXTURE_FILES["alpha/src/foo.rs"].splitlines()),
        )
        self.assertEqual(
            self._file_field("alpha/src/foo.rs", "item_count"),
            sum(1 for item in self.graph["items"] if item["file"] == "alpha/src/foo.rs"),
        )

    def test_item_kinds_line_ranges_and_parents(self) -> None:
        """条目类别、行范围（含右花括号）与 parent 归属。"""
        foo_source = FIXTURE_FILES["alpha/src/foo.rs"]
        widget = self.items_by_id["item:alpha::foo::Widget"]
        self.assertEqual(widget["kind"], "struct")
        self.assertEqual(widget["line"], _line_number(foo_source, "pub struct Widget"))
        self.assertEqual(widget["end_line"], _line_number(foo_source, "pub value: u32,\n}") + 1)
        self.assertEqual(widget["parent"], "item:alpha::foo")

        new_method = self.items_by_id["item:alpha::foo::Widget::new"]
        self.assertEqual(new_method["kind"], "method")
        self.assertEqual(new_method["line"], _line_number(foo_source, "pub fn new(value: u32)"))
        self.assertEqual(
            new_method["end_line"], _line_number(foo_source, "        Self { value }\n    }") + 1
        )
        self.assertEqual(new_method["parent"], "item:alpha::foo::Widget")
        self.assertEqual(new_method["lines"], new_method["end_line"] - new_method["line"] + 1)

        read_method = self.items_by_id["item:alpha::foo::Widget::read"]
        self.assertEqual(
            read_method["end_line"], _line_number(foo_source, "        self.value\n    }") + 1
        )

        trait_greet = self.items_by_id["item:alpha::foo::Greeter::greet"]
        self.assertEqual(trait_greet["kind"], "method")
        self.assertEqual(trait_greet["line"], _line_number(foo_source, "fn greet(&self) -> u32;"))
        self.assertEqual(trait_greet["end_line"], trait_greet["line"])
        self.assertEqual(trait_greet["parent"], "item:alpha::foo::Greeter")
        self.assertEqual(trait_greet["visibility"], "pub")

        impl_greet = self.items_by_id["item:alpha::foo::Widget::greet"]
        self.assertEqual(impl_greet["parent"], "item:alpha::foo::Widget")
        self.assertTrue(impl_greet["is_trait_impl_method"])
        self.assertEqual(impl_greet["trait_name"], "Greeter")

        call_bar = self.items_by_id["item:alpha::foo::call_bar"]
        self.assertEqual(call_bar["kind"], "fn")
        self.assertEqual(call_bar["line"], _line_number(foo_source, "pub fn call_bar"))
        self.assertEqual(
            call_bar["end_line"],
            _line_number(foo_source, "    make_bar() + helper::helper_value()\n}") + 1,
        )
        self.assertIn("allow(dead_code)", call_bar["attributes"])
        self.assertEqual(call_bar["visibility"], "pub")
        self.assertEqual(call_bar["parent"], "item:alpha::foo")

        helper_item = self.items_by_id["item:alpha::foo::helper::helper_value"]
        self.assertEqual(helper_item["parent"], "item:alpha::foo::helper")
        self.assertEqual(helper_item["file"], "alpha/src/foo/helper.rs")
        nested_item = self.items_by_id["item:alpha::inline_scope::nested::inner_value"]
        self.assertEqual(nested_item["parent"], "item:alpha::inline_scope::nested")
        custom_item = self.items_by_id["item:alpha::custom::custom_value"]
        self.assertEqual(custom_item["module"], "alpha::custom")

        kinds = {item["kind"] for item in self.graph["items"]}
        self.assertTrue(
            {
                "fn",
                "struct",
                "enum",
                "trait",
                "type",
                "const",
                "static",
                "union",
                "macro",
                "method",
                "mod",
            }
            <= kinds
        )
        self.assertIn("item:alpha::foo::Mode", self.items_by_id)
        self.assertIn("item:alpha::foo::Bits", self.items_by_id)
        self.assertIn("item:alpha::foo::Alias", self.items_by_id)
        self.assertIn("item:alpha::foo::LIMIT", self.items_by_id)
        self.assertIn("item:alpha::foo::NAME", self.items_by_id)
        macro_item = self.items_by_id["item:alpha::foo::double"]
        self.assertEqual(macro_item["kind"], "macro")
        self.assertEqual(macro_item["line"], _line_number(foo_source, "macro_rules! double"))
        self.assertEqual(macro_item["end_line"], _line_number(foo_source, "    };\n}") + 1)

    def test_test_items_are_marked(self) -> None:
        """#[cfg(test)] 模块与 #[test] 函数标 is_test；测试 target 的文件也标 is_test_file。"""
        tests_mod = self.items_by_id["item:alpha::foo::tests"]
        self.assertEqual(tests_mod["kind"], "mod")
        self.assertTrue(tests_mod["is_test"])
        self.assertIn("cfg(test)", tests_mod["attributes"])
        widget_test = self.items_by_id["item:alpha::foo::tests::widget_test"]
        self.assertTrue(widget_test["is_test"])
        self.assertIn("test", widget_test["attributes"])
        self.assertEqual(widget_test["parent"], "item:alpha::foo::tests")
        root_test = self.items_by_id["item:alpha::tests::root_test"]
        self.assertTrue(root_test["is_test"])
        first_test = self.items_by_id["item:alpha::first::first_test"]
        self.assertTrue(first_test["is_test"])
        self.assertTrue(
            self.items_by_id["item:alpha::first::first_test"]["file"].endswith("first.rs")
        )
        self.assertIsNone(first_test["parent"])

    def test_import_and_reexport_edges(self) -> None:
        """use 同时给出 文件->文件 与 文件->目标条目；pub use 用 reexport 边；#[path] 用 module 边。"""
        foo_imports_bar = self._edge("file:alpha/src/foo.rs", "file:alpha/src/bar/mod.rs", "import")
        self.assertIsNotNone(foo_imports_bar)
        self.assertIsNotNone(
            self._edge("file:alpha/src/foo.rs", "item:alpha::bar::make_bar", "import")
        )
        self.assertIsNotNone(
            self._edge("file:alpha/src/lib.rs", "item:alpha::foo::Widget", "reexport")
        )
        self.assertIsNotNone(
            self._edge("file:alpha/src/lib.rs", "file:alpha/src/foo.rs", "reexport")
        )
        self.assertIsNotNone(
            self._edge("file:alpha/src/bar/mod.rs", "file:alpha/src/bar/deep.rs", "module")
        )
        self.assertIsNotNone(
            self._edge("file:alpha/src/foo.rs", "file:alpha/src/foo/helper.rs", "module")
        )
        self.assertIsNotNone(
            self._edge(
                "item:alpha::foo::helper",
                "file:alpha/src/foo/helper.rs",
                "module",
            )
        )
        self.assertIsNotNone(
            self._edge("file:alpha/tests/first.rs", "file:alpha/shared/shared_helper.rs", "module")
        )
        self.assertIsNotNone(
            self._edge("file:alpha/tests/second.rs", "file:alpha/shared/shared_helper.rs", "module")
        )
        # 重新导出别名 ExportedWidget 在 root_entry 中被使用：应解析到 Widget::new。
        self.assertIsNotNone(
            self._edge("item:alpha::root_entry", "item:alpha::foo::Widget::new", "reference")
        )

    def test_reference_edges_direction_and_resolution(self) -> None:
        """reference 边方向为 使用者 -> 被引用者，覆盖跨文件、关联调用、self 方法、宏与 trait。"""
        self.assertIsNotNone(
            self._edge("item:alpha::foo::call_bar", "item:alpha::bar::make_bar", "reference")
        )
        self.assertIsNotNone(
            self._edge(
                "item:alpha::foo::call_bar",
                "item:alpha::foo::helper::helper_value",
                "reference",
            )
        )
        self.assertIsNotNone(
            self._edge(
                "item:alpha::bar::make_bar", "item:alpha::bar::deep::deep_value", "reference"
            )
        )
        self.assertIsNotNone(
            self._edge("item:alpha::root_entry", "item:alpha::foo::call_bar", "reference")
        )
        self.assertIsNotNone(
            self._edge("item:alpha::root_entry", "item:alpha::foo::Widget::read", "reference")
        )
        self.assertIsNotNone(
            self._edge(
                "item:alpha::root_entry",
                "item:alpha::inline_scope::nested::inner_value",
                "reference",
            )
        )
        self.assertIsNotNone(
            self._edge("item:alpha::root_entry", "item:alpha::custom::custom_value", "reference")
        )
        self.assertIsNotNone(
            self._edge("item:alpha::foo::Widget", "item:alpha::foo::Greeter", "reference")
        )
        self.assertIsNotNone(
            self._edge("item:alpha::foo::use_macro", "item:alpha::foo::double", "reference")
        )
        self.assertIsNotNone(
            self._edge("item:alpha::tests::root_test", "item:alpha::root_entry", "reference")
        )
        self.assertIsNotNone(
            self._edge(
                "item:alpha::first::first_test",
                "item:alpha::first::shared_helper::shared_value",
                "reference",
            )
        )
        self.assertIsNotNone(
            self._edge(
                "item:alpha::second::second_test",
                "item:alpha::first::shared_helper::shared_value",
                "reference",
            )
        )
        # 定义名自身、测试函数、孤立函数不产生来自自己或测试的“假引用”之外的错误边。
        self.assertIsNone(
            self._edge(
                "item:alpha::foo::orphaned_helper",
                "item:alpha::foo::orphaned_helper",
                "reference",
            )
        )
        for edge in self.graph["edges"]:
            if edge["kind"] == "reference":
                self.assertTrue(edge["source"].startswith("item:"))
                self.assertTrue(edge["target"].startswith("item:"))
                self.assertNotEqual(edge["source"], edge["target"])
                self.assertGreaterEqual(edge["count"], 1)

    def test_shared_path_file_has_one_item_copy_and_multiple_parents(self) -> None:
        """共享文件被多个 target 经 #[path] 引入时条目只出现一次，两条路由都能解析引用。"""
        shared_items = [
            item for item in self.graph["items"] if item["file"] == "alpha/shared/shared_helper.rs"
        ]
        self.assertEqual(
            [item["id"] for item in shared_items],
            ["item:alpha::first::shared_helper::shared_value"],
        )
        shared_file_nodes = [
            entry
            for entry in self.graph["files"]
            if entry["path"] == "alpha/shared/shared_helper.rs"
        ]
        self.assertEqual(len(shared_file_nodes), 1)

    def test_summary_and_edge_integrity(self) -> None:
        """汇总计数与 edges/files/items 一致，所有边的端点都存在。"""
        graph = self.graph
        summary = graph["summary"]
        node_ids = {entry["id"] for entry in graph["files"]} | {
            entry["id"] for entry in graph["items"]
        }
        self.assertEqual(len(node_ids), len(graph["files"]) + len(graph["items"]))
        self.assertEqual(summary["file_count"], len(graph["files"]))
        self.assertEqual(summary["item_count"], len(graph["items"]))
        self.assertEqual(summary["node_count"], summary["file_count"] + summary["item_count"])
        self.assertEqual(summary["edge_count"], len(graph["edges"]))
        self.assertEqual(
            summary["import_edge_count"],
            sum(1 for edge in graph["edges"] if edge["kind"] in ("import", "reexport")),
        )
        self.assertEqual(
            summary["reference_edge_count"],
            sum(1 for edge in graph["edges"] if edge["kind"] == "reference"),
        )
        self.assertEqual(
            summary["reference_occurrence_count"],
            sum(edge["count"] for edge in graph["edges"] if edge["kind"] == "reference"),
        )
        self.assertEqual(sum(summary["by_kind"].values()), summary["item_count"])
        self.assertEqual(summary["total_lines"], sum(entry["lines"] for entry in graph["files"]))
        self.assertGreater(summary["file_import_edge_count"], 0)
        self.assertGreater(summary["file_reference_edge_count"], 0)
        for edge in graph["edges"]:
            self.assertIn(edge["source"], node_ids)
            self.assertIn(edge["target"], node_ids)
            self.assertIn(
                edge["kind"], {"contains", "module", "import", "reference", "impl", "reexport"}
            )
            self.assertGreaterEqual(edge["count"], 1)
        ids = [item["id"] for item in graph["items"]]
        self.assertEqual(len(ids), len(set(ids)))
        for item in graph["items"]:
            self.assertGreaterEqual(item["lines"], 1)
            self.assertEqual(item["lines"], item["end_line"] - item["line"] + 1)
            self.assertIn(item["visibility"], {"pub", "pub(crate)", "private"})
        self.assertEqual(self.summary["file_count"], summary["file_count"])

    def test_run_graph_writes_json_and_html_and_returns_summary(self) -> None:
        """run_graph 返回汇总并写出 graph.json 与 graph/index.html。"""
        root = Path(self._temp_dir.name) / "second_out"
        summary = run_graph(Path(self._temp_dir.name), root)
        self.assertTrue((root / "graph" / "graph.json").is_file())
        self.assertTrue((root / "graph" / "index.html").is_file())
        self.assertEqual(summary["graph_json"], "graph/graph.json")
        self.assertEqual(summary["graph_html"], "graph/index.html")
        for key in (
            "node_count",
            "edge_count",
            "import_edge_count",
            "reference_edge_count",
            "file_count",
            "item_count",
        ):
            self.assertIn(key, summary)

    def test_html_page_is_self_contained_and_has_required_sections(self) -> None:
        """HTML 自包含（内联 CSS/JS、无外部资源）且含中文指标、排行、表格与死代码链接。"""
        page = self.html
        for text in (
            "Rust 关系图谱",
            "文件详情",
            "最大文件",
            "被引用最多的条目",
            "行数最大的条目",
            "最大的 20 个文件",
            "被依赖最多的 20 个文件",
            "死代码候选",
            "../dead-code/index.html",
            "搜索文件路径",
            "导入 import",
            "引用 reference",
            "模块 module",
            "已知局限",
        ):
            self.assertIn(text, page)
        self.assertIn("window.__GRAPH_DATA__", page)
        self.assertIn("graph-canvas", page)
        self.assertIn("<style>", page)
        self.assertNotIn("<link", page)
        self.assertNotIn("http://", page)
        self.assertNotIn("https://", page)
        self.assertNotIn("<script src", page)
        self.assertEqual(render_graph_html_page(self.graph), page)

    def test_build_repository_graph_is_side_effect_free(self) -> None:
        """build_repository_graph 只返回字典，不写文件。"""
        graph = build_repository_graph(self.root)
        self.assertEqual(graph["summary"]["file_count"], self.summary["file_count"])
        self.assertEqual(graph["summary"]["item_count"], self.summary["item_count"])
        self.assertFalse((self.root / "graph").exists())


class RealRepositoryGraphTest(unittest.TestCase):
    """真实 Liyunian 仓库上的冒烟测试（需要 git 与工作树文件）。"""

    def test_real_repository_scan_does_not_crash(self) -> None:
        """扫描真实仓库（含 1.4 万行的 runtime.rs）不崩溃并产出合理汇总。"""
        if shutil.which("git") is None or not (REPO_ROOT / ".git").exists():
            self.skipTest("当前目录不是 git 仓库")
        with tempfile.TemporaryDirectory() as temp_dir:
            summary = run_graph(REPO_ROOT, Path(temp_dir))
            self.assertGreater(summary["file_count"], 100)
            self.assertGreater(summary["item_count"], 1000)
            self.assertGreater(summary["edge_count"], 1000)
            self.assertGreater(summary["reference_edge_count"], 1000)
            graph = json.loads(
                (Path(temp_dir) / "graph" / "graph.json").read_text(encoding="utf-8")
            )
            runtime_files = [
                entry for entry in graph["files"] if entry["path"] == "gelv/ui/src/runtime.rs"
            ]
            self.assertEqual(len(runtime_files), 1)
            self.assertGreater(runtime_files[0]["lines"], 10000)
            page = (Path(temp_dir) / "graph" / "index.html").read_text(encoding="utf-8")
            self.assertIn("Rust 关系图谱", page)


if __name__ == "__main__":
    unittest.main()
