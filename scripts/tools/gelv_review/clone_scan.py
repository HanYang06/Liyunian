"""Rust 重复代码（clone）检查：基于归一化 token 流的类型 2 克隆检测。

本模块复用 ``tools.gelv_review.rust_tokens`` 的分词结果，只做归一化、窗口索引、
最大匹配扩展与报告输出。检测流程：

1. 用 ``git ls-files -z -- '*.rs'`` 列出当前工作树中受 git 跟踪的 Rust 文件并分词。
2. 按类型 2 克隆的要求归一化 token：非关键字标识符、数字、字符串、字符、生命周期
   各自折叠成占位符，关键字与标点保留原文。
3. 对长度至少为 ``min_tokens`` 的滑动窗口计算 64 位滚动哈希并建索引；同一窗口出现
   次数超过 ``MAX_WINDOW_OCCURRENCES`` 时视为高频样板直接跳过。
4. 同一窗口的多次出现两两配对，逐 token 校验窗口内容；若左端还能继续匹配就交给
   更左的窗口处理，否则向右扩展成最大匹配块。
5. 按（匹配长度、内容哈希）归并出克隆组，去掉被更长克隆实例完全包含的实例，
   最后写出 ``output_dir/clones/report.json`` 与自包含的中文页面 ``index.html``。
"""

from __future__ import annotations

import html
import json
import subprocess
import time
from bisect import bisect_right
from dataclasses import dataclass
from pathlib import Path

from tools.gelv_review.rust_tokens import Token, tokenize_rust

# Rust 关键字与保留关键字：归一化时保留原文，其余标识符统一折叠成 IDENT。
RUST_KEYWORDS: frozenset[str] = frozenset(
    {
        "as",
        "async",
        "await",
        "break",
        "const",
        "continue",
        "crate",
        "dyn",
        "else",
        "enum",
        "extern",
        "false",
        "fn",
        "for",
        "if",
        "impl",
        "in",
        "let",
        "loop",
        "match",
        "mod",
        "move",
        "mut",
        "pub",
        "ref",
        "return",
        "self",
        "Self",
        "static",
        "struct",
        "super",
        "trait",
        "true",
        "type",
        "unsafe",
        "use",
        "where",
        "while",
        "abstract",
        "become",
        "box",
        "do",
        "final",
        "macro",
        "override",
        "priv",
        "try",
        "typeof",
        "unsized",
        "virtual",
        "yield",
        "gen",
    }
)

# 归一化占位符：只用于比较与内部整数编号，不会出现在报告文本里。
IDENTIFIER_PLACEHOLDER = "<IDENT>"
NUMBER_PLACEHOLDER = "<NUMBER>"
STRING_PLACEHOLDER = "<STRING>"
CHARACTER_PLACEHOLDER = "<CHAR>"
LIFETIME_PLACEHOLDER = "<LIFETIME>"

# 64 位滚动哈希参数：奇数基数配合 2^64 取模，窗口哈希可以 O(1) 滑动更新。
WINDOW_HASH_BASE = 1_000_003
WINDOW_HASH_MASK = (1 << 64) - 1

# 同一最小窗口出现次数超过该上限时整桶跳过，避免高频样板造成配对数量爆炸。
MAX_WINDOW_OCCURRENCES = 64

# HTML 页面的源码嵌入上限，避免报告在大型仓库上过大。
MAX_EMBEDDED_CLONE_GROUPS = 100
MAX_EMBEDDED_LINES_PER_INSTANCE = 30
MAX_EMBEDDED_SOURCE_LINES_TOTAL = 20_000
TOP_FILES_LIMIT = 20

