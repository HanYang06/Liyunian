"""Rust 源码关系图谱：基于共享分词器的轻量结构与引用扫描。

本模块不依赖 rust-analyzer，也不展开宏，只用 token 做近似解析：文件与模块树、
条目定义与行范围、use 导入、impl/trait 成员归属，以及条目范围内标识符到全仓库
条目的 reference 边。目标是把仓库规模的关系图画出来并给出可复现的基线，而不是
做完整的名字解析；启发式与已知局限同时写在生成的 HTML 页面里。

扫描范围是当前工作树中由 git 跟踪的 .rs 文件（git ls-files -z -- '*.rs'）。
对外公开函数：
    build_repository_graph(repo_root): 只扫描并返回图字典，不写文件。
    render_graph_html_page(graph): 把图字典渲染成自包含的中文 HTML 页面文本。
    run_graph(repo_root, output_dir): 扫描并写出 output_dir/graph/graph.json 与
        output_dir/graph/index.html，返回汇总字典。
"""

from __future__ import annotations

import html
import json
import os
import posixpath
import subprocess
import tomllib
from collections import defaultdict
from dataclasses import dataclass, field
from pathlib import Path
from typing import Any

from .rust_tokens import Token, tokenize_rust

SCHEMA_VERSION = 1

# 条目关键字集合（union/macro_rules 这类需要额外看上下文的单独判断）。
ITEM_KEYWORDS = frozenset(
    {"fn", "struct", "enum", "trait", "type", "const", "static", "mod", "impl", "use"}
)

# Rust 关键字：引用扫描时作为普通标识符跳过（crate/self/super/Self 由路径解析专门处理）。
RUST_KEYWORDS = frozenset(
    {
        "as",
        "async",
        "await",
        "become",
        "box",
        "break",
        "const",
        "continue",
        "crate",
        "do",
        "dyn",
        "else",
        "enum",
        "extern",
        "false",
        "final",
        "fn",
        "for",
        "if",
        "impl",
        "in",
        "let",
        "loop",
        "macro",
        "match",
        "mod",
        "move",
        "mut",
        "override",
        "priv",
        "pub",
        "raw",
        "ref",
        "return",
        "self",
        "Self",
        "static",
        "struct",
        "super",
        "trait",
        "true",
        "try",
        "type",
        "typeof",
        "unsafe",
        "unsized",
        "use",
        "virtual",
        "where",
        "while",
        "yield",
        "union",
        "gen",
    }
)

# 类型类条目（impl 的 self 类型或 trait 声明的查找目标）。
TYPE_LIKE_KINDS = frozenset({"struct", "enum", "union", "trait"})

# 死代码候选的条目类别（与 dead_code.py 共享同一约定）。
CANDIDATE_KINDS = frozenset(
    {"fn", "struct", "enum", "trait", "type", "const", "static", "union", "macro", "method"}
)

EDGE_KINDS = ("contains", "module", "import", "reference", "impl", "reexport")

# lib 类 target 的 kind（cargo metadata 的写法）。
LIB_TARGET_KINDS = frozenset({"lib", "rlib", "dylib", "cdylib", "staticlib", "proc-macro"})

# target kind 的稳定顺序：生产 lib/bin 先走，共享文件最后才可能成为规范归属。
TARGET_KIND_PRIORITY = {
    "lib": 0,
    "rlib": 0,
    "dylib": 0,
    "cdylib": 0,
    "staticlib": 0,
    "proc-macro": 0,
    "bin": 1,
    "example": 2,
    "bench": 3,
    "test": 4,
    "custom-build": 5,
}

# 非生产 target 的 kind：其中条目会被标成 is_test 并在死代码检查中排除。
TEST_TARGET_KINDS = frozenset({"test", "bench", "example"})

# 常见外置 crate 名；cargo metadata 里的依赖名也会加入，用于阻断跨 crate 误解析。
BUILTIN_EXTERNAL_CRATES = frozenset({"std", "core", "alloc", "proc_macro", "test"})


def _normalize_relative_path(path: str) -> str:
    """把 git 或 os 输出的路径统一成不带 ./ 的 POSIX 风格字符串。"""
    normalized = path.replace("\\", "/")
    while normalized.startswith("./"):
        normalized = normalized[2:]
    return normalized


def _normalize_identifier(name: str) -> str:
    """把 cargo 包名/target 名转成 Rust 标识符风格（连字符换成下划线）。"""
    return name.replace("-", "_")


def _dirname(path: str) -> str:
    """POSIX 目录名；根目录返回空字符串。"""
    parent = posixpath.dirname(path)
    return "" if parent == "." else parent


def _join_posix(*parts: str) -> str:
    """拼接 POSIX 路径并规范化掉多余的 ./ 与 ..。"""
    joined = posixpath.join(*parts)
    normalized = posixpath.normpath(joined)
    return "" if normalized == "." else normalized


def _file_id(path: str) -> str:
    """文件节点的稳定 id。"""
    return "file:" + path


def _string_literal_value(text: str) -> str:
    """从字符串字面量 token 取出内容，支持普通/原始/字节字符串（用于 #[path]）。"""
    body = text
    if body[:1] in ("b", "c"):
        body = body[1:]
    if body.startswith("r"):
        hashes = 0
        remaining = body[1:]
        while remaining.startswith("#"):
            hashes += 1
            remaining = remaining[1:]
        if remaining.startswith('"') and remaining.endswith('"' + "#" * hashes):
            return remaining[1 : len(remaining) - 1 - hashes]
        return body
    if len(body) >= 2 and body[0] == '"' and body[-1] == '"':
        return body[1:-1]
    return body


def _build_bracket_matches(tokens: list[Token]) -> list[int]:
    """一次线性扫描计算 ()/[]/{} 的配对下标；未配对的记 -1。"""
    pairs = {"(": ")", "[": "]", "{": "}"}
    closing = {")": "(", "]": "[", "}": "{"}
    match = [-1] * len(tokens)
    stack: list[tuple[str, int]] = []
    for index, token in enumerate(tokens):
        if token.kind != "punct":
            continue
        text = token.text
        if text in pairs:
            stack.append((text, index))
        elif text in closing:
            expected = closing[text]
            # 容错：丢掉栈顶不匹配的开括号，再找最近一个匹配的开括号。
            while stack and stack[-1][0] != expected:
                stack.pop()
            if stack:
                _, open_index = stack.pop()
                match[open_index] = index
                match[index] = open_index
    return match


def _skip_angle_group(tokens: list[Token], index: int, end: int) -> int | None:
    """跳过从 < 开始的泛型参数组，返回配对的 > 之后的下标；失败返回 None。

    Rust 词法里 >> 会被切成单个 token，因此这里按 >> 扣两层。
    """
    depth = 0
    i = index
    while i < end:
        token = tokens[i]
        if token.kind == "punct":
            text = token.text
            if text == "<":
                depth += 1
            elif text == ">":
                depth -= 1
            elif text == ">>":
                depth -= 2
            elif text == "<<":
                depth += 2
            elif text in (";", "{", "}"):
                return None
            if depth <= 0:
                return i + 1
        i += 1
    return None


def _format_attribute_tokens(tokens: list[Token], start: int, end: int) -> str:
    """把属性方括号内的 token 拼成稳定字符串（如 allow(dead_code)、cfg(test)）。"""
    result = ""
    previous = ""
    for index in range(start, end):
        token = tokens[index]
        text = token.text
        if not result:
            result = text
        elif text in (")", "]", ",", "::", "(", "!", "#"):
            result += text
        elif previous in ("(", "::", "!", "#", "&"):
            result += text
        else:
            result += " " + text
        previous = text
    return result


def _split_top_level(
    tokens: list[Token], match: list[int], start: int, end: int, separator: str
) -> list[tuple[int, int]]:
    """按顶层分隔符把 token 区间切成若干 (start, end) 段，跳过括号组内部。"""
    segments: list[tuple[int, int]] = []
    segment_start = start
    i = start
    while i < end:
        token = tokens[i]
        if token.kind == "punct":
            if token.text in ("(", "[", "{"):
                close = match[i]
                if close < 0 or close >= end:
                    i = end
                    continue
                i = close + 1
                continue
            if token.text == separator:
                segments.append((segment_start, i))
                segment_start = i + 1
        i += 1
    segments.append((segment_start, end))
    return segments


def _cfg_expression_implies_test(
    tokens: list[Token], match: list[int], start: int, end: int
) -> bool:
    """判断 cfg(...) 括号内的表达式是否只在 test 配置下成立。

    test -> 真；all(...) 要求每个分支都为真；any(...) 也要求每个分支都为真才安全；
    not(...) 与其他条件一律按假处理，避免把非测试条目误标成测试代码。
    """
    while start < end and tokens[start].kind == "punct" and tokens[start].text == "(":
        close = match[start]
        if close < 0 or close > end:
            return False
        start += 1
        end = close
    if start >= end or tokens[start].kind != "ident":
        return False
    name = tokens[start].text
    if name == "test":
        return True
    if start + 1 >= end or tokens[start + 1].text != "(":
        return False
    open_index = start + 1
    close = match[open_index]
    if close < 0 or close > end:
        return False
    arguments = _split_top_level(tokens, match, open_index + 1, close, ",")
    arguments = [(a, b) for a, b in arguments if a < b]
    if not arguments:
        return False
    if name in ("all", "any"):
        return all(_cfg_expression_implies_test(tokens, match, a, b) for a, b in arguments)
    return False


@dataclass(slots=True)
class _Attribute:
    """一个已解析的属性：规范化文本、内外属性标志与几个常用判定结果。"""

    text: str
    is_inner: bool
    cfg_implies_test: bool
    is_test_attribute: bool
    path_value: str | None
    allows_dead_code: bool
    start: int
    end: int


def _read_attribute(
    tokens: list[Token], match: list[int], hash_index: int, end: int
) -> tuple[_Attribute, int] | None:
    """从 # 处读取一个 #[...] 或 #![...] 属性，返回属性与结束后的下标。"""
    i = hash_index + 1
    if i >= end:
        return None
    is_inner = False
    if tokens[i].kind == "punct" and tokens[i].text == "!":
        is_inner = True
        i += 1
    if i >= end or tokens[i].text != "[":
        return None
    open_index = i
    close = match[open_index]
    if close < 0 or close >= end:
        return None
    content_start = open_index + 1
    content_end = close
    text = _format_attribute_tokens(tokens, content_start, content_end)

    cfg_implies_test = False
    is_test_attribute = False
    path_value: str | None = None
    allows_dead_code = False
    if content_start < content_end:
        first = tokens[content_start]
        if first.kind == "ident" and first.text == "cfg" and content_end - content_start >= 3:
            if tokens[content_start + 1].text == "(":
                cfg_close = match[content_start + 1]
                if 0 <= cfg_close <= content_end:
                    cfg_implies_test = _cfg_expression_implies_test(
                        tokens, match, content_start + 2, cfg_close
                    )
        # #[test] 或 #[tokio::test] 之类的测试属性：整条属性是路径且以 test 结尾。
        last = tokens[content_end - 1]
        if last.kind == "ident" and last.text == "test":
            only_path = True
            expect_ident = True
            for index in range(content_start, content_end):
                token = tokens[index]
                if expect_ident:
                    if token.kind != "ident":
                        only_path = False
                        break
                elif token.kind != "punct" or token.text != "::":
                    only_path = False
                    break
                expect_ident = not expect_ident
            if only_path and not expect_ident:
                is_test_attribute = True
        if first.kind == "ident" and first.text == "path":
            for index in range(content_start + 1, content_end - 1):
                if tokens[index].text == "=" and tokens[index + 1].kind == "string":
                    path_value = _string_literal_value(tokens[index + 1].text)
                    break
        if first.kind == "ident" and first.text == "allow" and content_start + 1 < content_end:
            if tokens[content_start + 1].text == "(":
                allow_close = match[content_start + 1]
                if 0 <= allow_close <= content_end:
                    for a, b in _split_top_level(
                        tokens, match, content_start + 2, allow_close, ","
                    ):
                        path = [
                            tokens[index].text
                            for index in range(a, b)
                            if tokens[index].kind == "ident"
                        ]
                        if path and path[-1] == "dead_code":
                            allows_dead_code = True
                            break
    return (
        _Attribute(
            text=text,
            is_inner=is_inner,
            cfg_implies_test=cfg_implies_test,
            is_test_attribute=is_test_attribute,
            path_value=path_value,
            allows_dead_code=allows_dead_code,
            start=hash_index,
            end=close + 1,
        ),
        close + 1,
    )


def _parse_visibility(
    tokens: list[Token], match: list[int], index: int, end: int
) -> tuple[str, bool, int]:
    """解析 pub / pub(crate) / pub(in ...) / pub(self) 等可见性，返回 (三档值, 是否有 pub, 下一位置)。"""
    if index >= end or tokens[index].kind != "ident" or tokens[index].text != "pub":
        return "private", False, index
    i = index + 1
    visibility = "pub"
    if i < end and tokens[i].kind == "punct" and tokens[i].text == "(":
        close = match[i]
        if close < 0 or close >= end:
            return "pub", True, i
        inner = [tokens[j].text for j in range(i + 1, close) if tokens[j].kind == "ident"]
        if inner and inner[-1] == "self":
            visibility = "private"
        else:
            visibility = "pub(crate)"
        i = close + 1
    return visibility, True, i


def _looks_like_item_keyword(tokens: list[Token], index: int, end: int) -> str | None:
    """在给定位置识别条目关键字；无法构成条目时返回 None。"""
    if index >= end or tokens[index].kind != "ident":
        return None
    text = tokens[index].text
    next_token = tokens[index + 1] if index + 1 < end else None
    if text in ("fn", "struct", "enum", "trait", "type", "static", "mod"):
        if next_token is not None and next_token.kind == "ident" and next_token.text != "mut":
            return text
        if (
            text == "static"
            and next_token is not None
            and next_token.kind == "ident"
            and next_token.text == "mut"
        ):
            third = tokens[index + 2] if index + 2 < end else None
            if third is not None and third.kind == "ident":
                return text
        return None
    if text == "const":
        if next_token is not None and next_token.kind == "ident":
            return "const"
        return None
    if text == "union":
        if next_token is not None and next_token.kind == "ident":
            after = tokens[index + 2] if index + 2 < end else None
            if after is not None and after.text in ("{", "<", "where"):
                return "union"
        return None
    if text == "impl":
        return "impl"
    if text == "use":
        return "use"
    if text == "macro_rules":
        if index + 3 < end and tokens[index + 1].text == "!" and tokens[index + 2].kind == "ident":
            return "macro_rules"
        return None
    if text == "macro":
        if next_token is not None and next_token.kind == "ident":
            after = tokens[index + 2] if index + 2 < end else None
            if after is not None and after.text in ("{", "("):
                return "macro"
        return None
    return None


def _scan_to_item_keyword(tokens: list[Token], index: int, end: int) -> int | None:
    """跳过条目修饰符（async/unsafe/const/extern 等），返回条目关键字位置。"""
    j = index
    while j < end:
        token = tokens[j]
        if token.kind != "ident":
            break
        text = token.text
        if text in ("default", "auto", "safe", "async", "unsafe"):
            j += 1
            continue
        if text == "const":
            # 后面跳过 async/unsafe/extern 后是 fn 时，const 是修饰符；否则是 const 条目。
            k = j + 1
            while k < end and tokens[k].kind == "ident" and tokens[k].text in ("async", "unsafe"):
                k += 1
            if k < end and tokens[k].kind == "ident" and tokens[k].text == "extern":
                k += 1
                if k < end and tokens[k].kind == "string":
                    k += 1
            if k < end and tokens[k].kind == "ident" and tokens[k].text == "fn":
                j += 1
                continue
            break
        if text == "extern":
            k = j + 1
            if k < end and tokens[k].kind == "string":
                k += 1
            if k < end and tokens[k].kind == "ident" and tokens[k].text in ("fn", "trait", "impl"):
                j = k
                continue
            break
        break
    if j < end and _looks_like_item_keyword(tokens, j, end) is not None:
        return j
    return None


def _find_item_body_or_semi(
    tokens: list[Token], match: list[int], start: int, end: int
) -> tuple[str, int, int, int]:
    """从 start 起跳过括号组，找到条目头部的 { 或 ;。

    返回 (类型, 位置, 开括号下标, 闭括号下标)：类型为 brace/semi/eof。
    对函数、结构体、枚举、trait、impl、mod 都适用；元组结构体的 (...) 被整体跳过。
    """
    i = start
    while i < end:
        token = tokens[i]
        if token.kind == "punct":
            text = token.text
            if text in ("(", "["):
                close = match[i]
                if close < 0 or close >= end:
                    return "eof", end, -1, -1
                i = close + 1
                continue
            if text == "{":
                close = match[i]
                if close < 0 or close >= end:
                    return "eof", end, -1, -1
                return "brace", i, i, close
            if text == ";":
                return "semi", i, -1, -1
        i += 1
    return "eof", end, -1, -1


def _find_top_level_semicolon(tokens: list[Token], match: list[int], start: int, end: int) -> int:
    """从 start 起找到顶层分号，跳过所有括号组；找不到返回 end。"""
    i = start
    while i < end:
        token = tokens[i]
        if token.kind == "punct":
            if token.text in ("(", "[", "{"):
                close = match[i]
                if close < 0 or close >= end:
                    return end
                i = close + 1
                continue
            if token.text == ";":
                return i
        i += 1
    return end


def _skip_macro_definition(
    tokens: list[Token], match: list[int], keyword_index: int, keyword: str, end: int
) -> int:
    """跳过 macro_rules! 或 macro 2.0 定义，返回条目结束后的下标。"""
    name_index = keyword_index + 2 if keyword == "macro_rules" else keyword_index + 1
    i = name_index + 1
    if keyword == "macro" and i < end and tokens[i].text == "(":
        # macro 2.0：先跳过参数组，再找函数体 { ... }。
        close = match[i]
        if close < 0 or close >= end:
            return end
        i = close + 1
    while i < end:
        token = tokens[i]
        if token.kind == "punct" and token.text in ("{", "(", "["):
            close = match[i]
            if close < 0 or close >= end:
                return end
            i = close + 1
            if i < end and tokens[i].text == ";":
                i += 1
            return i
        if token.kind == "punct" and token.text == ";":
            return i + 1
        i += 1
    return end


def _skip_construct(
    tokens: list[Token], match: list[int], keyword_index: int, keyword: str, end: int
) -> int:
    """跳过任意非模块条目声明（用于第一阶段只找 mod 的浅扫描）。"""
    if keyword == "use":
        semicolon = _find_top_level_semicolon(tokens, match, keyword_index + 1, end)
        return min(semicolon + 1, end)
    if keyword in ("macro_rules", "macro"):
        return _skip_macro_definition(tokens, match, keyword_index, keyword, end)
    kind, position, _, close_index = _find_item_body_or_semi(tokens, match, keyword_index + 1, end)
    if kind == "brace":
        return close_index + 1
    if kind == "semi":
        return position + 1
    return end


@dataclass(slots=True)
class _ShallowModDecl:
    """浅扫描得到的一个 mod 声明；inline 时带内部作用域的声明列表。"""

    name: str
    visibility: str
    attributes: list[_Attribute]
    is_inline: bool
    child_scope: "_ShallowScope | None"


@dataclass(slots=True)
class _ShallowScope:
    """一个模块作用域的浅扫描结果。"""

    declarations: list[_ShallowModDecl]
    inner_cfg_test: bool


def _shallow_scan_scope(
    tokens: list[Token], match: list[int], start: int, end: int
) -> _ShallowScope:
    """只识别模块作用域里的 mod 声明（递归进入 inline mod），其余条目整块跳过。"""
    scope = _ShallowScope(declarations=[], inner_cfg_test=False)
    i = start
    while i < end:
        attributes: list[_Attribute] = []
        while i < end and tokens[i].kind == "punct" and tokens[i].text == "#":
            read = _read_attribute(tokens, match, i, end)
            if read is None:
                break
            attribute, next_index = read
            if attribute.is_inner and attribute.cfg_implies_test:
                scope.inner_cfg_test = True
            attributes.append(attribute)
            i = next_index
        if i >= end:
            break
        visibility, _, after_visibility = _parse_visibility(tokens, match, i, end)
        keyword_index = _scan_to_item_keyword(tokens, after_visibility, end)
        if keyword_index is None:
            if tokens[i].kind == "punct" and tokens[i].text in ("(", "[", "{"):
                close = match[i]
                i = close + 1 if close >= 0 else i + 1
            else:
                i += 1
            continue
        keyword = _looks_like_item_keyword(tokens, keyword_index, end)
        if keyword == "mod":
            name_token = tokens[keyword_index + 1]
            declaration_index = keyword_index + 2
            if declaration_index < end and tokens[declaration_index].text == "{":
                close = match[declaration_index]
                if close < 0 or close >= end:
                    i = end
                    continue
                child_scope = _shallow_scan_scope(tokens, match, declaration_index + 1, close)
                scope.declarations.append(
                    _ShallowModDecl(
                        name=name_token.text,
                        visibility=visibility,
                        attributes=attributes,
                        is_inline=True,
                        child_scope=child_scope,
                    )
                )
                i = close + 1
                continue
            scope.declarations.append(
                _ShallowModDecl(
                    name=name_token.text,
                    visibility=visibility,
                    attributes=attributes,
                    is_inline=False,
                    child_scope=None,
                )
            )
            i = (
                declaration_index + 1
                if declaration_index < end and tokens[declaration_index].text == ";"
                else keyword_index + 2
            )
            continue
        if keyword is not None:
            i = _skip_construct(tokens, match, keyword_index, keyword, end)
            continue
        # 不是条目：跳过括号组或单个 token，避免把函数体里的 mod 当模块声明。
        if tokens[i].kind == "punct" and tokens[i].text in ("(", "[", "{"):
            close = match[i]
            i = close + 1 if close >= 0 else i + 1
        else:
            i += 1
    return scope


