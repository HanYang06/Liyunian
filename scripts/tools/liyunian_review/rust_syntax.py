"""tree-sitter-rust 语法层：条目范围、可见性、属性与测试标记。

语法工作交给 tree-sitter-rust 的现成语法树，只从树上读取条目节点、可见性
修饰符、前置属性和所在上下文；名字解析、引用与跨 crate 语义不在这一层。
SCIP 图谱再用这些条目补全 visibility、attributes、is_test 等信息。
"""

from __future__ import annotations

import re
import subprocess
from dataclasses import dataclass
from pathlib import Path
from typing import Sequence

import tree_sitter_rust
from tree_sitter import Language, Node, Parser

_PARSER = Parser(Language(tree_sitter_rust.language()))

# tree-sitter-rust 的条目节点类型到报告 kind 的映射；函数在 impl/trait 里改记为 method。
_ITEM_NODE_KINDS = {
    "struct_item": "struct",
    "enum_item": "enum",
    "trait_item": "trait",
    "type_item": "type",
    "const_item": "const",
    "static_item": "static",
    "union_item": "union",
    "mod_item": "mod",
    "macro_definition": "macro",
    "associated_type": "type",
}
_TEST_DIRECTORY_NAMES = frozenset({"tests", "benches", "examples"})


@dataclass(frozen=True, slots=True)
class SyntaxItem:
    """一个由语法树读出的条目；名字行用于和 SCIP 定义位置对齐。"""

    file: str
    name: str
    kind: str
    name_line: int
    start_line: int
    end_line: int
    visibility: str
    attributes: tuple[str, ...]
    is_test: bool
    allow_dead_code: bool
    is_trait_impl_member: bool


@dataclass(frozen=True, slots=True)
class _Context:
    """当前遍历位置的语言上下文：impl/trait 内、trait impl 内、测试上下文。"""

    in_impl: bool = False
    in_trait: bool = False
    trait_impl: bool = False
    in_test: bool = False


def list_tracked_rust_files(repo_root: Path) -> list[str]:
    """当前工作树里受 git 跟踪的 .rs 文件，返回 POSIX 相对路径并按字典序排列。"""
    completed = subprocess.run(
        ["git", "ls-files", "-z", "--", "*.rs"],
        cwd=repo_root,
        capture_output=True,
        check=False,
    )
    if completed.returncode != 0:
        raise RuntimeError(
            "git ls-files 失败：" + completed.stderr.decode("utf-8", "replace").strip()
        )
    files = [
        raw.decode("utf-8", "replace").replace("\\", "/")
        for raw in completed.stdout.split(b"\0")
        if raw
    ]
    return sorted(files)


def is_test_file(path: str) -> bool:
    """路径位于 tests/benches/examples 下时视为测试或示例文件。"""
    parts = path.replace("\\", "/").split("/")
    return any(part in _TEST_DIRECTORY_NAMES for part in parts)


def _node_text(source: bytes, node: Node) -> str:
    """按 UTF-8 取节点源码文本，解码失败用替换字符。"""
    return source[node.start_byte : node.end_byte].decode("utf-8", "replace").strip()


def _attribute_inner_text(source: bytes, node: Node) -> str:
    """取属性项内部的 `allow(...)` / `cfg(...)` 文本，去掉 `#[` 与 `]`。"""
    text = _node_text(source, node)
    if text.startswith("#!["):
        text = text[3:]
    elif text.startswith("#["):
        text = text[2:]
    if text.endswith("]"):
        text = text[:-1]
    return text.strip()


def _attribute_base_name(attribute_text: str) -> str:
    """取属性名，去掉参数与 `unsafe(...)` 包装（与死代码模块的规则一致）。"""
    text = attribute_text.strip()
    if text.startswith("unsafe(") and text.endswith(")"):
        text = text[len("unsafe(") : -1].strip()
    for separator in ("(", "=", " "):
        position = text.find(separator)
        if position >= 0:
            text = text[:position]
    return text.strip()


def _attribute_is_allow_dead_code(attribute_text: str) -> bool:
    """判断属性是否为 `#[allow(dead_code)]` 或 `#[expect(dead_code)]`。"""
    text = attribute_text.strip()
    for name in ("allow", "expect"):
        prefix = name + "("
        if not text.startswith(prefix) or not text.endswith(")"):
            continue
        inner = text[len(prefix) : -1]
        if any(entry.strip() == "dead_code" for entry in inner.split(",")):
            return True
    return False