_HTML_STYLE = """
:root {
  --bg: #f4f6fb;
  --panel: #ffffff;
  --ink: #1c2434;
  --muted: #5f6b81;
  --line: #dbe2ef;
  --accent: #2c5cc5;
  --accent-soft: #e8efff;
  --code-bg: #101827;
  --code-ink: #e6edf7;
}
* { box-sizing: border-box; }
body {
  margin: 0;
  background: var(--bg);
  color: var(--ink);
  font-family: "Segoe UI", "Microsoft YaHei", "PingFang SC", "Noto Sans CJK SC", sans-serif;
  line-height: 1.55;
}
.page-header {
  padding: 28px 32px 18px;
  background: linear-gradient(120deg, #1f3a6e, #2c5cc5);
  color: #fff;
}
.page-header h1 { margin: 0 0 6px; font-size: 26px; letter-spacing: 0.5px; }
.page-header p { margin: 2px 0; color: #dbe6ff; font-size: 14px; }
main { padding: 22px 32px 40px; max-width: 1500px; margin: 0 auto; }
.cards {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(190px, 1fr));
  gap: 14px;
  margin-bottom: 18px;
}
.card {
  background: var(--panel);
  border: 1px solid var(--line);
  border-radius: 10px;
  padding: 14px 16px;
  box-shadow: 0 1px 2px rgba(20, 35, 70, 0.05);
}
.card-label { color: var(--muted); font-size: 13px; }
.card-value { font-size: 24px; font-weight: 700; margin: 4px 0; color: var(--accent); }
.card-note { color: var(--muted); font-size: 12px; }
.panel {
  background: var(--panel);
  border: 1px solid var(--line);
  border-radius: 10px;
  padding: 16px 18px;
  margin-bottom: 16px;
}
.panel h2 { margin: 0 0 10px; font-size: 17px; }
.filters {
  display: flex;
  flex-wrap: wrap;
  align-items: center;
  gap: 12px 18px;
  margin-bottom: 10px;
}
.filters label { font-size: 13px; color: var(--muted); display: flex; align-items: center; gap: 6px; }
.filters select, .filters input {
  font: inherit;
  font-size: 13px;
  padding: 5px 8px;
  border: 1px solid var(--line);
  border-radius: 6px;
  background: #fff;
  color: var(--ink);
}
.filters input { width: 240px; }
.filters button {
  font: inherit;
  font-size: 13px;
  padding: 5px 12px;
  border: 1px solid var(--accent);
  border-radius: 6px;
  background: var(--accent-soft);
  color: var(--accent);
  cursor: pointer;
}
.filters button:hover { background: var(--accent); color: #fff; }
#filter-status { font-size: 13px; color: var(--muted); }
.source-note { margin: 8px 0 2px; font-size: 12px; color: var(--muted); }
table {
  width: 100%;
  border-collapse: collapse;
  font-size: 13px;
}
thead th {
  text-align: left;
  padding: 9px 10px;
  background: #eef2fa;
  border-bottom: 2px solid var(--line);
  color: var(--muted);
  font-weight: 600;
  white-space: nowrap;
}
tbody td { padding: 9px 10px; border-bottom: 1px solid var(--line); vertical-align: top; }
tbody.clone-group:hover > tr.clone-row { background: #f7faff; }
.number-cell { text-align: right; font-variant-numeric: tabular-nums; white-space: nowrap; }
.clone-id { font-weight: 600; color: var(--accent); white-space: nowrap; }
.files-cell { max-width: 520px; color: var(--muted); }
.clone-detail-row > td { background: #fbfcff; padding-top: 4px; padding-bottom: 4px; }
details.clone-details > summary { cursor: pointer; color: var(--accent); font-size: 13px; }
.instance-list { display: flex; flex-direction: column; gap: 12px; padding: 10px 2px 6px; }
.instance { border-left: 3px solid var(--accent); padding-left: 10px; }
.instance-head { display: flex; flex-wrap: wrap; gap: 6px 12px; align-items: baseline; margin-bottom: 4px; }
.file-path { font-family: Consolas, "Cascadia Mono", "Courier New", monospace; font-size: 12px; }
.line-range { font-weight: 600; }
.muted { color: var(--muted); font-size: 12px; }
details.snippet > summary { cursor: pointer; color: var(--muted); font-size: 12px; }
.snippet-code {
  margin: 6px 0 0;
  padding: 10px 12px;
  background: var(--code-bg);
  color: var(--code-ink);
  border-radius: 8px;
  overflow-x: auto;
  font-family: Consolas, "Cascadia Mono", "Courier New", monospace;
  font-size: 12px;
  line-height: 1.5;
  max-height: 520px;
}
.snippet-missing { color: var(--muted); font-size: 12px; }
.empty-cell, #empty-result td { text-align: center; color: var(--muted); padding: 18px; }
footer { color: var(--muted); font-size: 12px; margin-top: 14px; }
"""

_HTML_SCRIPT = """
(function () {
  var groups = Array.prototype.slice.call(document.querySelectorAll('tbody.clone-group'));
  var fileSelect = document.getElementById('file-filter');
  var searchInput = document.getElementById('clone-search');
  var status = document.getElementById('filter-status');
  var emptyRow = document.getElementById('empty-result');

  function applyFilter() {
    var selectedFile = fileSelect ? fileSelect.value : '';
    var query = searchInput ? searchInput.value.trim().toLowerCase() : '';
    var visibleCount = 0;
    groups.forEach(function (group) {
      var fileList = group.getAttribute('data-files') || '';
      var searchText = (group.getAttribute('data-search') || '').toLowerCase();
      var matchesFile = !selectedFile || ('|' + fileList + '|').indexOf('|' + selectedFile + '|') !== -1;
      var matchesQuery = !query || searchText.indexOf(query) !== -1;
      var show = matchesFile && matchesQuery;
      group.style.display = show ? '' : 'none';
      if (show) {
        visibleCount += 1;
      }
    });
    if (status) {
      status.textContent = '显示 ' + visibleCount + ' / ' + groups.length + ' 组';
    }
    if (emptyRow) {
      emptyRow.style.display = visibleCount === 0 ? '' : 'none';
    }
  }

  function setAllDetails(open) {
    var detailsList = document.querySelectorAll('details.clone-details');
    Array.prototype.forEach.call(detailsList, function (item) {
      if (item.offsetParent !== null || open) {
        item.open = open;
      }
    });
  }

  if (fileSelect) {
    fileSelect.addEventListener('change', applyFilter);
  }
  if (searchInput) {
    searchInput.addEventListener('input', applyFilter);
  }
  var expandButton = document.getElementById('expand-all');
  var collapseButton = document.getElementById('collapse-all');
  if (expandButton) {
    expandButton.addEventListener('click', function () { setAllDetails(true); });
  }
  if (collapseButton) {
    collapseButton.addEventListener('click', function () { setAllDetails(false); });
  }
  applyFilter();
})();
"""