def _is_visible_from(item: "_ParsedItem", source_module_path: str, source_crate_root: str) -> bool:
    """按 Rust 的三档可见性近似判断条目能否被 source 所在模块引用。"""
    if item.visibility == "pub":
        return True
    if item.visibility == "pub(crate)":
        return item.crate_root == source_crate_root
    # 私有条目对定义它的模块及其后代模块可见。
    if source_module_path == item.module:
        return True
    return source_module_path.startswith(item.module + "::")


def _module_is_visible_from(
    child_path: str,
    parent_path: str,
    visibility: str,
    source_module_path: str,
    source_crate_root: str,
    module_crate_root: dict[str, str],
) -> bool:
    """判断模块声明对 source 是否可见（私有模块仅对声明处模块及其后代可见）。"""
    if visibility == "pub":
        return True
    if visibility == "pub(crate)":
        return module_crate_root.get(child_path) == source_crate_root
    return source_module_path == parent_path or source_module_path.startswith(parent_path + "::")


@dataclass(slots=True, eq=False)
class _ParsedItem:
    """一个扫描到的条目；eq=False 让对象可以按身份当作字典键。"""

    name: str
    kind: str
    file: str
    line: int
    end_line: int
    visibility: str
    attributes: list[_Attribute]
    crate: str
    crate_root: str
    module: str
    start_token: int
    end_token: int
    name_token: int
    parent_item: "_ParsedItem | None"
    parent_module_path: str | None
    is_module_level: bool
    is_test: bool
    is_trait_impl_member: bool
    impl_parent_name: str | None
    impl_trait_name: str | None
    self_path_override: str | None
    scope_path: str
    scan_ranges: list[tuple[int, int]]
    skip_ranges: list[tuple[int, int]]
    local_names: set[str]
    extra_skip_tokens: set[int] = field(default_factory=set)
    id: str = ""
    qualified_name: str = ""
    parent: str | None = None
    trait_name: str | None = None
    is_trait_impl_method: bool = False
    occurrence_groups: list["_OccurrenceGroup"] = field(default_factory=list)


@dataclass(slots=True)
class _Occurrence:
    """引用扫描得到的一次标识符出现：路径或多点方法调用。"""

    kind: str  # "path" 或 "method"
    segments: tuple[str, ...] = ()
    absolute: bool = False
    is_macro: bool = False
    receiver_is_self: bool = False
    qualified_after_angle: bool = False


@dataclass(slots=True)
class _OccurrenceGroup:
    """一组同源出现位置的解析上下文（普通条目，或 impl 头部的额外扫描）。"""

    source_item: _ParsedItem
    module_path: str
    crate_root: str
    file: str
    local_aliases_key: _ParsedItem | None
    allow_scope_chain: bool
    occurrences: list[_Occurrence]


@dataclass(slots=True)
class _UseSpec:
    """一条 use 树展开后的导入目标。"""

    segments: list[str]
    alias: str | None
    is_glob: bool
    is_public: bool
    is_module_scope: bool
    file: str
    module_path: str
    crate_root: str
    scope_owner: _ParsedItem | None
    start: int
    end: int


@dataclass(slots=True)
class _ModuleMeta:
    """模块路径对应的文件、crate 根与 target 标识。"""

    file: str
    crate_root: str
    target_ident: str
    crate: str


@dataclass(slots=True, eq=False)
class _TargetInfo:
    """一个 cargo target（或由 Cargo.toml 推断出的 target）。"""

    root_rel: str
    crate: str
    target_ident: str
    module_root: str
    kinds: tuple[str, ...]
    package_dir: str
    priority: int
    is_lib: bool


@dataclass(slots=True, eq=False)
class _ImplInfo:
    """一个 impl 块的解析记录，用于 finalize 阶段解析父类型与 trait。"""

    module_path: str
    crate_root: str
    file: str
    self_type_segments: list[str]
    trait_segments: list[str]
    trait_name: str | None
    is_trait_impl: bool
    generic_names: set[str]
    members: list[_ParsedItem]
    header_range: tuple[int, int] | None = None
    header_occurrences: list[_Occurrence] = field(default_factory=list)
    parent_item: _ParsedItem | None = None
    trait_item: _ParsedItem | None = None


@dataclass(slots=True)
class _NameContext:
    """一次路径或名称解析的上下文。"""

    module_path: str
    crate_root: str
    file: str
    aliases: dict[str, tuple[str, Any]]
    globs: list[str]
    self_target_ident: str
    scope_item: _ParsedItem | None
    self_parent_item: _ParsedItem | None


def _find_parameter_list_open(tokens: list[Token], match: list[int], start: int, end: int) -> int:
    """在函数签名的 start 之后找到参数列表的 (；跳过泛型参数组。"""
    i = start
    while i < end:
        token = tokens[i]
        if token.kind == "punct":
            if token.text == "<":
                after = _skip_angle_group(tokens, i, end)
                i = after if after is not None else i + 1
                continue
            if token.text == "(":
                return i
            if token.text in (";", "{"):
                return -1
        i += 1
    return -1


def _collect_generic_parameter_names(
    tokens: list[Token], match: list[int], open_index: int, end: int
) -> set[str]:
    """收集泛型参数列表 <T, const N: usize, 'a> 中的类型/常量参数名（生命周期忽略）。"""
    names: set[str] = set()
    if open_index >= end or tokens[open_index].text != "<":
        return names
    close = _skip_angle_group(tokens, open_index, end)
    if close is None:
        return names
    for start, finish in _split_top_level(tokens, match, open_index + 1, close - 1, ","):
        j = start
        if j < finish and tokens[j].kind == "punct" and tokens[j].text == "#":
            bracket = match[j + 1] if j + 1 < finish and tokens[j + 1].text == "[" else -1
            j = bracket + 1 if bracket >= 0 else j
        if j < finish and tokens[j].kind == "ident" and tokens[j].text == "const":
            j += 1
        if j < finish and tokens[j].kind == "ident" and tokens[j].text not in RUST_KEYWORDS:
            names.add(tokens[j].text)
    return names


def _collect_pattern_names(tokens: list[Token], start: int, end: int) -> set[str]:
    """从模式 token 区间收集绑定标识符，跳过路径/结构体/构造器名。"""
    names: set[str] = set()
    for i in range(start, end):
        token = tokens[i]
        if token.kind != "ident":
            continue
        text = token.text
        if text in RUST_KEYWORDS or text == "mut":
            continue
        prev_text = tokens[i - 1].text if i - 1 >= start else ""
        next_text = tokens[i + 1].text if i + 1 < end else ""
        if prev_text in ("::", ":") or next_text in ("::", "(", "{", ":", "!"):
            continue
        names.add(text)
    return names


def _collect_parameter_bindings(
    tokens: list[Token], match: list[int], start: int, end: int
) -> set[str]:
    """收集函数参数括号内的绑定名（跳过 self 与类型标注）。"""
    names: set[str] = set()
    for segment_start, segment_end in _split_top_level(tokens, match, start, end, ","):
        colon = -1
        i = segment_start
        while i < segment_end:
            token = tokens[i]
            if token.kind == "punct" and token.text in ("(", "[", "{"):
                close = match[i]
                i = close + 1 if close >= 0 else i + 1
                continue
            if token.kind == "punct" and token.text == ":":
                if i + 1 < segment_end and tokens[i + 1].text == ":":
                    i += 2
                    continue
                colon = i
                break
            i += 1
        pattern_end = colon if colon >= 0 else segment_end
        names.update(_collect_pattern_names(tokens, segment_start, pattern_end))
    names.discard("self")
    return names


def _collect_body_bindings(tokens: list[Token], start: int, end: int) -> set[str]:
    """收集函数体内 let / for / if-let 等模式引入的局部变量名。"""
    names: set[str] = set()
    i = start
    while i < end:
        token = tokens[i]
        if token.kind == "ident" and token.text == "let":
            j = i + 1
            depth = 0
            while j < end:
                t = tokens[j]
                if t.kind == "punct" and t.text in ("(", "[", "{"):
                    depth += 1
                elif t.kind == "punct" and t.text in (")", "]", "}"):
                    if depth == 0:
                        break
                    depth -= 1
                elif depth == 0 and t.kind == "punct" and t.text in ("=", ":", ";"):
                    break
                j += 1
            names.update(_collect_pattern_names(tokens, i + 1, j))
            i = j
            continue
        if token.kind == "ident" and token.text == "for":
            # 只处理 for <pattern> in <expr> 的循环；for<'a> 之类的高阶约束没有 in。
            j = i + 1
            depth = 0
            found_in = -1
            while j < end and j < i + 80:
                t = tokens[j]
                if t.kind == "punct" and t.text in ("(", "[", "{"):
                    depth += 1
                elif t.kind == "punct" and t.text in (")", "]", "}"):
                    if depth == 0:
                        break
                    depth -= 1
                elif depth == 0 and t.kind == "ident" and t.text == "in":
                    found_in = j
                    break
                elif depth == 0 and t.kind == "punct" and t.text in (";", "="):
                    break
                j += 1
            if found_in >= 0:
                names.update(_collect_pattern_names(tokens, i + 1, found_in))
                i = found_in + 1
                continue
        i += 1
    return names


def _extract_type_path(tokens: list[Token], generic_names: set[str]) -> list[str]:
    """从 impl 的 self 类型或 trait 头部 token 提取得路径段（跳过引用/生命周期/泛型参数）。"""
    i = 0
    while i < len(tokens):
        token = tokens[i]
        if token.kind == "punct" and token.text in ("&", "*", "(", "["):
            i += 1
            continue
        if token.kind == "lifetime":
            i += 1
            continue
        if token.kind == "ident" and token.text in ("mut", "dyn", "impl"):
            i += 1
            continue
        break
    segments: list[str] = []
    while i < len(tokens):
        token = tokens[i]
        if token.kind == "ident" and token.text not in RUST_KEYWORDS:
            segments.append(token.text)
            i += 1
            if i < len(tokens) and tokens[i].kind == "punct" and tokens[i].text == "<":
                after = _skip_angle_group(tokens, i, len(tokens))
                i = after if after is not None else len(tokens)
            if i < len(tokens) and tokens[i].kind == "punct" and tokens[i].text == "::":
                i += 1
                continue
            break
        break
    if not segments:
        return []
    if segments[0] in generic_names or segments[-1] in generic_names:
        return []
    return segments


def _collect_enum_variant_name_tokens(
    tokens: list[Token], match: list[int], start: int, end: int
) -> set[int]:
    """收集枚举体顶层的变体名 token 下标，引用扫描时跳过这些名字。"""
    skip: set[int] = set()
    i = start
    previous_top_text = "{"
    while i < end:
        token = tokens[i]
        if token.kind == "punct":
            if token.text in ("(", "[", "{"):
                close = match[i]
                if close < 0 or close >= end:
                    break
                i = close + 1
                continue
            if token.text == ",":
                previous_top_text = ","
            i += 1
            continue
        if token.kind == "ident":
            if previous_top_text in ("{", ",") and token.text not in RUST_KEYWORDS:
                skip.add(i)
            previous_top_text = "ident"
        i += 1
    return skip


def _parse_path_at(
    tokens: list[Token],
    match: list[int],
    index: int,
    end: int,
    skip_tokens: set[int],
) -> tuple[list[str], list[int], int, bool]:
    """从 index 处的标识符开始解析一条路径（a::b::<T>::c），返回段、段下标、结束下标、是否宏调用。"""
    segments = [tokens[index].text]
    segment_indexes = [index]
    i = index + 1
    while i < end:
        token = tokens[i]
        if token.kind != "punct" or token.text != "::":
            break
        k = i + 1
        if k < end and tokens[k].kind == "punct" and tokens[k].text == "<":
            after = _skip_angle_group(tokens, k, end)
            if after is None:
                break
            # 跳过 turbofish 后必须还有 :: 段或结束
            if after + 1 < end and tokens[after].text == "::" and tokens[after + 1].kind == "ident":
                segments.append(tokens[after + 1].text)
                segment_indexes.append(after + 1)
                i = after + 2
                continue
            break
        if k < end and tokens[k].kind == "ident" and k not in skip_tokens:
            segments.append(tokens[k].text)
            segment_indexes.append(k)
            i = k + 1
            continue
        break
    path_end = segment_indexes[-1] + 1
    is_macro = path_end < end and tokens[path_end].text == "!"
    return segments, segment_indexes, path_end, is_macro


