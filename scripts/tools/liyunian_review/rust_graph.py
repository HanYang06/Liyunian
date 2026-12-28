"""Rust 代码关系图谱：以 rust-analyzer SCIP 为语义来源，tree-sitter 补语法信息。

SCIP 索引给出真实的名字解析结果：每个符号的定义位置、全部引用出现、符号种类
与符号所属包。tree-sitter 语法树补出可见性、属性、测试上下文等 SCIP 不携带的
信息。本模块把这些数据聚合成 graph.json（files / items / edges / summary），
不解析 Rust 源码、不自己做名字解析。
"""

from __future__ import annotations

import json
import re
from collections import Counter, defaultdict
from pathlib import Path
from typing import Any, Sequence

from . import scip_pb2
from .graph_report import render_graph_html_page
from .rust_syntax import SyntaxItem, is_test_file, list_tracked_rust_files, scan_rust_syntax
from .scip_support import (
    DEFAULT_RUST_ANALYZER,
    generate_scip_index,
    load_scip_index,
    scip_index_path,
)

SCHEMA_VERSION = 2
DEFINITION_ROLE = scip_pb2.SymbolRole.Definition
CANDIDATE_KINDS = frozenset(
    {"fn", "struct", "enum", "trait", "type", "const", "static", "union", "macro", "method"}
)

# SCIP SymbolInformation.Kind 到本工具报告 kind 的映射；局部变量、参数、字段、枚举成员不入图。
_SCIP_KIND_MAP = {
    "Function": "fn",
    "Method": "method",
    "StaticMethod": "method",
    "TraitMethod": "method",
    "Struct": "struct",
    "Enum": "enum",
    "Trait": "trait",
    "TypeAlias": "type",
    "Constant": "const",
    "StaticVariable": "static",
    "Macro": "macro",
    "AssociatedType": "type",
}

_TRAIT_IMPL_PATTERN = re.compile(r"impl#\[[^\]]*\]\[([^\]]+)\]")


def _normalize_path(path: str) -> str:
    """把 SCIP 在 Windows 上输出的反斜杠路径归一成 POSIX 相对路径。"""
    return path.replace("\\", "/")


def _count_lines(content: bytes) -> int:
    """按换行符计行：空文件 0 行，没有结尾换行的最后一行也算一行。"""
    if not content:
        return 0
    return content.count(b"\n") + (0 if content.endswith(b"\n") else 1)


def _split_symbol(symbol: str) -> tuple[str, str]:
    """拆出 SCIP 符号的包名与描述符路径。

    rust-analyzer 的符号形如 `rust-analyzer cargo <package> <version> <path>`，
    不是这个形状时包名为空、整串当作路径。
    """
    parts = symbol.split(" ", 4)
    if len(parts) == 5 and parts[0] == "rust-analyzer":
        return parts[2], parts[4]
    return "", symbol


def _friendly_symbol_name(symbol: str) -> str:
    """把 SCIP 符号串压成可读的限定名，用于报告展示与排序。"""
    package, path = _split_symbol(symbol)
    cleaned = path.replace("/", "::").replace("#", "::")
    cleaned = re.sub(r"\(\)[.!]?$", "", cleaned)
    cleaned = cleaned.rstrip(".!")
    cleaned = cleaned.rstrip(":")
    return f"{package}::{cleaned}" if package else cleaned


def _symbol_is_test(symbol: str) -> bool:
    """SCIP 符号所在路径属于 test target 或 tests 模块时视为测试上下文。"""
    _, path = _split_symbol(symbol)
    return path.startswith("test/") or path.startswith("tests/") or "/tests/" in path


def _symbol_is_trait_impl_member(symbol: str) -> bool:
    """符号路径里的 `impl#[类型][trait]` 段说明它是 trait impl 的成员。"""
    _, path = _split_symbol(symbol)
    return _TRAIT_IMPL_PATTERN.search(path) is not None