@dataclass(slots=True)
class _CollectedTokenStream:
    """所有已扫描文件拼成的全局 token 流及其文件边界。"""

    token_ids: list[int]
    token_lines: list[int]
    token_columns: list[int]
    normalized_text_by_id: list[str]
    file_names: list[str]
    file_starts: list[int]
    file_ends: list[int]
    total_lines: int
    tracked_file_count: int
    scanned_file_count: int


def normalize_rust_token(token: Token) -> str:
    """把一个 Rust token 归一化成克隆比较文本：关键字与标点保留原文，其余按类别折叠。"""
    if token.kind == "ident":
        return token.text if token.text in RUST_KEYWORDS else IDENTIFIER_PLACEHOLDER
    if token.kind == "number":
        return NUMBER_PLACEHOLDER
    if token.kind == "string":
        return STRING_PLACEHOLDER
    if token.kind == "char":
        return CHARACTER_PLACEHOLDER
    if token.kind == "lifetime":
        return LIFETIME_PLACEHOLDER
    return token.text


def list_tracked_rust_files(repo_root: Path) -> list[str]:
    """列出 repo_root 当前工作树中受 git 跟踪的 .rs 文件（仓库相对路径、正斜杠、已排序）。"""
    completed = subprocess.run(
        ["git", "ls-files", "-z", "--", "*.rs"],
        cwd=str(repo_root),
        capture_output=True,
        check=False,
    )
    if completed.returncode != 0:
        error_text = completed.stderr.decode("utf-8", errors="replace").strip()
        raise RuntimeError(f"无法用 git 列出受跟踪的 Rust 文件：{error_text}")
    raw_names = completed.stdout.decode("utf-8", errors="replace").split("\0")
    return sorted(name for name in raw_names if name)


def _count_source_lines(source: str) -> int:
    """统计源码行数：只数换行符，末行没有换行符时也计一行，空文件为 0。"""
    if not source:
        return 0
    return source.count("\n") + (0 if source.endswith("\n") else 1)


def _collect_token_stream(repo_root: Path, tracked_files: list[str]) -> _CollectedTokenStream:
    """读取并分词所有受跟踪的 Rust 文件，把归一化后的 token 编号拼成全局流。"""
    token_ids: list[int] = []
    token_lines: list[int] = []
    token_columns: list[int] = []
    normalized_text_by_id: list[str] = []
    normalized_text_to_id: dict[str, int] = {}
    file_names: list[str] = []
    file_starts: list[int] = []
    file_ends: list[int] = []
    total_lines = 0
    scanned_file_count = 0

    for relative_path in tracked_files:
        try:
            source = (repo_root / relative_path).read_bytes().decode("utf-8", errors="replace")
        except OSError:
            # 已从工作树删除但仍被 git 跟踪的文件直接跳过，不中断整次扫描。
            continue
        scanned_file_count += 1
        total_lines += _count_source_lines(source)
        tokens = tokenize_rust(source)
        if not tokens:
            continue
        file_names.append(relative_path)
        file_starts.append(len(token_ids))
        for token in tokens:
            normalized_text = normalize_rust_token(token)
            token_id = normalized_text_to_id.get(normalized_text)
            if token_id is None:
                token_id = len(normalized_text_by_id)
                normalized_text_to_id[normalized_text] = token_id
                normalized_text_by_id.append(normalized_text)
            token_ids.append(token_id)
            token_lines.append(token.line)
            token_columns.append(token.column)
        file_ends.append(len(token_ids))

    return _CollectedTokenStream(
        token_ids=token_ids,
        token_lines=token_lines,
        token_columns=token_columns,
        normalized_text_by_id=normalized_text_by_id,
        file_names=file_names,
        file_starts=file_starts,
        file_ends=file_ends,
        total_lines=total_lines,
        tracked_file_count=len(tracked_files),
        scanned_file_count=scanned_file_count,
    )