class _FileParser:
    """单个 .rs 文件的完整结构解析器（第二阶段）。"""

    def __init__(
        self,
        builder: "_RepositoryGraphBuilder",
        file_path: str,
        tokens: list[Token],
        match: list[int],
        module_path: str,
        crate_name: str,
        crate_root: str,
        target_ident: str,
        test_context: bool,
    ) -> None:
        self.builder = builder
        self.file = file_path
        self.tokens = tokens
        self.match = match
        self.module_path = module_path
        self.crate = crate_name
        self.crate_root = crate_root
        self.target_ident = target_ident
        self.test_context = test_context
        self.items: list[_ParsedItem] = []
        self.module_uses: dict[str, list[_UseSpec]] = defaultdict(list)
        self.item_local_uses: dict[_ParsedItem, list[_UseSpec]] = defaultdict(list)
        self.impl_infos: list[_ImplInfo] = []

    def _read_attrs(
        self, index: int, end: int, owner: _ParsedItem | None
    ) -> tuple[list[_Attribute], int, bool]:
        """读取连续属性，记录为 owner 的跳过区间；返回 (属性列表, 新下标, 是否出现仅测试的 cfg)。"""
        attributes: list[_Attribute] = []
        inner_cfg_test = False
        i = index
        while i < end and self.tokens[i].kind == "punct" and self.tokens[i].text == "#":
            read = _read_attribute(self.tokens, self.match, i, end)
            if read is None:
                break
            attribute, next_index = read
            attributes.append(attribute)
            if attribute.is_inner and attribute.cfg_implies_test:
                inner_cfg_test = True
            if owner is not None:
                owner.skip_ranges.append((i, next_index))
            i = next_index
        return attributes, i, inner_cfg_test

    def _make_item(
        self,
        *,
        name: str,
        kind: str,
        start_token: int,
        end_token: int,
        name_token: int,
        visibility: str,
        attributes: list[_Attribute],
        parent_item: _ParsedItem | None,
        parent_module_path: str | None,
        is_module_level: bool,
        scope_kind: str,
        test_context: bool,
        impl_parent_name: str | None,
        impl_trait_name: str | None,
        is_trait_impl_member: bool,
        self_path_override: str | None,
        scope_path: str,
        scan_ranges: list[tuple[int, int]],
    ) -> _ParsedItem:
        """构造条目对象并放入当前文件的条目列表。"""
        test_attribute = any(attribute.is_test_attribute for attribute in attributes)
        cfg_test = any(attribute.cfg_implies_test for attribute in attributes)
        item = _ParsedItem(
            name=name,
            kind=kind,
            file=self.file,
            line=self.tokens[start_token].line,
            end_line=self.tokens[end_token - 1].line
            if end_token > start_token
            else self.tokens[start_token].line,
            visibility=visibility,
            attributes=attributes,
            crate=self.crate,
            crate_root=self.crate_root,
            module=self.module_path,
            start_token=start_token,
            end_token=end_token,
            name_token=name_token,
            parent_item=parent_item,
            parent_module_path=parent_module_path,
            is_module_level=is_module_level,
            is_test=test_context or test_attribute or cfg_test,
            is_trait_impl_member=is_trait_impl_member,
            impl_parent_name=impl_parent_name,
            impl_trait_name=impl_trait_name,
            self_path_override=self_path_override,
            scope_path=scope_path,
            scan_ranges=scan_ranges,
            skip_ranges=[],
            local_names=set(),
        )
        if parent_item is not None and scope_kind in ("block", "module"):
            parent_item.skip_ranges.append((start_token, end_token))
        self.items.append(item)
        return item

    def _scope_binding(
        self, defaults: dict[str, Any], module_path: str, name: str
    ) -> tuple[_ParsedItem | None, str | None, str | None, str | None, str]:
        """按当前作用域默认值给出新条目的 (父条目, 待定父模块, impl 父类型名, impl trait 名, 临时路径)。"""
        parent_item = defaults["parent_item"]
        impl_parent_name = defaults["impl_parent_name"]
        if parent_item is not None:
            scope_path = parent_item.scope_path + "::" + name
        elif impl_parent_name:
            scope_path = module_path + "::" + impl_parent_name + "::" + name
        else:
            scope_path = module_path + "::" + name
        return (
            parent_item,
            defaults["parent_module_path"],
            impl_parent_name,
            defaults["impl_trait_name"],
            scope_path,
        )

    def _item_visibility(
        self, parsed_visibility: str, has_pub: bool, defaults: dict[str, Any]
    ) -> str:
        """计算条目三档可见性：trait/impl 成员可被默认提升为 pub。"""
        if has_pub:
            return parsed_visibility
        return defaults["default_visibility"] or "private"

    # ---- 作用域解析 -------------------------------------------------------

    def parse(self) -> None:
        """解析整个文件（模块作用域从 0 到 token 数）。"""
        self._parse_scope(
            0,
            len(self.tokens),
            scope_kind="module",
            module_path=self.module_path,
            parent_item=None,
            test_context=self.test_context,
            impl_info=None,
            trait_item=None,
        )

    def _parse_scope(
        self,
        start: int,
        end: int,
        *,
        scope_kind: str,
        module_path: str,
        parent_item: _ParsedItem | None,
        test_context: bool,
        impl_info: _ImplInfo | None,
        trait_item: _ParsedItem | None,
    ) -> None:
        """解析一个作用域（模块体、impl/trait 体或函数体）内的条目与 use。"""
        tokens = self.tokens
        match = self.match
        if scope_kind == "impl" and impl_info is not None:
            defaults: dict[str, Any] = {
                "parent_item": None,
                "parent_module_path": None,
                "impl_parent_name": impl_info.self_type_segments[-1]
                if impl_info.self_type_segments
                else None,
                "impl_trait_name": impl_info.trait_name,
                "is_trait_impl_member": impl_info.is_trait_impl,
                "default_visibility": "pub" if impl_info.is_trait_impl else None,
                "inherited_locals": set(impl_info.generic_names),
            }
        elif scope_kind == "trait" and trait_item is not None:
            defaults = {
                "parent_item": trait_item,
                "parent_module_path": None,
                "impl_parent_name": None,
                "impl_trait_name": None,
                "is_trait_impl_member": False,
                "default_visibility": "pub",
                "inherited_locals": set(),
            }
        elif scope_kind == "block" and parent_item is not None:
            defaults = {
                "parent_item": parent_item,
                "parent_module_path": None,
                "impl_parent_name": None,
                "impl_trait_name": None,
                "is_trait_impl_member": False,
                "default_visibility": None,
                "inherited_locals": set(),
            }
        else:
            defaults = {
                "parent_item": parent_item,
                "parent_module_path": None if parent_item is not None else module_path,
                "impl_parent_name": None,
                "impl_trait_name": None,
                "is_trait_impl_member": False,
                "default_visibility": None,
                "inherited_locals": set(),
            }
        owner_for_attrs = (
            parent_item
            if scope_kind in ("block", "trait")
            else (parent_item if scope_kind == "module" else None)
        )
        effective_test = test_context
        i = start
        while i < end:
            attributes, i, inner_cfg_test = self._read_attrs(i, end, owner_for_attrs)
            if scope_kind == "module" and inner_cfg_test:
                effective_test = True
            if i >= end:
                break
            visibility_start = i
            visibility, has_pub, after_visibility = _parse_visibility(tokens, match, i, end)
            keyword_index = _scan_to_item_keyword(tokens, after_visibility, end)
            if keyword_index is None:
                token = tokens[i]
                if token.kind == "punct" and token.text in ("(", "[", "{"):
                    close = match[i]
                    i = close + 1 if close >= 0 else i + 1
                else:
                    i += 1
                continue
            keyword = _looks_like_item_keyword(tokens, keyword_index, end)
            if keyword is None:
                i += 1
                continue
            outer_attributes = [attribute for attribute in attributes if not attribute.is_inner]
            item_test = effective_test or any(
                attribute.cfg_implies_test or attribute.is_test_attribute
                for attribute in outer_attributes
            )
            if keyword == "use":
                i = self._parse_use(
                    keyword_index,
                    end,
                    visibility_start,
                    scope_kind,
                    module_path,
                    parent_item,
                    visibility,
                )
                continue
            if keyword == "impl":
                i = self._parse_impl(keyword_index, end, module_path, item_test)
                continue
            if keyword == "mod":
                i = self._parse_mod(
                    keyword_index,
                    end,
                    visibility_start,
                    visibility,
                    has_pub,
                    outer_attributes,
                    scope_kind,
                    module_path,
                    defaults,
                    item_test,
                )
                continue
            if keyword == "fn":
                i = self._parse_function(
                    keyword_index,
                    end,
                    visibility_start,
                    visibility,
                    has_pub,
                    outer_attributes,
                    scope_kind,
                    module_path,
                    defaults,
                    item_test,
                    impl_info,
                )
                continue
            if keyword in ("struct", "enum", "union", "type", "const", "static"):
                i = self._parse_simple_item(
                    keyword,
                    keyword_index,
                    end,
                    visibility_start,
                    visibility,
                    has_pub,
                    outer_attributes,
                    scope_kind,
                    module_path,
                    defaults,
                    item_test,
                )
                continue
            if keyword == "trait":
                i = self._parse_trait(
                    keyword_index,
                    end,
                    visibility_start,
                    visibility,
                    has_pub,
                    outer_attributes,
                    scope_kind,
                    module_path,
                    defaults,
                    item_test,
                )
                continue
            if keyword in ("macro_rules", "macro"):
                i = self._parse_macro(
                    keyword,
                    keyword_index,
                    end,
                    visibility_start,
                    visibility,
                    has_pub,
                    outer_attributes,
                    scope_kind,
                    module_path,
                    defaults,
                    item_test,
                )
                continue
            i = keyword_index + 1

    # ---- use / impl / mod -------------------------------------------------

    def _parse_use(
        self,
        keyword_index: int,
        end: int,
        start_token: int,
        scope_kind: str,
        module_path: str,
        parent_item: _ParsedItem | None,
        visibility: str,
    ) -> int:
        """解析 use 声明，展开 use 树为若干 _UseSpec，并记录跳过区间。"""
        semicolon = _find_top_level_semicolon(self.tokens, self.match, keyword_index + 1, end)
        item_end = min(semicolon + 1, end)
        is_public = visibility != "private"
        is_module_scope = scope_kind == "module"
        owner = parent_item if scope_kind == "block" else None
        if scope_kind == "block" and owner is not None:
            owner.skip_ranges.append((start_token, item_end))
        specs: list[_UseSpec] = []
        self._parse_use_tree(keyword_index + 1, semicolon, [], specs)
        for spec in specs:
            spec.is_public = is_public and is_module_scope
            spec.is_module_scope = is_module_scope
            spec.file = self.file
            spec.module_path = module_path
            spec.crate_root = self.crate_root
            spec.scope_owner = owner
            spec.start = start_token
            spec.end = item_end
        if is_module_scope:
            self.module_uses[module_path].extend(specs)
        elif owner is not None:
            self.item_local_uses[owner].extend(specs)
        return item_end

    def _parse_use_tree(
        self, index: int, end: int, prefix: list[str], specs: list[_UseSpec]
    ) -> int:
        """递归解析 use 树，把每条目标路径（含 self/*/as 别名）加入 specs。"""
        tokens = self.tokens
        match = self.match
        i = index
        while i < end and tokens[i].kind == "punct" and tokens[i].text == "::":
            i += 1
        if i >= end:
            return end
        if tokens[i].kind == "punct" and tokens[i].text == "{":
            close = match[i]
            if close < 0 or close > end:
                return end
            j = i + 1
            while j < close:
                if tokens[j].kind == "punct" and tokens[j].text == ",":
                    j += 1
                    continue
                next_j = self._parse_use_tree(j, close, list(prefix), specs)
                if next_j <= j:
                    next_j = j + 1
                j = next_j
            return close + 1
        if tokens[i].kind == "punct" and tokens[i].text == "*":
            specs.append(_UseSpec(list(prefix), None, True, False, False, "", "", "", None, 0, 0))
            return i + 1
        segments = list(prefix)
        while i < end:
            token = tokens[i]
            if token.kind == "punct" and token.text == "{":
                close = match[i]
                if close < 0 or close > end:
                    return end
                j = i + 1
                while j < close:
                    if tokens[j].kind == "punct" and tokens[j].text == ",":
                        j += 1
                        continue
                    next_j = self._parse_use_tree(j, close, list(segments), specs)
                    if next_j <= j:
                        next_j = j + 1
                    j = next_j
                return close + 1
            if token.kind == "punct" and token.text == "*":
                specs.append(
                    _UseSpec(list(segments), None, True, False, False, "", "", "", None, 0, 0)
                )
                return i + 1
            if token.kind == "punct" and token.text == "::":
                i += 1
                continue
            if token.kind != "ident":
                return i + 1
            text = token.text
            if text == "self":
                alias: str | None = None
                j = i + 1
                if j + 1 < end and tokens[j].text == "as" and tokens[j + 1].kind == "ident":
                    alias = tokens[j + 1].text
                    j += 2
                specs.append(
                    _UseSpec(list(segments), alias, False, False, False, "", "", "", None, 0, 0)
                )
                return j
            segments.append(text)
            i += 1
            if i + 1 < end and tokens[i].kind == "ident" and tokens[i].text == "as":
                alias = tokens[i + 1].text if tokens[i + 1].kind == "ident" else None
                specs.append(
                    _UseSpec(list(segments), alias, False, False, False, "", "", "", None, 0, 0)
                )
                return i + 2
            if i < end and tokens[i].kind == "punct" and tokens[i].text == "::":
                continue
            specs.append(
                _UseSpec(list(segments), None, False, False, False, "", "", "", None, 0, 0)
            )
            return i
        return i

    def _parse_impl(
        self, keyword_index: int, end: int, module_path: str, test_context: bool
    ) -> int:
        """解析 impl 块：识别 self 类型与 trait，记录头部扫描任务并解析成员。"""
        tokens = self.tokens
        match = self.match
        _, _, body_open, body_close = _find_item_body_or_semi(tokens, match, keyword_index + 1, end)
        if body_open < 0 or body_close < 0:
            return end
        header_end = body_open
        i = keyword_index + 1
        generic_names: set[str] = set()
        if i < header_end and tokens[i].kind == "punct" and tokens[i].text == "<":
            after = _skip_angle_group(tokens, i, header_end)
            if after is not None:
                generic_names = _collect_generic_parameter_names(tokens, match, i, after)
                i = after
        where_index = header_end
        for_index = -1
        j = i
        while j < header_end:
            token = tokens[j]
            if token.kind == "punct" and token.text == "<":
                after = _skip_angle_group(tokens, j, header_end)
                if after is not None:
                    j = after
                    continue
            if token.kind == "punct" and token.text in ("(", "["):
                close = match[j]
                j = close + 1 if close >= 0 else j + 1
                continue
            if token.kind == "ident" and token.text == "where":
                where_index = j
                break
            if token.kind == "ident" and token.text == "for" and for_index < 0:
                for_index = j
            j += 1
        if 0 <= for_index < where_index:
            trait_tokens = tokens[i:for_index]
            self_tokens = tokens[for_index + 1 : where_index]
            is_trait_impl = True
        else:
            trait_tokens = []
            self_tokens = tokens[i:where_index]
            is_trait_impl = False
        trait_segments = _extract_type_path(trait_tokens, generic_names)
        self_segments = _extract_type_path(self_tokens, generic_names)
        impl_info = _ImplInfo(
            module_path=module_path,
            crate_root=self.crate_root,
            file=self.file,
            self_type_segments=self_segments,
            trait_segments=trait_segments,
            trait_name=trait_segments[-1] if trait_segments else None,
            is_trait_impl=is_trait_impl,
            generic_names=generic_names,
            members=[],
            header_range=(keyword_index, body_open),
        )
        self.impl_infos.append(impl_info)
        self._parse_scope(
            body_open + 1,
            body_close,
            scope_kind="impl",
            module_path=module_path,
            parent_item=None,
            test_context=test_context,
            impl_info=impl_info,
            trait_item=None,
        )
        return body_close + 1

    def _parse_mod(
        self,
        keyword_index: int,
        end: int,
        start_token: int,
        visibility: str,
        has_pub: bool,
        attributes: list[_Attribute],
        scope_kind: str,
        module_path: str,
        defaults: dict[str, Any],
        test_context: bool,
    ) -> int:
        """解析 mod 声明：创建 mod 条目；inline 体递归解析，外部文件交由模块树阶段关联。"""
        tokens = self.tokens
        match = self.match
        name_token_index = keyword_index + 1
        name = tokens[name_token_index].text
        declaration_index = keyword_index + 2
        if scope_kind == "block":
            parent_prefix = (
                defaults["parent_item"].scope_path
                if defaults["parent_item"] is not None
                else module_path
            )
            new_module_path = parent_prefix + "::" + name
            parent_item = defaults["parent_item"]
            parent_module_path = None
        else:
            new_module_path = module_path + "::" + name
            parent_item = defaults["parent_item"]
            parent_module_path = defaults["parent_module_path"]
        item_visibility = self._item_visibility(visibility, has_pub, defaults)
        item_test = test_context
        if declaration_index < end and tokens[declaration_index].text == "{":
            close = match[declaration_index]
            if close < 0 or close >= end:
                return end
            item = self._make_item(
                name=name,
                kind="mod",
                start_token=start_token,
                end_token=close + 1,
                name_token=name_token_index,
                visibility=item_visibility,
                attributes=attributes,
                parent_item=parent_item,
                parent_module_path=parent_module_path,
                is_module_level=scope_kind == "module",
                scope_kind=scope_kind,
                test_context=item_test,
                impl_parent_name=None,
                impl_trait_name=None,
                is_trait_impl_member=False,
                self_path_override=new_module_path,
                scope_path=new_module_path,
                scan_ranges=[],
            )
            self.builder.register_inline_module(
                new_module_path=new_module_path,
                parent_module_path=module_path if scope_kind == "module" else parent_prefix,
                name=name,
                file=self.file,
                crate_root=self.crate_root,
                target_ident=self.target_ident,
                crate=self.crate,
                test_context=item_test,
                visibility=visibility,
                mod_item=item,
            )
            self._parse_scope(
                declaration_index + 1,
                close,
                scope_kind="module",
                module_path=new_module_path,
                parent_item=item,
                test_context=item_test,
                impl_info=None,
                trait_item=None,
            )
            return close + 1
        item = self._make_item(
            name=name,
            kind="mod",
            start_token=start_token,
            end_token=min(declaration_index + 1, end),
            name_token=name_token_index,
            visibility=item_visibility,
            attributes=attributes,
            parent_item=parent_item,
            parent_module_path=parent_module_path,
            is_module_level=scope_kind == "module",
            scope_kind=scope_kind,
            test_context=item_test,
            impl_parent_name=None,
            impl_trait_name=None,
            is_trait_impl_member=False,
            self_path_override=new_module_path,
            scope_path=new_module_path,
            scan_ranges=[],
        )
        self.builder.register_external_module_item(
            module_path=new_module_path,
            name=name,
            parent_module_path=module_path if scope_kind == "module" else parent_prefix,
            mod_item=item,
            visibility=visibility,
        )
        return min(declaration_index + 1, end)

    # ---- 函数 / 简单条目 / trait / macro -----------------------------------

    def _parse_function(
        self,
        keyword_index: int,
        end: int,
        start_token: int,
        visibility: str,
        has_pub: bool,
        attributes: list[_Attribute],
        scope_kind: str,
        module_path: str,
        defaults: dict[str, Any],
        test_context: bool,
        impl_info: _ImplInfo | None,
    ) -> int:
        """解析函数/方法/关联函数：记录行范围、参数与局部绑定，并递归解析函数体内的条目。"""
        tokens = self.tokens
        match = self.match
        name_token_index = keyword_index + 1
        if name_token_index >= end or tokens[name_token_index].kind != "ident":
            return keyword_index + 1
        name = tokens[name_token_index].text
        kind = "method" if scope_kind in ("impl", "trait") else "fn"
        kind_marker, marker_index, body_open, body_close = _find_item_body_or_semi(
            tokens, match, name_token_index + 1, end
        )
        if kind_marker == "brace":
            item_end = body_close + 1
        elif kind_marker == "semi":
            item_end = marker_index + 1
            body_open = -1
            body_close = -1
        else:
            item_end = end
            body_open = -1
            body_close = -1
        parent_item, parent_module_path, impl_parent_name, impl_trait_name, scope_path = (
            self._scope_binding(defaults, module_path, name)
        )
        item = self._make_item(
            name=name,
            kind=kind,
            start_token=start_token,
            end_token=item_end,
            name_token=name_token_index,
            visibility=self._item_visibility(visibility, has_pub, defaults),
            attributes=attributes,
            parent_item=parent_item,
            parent_module_path=parent_module_path,
            is_module_level=scope_kind == "module",
            scope_kind=scope_kind,
            test_context=test_context,
            impl_parent_name=impl_parent_name,
            impl_trait_name=impl_trait_name,
            is_trait_impl_member=bool(defaults["is_trait_impl_member"]) and scope_kind == "impl",
            self_path_override=None,
            scope_path=scope_path,
            scan_ranges=[(start_token, item_end)],
        )
        if scope_kind == "impl" and impl_info is not None:
            impl_info.members.append(item)
        locals_set: set[str] = set(defaults["inherited_locals"])
        signature_end = body_open if body_open >= 0 else item_end
        generic_open = name_token_index + 1
        if generic_open < signature_end and tokens[generic_open].text == "<":
            after = _skip_angle_group(tokens, generic_open, signature_end)
            if after is not None:
                locals_set.update(
                    _collect_generic_parameter_names(tokens, match, generic_open, after)
                )
                generic_open = after
        param_open = _find_parameter_list_open(tokens, match, generic_open, signature_end)
        if param_open >= 0:
            param_close = match[param_open]
            if 0 <= param_close <= item_end:
                locals_set.update(
                    _collect_parameter_bindings(tokens, match, param_open + 1, param_close)
                )
        if body_open >= 0:
            locals_set.update(_collect_body_bindings(tokens, body_open + 1, body_close))
        locals_set.update(defaults["inherited_locals"])
        item.local_names = locals_set
        if body_open >= 0:
            self._parse_scope(
                body_open + 1,
                body_close,
                scope_kind="block",
                module_path=module_path,
                parent_item=item,
                test_context=test_context,
                impl_info=None,
                trait_item=None,
            )
        return item_end

    def _parse_simple_item(
        self,
        keyword: str,
        keyword_index: int,
        end: int,
        start_token: int,
        visibility: str,
        has_pub: bool,
        attributes: list[_Attribute],
        scope_kind: str,
        module_path: str,
        defaults: dict[str, Any],
        test_context: bool,
    ) -> int:
        """解析 struct/enum/union/type/const/static 条目。"""
        tokens = self.tokens
        match = self.match
        name_index = keyword_index + 1
        if keyword == "static":
            if (
                name_index < end
                and tokens[name_index].kind == "ident"
                and tokens[name_index].text == "mut"
            ):
                name_index += 1
        if name_index >= end or tokens[name_index].kind != "ident":
            return keyword_index + 1
        name = tokens[name_index].text
        locals_set: set[str] = set(defaults["inherited_locals"])
        generic_open = name_index + 1
        if generic_open < end and tokens[generic_open].text == "<":
            after = _skip_angle_group(tokens, generic_open, end)
            if after is not None:
                locals_set.update(
                    _collect_generic_parameter_names(tokens, match, generic_open, after)
                )
        if keyword in ("type", "const", "static"):
            semicolon = _find_top_level_semicolon(tokens, match, name_index + 1, end)
            item_end = min(semicolon + 1, end)
        else:
            kind_marker, marker_index, body_open, body_close = _find_item_body_or_semi(
                tokens, match, name_index + 1, end
            )
            if kind_marker == "brace":
                item_end = body_close + 1
            elif kind_marker == "semi":
                item_end = marker_index + 1
            else:
                item_end = end
        parent_item, parent_module_path, impl_parent_name, impl_trait_name, scope_path = (
            self._scope_binding(defaults, module_path, name)
        )
        item = self._make_item(
            name=name,
            kind=keyword,
            start_token=start_token,
            end_token=item_end,
            name_token=name_index,
            visibility=self._item_visibility(visibility, has_pub, defaults),
            attributes=attributes,
            parent_item=parent_item,
            parent_module_path=parent_module_path,
            is_module_level=scope_kind == "module",
            scope_kind=scope_kind,
            test_context=test_context,
            impl_parent_name=impl_parent_name,
            impl_trait_name=impl_trait_name,
            is_trait_impl_member=bool(defaults["is_trait_impl_member"]) and scope_kind == "impl",
            self_path_override=None,
            scope_path=scope_path,
            scan_ranges=[(start_token, item_end)],
        )
        item.local_names = locals_set
        if keyword == "enum":
            kind_marker, _, body_open, body_close = _find_item_body_or_semi(
                tokens, match, name_index + 1, end
            )
            if kind_marker == "brace":
                item.extra_skip_tokens = _collect_enum_variant_name_tokens(
                    tokens, match, body_open + 1, body_close
                )
        return item_end

    def _parse_trait(
        self,
        keyword_index: int,
        end: int,
        start_token: int,
        visibility: str,
        has_pub: bool,
        attributes: list[_Attribute],
        scope_kind: str,
        module_path: str,
        defaults: dict[str, Any],
        test_context: bool,
    ) -> int:
        """解析 trait 条目：头部用于引用扫描，方法/关联条目递归录入并挂在 trait 下。"""
        tokens = self.tokens
        match = self.match
        name_index = keyword_index + 1
        if name_index >= end or tokens[name_index].kind != "ident":
            return keyword_index + 1
        name = tokens[name_index].text
        kind_marker, marker_index, body_open, body_close = _find_item_body_or_semi(
            tokens, match, name_index + 1, end
        )
        if kind_marker == "semi":
            item_end = marker_index + 1
            body_open = -1
            body_close = -1
        elif kind_marker == "brace":
            item_end = body_close + 1
        else:
            item_end = end
            body_open = -1
            body_close = -1
        parent_item, parent_module_path, impl_parent_name, impl_trait_name, scope_path = (
            self._scope_binding(defaults, module_path, name)
        )
        item = self._make_item(
            name=name,
            kind="trait",
            start_token=start_token,
            end_token=item_end,
            name_token=name_index,
            visibility=self._item_visibility(visibility, has_pub, defaults),
            attributes=attributes,
            parent_item=parent_item,
            parent_module_path=parent_module_path,
            is_module_level=scope_kind == "module",
            scope_kind=scope_kind,
            test_context=test_context,
            impl_parent_name=impl_parent_name,
            impl_trait_name=impl_trait_name,
            is_trait_impl_member=False,
            self_path_override=None,
            scope_path=scope_path,
            scan_ranges=[(start_token, body_open if body_open >= 0 else item_end)],
        )
        locals_set: set[str] = set(defaults["inherited_locals"])
        generic_open = name_index + 1
        if generic_open < end and tokens[generic_open].text == "<":
            after = _skip_angle_group(tokens, generic_open, end)
            if after is not None:
                locals_set.update(
                    _collect_generic_parameter_names(tokens, match, generic_open, after)
                )
        item.local_names = locals_set
        if body_open >= 0:
            self._parse_scope(
                body_open + 1,
                body_close,
                scope_kind="trait",
                module_path=module_path,
                parent_item=item,
                test_context=test_context,
                impl_info=None,
                trait_item=item,
            )
        return item_end

    def _parse_macro(
        self,
        keyword: str,
        keyword_index: int,
        end: int,
        start_token: int,
        visibility: str,
        has_pub: bool,
        attributes: list[_Attribute],
        scope_kind: str,
        module_path: str,
        defaults: dict[str, Any],
        test_context: bool,
    ) -> int:
        """解析 macro_rules! / macro 2.0 条目；宏体不参与引用扫描。"""
        tokens = self.tokens
        name_index = keyword_index + 2 if keyword == "macro_rules" else keyword_index + 1
        if name_index >= end or tokens[name_index].kind != "ident":
            return keyword_index + 1
        item_end = _skip_macro_definition(tokens, self.match, keyword_index, keyword, end)
        parent_item, parent_module_path, impl_parent_name, impl_trait_name, scope_path = (
            self._scope_binding(defaults, module_path, tokens[name_index].text)
        )
        self._make_item(
            name=tokens[name_index].text,
            kind="macro",
            start_token=start_token,
            end_token=item_end,
            name_token=name_index,
            visibility=self._item_visibility(visibility, has_pub, defaults),
            attributes=attributes,
            parent_item=parent_item,
            parent_module_path=parent_module_path,
            is_module_level=scope_kind == "module",
            scope_kind=scope_kind,
            test_context=test_context,
            impl_parent_name=impl_parent_name,
            impl_trait_name=impl_trait_name,
            is_trait_impl_member=bool(defaults["is_trait_impl_member"]) and scope_kind == "impl",
            self_path_override=None,
            scope_path=scope_path,
            scan_ranges=[],
        )
        return item_end

    # ---- 引用出现位置提取 ---------------------------------------------------

    def _extract_occurrences(
        self,
        scan_ranges: list[tuple[int, int]],
        skip_ranges: list[tuple[int, int]],
        local_names: set[str],
        definition_skip_tokens: set[int],
    ) -> list[_Occurrence]:
        """扫描一段 token 区间，提取路径与点方法调用（如 self.x()）出现位置。"""
        tokens = self.tokens
        match = self.match
        occurrences: list[_Occurrence] = []
        handled: set[int] = set()
        for scan_start, scan_end in scan_ranges:
            if scan_start >= scan_end:
                continue
            intervals: list[tuple[int, int]] = []
            for skip_start, skip_end in skip_ranges:
                a = max(skip_start, scan_start)
                b = min(skip_end, scan_end)
                if a < b:
                    intervals.append((a, b))
            intervals.sort()
            merged: list[tuple[int, int]] = []
            for a, b in intervals:
                if merged and a <= merged[-1][1]:
                    merged[-1] = (merged[-1][0], max(merged[-1][1], b))
                else:
                    merged.append((a, b))
            interval_index = 0
            i = scan_start
            while i < scan_end:
                while interval_index < len(merged) and merged[interval_index][1] <= i:
                    interval_index += 1
                if interval_index < len(merged) and merged[interval_index][0] <= i:
                    i = merged[interval_index][1]
                    continue
                token = tokens[i]
                if i in definition_skip_tokens:
                    i += 1
                    continue
                prev_text = tokens[i - 1].text if i - 1 >= scan_start else ""
                prev_prev_text = tokens[i - 2].text if i - 2 >= scan_start else ""
                if token.kind == "punct" and token.text == "::":
                    # 绝对路径 ::crate_name::... 或 <T as Trait>::item。
                    if prev_text == ">":
                        if i + 1 < scan_end and tokens[i + 1].kind == "ident":
                            occurrences.append(
                                _Occurrence(
                                    kind="path",
                                    segments=(tokens[i + 1].text,),
                                    qualified_after_angle=True,
                                )
                            )
                            handled.add(i + 1)
                            i += 2
                            continue
                    elif (
                        i + 1 < scan_end
                        and tokens[i + 1].kind == "ident"
                        and not (
                            prev_text and (prev_text.isalnum() or prev_text in ("_", ")", "]"))
                        )
                    ):
                        parsed = _parse_path_at(
                            tokens, match, i + 1, scan_end, definition_skip_tokens
                        )
                        segments, segment_indexes, path_end, is_macro = parsed
                        if segments:
                            occurrences.append(
                                _Occurrence(
                                    kind="path",
                                    segments=tuple(segments),
                                    absolute=True,
                                    is_macro=is_macro,
                                )
                            )
                            handled.update(segment_indexes)
                            i = path_end
                            continue
                    i += 1
                    continue
                if token.kind != "ident":
                    i += 1
                    continue
                if i in handled:
                    i += 1
                    continue
                if prev_text == ".":
                    # 字段访问不算引用；点方法调用记为 method 出现。
                    j = i + 1
                    if j + 1 < scan_end and tokens[j].text == "::" and tokens[j + 1].text == "<":
                        after = _skip_angle_group(tokens, j + 1, scan_end)
                        if after is not None:
                            j = after
                    if j < scan_end and tokens[j].text == "(":
                        occurrences.append(
                            _Occurrence(
                                kind="method",
                                segments=(token.text,),
                                receiver_is_self=prev_prev_text == "self",
                            )
                        )
                    i += 1
                    continue
                if prev_text == "::":
                    # 已被前面路径吸收的段已跳过；<T as Trait>::item 在 :: 分支处理；其余按单段处理。
                    if prev_prev_text == ">":
                        occurrences.append(
                            _Occurrence(
                                kind="path", segments=(token.text,), qualified_after_angle=True
                            )
                        )
                        i += 1
                        continue
                    if (
                        prev_prev_text in ("self", "super", "crate", "Self")
                        or prev_prev_text.isalnum()
                        or prev_prev_text in ("_", ")", "]")
                    ):
                        i += 1
                        continue
                    occurrences.append(_Occurrence(kind="path", segments=(token.text,)))
                    i += 1
                    continue
                if token.text in RUST_KEYWORDS and token.text not in (
                    "crate",
                    "self",
                    "super",
                    "Self",
                ):
                    i += 1
                    continue
                if token.text in local_names:
                    i += 1
                    continue
                next_text = tokens[i + 1].text if i + 1 < scan_end else ""
                if next_text == "@":
                    i += 1
                    continue
                if next_text == ":":
                    if not (i + 2 < scan_end and tokens[i + 2].text == ":"):
                        i += 1
                        continue
                parsed = _parse_path_at(tokens, match, i, scan_end, definition_skip_tokens)
                segments, segment_indexes, path_end, is_macro = parsed
                if not segments:
                    i += 1
                    continue
                if segments[0] in local_names:
                    handled.update(segment_indexes)
                    i = path_end
                    continue
                if segments[0] in RUST_KEYWORDS and segments[0] not in (
                    "crate",
                    "self",
                    "super",
                    "Self",
                ):
                    handled.update(segment_indexes)
                    i = path_end
                    continue
                occurrences.append(
                    _Occurrence(kind="path", segments=tuple(segments), is_macro=is_macro)
                )
                handled.update(segment_indexes)
                i = path_end
        return occurrences

    def extract_all_occurrences(self) -> None:
        """对本文件所有条目执行引用出现位置提取，产出 _OccurrenceGroup。"""
        for item in self.items:
            occurrences = self._extract_occurrences(
                item.scan_ranges,
                item.skip_ranges,
                item.local_names,
                item.extra_skip_tokens | {item.name_token},
            )
            if not item.scan_ranges:
                continue
            item.occurrence_groups.append(
                _OccurrenceGroup(
                    source_item=item,
                    module_path=item.module,
                    crate_root=item.crate_root,
                    file=item.file,
                    local_aliases_key=item,
                    allow_scope_chain=True,
                    occurrences=occurrences,
                )
            )
        for impl_info in self.impl_infos:
            if impl_info.header_range is not None:
                impl_info.header_occurrences = self._extract_occurrences(
                    [impl_info.header_range],
                    [],
                    set(impl_info.generic_names),
                    set(),
                )


