"""Rust 源码分词器：关系图谱扫描与重复代码检查共用的词法层。

只做词法切分，不解析语法。空白、普通注释与文档注释全部丢弃；字符串、字符、
生命周期、原始字符串和原始标识符各自作为单个 token，保留源码原文与从 1 开始的
起始行、列。这样两个互不依赖的检查器可以在同一份 token 流上工作。
"""

from __future__ import annotations

from dataclasses import dataclass


@dataclass(frozen=True, slots=True)
class Token:
    """一个 Rust token：kind 为 ident/number/string/char/lifetime/punct，line 与 column 从 1 开始。"""

    kind: str
    text: str
    line: int
    column: int


# 多字符运算符按长度从长到短匹配，保证 `..=` 不会被切成 `..` 和 `=`。
MULTI_CHAR_PUNCTUATION = (
    "<<=",
    ">>=",
    "..=",
    "...",
    "::",
    "->",
    "=>",
    "..",
    "<=",
    ">=",
    "==",
    "!=",
    "&&",
    "||",
    "+=",
    "-=",
    "*=",
    "/=",
    "%=",
    "^=",
    "&=",
    "|=",
    "<<",
    ">>",
)
_PUNCTUATION_BY_LENGTH = tuple(sorted(MULTI_CHAR_PUNCTUATION, key=len, reverse=True))


def _is_identifier_start(character: str) -> bool:
    """标识符首字符：下划线或 Unicode 字母（Rust 的 Unicode 标识符够用）。"""
    return character == "_" or character.isalpha()


def _is_identifier_continue(character: str) -> bool:
    """标识符后续字符：下划线或字母数字。"""
    return character == "_" or character.isalnum()


def _scan_quoted(source: str, position: int, quote: str) -> int:
    """从 position 开始扫描带反斜杠转义的引号字符串，返回结束下标（不含则到末尾）。"""
    length = len(source)
    while position < length:
        character = source[position]
        if character == "\\":
            position += 2
            continue
        position += 1
        if character == quote:
            return position
    return length


def _try_string_literal(source: str, start: int) -> tuple[int, str] | None:
    """start 处是字符串字面量开头时返回 (结束下标, 源码文本)，否则返回 None。

    覆盖普通字符串 "..."、字节/ C 字符串 b"..." / c"..."、原始字符串 r#"..."#、
    br#"..."#、cr#"..."#。前缀之后不是引号时说明只是普通标识符，交回主循环。
    """
    length = len(source)
    position = start
    if source[position] in "bc":
        position += 1
    if position < length and source[position] == "r":
        position += 1
        hashes = 0
        while position < length and source[position] == "#":
            hashes += 1
            position += 1
        if position < length and source[position] == '"':
            terminator = '"' + "#" * hashes
            end = source.find(terminator, position + 1)
            if end < 0:
                return length, source[start:length]
            end += len(terminator)
            return end, source[start:end]
        return None
    if position < length and source[position] == '"':
        end = _scan_quoted(source, position + 1, '"')
        return end, source[start:end]
    return None


def _try_character_literal(source: str, start: int) -> int | None:
    """start 为单引号位置；是字符字面量时返回结束下标，否则返回 None。"""
    length = len(source)
    position = start + 1
    if position >= length:
        return None
    if source[position] == "\\":
        position += 1
        if position >= length:
            return None
        escape = source[position]
        if escape == "x":
            position += 3  # x 加两位十六进制
        elif escape == "u":
            position += 1
            if position < length and source[position] == "{":
                close = source.find("}", position)
                if close < 0:
                    return None
                position = close + 1
            else:
                return None
        else:
            position += 1
    else:
        position += 1
    if position < length and source[position] == "'":
        return position + 1
    return None


def _scan_number(source: str, start: int) -> int:
    """扫描数字字面量：数字、字母后缀、下划线、小数点和指数符号。"""
    length = len(source)
    cursor = start
    while cursor < length:
        character = source[cursor]
        if character.isalnum() or character == "_":
            cursor += 1
            continue
        if character == "." and cursor + 1 < length and source[cursor + 1].isdigit():
            cursor += 1
            continue
        if character in "+-" and cursor > start and source[cursor - 1] in "eE":
            cursor += 1
            continue
        break
    return cursor


def tokenize_rust(source: str) -> list[Token]:
    """把 Rust 源码切成 token 列表；注释与空白被丢弃，行列为从 1 开始的原位置。"""
    tokens: list[Token] = []
    length = len(source)
    index = 0
    line = 1
    line_start = 0

    def advance(end: int) -> None:
        """把行号与行首偏移推进到 end，处理跨行字符串与块注释。"""
        nonlocal line, line_start
        segment = source[index:end]
        newlines = segment.count("\n")
        if newlines:
            line += newlines
            line_start = index + segment.rfind("\n") + 1

    while index < length:
        character = source[index]
        if character in " \t\r\f\v":
            index += 1
            continue
        if character == "\n":
            index += 1
            line += 1
            line_start = index
            continue
        column = index - line_start + 1
        if character == "/" and index + 1 < length and source[index + 1] == "/":
            newline = source.find("\n", index)
            index = length if newline < 0 else newline
            continue
        if character == "/" and index + 1 < length and source[index + 1] == "*":
            depth = 1
            cursor = index + 2
            while cursor < length and depth:
                if source.startswith("/*", cursor):
                    depth += 1
                    cursor += 2
                elif source.startswith("*/", cursor):
                    depth -= 1
                    cursor += 2
                else:
                    cursor += 1
            advance(cursor)
            index = cursor
            continue
        if (
            character == "r"
            and index + 2 < length
            and source[index + 1] == "#"
            and _is_identifier_start(source[index + 2])
        ):
            cursor = index + 3
            while cursor < length and _is_identifier_continue(source[cursor]):
                cursor += 1
            tokens.append(Token("ident", source[index:cursor], line, column))
            index = cursor
            continue
        if character in 'bcr"':
            literal = _try_string_literal(source, index)
            if literal is not None:
                end, text = literal
                tokens.append(Token("string", text, line, column))
                advance(end)
                index = end
                continue
        if character == "b" and index + 1 < length and source[index + 1] == "'":
            end = _try_character_literal(source, index + 1)
            if end is not None:
                tokens.append(Token("char", source[index:end], line, column))
                advance(end)
                index = end
                continue
        if character == "'":
            end = _try_character_literal(source, index)
            if end is not None:
                tokens.append(Token("char", source[index:end], line, column))
                advance(end)
                index = end
                continue
            cursor = index + 1
            if cursor < length and _is_identifier_start(source[cursor]):
                cursor += 1
                while cursor < length and _is_identifier_continue(source[cursor]):
                    cursor += 1
                tokens.append(Token("lifetime", source[index:cursor], line, column))
                index = cursor
                continue
            tokens.append(Token("punct", "'", line, column))
            index += 1
            continue
        if _is_identifier_start(character):
            cursor = index + 1
            while cursor < length and _is_identifier_continue(source[cursor]):
                cursor += 1
            tokens.append(Token("ident", source[index:cursor], line, column))
            index = cursor
            continue
        if character.isdigit():
            cursor = _scan_number(source, index)
            tokens.append(Token("number", source[index:cursor], line, column))
            index = cursor
            continue
        matched = character
        for symbol in _PUNCTUATION_BY_LENGTH:
            if source.startswith(symbol, index):
                matched = symbol
                break
        tokens.append(Token("punct", matched, line, column))
        index += len(matched)
    return tokens