def _index_minimum_windows(
    token_ids: list[int],
    file_starts: list[int],
    file_ends: list[int],
    minimum_token_count: int,
) -> dict[int, int | list[int]]:
    """为每个不低于 min_tokens 的窗口建立滚动哈希索引。

    字典值为单个起始位置（只出现一次）或起始位置列表（出现多次）；窗口不会跨文件。
    """
    occurrences: dict[int, int | list[int]] = {}
    high_power = pow(WINDOW_HASH_BASE, minimum_token_count - 1, 1 << 64)
    for file_start, file_end in zip(file_starts, file_ends):
        token_count = file_end - file_start
        if token_count < minimum_token_count:
            continue
        window_hash = 0
        for offset in range(file_start, file_start + minimum_token_count):
            window_hash = (window_hash * WINDOW_HASH_BASE + token_ids[offset]) & WINDOW_HASH_MASK
        last_window_start = file_end - minimum_token_count
        position = file_start
        while True:
            existing = occurrences.get(window_hash)
            if existing is None:
                occurrences[window_hash] = position
            elif isinstance(existing, int):
                occurrences[window_hash] = [existing, position]
            else:
                existing.append(position)
            if position >= last_window_start:
                break
            outgoing = token_ids[position]
            incoming = token_ids[position + minimum_token_count]
            window_hash = (
                (window_hash - outgoing * high_power) * WINDOW_HASH_BASE + incoming
            ) & WINDOW_HASH_MASK
            position += 1
    return occurrences


def _add_pair_to_group(
    groups: dict[tuple[int, int, int], set[int]],
    token_ids: list[int],
    match_length: int,
    content_hash: int,
    left: int,
    right: int,
) -> None:
    """把一对匹配实例并入克隆组；64 位哈希碰撞时用递增盐值另开一组并逐 token 区分。"""
    collision_salt = 0
    while True:
        key = (match_length, content_hash, collision_salt)
        members = groups.get(key)
        if members is None:
            groups[key] = {left, right}
            return
        representative = next(iter(members))
        if (
            token_ids[representative : representative + match_length]
            == token_ids[left : left + match_length]
        ):
            members.add(left)
            members.add(right)
            return
        collision_salt += 1


def _find_clone_groups(
    token_ids: list[int],
    file_starts: list[int],
    file_ends: list[int],
    window_occurrences: dict[int, int | list[int]],
    minimum_token_count: int,
    max_window_occurrences: int,
) -> tuple[dict[tuple[int, int, int], set[int]], int]:
    """从窗口索引找出最大匹配块，返回（克隆组字典, 被跳过的高频窗口数）。

    只处理左端已经无法继续扩展的配对（更左的窗口会负责生成同一个最大块），
    因此每个最大匹配块只向右扩展一次，避免长克隆的平方级重复扩展。
    """
    groups: dict[tuple[int, int, int], set[int]] = {}
    skipped_window_count = 0
    for window_hash, positions in window_occurrences.items():
        if isinstance(positions, int):
            continue
        if len(positions) > max_window_occurrences:
            skipped_window_count += 1
            continue
        occurrence_count = len(positions)
        for left_offset in range(occurrence_count - 1):
            left = positions[left_offset]
            left_file_index = bisect_right(file_starts, left) - 1
            left_file_start = file_starts[left_file_index]
            left_file_end = file_ends[left_file_index]
            for right_offset in range(left_offset + 1, occurrence_count):
                right = positions[right_offset]
                right_file_index = bisect_right(file_starts, right) - 1
                right_file_start = file_starts[right_file_index]
                right_file_end = file_ends[right_file_index]
                # 逐 token 校验窗口内容，排除 64 位哈希碰撞。
                if (
                    token_ids[left : left + minimum_token_count]
                    != token_ids[right : right + minimum_token_count]
                ):
                    continue
                # 左端还能扩展的配对交给更左的窗口处理。
                if (
                    left > left_file_start
                    and right > right_file_start
                    and token_ids[left - 1] == token_ids[right - 1]
                ):
                    continue
                match_length = minimum_token_count
                content_hash = window_hash
                while (
                    left + match_length < left_file_end
                    and right + match_length < right_file_end
                    and token_ids[left + match_length] == token_ids[right + match_length]
                ):
                    content_hash = (
                        content_hash * WINDOW_HASH_BASE + token_ids[left + match_length]
                    ) & WINDOW_HASH_MASK
                    match_length += 1
                _add_pair_to_group(groups, token_ids, match_length, content_hash, left, right)
    return groups, skipped_window_count