def _target_kind_label(kinds: tuple[str, ...]) -> str:
    """把 cargo target kind 列表压成一个短标签（bin/test/example/bench/build）。"""
    for kind in kinds:
        if kind == "custom-build":
            return "build"
        if kind in ("bin", "test", "example", "bench"):
            return kind
    return kinds[0] if kinds else "target"


def _load_cargo_metadata(repo_root: Path) -> dict[str, Any] | None:
    """运行 cargo metadata --no-deps 并解析 JSON；cargo 不可用或失败时返回 None。"""
    try:
        completed = subprocess.run(
            ["cargo", "metadata", "--no-deps", "--format-version", "1"],
            cwd=repo_root,
            capture_output=True,
            timeout=180,
            check=False,
        )
    except OSError, subprocess.TimeoutExpired:
        return None
    if completed.returncode != 0:
        return None
    try:
        return json.loads(completed.stdout.decode("utf-8", errors="replace"))
    except json.JSONDecodeError:
        return None


def _relative_or_none(path: Path, root: Path) -> str | None:
    """把绝对路径转成相对仓库根目录的 POSIX 路径；不在仓库内时返回 None。"""
    try:
        relative = Path(os.path.relpath(path, root))
    except OSError, ValueError:
        return None
    text = _normalize_relative_path(str(relative))
    if text == ".." or text.startswith("../"):
        return None
    return text