def _module_from_symbol(symbol: str) -> str:
    """从符号路径取所属模块前缀：遇到第一个含描述符字符的段即停止。"""
    _, path = _split_symbol(symbol)
    segments: list[str] = []
    for segment in path.split("/"):
        if not segment or any(marker in segment for marker in "#().!["):
            break
        segments.append(segment)
    return "::".join(segments)


def _decode_range(values: Sequence[int]) -> tuple[int, int, int, int] | None:
    """把 SCIP 的 3/4 元素 range 解成 (start_line, start_char, end_line, end_char)，均为 0 基。"""
    if len(values) == 3:
        start_line, start_char, end_char = values
        if start_line is None:
            return None
        return start_line, start_char, start_line, end_char
    if len(values) == 4:
        return values[0], values[1], values[2], values[3]
    return None


def _typed_range(
    message: Any, legacy: str, single: str, multi: str
) -> tuple[int, int, int, int] | None:
    """读取 SCIP 新式 typed range（优先）或旧式 repeated int32 range。"""
    if message.HasField(single):
        value = getattr(message, single)
        return value.line, value.start_character, value.line, value.end_character
    if message.HasField(multi):
        value = getattr(message, multi)
        return value.start_line, value.start_character, value.end_line, value.end_character
    return _decode_range(list(getattr(message, legacy)))


def _occurrence_range(occurrence: Any) -> tuple[int, int, int, int] | None:
    """发生位置（symbol 名称所在范围）。"""
    return _typed_range(occurrence, "range", "single_line_range", "multi_line_range")


def _occurrence_enclosing_range(occurrence: Any) -> tuple[int, int, int, int] | None:
    """定义所在的整个 AST 节点范围（定义出现）或父表达式范围（引用出现）。"""
    return _typed_range(
        occurrence,
        "enclosing_range",
        "single_line_enclosing_range",
        "multi_line_enclosing_range",
    )


def _lines_from_range(range_value: tuple[int, int, int, int]) -> tuple[int, int]:
    """把 0 基范围换成 1 基闭区间行号 (start_line, end_line)。"""
    start_line, _, end_line, end_char = range_value
    first = start_line + 1
    last = end_line + 1 if end_char > 0 else max(end_line, start_line + 1)
    return first, max(first, last)


def _position_key(
    range_value: tuple[int, int, int, int],
) -> tuple[tuple[int, int], tuple[int, int]]:
    """把范围转成 (start, end) 的 (line, char) 元组，便于包含关系比较。"""
    start_line, start_char, end_line, end_char = range_value
    return (start_line, start_char), (end_line, end_char)


def _contains(outer: tuple[int, int, int, int], inner: tuple[int, int, int, int]) -> bool:
    """outer 位置是否包含 inner 位置（都按 0 基线列比较）。"""
    outer_start, outer_end = _position_key(outer)
    inner_start, inner_end = _position_key(inner)
    return outer_start <= inner_start and inner_end <= outer_end