def _filter_contained_instances(
    groups: dict[tuple[int, int, int], set[int]],
) -> dict[tuple[int, int, int], set[int]]:
    """去掉被更长克隆实例完全包含的实例，并丢弃实例不足两个的克隆组。

    同一组内实例等长且起点不同，彼此不会互相包含；按起点扫描并记录已见最远终点，
    终点不超过最远终点的实例就是被更早开始的实例包含的重复上报。
    """
    intervals: list[tuple[int, int, tuple[int, int, int]]] = []
    for key, starts in groups.items():
        length = key[0]
        for start in starts:
            intervals.append((start, start + length, key))
    intervals.sort(key=lambda interval: (interval[0], -interval[1]))

    retained: dict[tuple[int, int, int], set[int]] = {key: set() for key in groups}
    farthest_end = -1
    for start, end, key in intervals:
        if end <= farthest_end:
            continue
        retained[key].add(start)
        if end > farthest_end:
            farthest_end = end
    return {key: starts for key, starts in retained.items() if len(starts) >= 2}


def _build_clone_records(
    groups: dict[tuple[int, int, int], set[int]],
    stream: _CollectedTokenStream,
) -> list[dict]:
    """把内部克隆组转换成报告里的克隆条目，按重复 token 总量降序排列并编号。"""
    records: list[dict] = []
    for (length, content_hash, collision_salt), starts in groups.items():
        instances: list[dict] = []
        for start in sorted(starts):
            file_index = bisect_right(stream.file_starts, start) - 1
            instances.append(
                {
                    "file": stream.file_names[file_index],
                    "start_line": stream.token_lines[start],
                    "end_line": stream.token_lines[start + length - 1],
                    "token_count": length,
                    "start_column": stream.token_columns[start],
                }
            )
        duplicated_lines = sum(
            instance["end_line"] - instance["start_line"] + 1 for instance in instances
        )
        normalized_hash = f"{content_hash:016x}"
        if collision_salt:
            normalized_hash = f"{normalized_hash}-{collision_salt}"
        records.append(
            {
                "token_count": length,
                "normalized_hash": normalized_hash,
                "instance_count": len(instances),
                "instances": instances,
                "duplicated_tokens": length * len(instances),
                "duplicated_lines": duplicated_lines,
            }
        )
    records.sort(
        key=lambda record: (
            -record["duplicated_tokens"],
            -record["token_count"],
            record["instances"][0]["file"],
            record["instances"][0]["start_line"],
        )
    )
    clones: list[dict] = []
    for clone_index, record in enumerate(records, start=1):
        clones.append({"id": f"clone-{clone_index}", **record})
    return clones


def _collect_top_files(clones: list[dict]) -> list[dict]:
    """按文件汇总克隆实例数与重复 token/行数，返回重复 token 最多的前几个文件。"""
    statistics: dict[str, dict[str, int]] = {}
    for clone in clones:
        clone_files = {instance["file"] for instance in clone["instances"]}
        for file_path in clone_files:
            statistics.setdefault(
                file_path,
                {
                    "clone_instance_count": 0,
                    "clone_group_count": 0,
                    "duplicated_tokens": 0,
                    "duplicated_lines": 0,
                },
            )["clone_group_count"] += 1
        for instance in clone["instances"]:
            entry = statistics[instance["file"]]
            entry["clone_instance_count"] += 1
            entry["duplicated_tokens"] += instance["token_count"]
            entry["duplicated_lines"] += instance["end_line"] - instance["start_line"] + 1
    ordered = sorted(
        statistics.items(),
        key=lambda item: (
            -item[1]["duplicated_tokens"],
            -item[1]["duplicated_lines"],
            item[0],
        ),
    )[:TOP_FILES_LIMIT]
    return [{"file": file_path, **entry} for file_path, entry in ordered]


def _build_summary(
    clones: list[dict],
    stream: _CollectedTokenStream,
    skipped_window_count: int,
    elapsed_seconds: float,
) -> dict:
    """汇总克隆组数、重复 token/行占比、最大克隆组与热点文件等指标。"""
    total_tokens = len(stream.token_ids)
    total_lines = stream.total_lines
    duplicated_token_occurrences = sum(clone["duplicated_tokens"] for clone in clones)
    duplicated_line_occurrences = sum(clone["duplicated_lines"] for clone in clones)
    involved_files = {instance["file"] for clone in clones for instance in clone["instances"]}
    largest_clone_group = None
    if clones:
        first_clone = clones[0]
        largest_clone_group = {
            "id": first_clone["id"],
            "token_count": first_clone["token_count"],
            "instance_count": first_clone["instance_count"],
            "duplicated_tokens": first_clone["duplicated_tokens"],
            "duplicated_lines": first_clone["duplicated_lines"],
        }
    return {
        "tracked_file_count": stream.tracked_file_count,
        "scanned_file_count": stream.scanned_file_count,
        "total_tokens": total_tokens,
        "total_lines": total_lines,
        "clone_group_count": len(clones),
        "cloned_instance_count": sum(len(clone["instances"]) for clone in clones),
        "duplicated_token_occurrences": duplicated_token_occurrences,
        "duplicated_line_occurrences": duplicated_line_occurrences,
        "token_duplication_ratio": (
            duplicated_token_occurrences / total_tokens if total_tokens else 0.0
        ),
        "line_duplication_ratio": (
            duplicated_line_occurrences / total_lines if total_lines else 0.0
        ),
        "involved_file_count": len(involved_files),
        "largest_clone_group": largest_clone_group,
        "top_files": _collect_top_files(clones),
        "skipped_window_count": skipped_window_count,
        "window_occurrence_limit": MAX_WINDOW_OCCURRENCES,
        "elapsed_seconds": round(elapsed_seconds, 3),
    }