class _RepositoryGraphBuilder:
    """一次仓库扫描的全部状态与流程：模块树 -> 条目解析 -> 名称解析 -> 图字典。"""

    def __init__(self, repo_root: Path) -> None:
        self.repo_root = Path(repo_root).resolve()
        self.tracked_rs: list[str] = []
        self.scanned_files: list[str] = []
        self.sources: dict[str, str] = {}
        self.manifests: dict[str, dict[str, Any]] = {}
        self.tracked_set: set[str] = set()
        self.targets: list[_TargetInfo] = []
        self.crate_root_map: dict[str, str] = {}
        self.external_crate_idents: set[str] = set(BUILTIN_EXTERNAL_CRATES)
        self.file_module: dict[str, str] = {}
        self.file_routes: dict[str, list[str]] = defaultdict(list)
        self.file_target_root: dict[str, str] = {}
        self.file_crate: dict[str, str] = {}
        self.file_target_ident: dict[str, str] = {}
        self.file_test: dict[str, bool] = {}
        self.file_any_test: dict[str, bool] = {}
        self.file_is_crate_root: dict[str, bool] = {}
        self.module_route_file: dict[str, str] = {}
        self.module_meta: dict[str, _ModuleMeta] = {}
        self.module_parent: dict[str, str | None] = {}
        self.module_children: dict[str, dict[str, str]] = {}
        self.module_child_visibility: dict[tuple[str, str], str] = {}
        self.module_crate_root: dict[str, str] = {}
        self.module_is_test: dict[str, bool] = {}
        self.module_alias_paths: dict[str, str] = {}
        self.visited_routes: set[tuple[str, str]] = set()
        self.shallow_cache: dict[str, _ShallowScope] = {}
        self.mod_item_by_path: dict[str, _ParsedItem] = {}
        self.items: list[_ParsedItem] = []
        self.items_by_id: dict[str, _ParsedItem] = {}
        self.items_by_file: dict[str, list[_ParsedItem]] = defaultdict(list)
        self.items_by_parent: dict[str, dict[str, list[_ParsedItem]]] = defaultdict(
            lambda: defaultdict(list)
        )
        self.short_names_all: dict[str, list[_ParsedItem]] = defaultdict(list)
        self.short_names_by_crate: dict[str, dict[str, list[_ParsedItem]]] = defaultdict(
            lambda: defaultdict(list)
        )
        self.module_items: dict[str, dict[str, list[_ParsedItem]]] = defaultdict(
            lambda: defaultdict(list)
        )
        self.module_level_items: list[_ParsedItem] = []
        self.method_short_names: dict[str, list[_ParsedItem]] = defaultdict(list)
        self.impl_infos: list[_ImplInfo] = []
        self.module_uses: dict[str, list[_UseSpec]] = defaultdict(list)
        self.item_local_uses: dict[_ParsedItem, list[_UseSpec]] = defaultdict(list)
        self.module_aliases: dict[str, dict[str, tuple[str, Any]]] = defaultdict(dict)
        self.module_globs: dict[str, list[str]] = defaultdict(list)
        self.module_reexports: dict[str, dict[str, tuple[str, Any]]] = defaultdict(dict)
        self.module_reexport_globs: dict[str, list[str]] = defaultdict(list)
        self.item_local_aliases: dict[_ParsedItem, dict[str, tuple[str, Any]]] = {}
        self.item_local_globs: dict[_ParsedItem, list[str]] = defaultdict(list)
        self.edge_counts: dict[tuple[str, str, str], int] = defaultdict(int)

    # ---- 输入：git 跟踪文件、源码、Cargo.toml ------------------------------

    def _run_git_ls_files(self, patterns: list[str]) -> list[str]:
        """运行 git ls-files -z -- <patterns>，返回规范化的相对路径列表。"""
        completed = subprocess.run(
            ["git", "ls-files", "-z", "--", *patterns],
            cwd=self.repo_root,
            capture_output=True,
            check=False,
        )
        if completed.returncode != 0:
            message = completed.stderr.decode("utf-8", errors="replace").strip()
            raise RuntimeError(f"git ls-files 失败（仓库 {self.repo_root}）：{message}")
        result: list[str] = []
        for raw in completed.stdout.split(b"\0"):
            if not raw:
                continue
            normalized = _normalize_relative_path(raw.decode("utf-8", errors="replace"))
            if normalized:
                result.append(normalized)
        return sorted(set(result))

    def _load_inputs(self) -> None:
        """读取 git 跟踪的 .rs 列表、文件内容以及 Cargo.toml 清单。"""
        self.tracked_rs = self._run_git_ls_files(["*.rs"])
        for relative in self.tracked_rs:
            path = self.repo_root / relative
            if not path.is_file():
                continue
            try:
                source = path.read_text(encoding="utf-8", errors="replace")
            except OSError:
                continue
            self.sources[relative] = source
            self.scanned_files.append(relative)
        self.tracked_set = set(self.scanned_files)
        manifest_paths = self._run_git_ls_files(["Cargo.toml", "*/Cargo.toml"])
        for relative in manifest_paths:
            path = self.repo_root / relative
            if not path.is_file() or relative in self.manifests:
                continue
            try:
                with path.open("rb") as handle:
                    data = tomllib.load(handle)
            except OSError, tomllib.TOMLDecodeError:
                continue
            if isinstance(data, dict):
                self.manifests[relative] = data

    # ---- target 发现与本 crate 映射 -----------------------------------------

    def _discover_targets(self) -> None:
        """用 cargo metadata 为主、Cargo.toml 推断为辅，收集全部 Rust target 与 crate 名。"""
        metadata = _load_cargo_metadata(self.repo_root)
        raw_targets: list[tuple[str, str, str, tuple[str, ...], str, bool, str]] = []
        known_manifests: set[str] = set()

        if metadata is not None:
            for package in metadata.get("packages", []):
                package_name = str(package.get("name", "unknown"))
                manifest_path = package.get("manifest_path")
                manifest_rel = (
                    _relative_or_none(Path(manifest_path), self.repo_root)
                    if manifest_path
                    else None
                )
                if manifest_rel is not None:
                    known_manifests.add(manifest_rel)
                package_dir = _dirname(manifest_rel) if manifest_rel else ""
                targets = package.get("targets", []) or []
                lib_target = None
                for target in targets:
                    kinds = tuple(target.get("kind", []) or [])
                    if any(kind in LIB_TARGET_KINDS for kind in kinds):
                        lib_target = target
                        break
                lib_ident = (
                    _normalize_identifier(str(lib_target.get("name")))
                    if lib_target is not None
                    else None
                )
                for target in targets:
                    src_path = target.get("src_path")
                    if not src_path:
                        continue
                    root_rel = _relative_or_none(Path(src_path), self.repo_root)
                    if root_rel is None:
                        continue
                    kinds = tuple(target.get("kind", []) or [])
                    is_lib = any(kind in LIB_TARGET_KINDS for kind in kinds)
                    target_ident = _normalize_identifier(str(target.get("name", "")))
                    namespace = lib_ident or _normalize_identifier(package_name)
                    if is_lib:
                        module_root = target_ident
                    else:
                        label = _target_kind_label(kinds)
                        part = target_ident if target_ident != namespace else label
                        module_root = namespace + "::" + part
                    raw_targets.append(
                        (
                            root_rel,
                            package_name,
                            target_ident,
                            kinds,
                            package_dir,
                            is_lib,
                            module_root,
                        )
                    )
                for dependency in package.get("dependencies", []) or []:
                    name = dependency.get("name")
                    if name:
                        self.external_crate_idents.add(_normalize_identifier(str(name)))

        # Cargo.toml 推断：覆盖未纳入根 workspace 的 experiments/* 等包，以及无 cargo 的环境。
        for manifest_rel, data in self.manifests.items():
            if manifest_rel in known_manifests:
                continue
            package_table = data.get("package")
            if not isinstance(package_table, dict):
                continue
            package_name = str(package_table.get("name", "unknown"))
            package_dir = _dirname(manifest_rel)
            for section in ("dependencies", "dev-dependencies", "build-dependencies"):
                table = data.get(section)
                if isinstance(table, dict):
                    for key in table:
                        self.external_crate_idents.add(_normalize_identifier(str(key)))
            target_table = data.get("target")
            if isinstance(target_table, dict):
                for cfg_table in target_table.values():
                    if not isinstance(cfg_table, dict):
                        continue
                    for section in ("dependencies", "dev-dependencies", "build-dependencies"):
                        table = cfg_table.get(section)
                        if isinstance(table, dict):
                            for key in table:
                                self.external_crate_idents.add(_normalize_identifier(str(key)))
            lib_table = data.get("lib")
            lib_name = lib_table.get("name") if isinstance(lib_table, dict) else None
            lib_path = lib_table.get("path") if isinstance(lib_table, dict) else None
            lib_ident = _normalize_identifier(str(lib_name or package_name))
            lib_root = (
                _join_posix(package_dir, str(lib_path))
                if lib_path
                else _join_posix(package_dir, "src/lib.rs")
            )
            has_lib = lib_root in self.tracked_set
            namespace = lib_ident if has_lib else _normalize_identifier(package_name)

            def add_heuristic(
                root_rel: str, target_name: str, kinds: tuple[str, ...], is_lib_target: bool
            ) -> None:
                """把一个推断出的 target 加入候选；模块根命名与 metadata 分支保持一致。"""
                if root_rel not in self.tracked_set:
                    return
                target_ident = _normalize_identifier(target_name)
                if is_lib_target:
                    module_root = target_ident
                else:
                    label = _target_kind_label(kinds)
                    part = target_ident if target_ident != namespace else label
                    module_root = namespace + "::" + part
                raw_targets.append(
                    (
                        root_rel,
                        package_name,
                        target_ident,
                        kinds,
                        package_dir,
                        is_lib_target,
                        module_root,
                    )
                )

            if has_lib:
                add_heuristic(lib_root, lib_ident, ("lib",), True)
            add_heuristic(
                _join_posix(package_dir, "src/main.rs"),
                _normalize_identifier(package_name),
                ("bin",),
                False,
            )
            for root_rel in self.scanned_files:
                if package_dir and not root_rel.startswith(package_dir + "/"):
                    continue
                relative = root_rel[len(package_dir) + 1 :] if package_dir else root_rel
                if relative.startswith("src/bin/"):
                    rest = relative[len("src/bin/") :]
                    if rest.endswith(".rs") and "/" not in rest:
                        add_heuristic(root_rel, rest[:-3], ("bin",), False)
                    elif rest.endswith("/main.rs") and rest.count("/") == 1:
                        add_heuristic(root_rel, rest.split("/")[0], ("bin",), False)
                elif (
                    relative.startswith("tests/")
                    and relative.endswith(".rs")
                    and relative.count("/") == 1
                ):
                    add_heuristic(root_rel, relative[len("tests/") : -3], ("test",), False)
                elif (
                    relative.startswith("examples/")
                    and relative.endswith(".rs")
                    and relative.count("/") == 1
                ):
                    add_heuristic(root_rel, relative[len("examples/") : -3], ("example",), False)
                elif (
                    relative.startswith("benches/")
                    and relative.endswith(".rs")
                    and relative.count("/") == 1
                ):
                    add_heuristic(root_rel, relative[len("benches/") : -3], ("bench",), False)
            bins_table = data.get("bin")
            if isinstance(bins_table, list):
                for entry in bins_table:
                    if not isinstance(entry, dict):
                        continue
                    entry_path = entry.get("path")
                    entry_name = entry.get("name")
                    if entry_path and entry_name:
                        add_heuristic(
                            _join_posix(package_dir, str(entry_path)),
                            str(entry_name),
                            ("bin",),
                            False,
                        )
            add_heuristic(_join_posix(package_dir, "build.rs"), "build", ("custom-build",), False)

        targets: list[_TargetInfo] = []
        for (
            root_rel,
            crate_name,
            target_ident,
            kinds,
            package_dir,
            is_lib,
            module_root,
        ) in raw_targets:
            if root_rel not in self.tracked_set:
                continue
            priority = min([TARGET_KIND_PRIORITY.get(kind, 6) for kind in kinds] or [6])
            targets.append(
                _TargetInfo(
                    root_rel=root_rel,
                    crate=crate_name,
                    target_ident=target_ident,
                    module_root=module_root,
                    kinds=kinds,
                    package_dir=package_dir,
                    priority=priority,
                    is_lib=is_lib,
                )
            )
        targets.sort(key=lambda t: (t.priority, t.crate, t.module_root, t.root_rel))
        used_roots: set[str] = set()
        for target in targets:
            root = target.module_root
            if root in used_roots:
                suffix = _normalize_identifier(target.crate) or "crate"
                candidate = root + "__" + suffix
                counter = 1
                while candidate in used_roots:
                    counter += 1
                    candidate = candidate + str(counter)
                target.module_root = candidate
            used_roots.add(target.module_root)
        self.targets = targets
        for target in targets:
            if target.is_lib:
                self.crate_root_map.setdefault(target.target_ident, target.module_root)
                self.crate_root_map.setdefault(
                    _normalize_identifier(target.crate), target.module_root
                )

    def _target_is_test(self, target: _TargetInfo) -> bool:
        """target 是否属于测试/示例/基准这类非生产入口。"""
        return any(kind in TEST_TARGET_KINDS for kind in target.kinds)

    # ---- 模块树发现（第一阶段） ---------------------------------------------

    def _shallow_scope_for(self, file_rel: str) -> _ShallowScope:
        """读取并浅扫描一个文件的模块声明（带缓存）。"""
        cached = self.shallow_cache.get(file_rel)
        if cached is not None:
            return cached
        source = self.sources.get(file_rel, "")
        tokens = tokenize_rust(source)
        match = _build_bracket_matches(tokens)
        scope = _shallow_scan_scope(tokens, match, 0, len(tokens))
        self.shallow_cache[file_rel] = scope
        return scope

    def _discover_module_tree(self) -> None:
        """从全部 target 根文件出发，按 Rust 规则展开模块树并登记每个文件路由。"""
        for target in self.targets:
            if target.root_rel not in self.tracked_set:
                continue
            file_dir = _dirname(target.root_rel)
            module_dir = file_dir
            self._walk_file_route(
                target.root_rel,
                target.module_root,
                target,
                parent_module=None,
                route_test=self._target_is_test(target),
                is_crate_root=True,
                module_dir=module_dir,
            )
        # 处理没有被任何 target/mod 触达的跟踪文件：给一个稳定但不冲突的回退模块路径。
        for file_rel in self.scanned_files:
            if file_rel in self.file_module:
                continue
            self._register_fallback_file(file_rel)
        # 共享文件（如多个测试经 #[path] 引入的 harness）会有多条路由：建立别名 -> 规范路径。
        modules_by_file: dict[str, list[str]] = defaultdict(list)
        for module_path, file_rel in self.module_route_file.items():
            canonical = self.file_module.get(file_rel)
            if canonical and (module_path == canonical or module_path.startswith(canonical + "::")):
                modules_by_file[file_rel].append(module_path)
        for file_rel, routes in self.file_routes.items():
            canonical = self.file_module.get(file_rel, "")
            if not canonical:
                continue
            for module_path in modules_by_file.get(file_rel, []):
                suffix = module_path[len(canonical) :]
                for route in routes:
                    if route != canonical and route:
                        self.module_alias_paths.setdefault(route + suffix, module_path)
        for alias, canonical in self.module_alias_paths.items():
            if alias in self.module_meta:
                continue
            meta = self.module_meta.get(canonical)
            if meta is not None:
                self.module_meta[alias] = meta
            if alias not in self.module_crate_root and canonical in self.module_crate_root:
                self.module_crate_root[alias] = self.module_crate_root[canonical]
            if alias not in self.module_parent and canonical in self.module_parent:
                self.module_parent[alias] = self.module_parent[canonical]
            if alias not in self.module_children and canonical in self.module_children:
                self.module_children[alias] = self.module_children[canonical]

    def _walk_file_route(
        self,
        file_rel: str,
        module_path: str,
        target: _TargetInfo,
        *,
        parent_module: str | None,
        route_test: bool,
        is_crate_root: bool,
        module_dir: str,
    ) -> None:
        """登记一个文件路由（可能同一文件被多个 target/mod 以不同模块路径引入）。"""
        key = (file_rel, module_path)
        if key in self.visited_routes:
            return
        self.visited_routes.add(key)
        shallow = self._shallow_scope_for(file_rel)
        file_test = route_test or self._target_is_test(target) or shallow.inner_cfg_test
        self.module_route_file.setdefault(module_path, file_rel)
        self.module_meta.setdefault(
            module_path,
            _ModuleMeta(file_rel, target.module_root, target.target_ident, target.crate),
        )
        self.module_crate_root.setdefault(module_path, target.module_root)
        self.module_is_test.setdefault(module_path, file_test)
        self.module_parent.setdefault(module_path, parent_module)
        self.file_any_test[file_rel] = self.file_any_test.get(file_rel, False) or file_test
        if file_rel not in self.file_module:
            self.file_module[file_rel] = module_path
            self.file_target_root[file_rel] = target.module_root
            self.file_crate[file_rel] = target.crate
            self.file_target_ident[file_rel] = target.target_ident
            self.file_test[file_rel] = file_test
            self.file_is_crate_root[file_rel] = is_crate_root and module_path == target.module_root
        if module_path not in self.file_routes[file_rel]:
            self.file_routes[file_rel].append(module_path)
        file_dir = _dirname(file_rel)
        self._walk_scope(
            shallow,
            module_path,
            file_rel,
            target,
            module_dir=module_dir,
            direct_path_base=file_dir,
            test_context=file_test,
        )

    def _walk_scope(
        self,
        scope: _ShallowScope,
        module_path: str,
        file_rel: str,
        target: _TargetInfo,
        *,
        module_dir: str,
        direct_path_base: str,
        test_context: bool,
    ) -> None:
        """沿浅扫描结果递归登记 inline 模块与子文件路由。"""
        effective_test = test_context or scope.inner_cfg_test
        for decl in scope.declarations:
            child_path = module_path + "::" + decl.name
            child_test = effective_test or any(
                attribute.cfg_implies_test for attribute in decl.attributes
            )
            self.module_parent.setdefault(child_path, module_path)
            self.module_children.setdefault(module_path, {})[decl.name] = child_path
            self.module_child_visibility[(module_path, decl.name)] = decl.visibility
            self.module_is_test.setdefault(child_path, child_test)
            if decl.is_inline:
                self.module_route_file.setdefault(child_path, file_rel)
                self.module_meta.setdefault(
                    child_path,
                    _ModuleMeta(file_rel, target.module_root, target.target_ident, target.crate),
                )
                self.module_crate_root.setdefault(child_path, target.module_root)
                child_dir = _join_posix(module_dir, decl.name)
                if decl.child_scope is not None:
                    self._walk_scope(
                        decl.child_scope,
                        child_path,
                        file_rel,
                        target,
                        module_dir=child_dir,
                        direct_path_base=child_dir,
                        test_context=child_test,
                    )
                continue
            path_attribute = next(
                (attribute.path_value for attribute in decl.attributes if attribute.path_value),
                None,
            )
            candidate: str | None = None
            if path_attribute:
                joined = _join_posix(direct_path_base, path_attribute)
                if joined.endswith(".rs"):
                    if joined in self.tracked_set:
                        candidate = joined
                else:
                    for option in (joined + ".rs", _join_posix(joined, "mod.rs")):
                        if option in self.tracked_set:
                            candidate = option
                            break
            else:
                for option in (
                    _join_posix(module_dir, decl.name + ".rs"),
                    _join_posix(module_dir, decl.name + "/mod.rs"),
                ):
                    if option in self.tracked_set:
                        candidate = option
                        break
            if candidate is None:
                continue
            self.module_route_file.setdefault(child_path, candidate)
            child_dir = _dirname(candidate)
            basename = posixpath.basename(candidate)
            if basename != "mod.rs":
                child_dir = _join_posix(child_dir, basename[:-3])
            self._walk_file_route(
                candidate,
                child_path,
                target,
                parent_module=module_path,
                route_test=child_test,
                is_crate_root=False,
                module_dir=child_dir,
            )

    def _register_fallback_file(self, file_rel: str) -> None:
        """给没有被任何 mod 声明的跟踪 .rs 文件登记回退模块路径与 crate 归属。"""
        best_target: _TargetInfo | None = None
        best_length = -1
        for target in self.targets:
            root_dir = _dirname(target.root_rel)
            inside = not root_dir or file_rel.startswith(root_dir + "/")
            if not inside:
                continue
            if len(root_dir) > best_length:
                best_target = target
                best_length = len(root_dir)
        if best_target is not None:
            base_dir = _dirname(best_target.root_rel)
            relative = (
                file_rel[len(base_dir) + 1 :]
                if base_dir and file_rel.startswith(base_dir + "/")
                else file_rel
            )
            module_root = best_target.module_root
            crate_root = best_target.module_root
            crate_name = best_target.crate
            target_ident = best_target.target_ident
            route_test = self._target_is_test(best_target)
        else:
            relative = file_rel
            crate_name = "repository"
            crate_root = "repository"
            module_root = "repository"
            target_ident = "repository"
            route_test = False
            for manifest_rel, data in sorted(
                self.manifests.items(), key=lambda pair: len(_dirname(pair[0])), reverse=True
            ):
                package_table = data.get("package")
                if not isinstance(package_table, dict):
                    continue
                package_dir = _dirname(manifest_rel)
                if package_dir and not file_rel.startswith(package_dir + "/"):
                    continue
                package_name = str(package_table.get("name", "repository"))
                crate_name = package_name
                module_root = _normalize_identifier(package_name)
                crate_root = module_root
                target_ident = module_root
                relative = file_rel[len(package_dir) + 1 :] if package_dir else file_rel
                break
        if relative.startswith("src/"):
            relative = relative[len("src/") :]
        parts = relative[:-3] if relative.endswith(".rs") else relative
        if parts.endswith("/mod"):
            parts = parts[: -len("/mod")]
        elif parts == "mod":
            parts = ""
        module_path = module_root + ("::" + parts.replace("/", "::") if parts else "")
        while module_path in self.module_meta:
            module_path = module_path + "_unlinked"
        self.file_module[file_rel] = module_path
        self.file_target_root[file_rel] = crate_root
        self.file_crate[file_rel] = crate_name
        self.file_target_ident[file_rel] = target_ident
        self.file_routes[file_rel].append(module_path)
        is_test_path = "/tests/" in "/" + file_rel or file_rel.startswith("tests/")
        self.file_test[file_rel] = route_test or is_test_path
        self.module_route_file.setdefault(module_path, file_rel)
        self.module_meta[module_path] = _ModuleMeta(file_rel, crate_root, target_ident, crate_name)
        self.module_crate_root[module_path] = crate_root
        self.module_parent.setdefault(module_path, None)
        self.module_is_test[module_path] = route_test or is_test_path

    # ---- 模块注册回调（第二阶段解析时调用） ---------------------------------

    def register_inline_module(
        self,
        *,
        new_module_path: str,
        parent_module_path: str,
        name: str,
        file: str,
        crate_root: str,
        target_ident: str,
        crate: str,
        test_context: bool,
        visibility: str,
        mod_item: _ParsedItem,
    ) -> None:
        """登记 inline 模块（含函数体内出现的 inline mod）的路径与元数据。"""
        self.mod_item_by_path.setdefault(new_module_path, mod_item)
        self.module_meta.setdefault(
            new_module_path, _ModuleMeta(file, crate_root, target_ident, crate)
        )
        self.module_route_file.setdefault(new_module_path, file)
        self.module_parent.setdefault(new_module_path, parent_module_path)
        self.module_children.setdefault(parent_module_path, {}).setdefault(name, new_module_path)
        self.module_child_visibility.setdefault((parent_module_path, name), visibility)
        self.module_crate_root.setdefault(new_module_path, crate_root)
        self.module_is_test.setdefault(new_module_path, test_context)

    def register_external_module_item(
        self,
        *,
        module_path: str,
        name: str,
        parent_module_path: str,
        mod_item: _ParsedItem,
        visibility: str,
    ) -> None:
        """登记外部 mod 声明的 mod 条目，用于把文件内条目挂到该模块节点下。"""
        self.mod_item_by_path.setdefault(module_path, mod_item)
        self.module_children.setdefault(parent_module_path, {}).setdefault(name, module_path)
        self.module_child_visibility.setdefault((parent_module_path, name), visibility)
        self.module_parent.setdefault(module_path, parent_module_path)

    # ---- 第二阶段：完整解析条目 ---------------------------------------------

    def _parse_all_files(self) -> None:
        """逐个文件做完整结构解析并立即提取引用出现位置，随后丢弃 token 列表控制内存。"""
        for file_rel in sorted(self.scanned_files):
            source = self.sources[file_rel]
            tokens = tokenize_rust(source)
            match = _build_bracket_matches(tokens)
            parser = _FileParser(
                self,
                file_rel,
                tokens,
                match,
                self.file_module.get(file_rel, file_rel),
                self.file_crate.get(file_rel, "repository"),
                self.file_target_root.get(file_rel, "repository"),
                self.file_target_ident.get(file_rel, "repository"),
                self.file_test.get(file_rel, False),
            )
            parser.parse()
            parser.extract_all_occurrences()
            self.items.extend(parser.items)
            for module_path, specs in parser.module_uses.items():
                self.module_uses[module_path].extend(specs)
            for item, specs in parser.item_local_uses.items():
                self.item_local_uses[item].extend(specs)
            self.impl_infos.extend(parser.impl_infos)

    # ---- finalize：解析 impl 父条目、生成唯一 id、建立索引 -------------------

    def _normalize_module_path(self, module_path: str) -> str:
        """把共享文件的多条路由别名折叠到规范模块路径。"""
        return self.module_alias_paths.get(module_path, module_path)

    def _lookup_named_items(
        self,
        segments: list[str],
        module_path: str,
        file_rel: str,
        crate_root: str,
        kind_filter: frozenset[str] | None = None,
    ) -> list[_ParsedItem]:
        """按简单路径或短名查找候选条目（impl 父类型/trait 解析用，先于别名阶段）。"""

        def matches(item: _ParsedItem) -> bool:
            """类型过滤；None 表示接受任意条目。"""
            return kind_filter is None or item.kind in kind_filter

        if not segments:
            return []
        name = segments[-1]
        candidates: list[_ParsedItem] = []
        if len(segments) == 1:
            candidates = [
                item
                for item in self.module_items.get(self._normalize_module_path(module_path), {}).get(
                    name, []
                )
                if matches(item) and _is_visible_from(item, module_path, crate_root)
            ]
        else:
            target_module = self._resolve_module_segments_simple(
                segments[:-1], module_path, crate_root, self.file_target_ident.get(file_rel, "")
            )
            if target_module is not None:
                candidates = [
                    item
                    for item in self.module_items.get(target_module, {}).get(name, [])
                    if matches(item) and _is_visible_from(item, module_path, crate_root)
                ]
        if not candidates:
            candidates = [
                item
                for item in self.items_by_file.get(file_rel, [])
                if item.name == name and matches(item)
            ]
        if not candidates:
            candidates = [
                item
                for item in self.short_names_by_crate.get(crate_root, {}).get(name, [])
                if matches(item)
            ]
        if len(candidates) > 1:
            same_file = [item for item in candidates if item.file == file_rel]
            if same_file:
                candidates = same_file
        return candidates

    def _resolve_module_segments_simple(
        self, segments: list[str], module_path: str, crate_root: str, target_ident: str
    ) -> str | None:
        """解析类型路径前缀里的模块段（crate/self/super/crate 名/子模块），返回模块路径或 None。"""
        if not segments:
            return self._normalize_module_path(module_path)
        index = 0
        if segments[0] == "crate":
            state = crate_root
            index = 1
        elif segments[0] == "self":
            state = self._normalize_module_path(module_path)
            index = 1
        elif segments[0] == "super":
            state = self._normalize_module_path(module_path)
            while index < len(segments) and segments[index] == "super":
                parent = self.module_parent.get(state)
                if parent is None:
                    return None
                state = self._normalize_module_path(parent)
                index += 1
        elif segments[0] == target_ident:
            state = crate_root
            index = 1
        elif segments[0] in self.crate_root_map:
            state = self.crate_root_map[segments[0]]
            index = 1
        else:
            state = self._normalize_module_path(module_path)
        while index < len(segments):
            children = self.module_children.get(self._normalize_module_path(state), {})
            child = children.get(segments[index])
            if child is None:
                return None
            state = child
            index += 1
        return self._normalize_module_path(state)

    def _finalize_items(self) -> None:
        """解析 impl 父条目与模块父条目，给每个条目生成唯一 id，并建立查询索引。"""
        for item in self.items:
            self.items_by_file[item.file].append(item)
        for item in self.items:
            if item.is_module_level and item.kind != "mod":
                self.module_items[self._normalize_module_path(item.module)][item.name].append(item)
                self.module_level_items.append(item)
                self.short_names_all[item.name].append(item)
                self.short_names_by_crate[item.crate_root][item.name].append(item)
                self.items_by_file.setdefault(item.file, [])
        for file_rel in {item.file for item in self.items}:
            self.items_by_file.setdefault(file_rel, [])

        # impl 父条目：先按模块/文件/短名查类型，查不到时退回 trait 条目。
        for impl_info in self.impl_infos:
            type_item: _ParsedItem | None = None
            if impl_info.self_type_segments:
                found = self._lookup_named_items(
                    impl_info.self_type_segments,
                    impl_info.module_path,
                    impl_info.file,
                    impl_info.crate_root,
                    kind_filter=TYPE_LIKE_KINDS,
                )
                if len(found) == 1:
                    type_item = found[0]
                elif len(found) > 1:
                    type_item = found[0]
            trait_item: _ParsedItem | None = None
            if impl_info.is_trait_impl and impl_info.trait_segments:
                found_trait = self._lookup_named_items(
                    impl_info.trait_segments,
                    impl_info.module_path,
                    impl_info.file,
                    impl_info.crate_root,
                    kind_filter=frozenset({"trait"}),
                )
                if found_trait:
                    trait_item = found_trait[0]
            impl_info.parent_item = type_item or trait_item
            impl_info.trait_item = trait_item
            for member in impl_info.members:
                if type_item is not None:
                    member.parent_item = type_item
                elif trait_item is not None:
                    member.parent_item = trait_item

        # 文件级条目（含 inline mod 条目自身）挂到声明它的 mod 条目下。
        for item in self.items:
            if item.parent_item is not None or item.parent_module_path is None:
                continue
            mod_item = self.mod_item_by_path.get(item.parent_module_path)
            if mod_item is not None and mod_item is not item:
                item.parent_item = mod_item

        # impl 头部扫描结果挂到父类型/trait 条目上。
        for impl_info in self.impl_infos:
            owner = impl_info.parent_item
            if owner is None or impl_info.header_range is None:
                continue
            owner.occurrence_groups.append(
                _OccurrenceGroup(
                    source_item=owner,
                    module_path=impl_info.module_path,
                    crate_root=impl_info.crate_root,
                    file=impl_info.file,
                    local_aliases_key=None,
                    allow_scope_chain=False,
                    occurrences=impl_info.header_occurrences,
                )
            )

        ordered_items = sorted(
            self.items, key=lambda item: (item.file, item.start_token, item.line)
        )
        path_memo: dict[int, str] = {}

        def item_path(item: _ParsedItem) -> str:
            """递归计算条目的限定路径（不含 item: 前缀）。"""
            key = id(item)
            if key in path_memo:
                return path_memo[key]
            if item.kind == "mod" and item.self_path_override:
                result = item.self_path_override
            elif item.kind == "mod":
                result = item.module
            elif item.parent_item is not None:
                result = item_path(item.parent_item) + "::" + item.name
            elif item.impl_parent_name:
                result = item.module + "::" + item.impl_parent_name + "::" + item.name
            else:
                result = item.module + "::" + item.name
            path_memo[key] = result
            return result

        used_ids: set[str] = set()
        for item in ordered_items:
            base = item_path(item)
            candidate = "item:" + base
            counter = 2
            while candidate in used_ids:
                candidate = "item:" + base + "#" + str(counter)
                counter += 1
            used_ids.add(candidate)
            item.id = candidate
            item.qualified_name = candidate[len("item:") :]
        # 所有 id 生成之后才能填 parent，否则父条目可能排在后面、id 还是空串。
        for item in ordered_items:
            item.parent = (
                item.parent_item.id
                if item.parent_item is not None and item.parent_item is not item
                else None
            )
            item.trait_name = item.impl_trait_name if item.is_trait_impl_member else None
            item.is_trait_impl_method = item.is_trait_impl_member and item.kind == "method"
        self.items = ordered_items
        self.items_by_id = {item.id: item for item in self.items}
        self.items_by_file = defaultdict(list)
        self.items_by_parent = defaultdict(lambda: defaultdict(list))
        self.method_short_names = defaultdict(list)
        for item in self.items:
            self.items_by_file[item.file].append(item)
            if item.parent_item is not None:
                self.items_by_parent[item.parent_item.id][item.name].append(item)
            if item.kind == "method":
                self.method_short_names[item.name].append(item)

    # ---- 边：contains / module / impl ---------------------------------------

    def _add_edge(self, source: str, target: str, kind: str, count: int = 1) -> None:
        """累计一条边（同一 source/target/kind 累加 count，自环丢弃）。"""
        if source == target:
            return
        self.edge_counts[(source, target, kind)] += count

    def _build_structural_edges(self) -> None:
        """生成 contains、module、impl 三类结构化边。"""
        for item in self.items:
            self._add_edge(_file_id(item.file), item.id, "contains", 1)
            if (
                item.parent_item is not None
                and item.parent_item.kind in TYPE_LIKE_KINDS
                and item.kind in ("method", "const", "static", "type")
            ):
                self._add_edge(item.id, item.parent_item.id, "impl", 1)
        for impl_info in self.impl_infos:
            if (
                impl_info.trait_item is not None
                and impl_info.parent_item is not None
                and impl_info.parent_item.kind != "trait"
                and impl_info.parent_item is not impl_info.trait_item
            ):
                self._add_edge(impl_info.parent_item.id, impl_info.trait_item.id, "impl", 1)
        for parent_module, children in self.module_children.items():
            parent_norm = self._normalize_module_path(parent_module)
            parent_file = self.module_route_file.get(parent_module) or self.module_route_file.get(
                parent_norm
            )
            if parent_file is None:
                parent_meta = self.module_meta.get(parent_module)
                if parent_meta is not None:
                    parent_file = parent_meta.file
            if parent_file is None:
                mod_item = self.mod_item_by_path.get(parent_module)
                if mod_item is not None:
                    parent_file = mod_item.file
            if parent_file is None:
                continue
            for child_name, child_path in children.items():
                child_file = self.module_route_file.get(child_path)
                if child_file is None:
                    child_meta = self.module_meta.get(child_path)
                    if child_meta is not None:
                        child_file = child_meta.file
                if child_file is not None and child_file != parent_file:
                    self._add_edge(_file_id(parent_file), _file_id(child_file), "module", 1)
        for module_path, mod_item in self.mod_item_by_path.items():
            child_file = self.module_route_file.get(module_path)
            if child_file is not None and child_file != mod_item.file:
                self._add_edge(mod_item.id, _file_id(child_file), "module", 1)

    # ---- 第三阶段：use 解析与导入边 -----------------------------------------

    def _resolve_all_uses(self) -> None:
        """解析模块级与函数级 use：记录导入/再导出边并建立别名表。"""
        pending = {module_path: list(specs) for module_path, specs in self.module_uses.items()}
        resolved_specs: set[int] = set()
        for _ in range(12):
            progress = False
            for module_path, specs in pending.items():
                meta = self.module_meta.get(self._normalize_module_path(module_path))
                if meta is None:
                    continue
                ctx = _NameContext(
                    module_path=module_path,
                    crate_root=meta.crate_root,
                    file=meta.file,
                    aliases=self.module_aliases[module_path],
                    globs=self.module_globs[module_path],
                    self_target_ident=meta.target_ident,
                    scope_item=None,
                    self_parent_item=None,
                )
                for spec in specs:
                    if id(spec) in resolved_specs:
                        continue
                    state, _ = self._resolve_use_target(spec, ctx)
                    if state is None:
                        continue
                    resolved_specs.add(id(spec))
                    progress = True
                    self._apply_use_result(spec, state, is_module_scope=True)
            if not progress:
                break
        for item in self.items:
            specs = self.item_local_uses.get(item)
            if not specs:
                continue
            base_aliases = dict(self.module_aliases.get(item.module, {}))
            base_globs = list(self.module_globs.get(item.module, []))
            local_aliases: dict[str, tuple[str, Any]] = {}
            local_globs: list[str] = []
            for spec in specs:
                merged = dict(base_aliases)
                merged.update(local_aliases)
                ctx = _NameContext(
                    module_path=item.module,
                    crate_root=item.crate_root,
                    file=item.file,
                    aliases=merged,
                    globs=base_globs + local_globs,
                    self_target_ident=self.file_target_ident.get(item.file, ""),
                    scope_item=None,
                    self_parent_item=None,
                )
                state, _ = self._resolve_use_target(spec, ctx)
                if state is None:
                    continue
                self._apply_use_result(
                    spec,
                    state,
                    is_module_scope=False,
                    local_aliases=local_aliases,
                    local_globs=local_globs,
                )
            self.item_local_aliases[item] = local_aliases
            self.item_local_globs[item] = local_globs

    def _resolve_use_target(
        self, spec: _UseSpec, ctx: _NameContext
    ) -> tuple[tuple[str, Any] | None, list[_ParsedItem]]:
        """把一条 use 目标解析为模块或条目状态；glob 只能指向模块。"""
        if not spec.segments:
            return None, []
        state, resolved_items = self._walk_path(list(spec.segments), ctx, absolute=False)
        if spec.is_glob:
            if state is not None and state[0] == "module":
                return state, []
            return None, []
        return state, resolved_items

    def _apply_use_result(
        self,
        spec: _UseSpec,
        state: tuple[str, Any],
        *,
        is_module_scope: bool,
        local_aliases: dict[str, tuple[str, Any]] | None = None,
        local_globs: list[str] | None = None,
    ) -> None:
        """记录导入边并把 use 绑定写入别名表 / glob 列表。"""
        kind = "reexport" if (spec.is_module_scope and spec.is_public) else "import"
        self._record_use_edges(spec, state, kind)
        if spec.is_glob:
            target_module = self._normalize_module_path(state[1])
            if local_globs is not None:
                local_globs.append(target_module)
            else:
                self.module_globs[spec.module_path].append(target_module)
                if spec.is_public and spec.is_module_scope:
                    self.module_reexport_globs[spec.module_path].append(target_module)
            return
        alias = spec.alias or (spec.segments[-1] if spec.segments else None)
        if not alias or alias == "_":
            return
        if local_aliases is not None:
            local_aliases[alias] = state
        else:
            self.module_aliases[spec.module_path][alias] = state
            if spec.is_public and spec.is_module_scope:
                self.module_reexports[spec.module_path][alias] = state

    def _record_use_edges(self, spec: _UseSpec, state: tuple[str, Any], kind: str) -> None:
        """把一次 use 解析结果累加成文件->文件与文件->条目的导入/再导出边。"""
        source_id = _file_id(spec.file)
        if state[0] == "module":
            target_module = state[1]
            normalized = self._normalize_module_path(target_module)
            mod_item = self.mod_item_by_path.get(target_module) or self.mod_item_by_path.get(
                normalized
            )
            if mod_item is not None:
                self._add_edge(source_id, mod_item.id, kind, 1)
            target_file = self.module_route_file.get(target_module) or self.module_route_file.get(
                normalized
            )
            if target_file is None:
                meta = self.module_meta.get(normalized)
                if meta is not None:
                    target_file = meta.file
            if target_file is not None and target_file != spec.file:
                self._add_edge(source_id, _file_id(target_file), kind, 1)
            return
        item: _ParsedItem = state[1]
        self._add_edge(source_id, item.id, kind, 1)
        if item.file != spec.file:
            self._add_edge(source_id, _file_id(item.file), kind, 1)

    # ---- 第三阶段：名称解析 --------------------------------------------------

    def _visible_module_items(
        self, module_path: str, name: str, ctx: _NameContext
    ) -> list[_ParsedItem]:
        """在模块的模块级条目里按名字取可见候选。"""
        normalized = self._normalize_module_path(module_path)
        candidates = self.module_items.get(normalized, {}).get(name, [])
        return [
            item for item in candidates if _is_visible_from(item, ctx.module_path, ctx.crate_root)
        ]

    def _lookup_via_globs(
        self, name: str, glob_modules: list[str], ctx: _NameContext
    ) -> list[_ParsedItem] | None:
        """通过 glob 导入的模块查找名字；唯一命中返回列表，歧义返回 None，未命中返回空列表。"""
        found: list[_ParsedItem] = []
        seen: set[int] = set()
        pending_globs = list(glob_modules)
        visited_globs: set[str] = set()
        while pending_globs:
            glob_module = pending_globs.pop(0)
            normalized = self._normalize_module_path(glob_module)
            if normalized in visited_globs:
                continue
            visited_globs.add(normalized)
            for item in self._visible_module_items(normalized, name, ctx):
                if id(item) not in seen:
                    seen.add(id(item))
                    found.append(item)
            alias = self.module_reexports.get(normalized, {}).get(name)
            if alias is not None and alias[0] == "item":
                item = alias[1]
                if id(item) not in seen:
                    seen.add(id(item))
                    found.append(item)
            pending_globs.extend(self.module_reexport_globs.get(normalized, []))
        if len(found) == 1:
            return found
        if len(found) > 1:
            return None
        return []

    def _lookup_nested_items(self, name: str, scope_item: _ParsedItem | None) -> list[_ParsedItem]:
        """在函数/方法体的嵌套条目作用域链里查找名字（最近的块优先）。"""
        current = scope_item
        depth = 0
        while current is not None and depth < 16:
            depth += 1
            if current.kind not in ("fn", "method"):
                return []
            children = self.items_by_parent.get(current.id, {}).get(name, [])
            children = [
                child for child in children if not child.is_module_level and child.kind != "mod"
            ]
            if children:
                return children
            parent = current.parent_item
            if parent is not None and parent.kind in ("fn", "method"):
                current = parent
            else:
                current = None
        return []

    def _lookup_short_name(self, name: str, ctx: _NameContext) -> list[_ParsedItem]:
        """按“本 crate（再本文件）优先、其次全仓库唯一”的顺序做短名查找。"""
        candidates = self.short_names_by_crate.get(ctx.crate_root, {}).get(name, [])
        if candidates:
            if len(candidates) > 1:
                same_file = [item for item in candidates if item.file == ctx.file]
                if same_file:
                    candidates = same_file
            if len(candidates) == 1:
                return candidates
            return []
        candidates = self.short_names_all.get(name, [])
        if len(candidates) == 1:
            return candidates
        return []

    def _resolve_first_segment(
        self, name: str, ctx: _NameContext
    ) -> tuple[tuple[str, Any] | None, list[_ParsedItem]]:
        """解析路径的起始段：子模块、模块条目、glob 导入或嵌套局部条目。"""
        module_path = self._normalize_module_path(ctx.module_path)
        children = self.module_children.get(module_path, {})
        child = children.get(name)
        if child is not None:
            visibility = self.module_child_visibility.get((module_path, name), "private")
            if _module_is_visible_from(
                child,
                module_path,
                visibility,
                module_path,
                ctx.crate_root,
                self.module_crate_root,
            ):
                return ("module", child), []
        items = self._visible_module_items(module_path, name, ctx)
        if items:
            return ("item", items[0]), items
        alias = self.module_aliases.get(module_path, {}).get(name)
        if alias is not None:
            return alias, ([alias[1]] if alias[0] == "item" else [])
        glob_items = self._lookup_via_globs(name, ctx.globs, ctx)
        if glob_items:
            return ("item", glob_items[0]), glob_items
        return None, []

    def _walk_path(
        self, segments: list[str], ctx: _NameContext, absolute: bool = False
    ) -> tuple[tuple[str, Any] | None, list[_ParsedItem]]:
        """解析一条路径；返回最终状态与路径上解析出的条目引用列表。

        状态为 ("module", module_path) 或 ("item", _ParsedItem)。路径中断时返回 None 与
        已解析出的前缀条目引用（例如 Type::missing 仍记下 Type 的引用）。
        """
        if not segments:
            return None, []
        resolved: list[_ParsedItem] = []
        index = 0
        state: tuple[str, Any] | None = None
        first = segments[0]
        if absolute:
            root = self.crate_root_map.get(first)
            if root is None and first == ctx.self_target_ident:
                root = ctx.crate_root
            if root is None:
                return None, []
            state = ("module", root)
            index = 1
        elif first == "crate":
            state = ("module", ctx.crate_root)
            index = 1
        elif first == "self":
            state = ("module", ctx.module_path)
            index = 1
        elif first == "super":
            current = ctx.module_path
            while index < len(segments) and segments[index] == "super":
                parent = self.module_parent.get(self._normalize_module_path(current))
                if parent is None:
                    return None, resolved
                current = parent
                index += 1
            state = ("module", current)
        elif first == "Self":
            if ctx.self_parent_item is not None:
                state = ("item", ctx.self_parent_item)
            index = 1
        else:
            alias = ctx.aliases.get(first)
            if alias is not None:
                state = alias
                if state[0] == "item":
                    resolved.append(state[1])
                index = 1
            elif first == ctx.self_target_ident:
                state = ("module", ctx.crate_root)
                index = 1
            elif first in self.crate_root_map:
                state = ("module", self.crate_root_map[first])
                index = 1
            else:
                nested = (
                    self._lookup_nested_items(first, ctx.scope_item)
                    if ctx.scope_item is not None
                    else []
                )
                if nested:
                    resolved.extend(nested)
                    state = ("item", nested[0])
                    index = 1
                else:
                    state, items = self._resolve_first_segment(first, ctx)
                    if state is None:
                        if first in self.external_crate_idents:
                            return None, resolved
                        short_items = self._lookup_short_name(first, ctx)
                        if not short_items:
                            return None, resolved
                        resolved.extend(short_items)
                        state = ("item", short_items[0])
                        index = 1
                    else:
                        resolved.extend(items)
                        index = 1
        while index < len(segments) and state is not None:
            segment = segments[index]
            if state[0] == "module":
                normalized_module = self._normalize_module_path(state[1])
                child = self.module_children.get(normalized_module, {}).get(segment)
                if child is not None:
                    visibility = self.module_child_visibility.get(
                        (normalized_module, segment), "private"
                    )
                    if _module_is_visible_from(
                        child,
                        normalized_module,
                        visibility,
                        ctx.module_path,
                        ctx.crate_root,
                        self.module_crate_root,
                    ):
                        state = ("module", child)
                        index += 1
                        continue
                items = self._visible_module_items(normalized_module, segment, ctx)
                if items:
                    resolved.extend(items)
                    state = ("item", items[0])
                    index += 1
                    continue
                if normalized_module == self._normalize_module_path(ctx.module_path):
                    alias = self.module_aliases.get(normalized_module, {}).get(segment)
                    if alias is not None:
                        state = alias
                        if state[0] == "item":
                            resolved.append(state[1])
                        index += 1
                        continue
                reexport = self.module_reexports.get(normalized_module, {}).get(segment)
                if reexport is not None:
                    state = reexport
                    if state[0] == "item":
                        resolved.append(state[1])
                    index += 1
                    continue
                glob_items = self._lookup_via_globs(
                    segment, self.module_reexport_globs.get(normalized_module, []), ctx
                )
                if glob_items:
                    resolved.extend(glob_items)
                    state = ("item", glob_items[0])
                    index += 1
                    continue
                return None, resolved
            parent_item: _ParsedItem = state[1]
            children = self.items_by_parent.get(parent_item.id, {}).get(segment, [])
            associated = [
                child
                for child in children
                if not child.is_module_level and child.kind != "mod" and child is not parent_item
            ]
            if not associated:
                return None, resolved
            resolved.extend(associated)
            state = ("item", associated[0])
            index += 1
        if index < len(segments):
            return None, resolved
        return state, resolved

    def _enclosing_self_type(self, item: _ParsedItem) -> _ParsedItem | None:
        """找到条目的 Self 指向的具体类型（trait 声明/外部类型实现的 Self 不解析）。"""
        current: _ParsedItem | None = item
        depth = 0
        while current is not None and depth < 8:
            depth += 1
            if current.kind == "trait":
                return None
            if current.kind in ("struct", "enum", "union"):
                return current
            current = current.parent_item
        return None

    def _resolve_method_call(
        self, name: str, receiver_is_self: bool, source: _ParsedItem, ctx: _NameContext
    ) -> list[_ParsedItem]:
        """解析点方法调用：self.x() 优先按 impl 父类型，其余按同文件/同 crate/全局唯一方法。"""
        if receiver_is_self:
            parent = self._enclosing_self_type(source)
            if (
                parent is None
                and source.parent_item is not None
                and source.parent_item.kind == "trait"
            ):
                parent = source.parent_item
            if parent is None:
                return []
            candidates = [
                child
                for child in self.items_by_parent.get(parent.id, {}).get(name, [])
                if child.kind == "method"
            ]
            return candidates if len(candidates) == 1 else []
        candidates = self.method_short_names.get(name, [])
        if not candidates:
            return []
        same_file = [item for item in candidates if item.file == ctx.file]
        if len(same_file) == 1:
            return same_file
        if len(same_file) > 1:
            return []
        same_crate = [item for item in candidates if item.crate_root == ctx.crate_root]
        if len(same_crate) == 1:
            return same_crate
        if len(same_crate) > 1:
            return []
        if len(candidates) == 1:
            return candidates
        return []

    def _resolve_bare_item(
        self, name: str, ctx: _NameContext, kind_filter: str | None = None
    ) -> list[_ParsedItem]:
        """按名字解析条目（宏调用、限定路径方法回退用），支持按 kind 过滤。"""

        def matches(item: _ParsedItem) -> bool:
            """kind 过滤。"""
            return kind_filter is None or item.kind == kind_filter

        if name in ctx.aliases:
            state = ctx.aliases[name]
            if state[0] == "item" and matches(state[1]):
                return [state[1]]
            return []
        nested = (
            self._lookup_nested_items(name, ctx.scope_item) if ctx.scope_item is not None else []
        )
        nested = [item for item in nested if matches(item)]
        if nested:
            return nested
        items = [
            item for item in self._visible_module_items(ctx.module_path, name, ctx) if matches(item)
        ]
        if items:
            return items
        glob_items = self._lookup_via_globs(name, ctx.globs, ctx)
        if glob_items is None:
            return []
        filtered_globs = [item for item in glob_items if matches(item)]
        if filtered_globs:
            return filtered_globs
        candidates = [
            item
            for item in self.short_names_by_crate.get(ctx.crate_root, {}).get(name, [])
            if matches(item)
        ]
        if candidates:
            if len(candidates) > 1:
                same_file = [item for item in candidates if item.file == ctx.file]
                if same_file:
                    candidates = same_file
            if len(candidates) == 1:
                return candidates
            return []
        candidates = [item for item in self.short_names_all.get(name, []) if matches(item)]
        if len(candidates) == 1:
            return candidates
        return []

    def _resolve_macro_occurrence(
        self, occurrence: _Occurrence, ctx: _NameContext
    ) -> list[_ParsedItem]:
        """解析宏调用路径（foo! 或 crate::foo!），只接受宏条目。"""
        if len(occurrence.segments) == 1:
            return self._resolve_bare_item(occurrence.segments[0], ctx, kind_filter="macro")
        state, resolved_items = self._walk_path(list(occurrence.segments), ctx)
        if state is not None and state[0] == "item" and state[1].kind == "macro":
            return [state[1]]
        macros = [item for item in resolved_items if item.kind == "macro"]
        return macros[-1:] if macros else []

    def _resolve_all_references(self) -> None:
        """对全部条目的出现位置做名称解析，生成 item -> item 的 reference 边。"""
        for item in self.items:
            for group in item.occurrence_groups:
                source = group.source_item
                local_key = group.local_aliases_key
                module_aliases = self.module_aliases.get(group.module_path, {})
                if local_key is not None and self.item_local_aliases.get(local_key):
                    aliases = dict(module_aliases)
                    aliases.update(self.item_local_aliases[local_key])
                    globs = list(self.module_globs.get(group.module_path, [])) + list(
                        self.item_local_globs.get(local_key, [])
                    )
                else:
                    aliases = module_aliases
                    globs = list(self.module_globs.get(group.module_path, []))
                meta = self.module_meta.get(self._normalize_module_path(group.module_path))
                self_target_ident = (
                    meta.target_ident
                    if meta is not None
                    else self.file_target_ident.get(group.file, "")
                )
                ctx = _NameContext(
                    module_path=group.module_path,
                    crate_root=group.crate_root,
                    file=group.file,
                    aliases=aliases,
                    globs=globs,
                    self_target_ident=self_target_ident,
                    scope_item=source if group.allow_scope_chain else None,
                    self_parent_item=self._enclosing_self_type(source),
                )
                for occurrence in group.occurrences:
                    if occurrence.kind == "method":
                        targets = self._resolve_method_call(
                            occurrence.segments[0], occurrence.receiver_is_self, source, ctx
                        )
                    elif occurrence.qualified_after_angle:
                        targets = self._resolve_method_call(
                            occurrence.segments[0], False, source, ctx
                        )
                    elif occurrence.is_macro:
                        targets = self._resolve_macro_occurrence(occurrence, ctx)
                    else:
                        _, resolved_items = self._walk_path(
                            list(occurrence.segments), ctx, absolute=occurrence.absolute
                        )
                        targets = resolved_items
                    for target in targets:
                        if target is source or target.kind == "mod":
                            continue
                        self._add_edge(source.id, target.id, "reference", 1)

    # ---- 输出 JSON ----------------------------------------------------------

    def _line_count(self, file_rel: str) -> int:
        """文件总行数。"""
        return len(self.sources.get(file_rel, "").splitlines())

    def _build_graph_dictionary(self) -> dict[str, Any]:
        """把内部状态序列化成稳定的图字典（files / items / edges / summary）。"""
        files: list[dict[str, Any]] = []
        for file_rel in sorted(self.file_module):
            files.append(
                {
                    "id": _file_id(file_rel),
                    "path": file_rel,
                    "lines": self._line_count(file_rel),
                    "crate": self.file_crate.get(file_rel, ""),
                    "module": self.file_module.get(file_rel, ""),
                    "item_count": len(self.items_by_file.get(file_rel, [])),
                    "is_test_file": bool(self.file_test.get(file_rel, False)),
                }
            )
        items: list[dict[str, Any]] = []
        for item in self.items:
            lines = item.end_line - item.line + 1
            items.append(
                {
                    "id": item.id,
                    "name": item.name,
                    "qualified_name": item.qualified_name,
                    "kind": item.kind,
                    "file": item.file,
                    "line": item.line,
                    "end_line": item.end_line,
                    "lines": lines,
                    "visibility": item.visibility,
                    "attributes": [attribute.text for attribute in item.attributes],
                    "is_test": item.is_test,
                    "parent": item.parent,
                    "crate": item.crate,
                    "module": item.module,
                    "is_trait_impl_method": item.is_trait_impl_method,
                    "is_trait_impl_member": item.is_trait_impl_member,
                    "trait_name": item.trait_name,
                }
            )
        edges: list[dict[str, Any]] = []
        for (source, target, kind), count in sorted(
            self.edge_counts.items(), key=lambda entry: (entry[0][2], entry[0][0], entry[0][1])
        ):
            edges.append({"source": source, "target": target, "kind": kind, "count": count})

        by_kind: dict[str, int] = defaultdict(int)
        by_visibility: dict[str, int] = defaultdict(int)
        edge_kind_counts: dict[str, int] = defaultdict(int)
        for item in items:
            by_kind[item["kind"]] += 1
            by_visibility[item["visibility"]] += 1
        for edge in edges:
            edge_kind_counts[edge["kind"]] += 1
        file_items = {file_entry["id"]: file_entry for file_entry in files}
        file_import_edges = 0
        file_module_edges = 0
        item_file_by_id = {item["id"]: item["file"] for item in items}
        reference_file_pairs: set[tuple[str, str]] = set()
        for edge in edges:
            if edge["source"] in file_items and edge["target"] in file_items:
                if edge["kind"] in ("import", "reexport"):
                    file_import_edges += 1
                elif edge["kind"] == "module":
                    file_module_edges += 1
            elif edge["kind"] == "reference":
                source_file = item_file_by_id.get(edge["source"])
                target_file = item_file_by_id.get(edge["target"])
                if (
                    source_file is not None
                    and target_file is not None
                    and source_file != target_file
                ):
                    reference_file_pairs.add((source_file, target_file))
        file_reference_edges = len(reference_file_pairs)
        import_edge_count = edge_kind_counts["import"] + edge_kind_counts["reexport"]
        reference_edges = [edge for edge in edges if edge["kind"] == "reference"]
        summary: dict[str, Any] = {
            "node_count": len(files) + len(items),
            "edge_count": len(edges),
            "file_count": len(files),
            "item_count": len(items),
            "module_count": len(self.module_meta),
            "crate_count": len({file_entry["crate"] for file_entry in files}),
            "total_lines": sum(file_entry["lines"] for file_entry in files),
            "contains_edge_count": edge_kind_counts["contains"],
            "module_edge_count": edge_kind_counts["module"],
            "impl_edge_count": edge_kind_counts["impl"],
            "import_edge_count": import_edge_count,
            "reexport_edge_count": edge_kind_counts["reexport"],
            "reference_edge_count": edge_kind_counts["reference"],
            "reference_occurrence_count": sum(edge["count"] for edge in reference_edges),
            "file_import_edge_count": file_import_edges,
            "file_module_edge_count": file_module_edges,
            "file_reference_edge_count": file_reference_edges,
            "test_file_count": sum(1 for file_entry in files if file_entry["is_test_file"]),
            "test_item_count": sum(1 for item in items if item["is_test"]),
            "by_kind": dict(sorted(by_kind.items())),
            "by_visibility": dict(sorted(by_visibility.items())),
            "edge_kind_counts": dict(sorted(edge_kind_counts.items())),
        }
        return {
            "schema_version": SCHEMA_VERSION,
            "tool": "gelv-review/rust-graph",
            "files": files,
            "items": items,
            "edges": edges,
            "summary": summary,
        }

    def build(self) -> dict[str, Any]:
        """执行完整扫描流程并返回图字典。"""
        self._load_inputs()
        self._discover_targets()
        self._discover_module_tree()
        self._parse_all_files()
        self._finalize_items()
        self._build_structural_edges()
        self._resolve_all_uses()
        self._resolve_all_references()
        return self._build_graph_dictionary()