class _GraphBuilder:
    """把 SCIP 索引与语法信息聚合成图字典的可测试实现。"""

    def __init__(
        self,
        repo_root: Path,
        index: scip_pb2.Index,
        rust_files: Sequence[str],
        syntax_items: Sequence[SyntaxItem],
    ) -> None:
        self.repo_root = repo_root
        self.index = index
        self.rust_files = list(rust_files)
        self.syntax_items = list(syntax_items)
        self.syntax_by_key: dict[tuple[str, int, str], SyntaxItem] = {}
        self.syntax_by_line: dict[tuple[str, int], SyntaxItem] = {}
        for syntax in syntax_items:
            self.syntax_by_key[(syntax.file, syntax.name_line, syntax.name)] = syntax
            self.syntax_by_line.setdefault((syntax.file, syntax.name_line), syntax)
        self.files: dict[str, dict[str, Any]] = {}
        self.items: list[dict[str, Any]] = []
        self.item_by_symbol: dict[str, dict[str, Any]] = {}
        self.file_by_path: dict[str, dict[str, Any]] = {}
        self.spans_by_file: dict[str, list[tuple[tuple[int, int, int, int], str]]] = defaultdict(
            list
        )
        self.edge_counts: dict[tuple[str, str, str], int] = defaultdict(int)
        self.reference_counts: Counter[str] = Counter()

    def run(self) -> dict[str, Any]:
        """依次注册文件、条目、定义范围，再扫描引用得到边。"""
        self._register_files()
        self._register_documents()
        self._collect_references()
        return self._build_result()

    def _register_files(self) -> None:
        """先按受跟踪 .rs 文件建节点，并补上 SCIP 中出现但不在跟踪列表的文件。"""
        paths = list(self.rust_files)
        for document in self.index.documents:
            path = _normalize_path(document.relative_path)
            if path not in paths:
                paths.append(path)
        for path in sorted(set(paths)):
            file_path = self.repo_root / path
            try:
                lines = _count_lines(file_path.read_bytes())
            except OSError:
                lines = 0
            file_node = {
                "id": f"file:{path}",
                "path": path,
                "lines": lines,
                "crate": None,
                "module": "",
                "item_count": 0,
                "is_test_file": is_test_file(path),
            }
            self.files[file_node["id"]] = file_node
            self.file_by_path[path] = file_node

    def _register_documents(self) -> None:
        """扫描每个 SCIP 文档：符号元数据、定义位置与所属文件信息。"""
        for document in self.index.documents:
            path = _normalize_path(document.relative_path)
            file_node = self.file_by_path.get(path)
            if file_node is None:
                continue
            symbol_info = {symbol.symbol: symbol for symbol in document.symbols}
            definitions: dict[str, Any] = {}
            for occurrence in document.occurrences:
                if occurrence.symbol and (occurrence.symbol_roles & DEFINITION_ROLE):
                    definitions.setdefault(occurrence.symbol, occurrence)
            packages: Counter[str] = Counter()
            for symbol, occurrence in definitions.items():
                info = symbol_info.get(symbol)
                if info is None:
                    continue
                package, _ = _split_symbol(symbol)
                if package:
                    packages[package] += 1
                item = self._build_item(path, symbol, info, occurrence, package)
                if item is None or symbol in self.item_by_symbol:
                    continue
                self.items.append(item)
                self.item_by_symbol[symbol] = item
                enclosing = _occurrence_enclosing_range(occurrence) or _occurrence_range(occurrence)
                if enclosing is not None:
                    self.spans_by_file[path].append((enclosing, item["id"]))
                self.edge_counts[(file_node["id"], item["id"], "contains")] = 1
                file_node["item_count"] += 1
                if item.get("module") and not file_node["module"]:
                    file_node["module"] = item["module"]
                if not file_node["crate"] and package:
                    file_node["crate"] = package
            if packages:
                file_node["crate"] = packages.most_common(1)[0][0]
            _, path_part = (
                _split_symbol(document.symbols[0].symbol) if document.symbols else ("", "")
            )
            if path_part.startswith("test/"):
                file_node["is_test_file"] = True
        for spans in self.spans_by_file.values():
            spans.sort(key=lambda entry: self._span_size(entry[0]))

    @staticmethod
    def _span_size(range_value: tuple[int, int, int, int]) -> tuple[int, int]:
        """范围大小，用于从小到大找到最内层包含引用位置的条目。"""
        start_line, start_char, end_line, end_char = range_value
        return (end_line - start_line, (end_char - start_char) if end_line == start_line else 0)

    def _build_item(
        self,
        path: str,
        symbol: str,
        info: Any,
        occurrence: Any,
        package: str,
    ) -> dict[str, Any] | None:
        """把一个 SCIP 符号定义转成条目字典；不是图谱关心的条目时返回 None。"""
        kind_name = scip_pb2.SymbolInformation.Kind.Name(info.kind)
        kind = _SCIP_KIND_MAP.get(kind_name)
        if kind is None:
            return None
        _, path_part = _split_symbol(symbol)
        if "impl#[" in path_part and kind == "type":
            # impl 块本身在 SCIP 里是 TypeAlias 且没有名字；它的方法会各自作为定义出现。
            return None
        name = info.display_name
        if not name:
            return None
        definition_range = _occurrence_range(occurrence)
        enclosing_range = _occurrence_enclosing_range(occurrence) or definition_range
        if definition_range is None or enclosing_range is None:
            return None
        first_line, last_line = _lines_from_range(enclosing_range)
        syntax = self.syntax_by_key.get((path, definition_range[0] + 1, name))
        if syntax is None:
            syntax = self.syntax_by_line.get((path, definition_range[0] + 1))
        if syntax is not None and syntax.name != name:
            syntax = None
        visibility = "unknown"
        attributes: tuple[str, ...] = ()
        is_test = _symbol_is_test(symbol) or self.file_by_path[path]["is_test_file"]
        is_trait_impl_member = _symbol_is_trait_impl_member(symbol)
        if syntax is not None:
            first_line, last_line = syntax.start_line, syntax.end_line
            visibility = syntax.visibility
            attributes = syntax.attributes
            is_test = is_test or syntax.is_test
            is_trait_impl_member = is_trait_impl_member or syntax.is_trait_impl_member
        return {
            "id": f"item:{symbol}",
            "symbol": symbol,
            "name": name,
            "qualified_name": _friendly_symbol_name(symbol),
            "kind": kind,
            "file": path,
            "line": first_line,
            "end_line": last_line,
            "lines": max(1, last_line - first_line + 1),
            "visibility": visibility,
            "attributes": list(attributes),
            "is_test": bool(is_test),
            "is_trait_impl_member": bool(is_trait_impl_member),
            "crate": package or None,
            "module": _module_from_symbol(symbol),
            "reference_count": 0,
        }

    def _source_item_for(self, path: str, occurrence: Any) -> str | None:
        """找出引用出现位置所在的最内层条目 id；没有时视为文件级引用。"""
        occurrence_range = _occurrence_range(occurrence)
        if occurrence_range is None:
            return None
        for span_range, item_id in self.spans_by_file.get(path, []):
            if _contains(span_range, occurrence_range):
                return item_id
        return None

    def _collect_references(self) -> None:
        """遍历所有非定义出现，累积条目/文件间的引用边与引用计数。"""
        for document in self.index.documents:
            path = _normalize_path(document.relative_path)
            source_file_id = f"file:{path}"
            for occurrence in document.occurrences:
                if not occurrence.symbol or (occurrence.symbol_roles & DEFINITION_ROLE):
                    continue
                target_item = self.item_by_symbol.get(occurrence.symbol)
                if target_item is None:
                    continue
                target_item_id = target_item["id"]
                target_file_id = f"file:{target_item['file']}"
                source_item_id = self._source_item_for(path, occurrence)
                if source_item_id == target_item_id:
                    continue
                self.reference_counts[target_item_id] += 1
                if source_item_id is not None:
                    self.edge_counts[(source_item_id, target_item_id, "reference")] += 1
                elif source_file_id != target_item_id:
                    self.edge_counts[(source_file_id, target_item_id, "reference")] += 1
                if source_file_id != target_file_id:
                    self.edge_counts[(source_file_id, target_file_id, "reference")] += 1

    def _build_result(self) -> dict[str, Any]:
        """整理输出结构、排序并计算汇总字段。"""
        for item in self.items:
            item["reference_count"] = self.reference_counts.get(item["id"], 0)
        items = sorted(self.items, key=lambda item: (item["file"], item["line"], item["id"]))
        files = sorted(self.files.values(), key=lambda file: file["path"])
        edges: list[dict[str, Any]] = [
            {"source": source, "target": target, "kind": kind, "count": count}
            for (source, target, kind), count in self.edge_counts.items()
            if count > 0
        ]
        edges.sort(key=lambda edge: (edge["kind"], edge["source"], edge["target"]))
        reference_edges: list[dict[str, Any]] = [
            edge for edge in edges if edge["kind"] == "reference"
        ]
        item_reference_edges: list[dict[str, Any]] = [
            edge for edge in reference_edges if edge["source"].startswith("item:")
        ]
        file_reference_edges = [
            edge
            for edge in reference_edges
            if edge["source"].startswith("file:") and edge["target"].startswith("file:")
        ]
        crates = sorted({file["crate"] for file in files if file.get("crate")})
        summary = {
            "scip_tool": self.index.metadata.tool_info.name,
            "scip_tool_version": self.index.metadata.tool_info.version,
            "scip_project_root": self.index.metadata.project_root,
            "file_count": len(files),
            "item_count": len(items),
            "node_count": len(files) + len(items),
            "edge_count": len(edges),
            "contains_edge_count": len(items),
            "reference_edge_count": len(item_reference_edges),
            "file_reference_edge_count": len(file_reference_edges),
            "reference_occurrence_count": sum(self.reference_counts.values()),
            "crate_count": len(crates),
            "total_lines": sum(file["lines"] for file in files),
        }
        return {
            "schema_version": SCHEMA_VERSION,
            "summary": summary,
            "files": files,
            "items": items,
            "edges": edges,
        }