def _format_percentage(ratio: float) -> str:
    """把 0..1 的比例格式化为保留两位小数的百分比文本。"""
    return f"{ratio * 100:.2f}%"


def _load_source_lines(
    repo_root: Path,
    relative_path: str,
    line_cache: dict[str, list[str] | None],
) -> list[str] | None:
    """惰性读取并缓存某个仓库相对路径的源码行，供 HTML 嵌入片段使用。"""
    if relative_path in line_cache:
        return line_cache[relative_path]
    try:
        text = (repo_root / relative_path).read_bytes().decode("utf-8", errors="replace")
    except OSError:
        line_cache[relative_path] = None
        return None
    lines = text.splitlines()
    line_cache[relative_path] = lines
    return lines


def _render_instance_block(
    instance: dict,
    repo_root: Path,
    line_cache: dict[str, list[str] | None],
    embed_source: bool,
) -> str:
    """生成一个克隆实例的 HTML：文件、行号、token 数与可展开的源码片段。"""
    file_path = instance["file"]
    start_line = instance["start_line"]
    end_line = instance["end_line"]
    line_span = end_line - start_line + 1
    header = (
        '<div class="instance-head">'
        f'<code class="file-path">{html.escape(file_path)}</code>'
        f'<span class="line-range">第 {start_line}–{end_line} 行</span>'
        f'<span class="muted">{instance["token_count"]} 个 token</span>'
        f'<span class="muted">起始列 {instance["start_column"]}</span>'
        "</div>"
    )
    if not embed_source:
        return (
            f'<div class="instance">{header}'
            '<div class="snippet-missing">本组未嵌入源码片段，仅显示路径位置。</div>'
            "</div>"
        )
    source_lines = _load_source_lines(repo_root, file_path, line_cache)
    if source_lines is None:
        return (
            f'<div class="instance">{header}'
            '<div class="snippet-missing">无法读取源码文件，仅显示路径位置。</div>'
            "</div>"
        )
    available_lines = source_lines[start_line - 1 : end_line]
    shown_lines = available_lines[:MAX_EMBEDDED_LINES_PER_INSTANCE]
    truncated = len(shown_lines) < len(available_lines)
    if shown_lines:
        shown_range = f"显示第 {start_line}–{start_line + len(shown_lines) - 1} 行"
    else:
        shown_range = "没有可显示的行"
    if truncated:
        shown_range += f"（片段已截断：共 {line_span} 行，仅显示前 {len(shown_lines)} 行）"
    code_text = html.escape("\n".join(shown_lines))
    snippet = (
        '<details class="snippet">'
        f"<summary>展开源码片段（{shown_range}）</summary>"
        f'<pre class="snippet-code"><code>{code_text}</code></pre>'
        "</details>"
    )
    return f'<div class="instance">{header}{snippet}</div>'


def _render_clone_rows(
    clones: list[dict],
    repo_root: Path,
    line_cache: dict[str, list[str] | None],
) -> tuple[list[str], int]:
    """生成每个克隆组的表格 tbody（主行与详情行），并返回嵌入源码的组数。"""
    rows: list[str] = []
    embedded_group_count = 0
    remaining_line_budget = MAX_EMBEDDED_SOURCE_LINES_TOTAL
    for clone_index, clone in enumerate(clones):
        instances = clone["instances"]
        files = sorted({instance["file"] for instance in instances})
        embed_source = clone_index < MAX_EMBEDDED_CLONE_GROUPS
        if embed_source:
            needed_lines = sum(
                min(
                    instance["end_line"] - instance["start_line"] + 1,
                    MAX_EMBEDDED_LINES_PER_INSTANCE,
                )
                for instance in instances
            )
            if needed_lines > remaining_line_budget:
                embed_source = False
            else:
                remaining_line_budget -= needed_lines
                embedded_group_count += 1
        if len(files) <= 3:
            files_text = "、".join(files)
        else:
            files_text = f"{'、'.join(files[:3])} 等 {len(files)} 个文件"
        files_attribute = html.escape("|".join(files), quote=True)
        search_attribute = html.escape(" ".join([clone["id"], *files]), quote=True)
        instance_blocks = "\n".join(
            _render_instance_block(instance, repo_root, line_cache, embed_source)
            for instance in instances
        )
        embed_suffix = "" if embed_source else "（仅路径位置）"
        rows.append(
            f'<tbody class="clone-group" data-files="{files_attribute}" '
            f'data-search="{search_attribute}">'
            '<tr class="clone-row">'
            f'<td><span class="clone-id">{html.escape(clone["id"])}</span></td>'
            f'<td class="number-cell">{clone["token_count"]}</td>'
            f'<td class="number-cell">{clone["instance_count"]}</td>'
            f'<td class="files-cell">{html.escape(files_text)}</td>'
            f'<td class="number-cell">{clone["duplicated_tokens"]}</td>'
            f'<td class="number-cell">{clone["duplicated_lines"]}</td>'
            "</tr>"
            '<tr class="clone-detail-row"><td colspan="6">'
            '<details class="clone-details">'
            f"<summary>展开 {clone['instance_count']} 个实例与源码片段{embed_suffix}</summary>"
            f'<div class="instance-list">{instance_blocks}</div>'
            "</details></td></tr></tbody>"
        )
    return rows, embedded_group_count