def build_repository_graph(repo_root: Path) -> dict[str, Any]:
    """扫描仓库并返回图字典（files/items/edges/summary），不写出任何文件。"""
    return _RepositoryGraphBuilder(Path(repo_root)).build()


def _escape_html(value: Any) -> str:
    """HTML 转义，防止路径/名称破坏页面结构。"""
    return html.escape(str(value), quote=True)


def _html_table(headers: list[str], rows: list[list[Any]], empty_text: str = "暂无数据") -> str:
    """把表头与行渲染成简单的 HTML 表格。"""
    head = "".join(f"<th>{_escape_html(header)}</th>" for header in headers)
    if not rows:
        body = (
            f'<tr><td colspan="{len(headers)}" class="muted">{_escape_html(empty_text)}</td></tr>'
        )
    else:
        body = "".join(
            "<tr>" + "".join(f"<td>{cell}</td>" for cell in row) + "</tr>" for row in rows
        )
    return f'<table class="data-table"><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table>'


def _build_graph_page_payload(graph: dict[str, Any]) -> dict[str, Any]:
    """从完整图字典裁剪出 HTML 页面需要的数据（只含文件级边、排行与指标）。"""
    files = graph["files"]
    items = graph["items"]
    edges = graph["edges"]
    path_to_index = {entry["path"]: index for index, entry in enumerate(files)}
    item_by_id = {item["id"]: item for item in items}
    file_edge_counts: dict[tuple[int, int, str], int] = {}
    for edge in edges:
        source_kind = edge["source"].split(":", 1)[0]
        target_kind = edge["target"].split(":", 1)[0]
        if source_kind != "file" or target_kind != "file":
            continue
        source_path = edge["source"].split(":", 1)[1]
        target_path = edge["target"].split(":", 1)[1]
        source_index = path_to_index.get(source_path)
        target_index = path_to_index.get(target_path)
        if source_index is None or target_index is None or source_index == target_index:
            continue
        kind = edge["kind"]
        if kind in ("import", "reexport"):
            key = (source_index, target_index, "import")
            file_edge_counts[key] = file_edge_counts.get(key, 0) + int(edge["count"])
        elif kind == "module":
            key = (source_index, target_index, "module")
            file_edge_counts[key] = file_edge_counts.get(key, 0) + 1
    for edge in edges:
        if edge["kind"] != "reference":
            continue
        source_item = item_by_id.get(edge["source"])
        target_item = item_by_id.get(edge["target"])
        if source_item is None or target_item is None:
            continue
        source_index = path_to_index.get(source_item["file"])
        target_index = path_to_index.get(target_item["file"])
        if source_index is None or target_index is None or source_index == target_index:
            continue
        key = (source_index, target_index, "reference")
        file_edge_counts[key] = file_edge_counts.get(key, 0) + int(edge["count"])
    page_edges: list[dict[str, Any]] = [
        {"source": source, "target": target, "kind": kind, "count": count}
        for (source, target, kind), count in sorted(
            file_edge_counts.items(), key=lambda entry: (entry[0][2], entry[0][0], entry[0][1])
        )
    ]

    import_in_sources: dict[int, set[int]] = defaultdict(set)
    import_out_targets: dict[int, set[int]] = defaultdict(set)
    import_in_counts: dict[int, int] = defaultdict(int)
    import_out_counts: dict[int, int] = defaultdict(int)
    reference_in_sources: dict[int, set[int]] = defaultdict(set)
    reference_out_targets: dict[int, set[int]] = defaultdict(set)
    reference_in_counts: dict[int, int] = defaultdict(int)
    reference_out_counts: dict[int, int] = defaultdict(int)
    for edge in page_edges:
        source = edge["source"]
        target = edge["target"]
        if edge["kind"] == "import":
            import_in_sources[target].add(source)
            import_out_targets[source].add(target)
            import_in_counts[target] += edge["count"]
            import_out_counts[source] += edge["count"]
        elif edge["kind"] == "reference":
            reference_in_sources[target].add(source)
            reference_out_targets[source].add(target)
            reference_in_counts[target] += edge["count"]
            reference_out_counts[source] += edge["count"]

    largest_file = max(files, key=lambda entry: (entry["lines"], entry["path"])) if files else None
    most_depended_file = (
        max(
            range(len(files)),
            key=lambda index: (
                len(import_in_sources.get(index, ())),
                import_in_counts.get(index, 0),
                -index,
            ),
        )
        if files
        else None
    )
    most_depending_file = (
        max(
            range(len(files)),
            key=lambda index: (
                len(import_out_targets.get(index, ())),
                import_out_counts.get(index, 0),
                -index,
            ),
        )
        if files
        else None
    )
    metrics = {
        "file_count": len(files),
        "item_count": len(items),
        "edge_count": len(edges),
        "total_lines": sum(entry["lines"] for entry in files),
        "crate_count": len({entry["crate"] for entry in files}),
        "file_import_edge_count": sum(1 for edge in page_edges if edge["kind"] == "import"),
        "file_reference_edge_count": sum(1 for edge in page_edges if edge["kind"] == "reference"),
        "file_module_edge_count": sum(1 for edge in page_edges if edge["kind"] == "module"),
        "largest_file": (
            {"path": largest_file["path"], "lines": largest_file["lines"]} if largest_file else None
        ),
        "most_depended_on_file": (
            {
                "path": files[most_depended_file]["path"],
                "sources": len(import_in_sources.get(most_depended_file, ())),
                "edges": import_in_counts.get(most_depended_file, 0),
            }
            if most_depended_file is not None
            else None
        ),
        "most_depending_file": (
            {
                "path": files[most_depending_file]["path"],
                "targets": len(import_out_targets.get(most_depending_file, ())),
                "edges": import_out_counts.get(most_depending_file, 0),
            }
            if most_depending_file is not None
            else None
        ),
    }

    referenced_by: dict[str, set[str]] = defaultdict(set)
    reference_counts: dict[str, int] = defaultdict(int)
    for edge in edges:
        if edge["kind"] != "reference" or edge["source"] == edge["target"]:
            continue
        reference_counts[edge["target"]] += int(edge["count"])
        referenced_by[edge["target"]].add(edge["source"])
    most_referenced_items = []
    for target_item_id, count in sorted(
        reference_counts.items(),
        key=lambda entry: (
            -entry[1],
            -len(referenced_by.get(entry[0], ())),
            item_by_id.get(entry[0], {}).get("qualified_name", entry[0]),
        ),
    )[:15]:
        item = item_by_id.get(target_item_id)
        if item is None:
            continue
        most_referenced_items.append(
            {
                "qualified_name": item["qualified_name"],
                "kind": item["kind"],
                "file": item["file"],
                "line": item["line"],
                "reference_count": count,
                "referenced_by": len(referenced_by.get(target_item_id, ())),
            }
        )
    largest_items = [
        {
            "qualified_name": item["qualified_name"],
            "kind": item["kind"],
            "file": item["file"],
            "line": item["line"],
            "end_line": item["end_line"],
            "lines": item["lines"],
            "visibility": item["visibility"],
        }
        for item in sorted(
            items, key=lambda entry: (-entry["lines"], entry["file"], entry["line"])
        )[:15]
    ]
    largest_files = [
        {
            "path": entry["path"],
            "lines": entry["lines"],
            "item_count": entry["item_count"],
            "crate": entry["crate"],
        }
        for entry in sorted(files, key=lambda entry: (-entry["lines"], entry["path"]))[:20]
    ]
    most_depended_on_files = [
        {
            "path": files[index]["path"],
            "lines": files[index]["lines"],
            "item_count": files[index]["item_count"],
            "import_sources": len(import_in_sources.get(index, ())),
            "import_edges": import_in_counts.get(index, 0),
            "reference_sources": len(reference_in_sources.get(index, ())),
            "reference_edges": reference_in_counts.get(index, 0),
        }
        for index in sorted(
            range(len(files)),
            key=lambda index: (
                -len(import_in_sources.get(index, ())),
                -import_in_counts.get(index, 0),
                -len(reference_in_sources.get(index, ())),
                files[index]["path"],
            ),
        )[:20]
    ]
    return {
        "files": [
            {
                "path": entry["path"],
                "lines": entry["lines"],
                "crate": entry["crate"],
                "module": entry["module"],
                "item_count": entry["item_count"],
                "is_test_file": entry["is_test_file"],
            }
            for entry in files
        ],
        "edges": page_edges,
        "metrics": metrics,
        "rankings": {
            "most_referenced_items": most_referenced_items,
            "largest_items": largest_items,
            "largest_files": largest_files,
            "most_depended_on_files": most_depended_on_files,
            "dead_code_href": "../dead-code/index.html",
        },
    }