def build_graph_from_index(
    index: scip_pb2.Index,
    repo_root: Path,
    *,
    rust_files: Sequence[str] | None = None,
    syntax_items: Sequence[SyntaxItem] | None = None,
) -> dict[str, Any]:
    """从已解析的 SCIP 索引构造图字典；测试可直接注入合成索引。"""
    if rust_files is None:
        rust_files = list_tracked_rust_files(repo_root)
    if syntax_items is None:
        syntax_items = scan_rust_syntax(repo_root, rust_files)
    return _GraphBuilder(repo_root, index, rust_files, syntax_items).run()


def build_repository_graph(
    repo_root: Path,
    *,
    output_dir: Path | None = None,
    rust_analyzer: str = DEFAULT_RUST_ANALYZER,
    rebuild_index: bool = False,
    index: scip_pb2.Index | None = None,
    rust_files: Sequence[str] | None = None,
    syntax_items: Sequence[SyntaxItem] | None = None,
) -> dict[str, Any]:
    """确保 SCIP 索引可用并构造图字典。

    index 已传入时不调用 rust-analyzer；否则使用 output_dir/graph/index.scip
    （默认仓库根下的 artifacts/liyunian-review）并按需生成。
    """
    if index is None:
        if output_dir is None:
            output_dir = repo_root / "artifacts" / "liyunian-review"
        index_path = generate_scip_index(
            repo_root,
            scip_index_path(output_dir),
            rust_analyzer=rust_analyzer,
            rebuild=rebuild_index,
        )
        index = load_scip_index(index_path)
    return build_graph_from_index(
        index, repo_root, rust_files=rust_files, syntax_items=syntax_items
    )


def run_graph(
    repo_root: Path,
    output_dir: Path,
    *,
    rust_analyzer: str = DEFAULT_RUST_ANALYZER,
    rebuild_index: bool = False,
) -> dict[str, Any]:
    """生成 graph.json 与自包含 index.html，返回汇总字典。"""
    graph = build_repository_graph(
        repo_root,
        output_dir=output_dir,
        rust_analyzer=rust_analyzer,
        rebuild_index=rebuild_index,
    )
    destination = output_dir / "graph"
    destination.mkdir(parents=True, exist_ok=True)
    (destination / "graph.json").write_text(
        json.dumps(graph, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
    )
    (destination / "index.html").write_text(render_graph_html_page(graph), encoding="utf-8")
    summary = dict(graph["summary"])
    summary["scip_index"] = str(scip_index_path(output_dir))
    summary["output_dir"] = str(destination)
    return summary