def _render_summary_cards(summary: dict) -> str:
    """生成摘要卡片区域的 HTML：克隆组数、重复占比、最大克隆组与参与文件数等。"""
    largest_clone_group = summary.get("largest_clone_group")
    if largest_clone_group:
        largest_value = (
            f"{largest_clone_group['token_count']} token × "
            f"{largest_clone_group['instance_count']} 实例"
        )
        largest_note = (
            f"{largest_clone_group['id']} · 重复 token {largest_clone_group['duplicated_tokens']}"
        )
    else:
        largest_value = "无"
        largest_note = "未发现达到阈值的克隆"
    cards = [
        (
            "克隆组数",
            str(summary["clone_group_count"]),
            f"参与文件 {summary['involved_file_count']} 个",
        ),
        (
            "重复 token 占比",
            _format_percentage(summary["token_duplication_ratio"]),
            f"{summary['duplicated_token_occurrences']} / {summary['total_tokens']} 个 token",
        ),
        (
            "重复行占比",
            _format_percentage(summary["line_duplication_ratio"]),
            f"{summary['duplicated_line_occurrences']} / {summary['total_lines']} 行",
        ),
        ("最大克隆组", largest_value, largest_note),
        (
            "参与文件数",
            str(summary["involved_file_count"]),
            f"受跟踪 {summary['tracked_file_count']} 个文件，已扫描 {summary['scanned_file_count']} 个",
        ),
        (
            "跳过高频窗口",
            str(summary["skipped_window_count"]),
            f"窗口出现次数上限 {summary['window_occurrence_limit']}",
        ),
    ]
    parts = []
    for label, value, note in cards:
        parts.append(
            '<div class="card">'
            f'<div class="card-label">{html.escape(label)}</div>'
            f'<div class="card-value">{html.escape(value)}</div>'
            f'<div class="card-note">{html.escape(note)}</div>'
            "</div>"
        )
    return "\n".join(parts)