_GRAPH_PAGE_STYLE = """
:root { color-scheme: light; }
* { box-sizing: border-box; }
body { margin: 0; font-family: "Segoe UI", "Microsoft YaHei", "PingFang SC", sans-serif; background: #f4f6fb; color: #1e293b; }
a { color: #2563eb; }
.page-header { display: flex; justify-content: space-between; align-items: flex-end; gap: 16px; padding: 24px 32px 12px; }
.page-header h1 { margin: 0; font-size: 26px; letter-spacing: 1px; }
.subtitle { margin: 6px 0 0; color: #64748b; font-size: 13px; }
.nav-link { display: inline-block; padding: 8px 14px; border-radius: 8px; background: #1e293b; color: #f8fafc; text-decoration: none; font-size: 13px; white-space: nowrap; }
main { max-width: 1500px; margin: 0 auto; padding: 12px 24px 48px; }
.metric-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: 12px; margin-bottom: 18px; }
.metric-card { background: #ffffff; border: 1px solid #e2e8f0; border-radius: 12px; padding: 14px 16px; box-shadow: 0 1px 2px rgba(15,23,42,0.04); min-width: 0; }
.metric-label { color: #64748b; font-size: 12px; }
.metric-value { font-size: 24px; font-weight: 700; margin-top: 4px; overflow-wrap: anywhere; }
.metric-value.small { font-size: 13px; line-height: 1.5; font-weight: 600; }
.metric-detail { color: #64748b; font-size: 12px; margin-top: 4px; overflow-wrap: anywhere; }
.graph-layout { display: grid; grid-template-columns: minmax(0, 1fr) 340px; gap: 14px; margin-bottom: 18px; }
@media (max-width: 1100px) { .graph-layout { grid-template-columns: 1fr; } }
.graph-panel, .detail-panel, .card { background: #ffffff; border: 1px solid #e2e8f0; border-radius: 12px; padding: 14px; }
.toolbar { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin-bottom: 10px; font-size: 13px; }
.toolbar input[type=search] { border: 1px solid #cbd5e1; border-radius: 8px; padding: 6px 10px; min-width: 220px; font-size: 13px; }
.toolbar label { display: inline-flex; align-items: center; gap: 4px; cursor: pointer; }
.toolbar button { border: 1px solid #cbd5e1; background: #f8fafc; border-radius: 8px; padding: 6px 12px; cursor: pointer; font-size: 13px; }
.toolbar .spacer { flex: 1; }
.legend { display: inline-flex; gap: 10px; align-items: center; color: #64748b; font-size: 12px; }
.legend-dot { display: inline-block; width: 10px; height: 10px; border-radius: 3px; margin-right: 4px; vertical-align: -1px; }
.canvas-wrap { border-radius: 10px; overflow: hidden; border: 1px solid #1e293b; }
#graph-canvas { display: block; width: 100%; height: 680px; }
.hint { color: #64748b; font-size: 12px; margin: 8px 0 0; }
.detail-panel { min-height: 300px; max-height: 800px; overflow-y: auto; font-size: 13px; }
.detail-panel h2 { font-size: 16px; margin: 0 0 10px; }
.detail-panel h3 { font-size: 13px; margin: 14px 0 6px; color: #334155; }
.detail-path { font-family: Consolas, monospace; font-size: 12px; background: #f1f5f9; padding: 6px 8px; border-radius: 6px; overflow-wrap: anywhere; }
.detail-meta { display: grid; grid-template-columns: 84px 1fr; gap: 4px 8px; margin: 10px 0 0; }
.detail-meta dt { color: #64748b; }
.detail-meta dd { margin: 0; overflow-wrap: anywhere; }
.edge-list { list-style: none; padding: 0; margin: 0; }
.edge-list li { margin-bottom: 4px; padding: 4px 0; border-bottom: 1px dashed #e2e8f0; overflow-wrap: anywhere; }
.neighbour-link { border: 0; background: none; color: #2563eb; cursor: pointer; padding: 0; font: inherit; text-align: left; }
.kind-badge { display: inline-block; padding: 1px 6px; border-radius: 999px; font-size: 11px; color: #ffffff; }
.kind-import { background: #4f8ef7; }
.kind-reference { background: #d98a1f; }
.kind-module { background: #2fa77a; }
.muted { color: #64748b; }
.ranking-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; margin-bottom: 18px; }
.table-grid { display: grid; grid-template-columns: 1fr 1fr; gap: 14px; }
@media (max-width: 1100px) { .ranking-grid, .table-grid { grid-template-columns: 1fr; } }
.card h2 { font-size: 16px; margin: 0 0 10px; }
.data-table { width: 100%; border-collapse: collapse; font-size: 12px; }
.data-table th { text-align: left; color: #64748b; font-weight: 600; border-bottom: 1px solid #cbd5e1; padding: 6px 8px; white-space: nowrap; }
.data-table td { border-bottom: 1px solid #eef2f7; padding: 6px 8px; vertical-align: top; overflow-wrap: anywhere; }
.data-table td.num, .data-table th.num { text-align: right; white-space: nowrap; }
.data-table tr:hover td { background: #f8fafc; }
.code { font-family: Consolas, "Cascadia Mono", monospace; font-size: 11px; }
.dead-link { display: inline-block; margin-top: 8px; padding: 8px 14px; border-radius: 8px; background: #dc2626; color: #ffffff; text-decoration: none; font-size: 13px; }
.limit-list { margin: 8px 0 0; padding-left: 20px; color: #475569; font-size: 12px; line-height: 1.7; }
"""