def _attributes_imply_test(attributes: Sequence[str]) -> bool:
    """`#[test]`、`#[tokio::test]` 或 `#[cfg(...test...)]` 视为测试上下文。"""
    for attribute in attributes:
        base = _attribute_base_name(attribute)
        if base == "test" or base.endswith("::test"):
            return True
        if base == "cfg" and re.search(r"\btest\b", attribute):
            return True
    return False


def _find_visibility_modifier(node: Node) -> Node | None:
    """在条目节点的子节点里找 visibility_modifier（不是在字段名上）。"""
    for child in node.children:
        if child.type == "visibility_modifier":
            return child
    return None


def _visibility(node: Node, source: bytes, context: _Context) -> str:
    """把可见性修饰符归一成 pub / pub(crate) / private。"""
    modifier = _find_visibility_modifier(node)
    if modifier is not None:
        text = _node_text(source, modifier)
        if text == "pub":
            return "pub"
        return "pub(crate)"
    if context.in_trait or node.type == "function_signature_item":
        return "pub"
    return "private"


def _item_kind(node: Node, context: _Context) -> str | None:
    """判断节点是否是图谱关心的条目，并给出报告 kind。"""
    if node.type == "function_item":
        return "method" if (context.in_impl or context.in_trait) else "fn"
    if node.type == "function_signature_item":
        return "method"
    return _ITEM_NODE_KINDS.get(node.type)


def _item_name(node: Node, source: bytes) -> str:
    """取条目的 name 字段文本；没有 name 字段时返回空串。"""
    name_node = node.child_by_field_name("name")
    if name_node is None:
        return ""
    return _node_text(source, name_node)


def _walk_children(
    container: Node,
    source: bytes,
    file: str,
    out: list[SyntaxItem],
    context: _Context,
    file_is_test: bool,
) -> None:
    """遍历容器节点的子节点，累积前置属性并在条目上记录语法信息。"""
    pending_attributes: list[str] = []
    for child in container.named_children:
        if child.type == "attribute_item":
            pending_attributes.append(_attribute_inner_text(source, child))
            continue
        if child.type == "inner_attribute_item":
            # 文件/模块级内部属性不单独挂在条目上；测试上下文由文件路径与 cfg(test) 判定。
            continue
        if child.type in ("line_comment", "block_comment"):
            continue
        attributes = tuple(pending_attributes)
        pending_attributes = []
        if child.type == "impl_item":
            trait_node = child.child_by_field_name("trait")
            body = child.child_by_field_name("body")
            if body is not None:
                _walk_children(
                    body,
                    source,
                    file,
                    out,
                    _Context(
                        in_impl=True,
                        in_trait=False,
                        trait_impl=trait_node is not None,
                        in_test=context.in_test
                        or file_is_test
                        or _attributes_imply_test(attributes),
                    ),
                    file_is_test,
                )
            continue
        kind = _item_kind(child, context)
        name = _item_name(child, source)
        name_node = child.child_by_field_name("name")
        if kind is not None and name and name_node is not None:
            attributes_imply_test = _attributes_imply_test(attributes)
            item_is_test = context.in_test or file_is_test or attributes_imply_test
            out.append(
                SyntaxItem(
                    file=file,
                    name=name,
                    kind=kind,
                    name_line=name_node.start_point.row + 1,
                    start_line=child.start_point.row + 1,
                    end_line=child.end_point.row + 1,
                    visibility=_visibility(child, source, context),
                    attributes=attributes,
                    is_test=item_is_test,
                    allow_dead_code=any(
                        _attribute_is_allow_dead_code(attribute) for attribute in attributes
                    ),
                    is_trait_impl_member=context.trait_impl,
                )
            )
        if child.type in ("mod_item", "trait_item"):
            body = child.child_by_field_name("body")
            if body is not None:
                child_context = _Context(
                    in_impl=False,
                    in_trait=child.type == "trait_item",
                    trait_impl=False,
                    in_test=context.in_test or file_is_test or _attributes_imply_test(attributes),
                )
                _walk_children(body, source, file, out, child_context, file_is_test)


def scan_rust_syntax(
    repo_root: Path,
    rust_files: Sequence[str] | None = None,
) -> list[SyntaxItem]:
    """用 tree-sitter-rust 解析每个受跟踪的 .rs 文件，返回条目语法信息列表。"""
    if rust_files is None:
        rust_files = list_tracked_rust_files(repo_root)
    items: list[SyntaxItem] = []
    for relative in rust_files:
        source_path = repo_root / relative
        try:
            source = source_path.read_bytes()
        except OSError:
            continue
        tree = _PARSER.parse(source)
        file_is_test = is_test_file(relative)
        _walk_children(tree.root_node, source, relative, items, _Context(), file_is_test)
    return items