def _render_html_document(report: dict, repo_root: Path) -> str:
    """生成自包含的中文 HTML 报告：内联 CSS/JS，不引用任何外部资源。"""
    summary = report["summary"]
    clones = report["clones"]
    parameters = report["parameters"]
    line_cache: dict[str, list[str] | None] = {}
    filter_files = sorted({instance["file"] for clone in clones for instance in clone["instances"]})
    file_options = ['<option value="">全部文件</option>']
    for file_path in filter_files:
        escaped_path = html.escape(file_path, quote=True)
        file_options.append(f'<option value="{escaped_path}">{escaped_path}</option>')
    clone_rows, embedded_group_count = _render_clone_rows(clones, repo_root, line_cache)
    unembedded_group_count = len(clones) - embedded_group_count
    if not clones:
        empty_message = "没有发现达到阈值的重复代码块。"
    else:
        empty_message = "没有符合筛选条件的克隆组。"
    if unembedded_group_count > 0:
        source_note = (
            f"源码片段说明：前 {embedded_group_count} 组已嵌入每个实例的前 "
            f"{MAX_EMBEDDED_LINES_PER_INSTANCE} 行源码（超出部分注明截断）；"
            f"其余 {unembedded_group_count} 组仅列出文件与行号位置。"
        )
    else:
        source_note = (
            "源码片段说明：每个克隆实例展开后可查看前 "
            f"{MAX_EMBEDDED_LINES_PER_INSTANCE} 行源码（超出部分注明截断）。"
        )
    parameter_text = (
        f"最小 token 数 {parameters['min_tokens']} · "
        f"高频窗口上限 {parameters['max_window_occurrences']} · "
        f"扫描文件 {summary['scanned_file_count']} 个 · "
        f"总 token {summary['total_tokens']} 个 · "
        f"耗时 {summary['elapsed_seconds']} 秒"
    )
    table_head = (
        "<thead><tr>"
        "<th>编号</th><th>token 数</th><th>实例数</th>"
        "<th>涉及文件</th><th>重复 token</th><th>重复行</th>"
        "</tr></thead>"
    )
    if clone_rows:
        table_body = "\n".join(clone_rows)
    else:
        table_body = ""
    document_parts = [
        "<!DOCTYPE html>",
        '<html lang="zh-CN">',
        "<head>",
        '<meta charset="utf-8">',
        '<meta name="viewport" content="width=device-width, initial-scale=1">',
        "<title>Rust 重复代码检查报告</title>",
        f"<style>{_HTML_STYLE}</style>",
        "</head>",
        "<body>",
        '<header class="page-header">',
        "<h1>Rust 重复代码检查报告</h1>",
        f"<p>{html.escape(parameter_text)}</p>",
        f"<p>仓库：{html.escape(str(repo_root))}</p>",
        "</header>",
        "<main>",
        '<section class="cards">',
        _render_summary_cards(summary),
        "</section>",
        '<section class="panel">',
        "<h2>克隆组（按重复量降序）</h2>",
        '<div class="filters">',
        "<label>按文件过滤：",
        '<select id="file-filter" aria-label="按文件过滤">',
        "".join(file_options),
        "</select></label>",
        "<label>搜索：",
        '<input id="clone-search" type="search" '
        'placeholder="输入文件路径或克隆编号" aria-label="搜索克隆组">',
        "</label>",
        '<button id="expand-all" type="button">全部展开</button>',
        '<button id="collapse-all" type="button">全部收起</button>',
        '<span id="filter-status">显示 0 / 0 组</span>',
        "</div>",
        f'<p class="source-note">{html.escape(source_note)}</p>',
        "<table>",
        table_head,
        table_body,
        f'<tbody id="empty-result"><tr><td colspan="6">{html.escape(empty_message)}</td></tr></tbody>',
        "</table>",
        "</section>",
        "<footer>由 clone_scan.py 生成 · 类型 2 归一化 token 克隆检测</footer>",
        "</main>",
        f"<script>{_HTML_SCRIPT}</script>",
        "</body>",
        "</html>",
        "",
    ]
    return "\n".join(document_parts)


def run_clone_scan(repo_root: Path, output_dir: Path, min_tokens: int = 50) -> dict:
    """扫描 repo_root 中受 git 跟踪的 Rust 文件，检测重复代码块并写出报告与页面。

    写出 output_dir/clones/report.json 与 output_dir/clones/index.html。
    返回值是汇总 dict：顶层既有 summary 里的全部指标（clone_group_count、
    duplicated_token_occurrences、duplicated_line_occurrences、total_tokens、
    token_duplication_ratio、top_files 等），也包含 parameters、summary、
    skipped_window_count 与 clones，方便调用方直接取用或核对 report.json。
    """
    if min_tokens < 1:
        raise ValueError("min_tokens 必须至少为 1")
    started_at = time.perf_counter()
    repo_root = Path(repo_root)
    output_dir = Path(output_dir)
    tracked_files = list_tracked_rust_files(repo_root)
    stream = _collect_token_stream(repo_root, tracked_files)
    window_occurrences = _index_minimum_windows(
        stream.token_ids, stream.file_starts, stream.file_ends, min_tokens
    )
    raw_groups, skipped_window_count = _find_clone_groups(
        stream.token_ids,
        stream.file_starts,
        stream.file_ends,
        window_occurrences,
        min_tokens,
        MAX_WINDOW_OCCURRENCES,
    )
    filtered_groups = _filter_contained_instances(raw_groups)
    clones = _build_clone_records(filtered_groups, stream)
    elapsed_seconds = time.perf_counter() - started_at
    summary = _build_summary(clones, stream, skipped_window_count, elapsed_seconds)
    parameters = {
        "min_tokens": min_tokens,
        "max_window_occurrences": MAX_WINDOW_OCCURRENCES,
        "hash_bit_width": 64,
        "hash_base": WINDOW_HASH_BASE,
        "tracked_file_command": "git ls-files -z -- '*.rs'",
        "normalization": (
            "non-keyword identifiers/numbers/strings/chars/lifetimes folded to placeholders; "
            "keywords and punctuation kept verbatim"
        ),
    }
    report = {
        "parameters": parameters,
        "summary": summary,
        "clones": clones,
        "skipped_window_count": skipped_window_count,
    }
    clones_directory = output_dir / "clones"
    clones_directory.mkdir(parents=True, exist_ok=True)
    report_path = clones_directory / "report.json"
    report_path.write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
        newline="\n",
    )
    html_document = _render_html_document(report, repo_root)
    (clones_directory / "index.html").write_text(html_document, encoding="utf-8", newline="\n")
    result = dict(summary)
    result["parameters"] = parameters
    result["summary"] = summary
    result["skipped_window_count"] = skipped_window_count
    result["clones"] = clones
    return result