_GRAPH_PAGE_SCRIPT = r"""
(function () {
  var DATA = window.__GRAPH_DATA__;
  var files = DATA.files;
  var edges = DATA.edges;
  var canvas = document.getElementById('graph-canvas');
  if (!canvas) { return; }
  var ctx = canvas.getContext('2d');
  var detail = document.getElementById('detail-panel');
  var searchInput = document.getElementById('search-input');
  var kindInputs = Array.prototype.slice.call(document.querySelectorAll('input[data-kind]'));
  var resetButton = document.getElementById('reset-button');
  var W = 1200;
  var H = 780;
  var KIND_COLORS = { import: '#4f8ef7', reference: '#f0a23c', module: '#3fbf8f' };
  var KIND_LABELS = { import: '导入', reference: '引用', module: '模块' };
  var n = files.length;

  function hashColor(text) {
    var hash = 0;
    for (var i = 0; i < text.length; i++) { hash = (hash * 31 + text.charCodeAt(i)) >>> 0; }
    return 'hsl(' + (hash % 360) + ', 62%, 58%)';
  }
  var nodes = files.map(function (f, index) {
    var angle = (index / Math.max(1, n)) * Math.PI * 2;
    var base = f.crate + '|' + f.path.split('/').slice(0, -1).join('/');
    return {
      index: index,
      path: f.path,
      lines: f.lines,
      crate: f.crate,
      module: f.module,
      itemCount: f.item_count,
      isTest: f.is_test_file,
      color: hashColor(base),
      x: W / 2 + Math.cos(angle) * 320,
      y: H / 2 + Math.sin(angle) * 320,
      radius: Math.max(4, Math.min(24, 3 + Math.sqrt(f.lines) * 0.55)),
      label: f.path.split('/').pop()
    };
  });
  var linkEntries = edges.filter(function (e) { return e.source !== e.target; });

  function simulate() {
    var iterations = 80;
    var iter, i, j, k;
    for (iter = 0; iter < iterations; iter++) {
      for (i = 0; i < n; i++) { nodes[i].vx = 0; nodes[i].vy = 0; }
      for (i = 0; i < n; i++) {
        var a = nodes[i];
        for (j = i + 1; j < n; j++) {
          var b = nodes[j];
          var dx = a.x - b.x;
          var dy = a.y - b.y;
          var d2 = dx * dx + dy * dy;
          if (d2 < 1) { dx = 0.5 + (i - j) * 0.001; dy = 0.5; d2 = dx * dx + dy * dy; }
          var d = Math.sqrt(d2);
          var force = 1400 / d2;
          var fx = dx / d * force;
          var fy = dy / d * force;
          a.vx += fx; a.vy += fy; b.vx -= fx; b.vy -= fy;
        }
      }
      for (k = 0; k < linkEntries.length; k++) {
        var e = linkEntries[k];
        var sa = nodes[e.source];
        var sb = nodes[e.target];
        var ex = sb.x - sa.x;
        var ey = sb.y - sa.y;
        var dist = Math.max(1, Math.sqrt(ex * ex + ey * ey));
        var targetLength = e.kind === 'module' ? 150 : 105;
        var strength = e.kind === 'module' ? 0.05 : 0.012;
        var pull = (dist - targetLength) * strength;
        var pfx = ex / dist * pull;
        var pfy = ey / dist * pull;
        sa.vx += pfx; sa.vy += pfy; sb.vx -= pfx; sb.vy -= pfy;
      }
      for (i = 0; i < n; i++) {
        var node = nodes[i];
        node.vx += (W / 2 - node.x) * 0.002;
        node.vy += (H / 2 - node.y) * 0.002;
        if (node.vx > 30) { node.vx = 30; }
        if (node.vx < -30) { node.vx = -30; }
        if (node.vy > 30) { node.vy = 30; }
        if (node.vy < -30) { node.vy = -30; }
        node.x += node.vx;
        node.y += node.vy;
        if (node.x < 20) { node.x = 20; }
        if (node.x > W - 20) { node.x = W - 20; }
        if (node.y < 20) { node.y = 20; }
        if (node.y > H - 20) { node.y = H - 20; }
      }
    }
  }
  simulate();

  var filters = { import: true, reference: true, module: true };
  var query = '';
  var hoveredIndex = -1;
  var selectedIndex = -1;
  var view = { scale: 1, offsetX: 0, offsetY: 0 };
  var deviceScale = 1;

  function visibleEdges() {
    return linkEntries.filter(function (e) { return filters[e.kind]; });
  }
  function searchMatches(node) {
    if (!query) { return true; }
    var q = query.toLowerCase();
    return node.path.toLowerCase().indexOf(q) !== -1 || node.crate.toLowerCase().indexOf(q) !== -1 || node.module.toLowerCase().indexOf(q) !== -1;
  }
  function computeView() {
    var rect = canvas.getBoundingClientRect();
    var cssWidth = Math.max(320, rect.width);
    var cssHeight = Math.max(320, rect.height);
    var minX = Infinity, maxX = -Infinity, minY = Infinity, maxY = -Infinity;
    for (var i = 0; i < n; i++) {
      var node = nodes[i];
      minX = Math.min(minX, node.x - node.radius);
      maxX = Math.max(maxX, node.x + node.radius);
      minY = Math.min(minY, node.y - node.radius);
      maxY = Math.max(maxY, node.y + node.radius);
    }
    if (!isFinite(minX)) { minX = 0; maxX = W; minY = 0; maxY = H; }
    var padding = 22;
    var scale = Math.min((cssWidth - padding * 2) / Math.max(1, maxX - minX), (cssHeight - padding * 2) / Math.max(1, maxY - minY));
    if (scale > 2.2) { scale = 2.2; }
    view.scale = scale;
    view.offsetX = (cssWidth - (maxX - minX) * scale) / 2 - minX * scale;
    view.offsetY = (cssHeight - (maxY - minY) * scale) / 2 - minY * scale;
  }
  function resizeCanvas() {
    var rect = canvas.getBoundingClientRect();
    deviceScale = window.devicePixelRatio || 1;
    canvas.width = Math.max(320, Math.floor(rect.width * deviceScale));
    canvas.height = Math.max(320, Math.floor(rect.height * deviceScale));
    computeView();
    draw();
  }
  function neighbours(activeIndex) {
    var set = {};
    set[activeIndex] = true;
    var es = visibleEdges();
    for (var i = 0; i < es.length; i++) {
      if (es[i].source === activeIndex) { set[es[i].target] = true; }
      if (es[i].target === activeIndex) { set[es[i].source] = true; }
    }
    return set;
  }
  function draw() {
    if (!ctx) { return; }
    ctx.setTransform(deviceScale, 0, 0, deviceScale, 0, 0);
    var cssWidth = canvas.width / deviceScale;
    var cssHeight = canvas.height / deviceScale;
    ctx.clearRect(0, 0, cssWidth, cssHeight);
    ctx.fillStyle = '#0f172a';
    ctx.fillRect(0, 0, cssWidth, cssHeight);
    var es = visibleEdges();
    var active = hoveredIndex >= 0 ? hoveredIndex : selectedIndex;
    var neighbourSet = active >= 0 ? neighbours(active) : null;
    var i, e;
    for (i = 0; i < es.length; i++) {
      e = es[i];
      var sa = nodes[e.source];
      var sb = nodes[e.target];
      var x1 = view.offsetX + sa.x * view.scale;
      var y1 = view.offsetY + sa.y * view.scale;
      var x2 = view.offsetX + sb.x * view.scale;
      var y2 = view.offsetY + sb.y * view.scale;
      var incident = active >= 0 && (e.source === active || e.target === active);
      ctx.strokeStyle = KIND_COLORS[e.kind] || '#94a3b8';
      ctx.globalAlpha = active >= 0 ? (incident ? 0.85 : 0.04) : (e.kind === 'reference' ? 0.1 : (e.kind === 'import' ? 0.18 : 0.3));
      ctx.lineWidth = incident ? Math.min(3, 1 + Math.log(1 + e.count)) : 0.7;
      ctx.beginPath();
      ctx.moveTo(x1, y1);
      ctx.lineTo(x2, y2);
      ctx.stroke();
    }
    ctx.globalAlpha = 1;
    for (i = 0; i < n; i++) {
      var node = nodes[i];
      var x = view.offsetX + node.x * view.scale;
      var y = view.offsetY + node.y * view.scale;
      var radius = Math.max(2.5, node.radius * view.scale);
      var matches = searchMatches(node);
      var dim = (query && !matches) || (neighbourSet && !neighbourSet[i]);
      ctx.globalAlpha = dim ? 0.18 : 1;
      ctx.beginPath();
      ctx.arc(x, y, radius, 0, Math.PI * 2);
      ctx.fillStyle = node.color;
      ctx.fill();
      ctx.lineWidth = i === selectedIndex ? 2.5 : (i === hoveredIndex ? 2 : ((query && matches) ? 1.6 : 0.6));
      ctx.strokeStyle = i === selectedIndex ? '#ffffff' : ((query && matches) ? '#fde68a' : 'rgba(15,23,42,0.85)');
      ctx.stroke();
    }
    ctx.globalAlpha = 1;
    var labelled = {};
    var ordered = nodes.slice().sort(function (a, b) { return b.lines - a.lines; });
    for (i = 0; i < Math.min(18, ordered.length); i++) { labelled[ordered[i].index] = true; }
    if (active >= 0) {
      labelled[active] = true;
      if (neighbourSet) {
        for (var key in neighbourSet) {
          if (Object.prototype.hasOwnProperty.call(neighbourSet, key)) { labelled[key] = true; }
        }
      }
    }
    if (query) {
      for (i = 0; i < n; i++) { if (searchMatches(nodes[i])) { labelled[i] = true; } }
    }
    ctx.font = '11px "Segoe UI", "Microsoft YaHei", sans-serif';
    ctx.textAlign = 'center';
    ctx.textBaseline = 'top';
    for (i = 0; i < n; i++) {
      if (!labelled[i]) { continue; }
      var nd = nodes[i];
      var lx = view.offsetX + nd.x * view.scale;
      var ly = view.offsetY + nd.y * view.scale + Math.max(2.5, nd.radius * view.scale) + 3;
      var label = nd.label.length > 30 ? nd.label.slice(0, 29) + '…' : nd.label;
      ctx.globalAlpha = ((query && !searchMatches(nd)) || (neighbourSet && !neighbourSet[i])) ? 0.25 : 0.95;
      ctx.fillStyle = '#e2e8f0';
      ctx.fillText(label, lx, ly);
    }
    ctx.globalAlpha = 1;
  }
  function hitTest(event) {
    var rect = canvas.getBoundingClientRect();
    var mx = event.clientX - rect.left;
    var my = event.clientY - rect.top;
    var best = -1;
    var bestDistance = Infinity;
    for (var i = 0; i < n; i++) {
      var node = nodes[i];
      var x = view.offsetX + node.x * view.scale;
      var y = view.offsetY + node.y * view.scale;
      var radius = Math.max(5, node.radius * view.scale + 4);
      var dx = mx - x;
      var dy = my - y;
      var d = Math.sqrt(dx * dx + dy * dy);
      if (d <= radius && d < bestDistance) { bestDistance = d; best = i; }
    }
    return best;
  }
  function escapeHtml(text) {
    return String(text).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  }
  function edgeListHtml(list, otherKey) {
    if (!list.length) { return '<p class="muted">无</p>'; }
    list = list.slice().sort(function (a, b) { return b.count - a.count; });
    var markup = '<ul class="edge-list">';
    for (var k = 0; k < Math.min(list.length, 200); k++) {
      var e = list[k];
      var other = nodes[e[otherKey]];
      markup += '<li><button type="button" class="neighbour-link" data-node="' + other.index + '">' + escapeHtml(other.path) + '</button> <span class="kind-badge kind-' + e.kind + '">' + KIND_LABELS[e.kind] + '</span> <span class="muted">×' + e.count + '</span></li>';
    }
    markup += '</ul>';
    if (list.length > 200) { markup += '<p class="muted">仅显示前 200 条，共 ' + list.length + ' 条。</p>'; }
    return markup;
  }
  function renderDetail(index) {
    if (index < 0) {
      detail.innerHTML = '<h2>文件详情</h2><p class="muted">把鼠标移到节点上或点击节点，查看路径、行数、条目数以及入边/出边列表。</p>';
      return;
    }
    var node = nodes[index];
    var incoming = [];
    var outgoing = [];
    var es = visibleEdges();
    for (var i = 0; i < es.length; i++) {
      var e = es[i];
      if (e.target === index) { incoming.push(e); }
      if (e.source === index) { outgoing.push(e); }
    }
    var markup = '<h2>文件详情</h2>';
    markup += '<div class="detail-path">' + escapeHtml(node.path) + '</div>';
    markup += '<dl class="detail-meta"><dt>crate</dt><dd>' + escapeHtml(node.crate) + '</dd><dt>模块</dt><dd>' + escapeHtml(node.module) + '</dd><dt>行数</dt><dd>' + node.lines + '</dd><dt>条目数</dt><dd>' + node.itemCount + '</dd><dt>测试文件</dt><dd>' + (node.isTest ? '是' : '否') + '</dd><dt>入边 / 出边</dt><dd>' + incoming.length + ' / ' + outgoing.length + '</dd></dl>';
    markup += '<h3>入边（' + incoming.length + '）</h3>' + edgeListHtml(incoming, 'source');
    markup += '<h3>出边（' + outgoing.length + '）</h3>' + edgeListHtml(outgoing, 'target');
    detail.innerHTML = markup;
    var links = detail.querySelectorAll('.neighbour-link');
    Array.prototype.forEach.call(links, function (button) {
      button.addEventListener('click', function () {
        selectedIndex = parseInt(button.getAttribute('data-node'), 10);
        draw();
        renderDetail(activeIndex());
      });
    });
  }
  function activeIndex() {
    return selectedIndex >= 0 ? selectedIndex : hoveredIndex;
  }
  function refreshDetail() {
    renderDetail(selectedIndex >= 0 ? selectedIndex : hoveredIndex);
  }
  canvas.addEventListener('mousemove', function (event) {
    var hit = hitTest(event);
    if (hit !== hoveredIndex) {
      hoveredIndex = hit;
      draw();
      refreshDetail();
    }
  });
  canvas.addEventListener('mouseleave', function () {
    if (hoveredIndex !== -1) { hoveredIndex = -1; draw(); refreshDetail(); }
  });
  canvas.addEventListener('click', function (event) {
    var hit = hitTest(event);
    selectedIndex = hit;
    draw();
    refreshDetail();
  });
  searchInput.addEventListener('input', function () {
    query = searchInput.value.trim();
    draw();
  });
  kindInputs.forEach(function (input) {
    input.addEventListener('change', function () {
      filters[input.getAttribute('data-kind')] = input.checked;
      draw();
      refreshDetail();
    });
  });
  resetButton.addEventListener('click', function () {
    searchInput.value = '';
    query = '';
    hoveredIndex = -1;
    selectedIndex = -1;
    kindInputs.forEach(function (input) { input.checked = true; filters[input.getAttribute('data-kind')] = true; });
    draw();
    refreshDetail();
  });
  window.addEventListener('resize', function () { resizeCanvas(); });
  if (window.ResizeObserver) {
    var observer = new ResizeObserver(function () { resizeCanvas(); });
    observer.observe(canvas);
  }
  resizeCanvas();
  refreshDetail();
})();
"""


def render_graph_html_page(graph: dict[str, Any]) -> str:
    """把图字典渲染成自包含的中文 HTML 页面（内联 CSS/JS，无外部资源）。"""
    payload = _build_graph_page_payload(graph)
    metrics = payload["metrics"]
    rankings = payload["rankings"]

    def metric_card(label: str, value: str, detail: str = "", small: bool = False) -> str:
        """生成一张指标卡片。"""
        value_class = "metric-value small" if small else "metric-value"
        detail_html = f'<div class="metric-detail">{_escape_html(detail)}</div>' if detail else ""
        return (
            f'<div class="metric-card"><div class="metric-label">{_escape_html(label)}</div>'
            f'<div class="{value_class}">{_escape_html(value)}</div>{detail_html}</div>'
        )

    largest = metrics["largest_file"] or {"path": "—", "lines": 0}
    depended = metrics["most_depended_on_file"]
    depending = metrics["most_depending_file"]
    metric_cards = [
        metric_card("文件数", str(metrics["file_count"]), f"{metrics['crate_count']} 个 cargo 包"),
        metric_card("条目数", str(metrics["item_count"]), "fn/struct/enum/trait/method 等"),
        metric_card(
            "边数", str(metrics["edge_count"]), "contains/module/import/reference/impl/reexport"
        ),
        metric_card("总行数", str(metrics["total_lines"]), "git 跟踪的 .rs 文件"),
        metric_card("最大文件", str(largest["path"]), f"{largest['lines']} 行", small=True),
        metric_card(
            "被依赖最多的文件（导入入度）",
            depended["path"] if depended else "—",
            f"{depended['sources']} 个来源文件，{depended['edges']} 条导入边" if depended else "",
            small=True,
        ),
        metric_card(
            "依赖最多的文件（导出入度）",
            depending["path"] if depending else "—",
            f"{depending['targets']} 个目标文件，{depending['edges']} 条导入边"
            if depending
            else "",
            small=True,
        ),
        metric_card(
            "文件级边数",
            f"{metrics['file_import_edge_count']} / {metrics['file_reference_edge_count']} / {metrics['file_module_edge_count']}",
            "导入 / 引用 / 模块（文件→文件）",
        ),
    ]

    def code_cell(text: str) -> str:
        """等宽字体单元格。"""
        return f'<span class="code">{_escape_html(text)}</span>'

    most_referenced_rows = [
        [
            code_cell(entry["qualified_name"]),
            _escape_html(entry["kind"]),
            code_cell(f"{entry['file']}:{entry['line']}"),
            f'<span class="num">{entry["referenced_by"]}</span>',
            f'<span class="num">{entry["reference_count"]}</span>',
        ]
        for entry in rankings["most_referenced_items"]
    ]
    largest_item_rows = [
        [
            code_cell(entry["qualified_name"]),
            _escape_html(entry["kind"]),
            code_cell(f"{entry['file']}:{entry['line']}-{entry['end_line']}"),
            f'<span class="num">{entry["lines"]}</span>',
        ]
        for entry in rankings["largest_items"]
    ]
    largest_file_rows = [
        [
            code_cell(entry["path"]),
            f'<span class="num">{entry["lines"]}</span>',
            f'<span class="num">{entry["item_count"]}</span>',
            _escape_html(entry["crate"]),
        ]
        for entry in rankings["largest_files"]
    ]
    depended_file_rows = [
        [
            code_cell(entry["path"]),
            f'<span class="num">{entry["import_sources"]}</span>',
            f'<span class="num">{entry["import_edges"]}</span>',
            f'<span class="num">{entry["reference_sources"]}</span>',
            f'<span class="num">{entry["reference_edges"]}</span>',
            f'<span class="num">{entry["lines"]}</span>',
        ]
        for entry in rankings["most_depended_on_files"]
    ]
    data_json = json.dumps(payload, ensure_ascii=False, separators=(",", ":"))
    data_json = data_json.replace("</", "<\\/")
    dead_href = _escape_html(rankings["dead_code_href"])
    return (
        "<!DOCTYPE html>\n"
        '<html lang="zh-CN">\n<head>\n<meta charset="utf-8">\n'
        '<meta name="viewport" content="width=device-width, initial-scale=1">\n'
        "<title>Rust 关系图谱 · Gelv Review</title>\n"
        f"<style>{_GRAPH_PAGE_STYLE}</style>\n</head>\n<body>\n"
        '<header class="page-header"><div><h1>Rust 关系图谱</h1>'
        '<p class="subtitle">基于 git 跟踪的 .rs 文件 · 文件级依赖可视化与条目排行</p></div>'
        f'<nav><a class="nav-link" href="{dead_href}">死代码候选报告</a></nav></header>\n'
        "<main>\n"
        '<section class="metric-grid">' + "".join(metric_cards) + "</section>\n"
        '<section class="graph-layout">\n'
        '<div class="graph-panel">\n'
        '<div class="toolbar"><input id="search-input" type="search" placeholder="搜索文件路径 / crate / 模块">'
        '<label><input type="checkbox" data-kind="import" checked> 导入 import</label>'
        '<label><input type="checkbox" data-kind="reference" checked> 引用 reference</label>'
        '<label><input type="checkbox" data-kind="module" checked> 模块 module</label>'
        '<button id="reset-button" type="button">重置视图</button><span class="spacer"></span>'
        '<span class="legend"><span><span class="legend-dot" style="background:#4f8ef7"></span>导入</span>'
        '<span><span class="legend-dot" style="background:#f0a23c"></span>引用</span>'
        '<span><span class="legend-dot" style="background:#3fbf8f"></span>模块</span>'
        "<span>节点大小 = 行数，颜色 = crate/目录</span></span></div>\n"
        '<div class="canvas-wrap"><canvas id="graph-canvas"></canvas></div>\n'
        '<p class="hint">默认只绘制文件节点之间的边；悬停或点击节点会高亮相邻节点与边并显示详情。'
        "共享文件（例如多个测试通过 #[path] 引入的 harness）只保留一条规范模块路径。</p>\n"
        "</div>\n"
        '<aside class="detail-panel" id="detail-panel"><h2>文件详情</h2>'
        '<p class="muted">把鼠标移到节点上或点击节点，查看路径、行数、条目数以及入边/出边列表。</p>'
        "</aside>\n</section>\n"
        '<section class="ranking-grid">\n'
        '<div class="card"><h2>被引用最多的条目</h2>'
        + _html_table(
            ["条目", "类型", "位置", "引用来源数", "引用次数"],
            most_referenced_rows,
            "尚无可统计的条目引用",
        )
        + "</div>\n"
        '<div class="card"><h2>行数最大的条目</h2>'
        + _html_table(["条目", "类型", "位置（行范围）", "行数"], largest_item_rows, "尚无条目")
        + "</div>\n</section>\n"
        '<section class="card" style="margin-bottom:18px"><h2>死代码候选</h2>'
        "<p>死代码候选基于本图的 reference 边启发式计算，公开条目与 trait 实现方法有专门的标注。"
        "它只是需要人工确认的候选列表，不是自动删除依据。</p>"
        f'<a class="dead-link" href="{dead_href}">查看死代码候选（dead-code/index.html）</a></section>\n'
        '<section class="table-grid">\n'
        '<div class="card"><h2>最大的 20 个文件</h2>'
        + _html_table(["文件", "行数", "条目数", "crate"], largest_file_rows)
        + "</div>\n"
        '<div class="card"><h2>被依赖最多的 20 个文件</h2>'
        + _html_table(
            ["文件", "导入来源文件数", "导入边数", "引用来源文件数", "引用边数", "行数"],
            depended_file_rows,
        )
        + "</div>\n</section>\n"
        '<section class="card" style="margin-top:18px"><h2>扫描口径与已知局限</h2>'
        '<ul class="limit-list">'
        "<li>扫描范围是 git ls-files 报告的 .rs 文件，未跟踪文件与依赖目录不参与。</li>"
        "<li>宏不展开（包括 include!、derive 与属性宏），宏体不参与引用扫描；只统计宏调用指向 macro_rules!/macro 条目。</li>"
        "<li>cfg 条件不按平台/feature 求值；#[cfg(test)] 与 #[test] 只用于测试标记。</li>"
        "<li>引用解析基于标识符与 use 别名、短名表，同名歧义时跳过；方法调用先看 self 的 impl 类型，否则按唯一方法名匹配。</li>"
        "<li>共享文件被多个模块以 #[path] 引入时只解析一次，item id 使用规范模块路径。</li>"
        "<li>trait 声明方法、trait impl 成员与符号导出属性（no_mangle/export_name 等）在死代码报告中另有启发式排除。</li>"
        "</ul></section>\n"
        "</main>\n"
        f"<script>window.__GRAPH_DATA__ = {data_json};</script>\n"
        f"<script>{_GRAPH_PAGE_SCRIPT}</script>\n"
        "</body>\n</html>\n"
    )


def run_graph(repo_root: Path, output_dir: Path) -> dict[str, Any]:
    """扫描仓库并写出 graph/graph.json 与 graph/index.html，返回汇总与产物相对路径。"""
    root = Path(repo_root)
    graph = build_repository_graph(root)
    destination = Path(output_dir) / "graph"
    destination.mkdir(parents=True, exist_ok=True)
    (destination / "graph.json").write_text(
        json.dumps(graph, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    (destination / "index.html").write_text(render_graph_html_page(graph), encoding="utf-8")
    summary = dict(graph["summary"])
    summary["output_dir"] = str(output_dir)
    summary["graph_json"] = "graph/graph.json"
    summary["graph_html"] = "graph/index.html"
    return summary


# 实现说明（与生成页面的局限列表保持一致）：
# 1. 词法层全部复用 rust_tokens.tokenize_rust；注释、字符串、生命周期已经处理。
# 2. 模块解析支持 foo.rs 与 foo/mod.rs（同时存在时优先 foo.rs）、#[path]、inline mod；
#    共享文件被多处引入时只按第一条（生产 target 优先）路由解析，其余路由作为别名。
# 3. 条目 id 形如 item:<crate 模块路径>::<名称>；方法挂在 impl/trait 父条目路径下；
#    同名重复（如 cfg 分支重复定义）用 #2、#3 后缀保证唯一。
# 4. reference 边只统计条目到条目；import/reexport 同时产出 文件->文件 与 文件->目标条目；
#    module 边是父模块文件->子模块文件与 mod 条目->子文件；impl 边是成员->父类型/trait 与类型->trait。
# 5. 这是只读扫描，不写仓库，不调用 git 之外的外部状态；cargo metadata 只用于取包名和 target 根文件。
