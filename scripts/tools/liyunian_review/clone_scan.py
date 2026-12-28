"""Rust 重复代码（clone）检查：用 jscpd 做 token 级重复检测并渲染统一报告。

检测交给固定的 jscpd 5.5.0（npx --yes jscpd@5.5.0 --format rust --min-tokens N
--min-lines 1，JSON 报告；排除 target/node_modules/.git/artifacts/site/.venv/dist）。
本模块只做三件事：组织命令、把原始 JSON 映射成统一结构（map_jscpd_report）、
渲染自包含中文 HTML（render_clone_report_html）。

克隆组 = 参考位置（firstFile 文件与起止行）、token 数和 kind 相同的 jscpd duplicates
合并；实例 = 参考实例 + 各条 secondFile 实例。duplicated_tokens/duplicated_lines 与
duplicated_token_occurrences/duplicated_line_occurrences 统计全部实例（含参考实例）；
占比优先取 jscpd statistics.total 的 percentageTokens/percentage（除以 100），其
duplicatedTokens/duplicatedLines 只计额外副本。parameters.ratio_source 记录口径来源。
输出 output_dir/clones 下的 jscpd-report.json（原始报告，保留）、report.json 与 index.html。
"""

from __future__ import annotations

import html
import json
import math
import os
import shutil
import subprocess
import time
from pathlib import Path
from typing import Any

# jscpd 的固定版本与固定参数：升级版本时同步更新这里、文档和测试断言。
JSCPD_VERSION = "5.5.0"
JSCPD_MIN_LINES = 1
JSCPD_REPORT_NAME = "jscpd-report"
JSCPD_JSON_REPORT_NAME = "jscpd-report.json"
DEFAULT_JSCPD_TIMEOUT_SECONDS = 300.0
JSCPD_TIMEOUT_ENV_VAR = "LIYUNIAN_REVIEW_JSCPD_TIMEOUT"

# 扫描时排除的目录：只保留 Rust 源码。experiments/ 不排除，与旧工具保持一致。
JSCPD_IGNORE_PATTERNS = (
    "**/target/**",
    "**/node_modules/**",
    "**/.git/**",
    "**/artifacts/**",
    "**/site/**",
    "**/.venv/**",
    "**/dist/**",
)

# HTML 页面最多嵌入 jscpd fragment 的克隆组数，以及 top_files 保留的文件数。
MAX_EMBEDDED_CLONE_GROUPS = 100
TOP_FILES_LIMIT = 20

_HTML_STYLE = """
:root { --bg: #f4f6fb; --panel: #ffffff; --ink: #1c2434; --muted: #5f6b81; --line: #dbe2ef; --accent: #2c5cc5; --accent-soft: #e8efff; --code-bg: #101827; --code-ink: #e6edf7; }
* { box-sizing: border-box; }
body { margin: 0; background: var(--bg); color: var(--ink); font-family: "Segoe UI", "Microsoft YaHei", "PingFang SC", "Noto Sans CJK SC", sans-serif; line-height: 1.55; }
.page-header { padding: 28px 32px 18px; background: linear-gradient(120deg, #1f3a6e, #2c5cc5); color: #fff; }
.page-header h1 { margin: 0 0 6px; font-size: 26px; letter-spacing: 0.5px; }
.page-header p { margin: 2px 0; color: #dbe6ff; font-size: 14px; }
main { padding: 22px 32px 40px; max-width: 1500px; margin: 0 auto; }
.cards { display: grid; grid-template-columns: repeat(auto-fit, minmax(190px, 1fr)); gap: 14px; margin-bottom: 18px; }
.card { background: var(--panel); border: 1px solid var(--line); border-radius: 10px; padding: 14px 16px; box-shadow: 0 1px 2px rgba(20, 35, 70, 0.05); }
.card-label { color: var(--muted); font-size: 13px; }
.card-value { font-size: 24px; font-weight: 700; margin: 4px 0; color: var(--accent); }
.card-note { color: var(--muted); font-size: 12px; }
.panel { background: var(--panel); border: 1px solid var(--line); border-radius: 10px; padding: 16px 18px; margin-bottom: 16px; }
.panel h2 { margin: 0 0 10px; font-size: 17px; }
.method-note { margin: 0; font-size: 13px; color: var(--ink); line-height: 1.7; }
.filters { display: flex; flex-wrap: wrap; align-items: center; gap: 12px 18px; margin-bottom: 10px; }
.filters label { font-size: 13px; color: var(--muted); display: flex; align-items: center; gap: 6px; }
.filters select, .filters input { font: inherit; font-size: 13px; padding: 5px 8px; border: 1px solid var(--line); border-radius: 6px; background: #fff; color: var(--ink); }
.filters input { width: 240px; }
.filters button { font: inherit; font-size: 13px; padding: 5px 12px; border: 1px solid var(--accent); border-radius: 6px; background: var(--accent-soft); color: var(--accent); cursor: pointer; }
.filters button:hover { background: var(--accent); color: #fff; }
#filter-status { font-size: 13px; color: var(--muted); }
.source-note { margin: 8px 0 2px; font-size: 12px; color: var(--muted); }
table { width: 100%; border-collapse: collapse; font-size: 13px; }
thead th { text-align: left; padding: 9px 10px; background: #eef2fa; border-bottom: 2px solid var(--line); color: var(--muted); font-weight: 600; white-space: nowrap; }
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
.snippet-code { margin: 6px 0 0; padding: 10px 12px; background: var(--code-bg); color: var(--code-ink); border-radius: 8px; overflow-x: auto; font-family: Consolas, "Cascadia Mono", "Courier New", monospace; font-size: 12px; line-height: 1.5; max-height: 520px; }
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
      if (show) { visibleCount += 1; }
    });
    if (status) { status.textContent = '显示 ' + visibleCount + ' / ' + groups.length + ' 组'; }
    if (emptyRow) { emptyRow.style.display = visibleCount === 0 ? '' : 'none'; }
  }
  function setAllDetails(open) {
    Array.prototype.forEach.call(document.querySelectorAll('details.clone-details'), function (item) {
      if (item.offsetParent !== null || open) { item.open = open; }
    });
  }
  if (fileSelect) { fileSelect.addEventListener('change', applyFilter); }
  if (searchInput) { searchInput.addEventListener('input', applyFilter); }
  var expandButton = document.getElementById('expand-all');
  var collapseButton = document.getElementById('collapse-all');
  if (expandButton) { expandButton.addEventListener('click', function () { setAllDetails(true); }); }
  if (collapseButton) { collapseButton.addEventListener('click', function () { setAllDetails(false); }); }
  applyFilter();
})();
"""


def _number_or_none(value: object) -> float | None:
    """把统计字段转成浮点数；缺失、布尔或非数字字符串返回 None 以便走回退口径。"""
    if isinstance(value, bool):
        return None
    if isinstance(value, (int, float)):
        return float(value)
    if isinstance(value, str):
        try:
            return float(value)
        except ValueError:
            return None
    return None


def _int_or_zero(value: object) -> int:
    """把 jscpd 报告里的数字字段宽松地转成整数，缺失或非法时返回 0。"""
    number = _number_or_none(value)
    return int(number) if number is not None else 0


def _clamp_ratio(value: float) -> float:
    """把比例夹到 0..1，避免上游百分数超过 100 时产生无意义的占比。"""
    return max(0.0, min(1.0, value))


def _select_duplication_ratio(
    total_statistics: dict[str, Any],
    *,
    percentage_key: str,
    duplicated_key: str,
    total_key: str,
    occurrence_count: int,
    total_fallback: int,
) -> tuple[float, str]:
    """按 jscpd 百分数、jscpd 计数比值、全部实例因数的顺序选出占比与口径说明。"""
    percentage = _number_or_none(total_statistics.get(percentage_key))
    if percentage is not None:
        return _clamp_ratio(percentage / 100.0), f"jscpd.statistics.total.{percentage_key}/100"
    duplicated = _number_or_none(total_statistics.get(duplicated_key))
    total = _number_or_none(total_statistics.get(total_key))
    if duplicated is not None and total is not None and total > 0:
        return (
            _clamp_ratio(duplicated / total),
            f"jscpd.statistics.total.{duplicated_key}/{total_key}",
        )
    if total_fallback > 0:
        return (
            _clamp_ratio(occurrence_count / total_fallback),
            "clone occurrences/total (jscpd statistics unavailable)",
        )
    return 0.0, "unavailable (no jscpd statistics and no token total)"


def _normalize_repo_path(raw_path: str, repo_root: Path) -> str:
    """把 jscpd 的文件名统一成仓库相对 POSIX 路径（Windows 反斜杠转正斜杠）。"""
    text = str(raw_path).replace("\\", "/")
    while text.startswith("./"):
        text = text[2:]
    roots = {repo_root.as_posix(), repo_root.resolve().as_posix()}
    comparable_text = text.lower() if os.name == "nt" else text
    for root in roots:
        normalized_root = root.rstrip("/")
        if not normalized_root:
            continue
        comparable_root = normalized_root.lower() if os.name == "nt" else normalized_root
        if comparable_text.startswith(comparable_root + "/"):
            return text[len(normalized_root) + 1 :]
    return text


def _instance_from_side(side: object, token_count: int, repo_root: Path) -> dict | None:
    """从 jscpd 的 firstFile/secondFile 构造一个实例；缺少文件名的异常数据返回 None。"""
    if not isinstance(side, dict):
        return None
    name = side.get("name")
    if not isinstance(name, str) or not name.strip():
        return None
    start_loc = side.get("startLoc")
    end_loc = side.get("endLoc")
    start_line = (
        _int_or_zero(start_loc.get("line") if isinstance(start_loc, dict) else None)
        or _int_or_zero(side.get("start"))
        or 1
    )
    end_line = (
        _int_or_zero(end_loc.get("line") if isinstance(end_loc, dict) else None)
        or _int_or_zero(side.get("end"))
        or start_line
    )
    if end_line < start_line:
        end_line = start_line
    return {
        "file": _normalize_repo_path(name, repo_root),
        "start_line": start_line,
        "end_line": end_line,
        "token_count": token_count,
    }


def _is_complete_duplicate(duplicate: dict, repo_root: Path) -> bool:
    """判断一条 jscpd duplicate 是否同时带有可用的 firstFile 与 secondFile。"""
    return (
        _instance_from_side(duplicate.get("firstFile"), 0, repo_root) is not None
        and _instance_from_side(duplicate.get("secondFile"), 0, repo_root) is not None
    )


def _collect_clone_groups(raw_duplicates: list[dict], repo_root: Path) -> list[dict]:
    """把 jscpd duplicates 合并成克隆组，按 duplicated_tokens 稳定降序并编号 clone-1...。"""
    instances_by_key: dict[tuple[str, int, int, int, str], list[dict]] = {}
    seen_by_key: dict[tuple[str, int, int, int, str], set[tuple[str, int, int]]] = {}
    fragment_by_key: dict[tuple[str, int, int, int, str], str] = {}
    for duplicate in raw_duplicates:
        token_count = _int_or_zero(duplicate.get("tokens"))
        raw_kind = duplicate.get("kind")
        kind = raw_kind if isinstance(raw_kind, str) and raw_kind else "exact"
        raw_fragment = duplicate.get("fragment")
        fragment = raw_fragment if isinstance(raw_fragment, str) else ""
        first = _instance_from_side(duplicate.get("firstFile"), token_count, repo_root)
        second = _instance_from_side(duplicate.get("secondFile"), token_count, repo_root)
        if first is None or second is None:
            continue
        reference_key = (first["file"], first["start_line"], first["end_line"], token_count, kind)
        instances = instances_by_key.get(reference_key)
        if instances is None:
            instances = [first]
            instances_by_key[reference_key] = instances
            seen_by_key[reference_key] = {(first["file"], first["start_line"], first["end_line"])}
            fragment_by_key[reference_key] = fragment
        second_location = (second["file"], second["start_line"], second["end_line"])
        if second_location not in seen_by_key[reference_key]:
            seen_by_key[reference_key].add(second_location)
            instances.append(second)
    records: list[dict] = []
    for reference_key, instances in instances_by_key.items():
        token_count = reference_key[3]
        duplicated_lines = sum(
            instance["end_line"] - instance["start_line"] + 1 for instance in instances
        )
        records.append(
            {
                "token_count": token_count,
                "kind": reference_key[4],
                "instance_count": len(instances),
                "instances": instances,
                "duplicated_tokens": token_count * len(instances),
                "duplicated_lines": duplicated_lines,
                "fragment": fragment_by_key[reference_key],
            }
        )
    # 只按 duplicated_tokens 降序；同值由稳定排序保持 jscpd 首次出现的顺序。
    records.sort(key=lambda record: -record["duplicated_tokens"])
    return [{"id": f"clone-{index}", **record} for index, record in enumerate(records, start=1)]


def _collect_top_files(clones: list[dict]) -> list[dict]:
    """按文件汇总重复实例数、涉及克隆组数与重复量，返回 duplicated_tokens 最多的文件。"""
    statistics: dict[str, dict[str, int]] = {}
    for clone in clones:
        group_files = sorted({instance["file"] for instance in clone["instances"]})
        for file_path in group_files:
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


def _build_parameters(min_tokens: int, ratio_source: str) -> dict:
    """返回写入报告的 jscpd 参数与口径说明。"""
    return {
        "min_tokens": min_tokens,
        "min_lines": JSCPD_MIN_LINES,
        "tool": "jscpd",
        "tool_version": JSCPD_VERSION,
        "format": "rust",
        "reporters": ["json"],
        "ignore_patterns": list(JSCPD_IGNORE_PATTERNS),
        "ratio_source": ratio_source,
        "detection_semantics": (
            "jscpd token-level clone detection (kind: exact/renamed/...); not a semantic proof"
        ),
        "grouping_rule": (
            "merge duplicate pairs sharing reference location (firstFile), tokens and kind; "
            "instances = reference + every secondFile"
        ),
        "occurrence_definition": (
            "duplicated_tokens/duplicated_lines count every instance including the reference; "
            "jscpd statistics count only extra copies"
        ),
    }


def map_jscpd_report(raw_report: dict, repo_root: Path, min_tokens: int) -> dict:
    """把 jscpd 原始报告映射成统一报告结构（纯函数：不读写文件、不读取时间）。"""
    report_data = raw_report if isinstance(raw_report, dict) else {}
    duplicates_value = report_data.get("duplicates")
    raw_duplicates: list[dict[str, Any]] = (
        [item for item in duplicates_value if isinstance(item, dict)]
        if isinstance(duplicates_value, list)
        else []
    )
    repository_root = Path(repo_root)
    valid_duplicates: list[dict[str, Any]] = [
        item for item in raw_duplicates if _is_complete_duplicate(item, repository_root)
    ]
    clones = _collect_clone_groups(valid_duplicates, repository_root)
    statistics_value = report_data.get("statistics")
    total_value = statistics_value.get("total") if isinstance(statistics_value, dict) else None
    total_statistics: dict[str, Any] = total_value if isinstance(total_value, dict) else {}
    total_tokens = _int_or_zero(total_statistics.get("tokens"))
    total_lines = _int_or_zero(total_statistics.get("lines"))
    scanned_file_count = _int_or_zero(total_statistics.get("sources"))
    duplicated_token_occurrences = sum(clone["duplicated_tokens"] for clone in clones)
    duplicated_line_occurrences = sum(clone["duplicated_lines"] for clone in clones)
    token_ratio, token_ratio_source = _select_duplication_ratio(
        total_statistics,
        percentage_key="percentageTokens",
        duplicated_key="duplicatedTokens",
        total_key="tokens",
        occurrence_count=duplicated_token_occurrences,
        total_fallback=total_tokens,
    )
    line_ratio, line_ratio_source = _select_duplication_ratio(
        total_statistics,
        percentage_key="percentage",
        duplicated_key="duplicatedLines",
        total_key="lines",
        occurrence_count=duplicated_line_occurrences,
        total_fallback=total_lines,
    )
    ratio_source = f"tokens: {token_ratio_source}; lines: {line_ratio_source}"
    jscpd_duplicated_tokens_value = _number_or_none(total_statistics.get("duplicatedTokens"))
    jscpd_duplicated_lines_value = _number_or_none(total_statistics.get("duplicatedLines"))
    jscpd_duplicated_tokens: int = (
        int(jscpd_duplicated_tokens_value)
        if jscpd_duplicated_tokens_value is not None
        else sum(_int_or_zero(item.get("tokens")) for item in valid_duplicates)
    )
    jscpd_duplicated_lines: int = (
        int(jscpd_duplicated_lines_value)
        if jscpd_duplicated_lines_value is not None
        else sum(_int_or_zero(item.get("lines")) for item in valid_duplicates)
    )
    involved_files = {instance["file"] for clone in clones for instance in clone["instances"]}
    largest_clone_group = None
    if clones:
        first_clone = clones[0]
        largest_clone_group = {
            key: first_clone[key]
            for key in (
                "id",
                "token_count",
                "instance_count",
                "duplicated_tokens",
                "duplicated_lines",
            )
        }
    kind_counts: dict[str, int] = {}
    for clone in clones:
        kind_counts[clone["kind"]] = kind_counts.get(clone["kind"], 0) + 1
    summary = {
        "scanned_file_count": scanned_file_count,
        "total_tokens": total_tokens,
        "total_lines": total_lines,
        "clone_group_count": len(clones),
        "clone_pair_count": len(valid_duplicates),
        "cloned_instance_count": sum(clone["instance_count"] for clone in clones),
        "duplicated_token_occurrences": duplicated_token_occurrences,
        "duplicated_line_occurrences": duplicated_line_occurrences,
        "jscpd_duplicated_tokens": jscpd_duplicated_tokens,
        "jscpd_duplicated_lines": jscpd_duplicated_lines,
        "token_duplication_ratio": token_ratio,
        "line_duplication_ratio": line_ratio,
        "involved_file_count": len(involved_files),
        "largest_clone_group": largest_clone_group,
        "top_files": _collect_top_files(clones),
        "kind_counts": kind_counts,
        "skipped_window_count": 0,
    }
    parameters = _build_parameters(min_tokens, ratio_source)
    return {
        "parameters": parameters,
        "summary": summary,
        "clones": clones,
        "skipped_window_count": 0,
    }


def _format_percentage(ratio: float) -> str:
    """把 0..1 的比例格式化为保留两位小数的百分比文本。"""
    return f"{ratio * 100:.2f}%"


def _render_clone_rows(clones: list[dict]) -> list[str]:
    """生成每个克隆组的表格 tbody（主行与详情行）；前 100 组嵌入 jscpd fragment。"""
    rows: list[str] = []
    for clone_index, clone in enumerate(clones):
        instances = clone["instances"]
        files = sorted({instance["file"] for instance in instances})
        files_text = (
            "、".join(files)
            if len(files) <= 3
            else f"{'、'.join(files[:3])} 等 {len(files)} 个文件"
        )
        instance_blocks = "\n".join(
            '<div class="instance"><div class="instance-head">'
            f'<code class="file-path">{html.escape(instance["file"])}</code>'
            f'<span class="line-range">第 {instance["start_line"]}–{instance["end_line"]} 行</span>'
            f'<span class="muted">{instance["token_count"]} 个 token</span>'
            "</div></div>"
            for instance in instances
        )
        embed_suffix = ""
        if clone_index < MAX_EMBEDDED_CLONE_GROUPS:
            fragment = clone.get("fragment") or ""
            if fragment:
                fragment_block = (
                    '<details class="snippet">'
                    "<summary>展开 jscpd 源码片段（来自参考实例）</summary>"
                    f'<pre class="snippet-code"><code>{html.escape(fragment)}</code></pre>'
                    "</details>"
                )
            else:
                fragment_block = (
                    '<div class="snippet-missing">jscpd 未提供源码片段，仅列出位置。</div>'
                )
        else:
            fragment_block = (
                '<div class="snippet-missing">本组仅列出文件与行号位置，未嵌入源码片段。</div>'
            )
            embed_suffix = "（仅路径位置）"
        files_attribute = html.escape("|".join(files), quote=True)
        search_attribute = html.escape(" ".join([clone["id"], clone["kind"], *files]), quote=True)
        rows.append(
            f'<tbody class="clone-group" data-files="{files_attribute}" '
            f'data-search="{search_attribute}"><tr class="clone-row">'
            f'<td><span class="clone-id">{html.escape(clone["id"])}</span></td>'
            f"<td>{html.escape(clone['kind'])}</td>"
            f'<td class="number-cell">{clone["token_count"]}</td>'
            f'<td class="number-cell">{clone["instance_count"]}</td>'
            f'<td class="number-cell">{clone["duplicated_tokens"]}</td>'
            f'<td class="number-cell">{clone["duplicated_lines"]}</td>'
            f'<td class="files-cell">{html.escape(files_text)}</td>'
            '</tr><tr class="clone-detail-row"><td colspan="7"><details class="clone-details">'
            f"<summary>展开 {clone['instance_count']} 个实例与 jscpd 片段{embed_suffix}</summary>"
            f'<div class="instance-list">{instance_blocks}</div>{fragment_block}'
            "</details></td></tr></tbody>"
        )
    return rows


def _render_summary_cards(summary: dict, parameters: dict) -> str:
    """生成摘要卡片：克隆组数、重复 token/行占比、最大克隆组、参与文件数与 jscpd 参数。"""
    largest = summary.get("largest_clone_group")
    if isinstance(largest, dict):
        largest_value = f"{largest['token_count']} token × {largest['instance_count']} 实例"
        largest_note = f"{largest['id']} · 重复 token {largest['duplicated_tokens']}"
    else:
        largest_value = "无"
        largest_note = "未发现达到阈值的克隆"
    cards = [
        (
            "克隆组数",
            str(summary["clone_group_count"]),
            f"克隆实例 {summary['cloned_instance_count']} 个 · "
            f"涉及文件 {summary['involved_file_count']} 个",
        ),
        (
            "重复 token 占比",
            _format_percentage(summary["token_duplication_ratio"]),
            f"jscpd 统计 {summary['jscpd_duplicated_tokens']} / {summary['total_tokens']} 个 token",
        ),
        (
            "重复行占比",
            _format_percentage(summary["line_duplication_ratio"]),
            f"jscpd 统计 {summary['jscpd_duplicated_lines']} / {summary['total_lines']} 行",
        ),
        ("最大克隆组", largest_value, largest_note),
        (
            "参与文件数",
            str(summary["involved_file_count"]),
            f"jscpd 扫描 {summary['scanned_file_count']} 个文件",
        ),
        (
            "jscpd 版本与参数",
            f"jscpd {parameters['tool_version']}",
            f"--min-tokens {parameters['min_tokens']} · "
            f"--min-lines {parameters['min_lines']} · --format {parameters['format']}",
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


def render_clone_report_html(report: dict, repo_root: Path) -> str:
    """把统一报告渲染成自包含的中文 HTML 页面（内联 CSS/JS，不引用任何外部资源）。"""
    summary = report["summary"]
    clones = report["clones"]
    parameters = report["parameters"]
    filter_files = sorted({instance["file"] for clone in clones for instance in clone["instances"]})
    file_options = ['<option value="">全部文件</option>']
    for file_path in filter_files:
        escaped_path = html.escape(file_path, quote=True)
        file_options.append(f'<option value="{escaped_path}">{escaped_path}</option>')
    embedded_group_count = min(len(clones), MAX_EMBEDDED_CLONE_GROUPS)
    unembedded_group_count = len(clones) - embedded_group_count
    if not clones:
        empty_message = "没有发现达到阈值的重复代码块。"
        source_note = "源码片段说明：未发现重复代码块，没有可嵌入的片段。"
    else:
        empty_message = "没有符合筛选条件的克隆组。"
        source_note = (
            f"源码片段说明：前 {embedded_group_count} 组已嵌入 jscpd 的 fragment"
            "（每个克隆组一份，取自参考实例）；"
            f"其余 {unembedded_group_count} 组超出嵌入上限，仅列出文件与行号位置。"
            if unembedded_group_count > 0
            else "源码片段说明：每个克隆组展开后可查看 jscpd 提供的 fragment（取自参考实例）。"
        )
    elapsed_seconds = summary.get("elapsed_seconds")
    elapsed_text = (
        f"耗时 {elapsed_seconds} 秒" if isinstance(elapsed_seconds, (int, float)) else "耗时未记录"
    )
    parameter_text = (
        f"工具 jscpd {parameters['tool_version']} · 最小 token 数 {parameters['min_tokens']} · "
        f"最小行数 {parameters['min_lines']} · 扫描文件 {summary['scanned_file_count']} 个 · "
        f"总 token {summary['total_tokens']} 个 · 总行 {summary['total_lines']} 行 · {elapsed_text}"
    )
    methodology_note = (
        "检测口径：本报告由 jscpd 按 Rust token 流做重复检测（kind 可能是 exact、renamed 等），"
        "只说明 token 序列重复，不是语义等价证明，也不能替代人工判断。"
        f"占比口径：{parameters.get('ratio_source', '未知')}；"
        "duplicated_token_occurrences / duplicated_line_occurrences 统计每个克隆实例的全部 "
        "token 与行（含参考副本），而 jscpd 的 duplicatedTokens / duplicatedLines 只统计每个"
        "重复关系的额外副本，二者不是同一口径。克隆组合并规则：参考位置（firstFile 的文件"
        "与起止行）、token 数和 kind 相同的 jscpd duplicate 合并为一组。"
    )
    table_head = (
        "<thead><tr><th>编号</th><th>类型</th><th>token 数</th><th>实例数</th>"
        "<th>重复 token</th><th>重复行</th><th>涉及文件</th></tr></thead>"
    )
    return (
        "<!DOCTYPE html>\n"
        '<html lang="zh-CN">\n'
        '<head><meta charset="utf-8">'
        '<meta name="viewport" content="width=device-width, initial-scale=1">'
        f"<title>Rust 重复代码检查报告</title><style>{_HTML_STYLE}</style></head>\n"
        '<body><header class="page-header"><h1>Rust 重复代码检查报告</h1>'
        f"<p>{html.escape(parameter_text)}</p>"
        f"<p>仓库：{html.escape(str(repo_root))}</p></header>\n"
        f'<main><section class="cards">{_render_summary_cards(summary, parameters)}</section>\n'
        '<section class="panel"><h2>检测口径</h2>'
        f'<p class="method-note">{html.escape(methodology_note)}</p></section>\n'
        '<section class="panel"><h2>克隆组（按重复量降序）</h2>\n'
        '<div class="filters"><label>按文件过滤：'
        f'<select id="file-filter" aria-label="按文件过滤">{"".join(file_options)}</select></label>'
        '<label>搜索：<input id="clone-search" type="search" '
        'placeholder="输入文件路径、克隆编号或类型" aria-label="搜索克隆组"></label>'
        '<button id="expand-all" type="button">全部展开</button>'
        '<button id="collapse-all" type="button">全部收起</button>'
        '<span id="filter-status">显示 0 / 0 组</span></div>\n'
        f'<p class="source-note">{html.escape(source_note)}</p>\n'
        f"<table>{table_head}{''.join(_render_clone_rows(clones))}"
        f'<tbody id="empty-result"><tr><td colspan="7">{html.escape(empty_message)}</td></tr></tbody>'
        "</table></section>\n"
        "<footer>由 clone_scan.py 生成 · 基于 jscpd 的 Rust token 级重复检测"
        "（kind: exact/renamed 等）</footer>\n"
        f"</main><script>{_HTML_SCRIPT}</script></body></html>\n"
    )


def find_npx_executable() -> str:
    """在 PATH 中查找 npx；找不到时抛出清晰的 RuntimeError。"""
    npx_path = shutil.which("npx")
    if npx_path is None:
        raise RuntimeError(
            "找不到 npx：重复代码检查需要 Node.js（npx 会按需运行 jscpd@"
            f"{JSCPD_VERSION}）。请安装 Node.js 并确认 npx 在 PATH 中。"
        )
    return npx_path


def _jscpd_arguments(repo_root: Path, clones_directory: Path, min_tokens: int) -> list[str]:
    """jscpd 的命令行参数（不含 npx 可执行文件本身）。"""
    command = ["--yes", f"jscpd@{JSCPD_VERSION}", "--format", "rust"]
    command += ["--min-tokens", str(min_tokens), "--min-lines", str(JSCPD_MIN_LINES)]
    command += ["--reporters", "json", "--output", str(clones_directory)]
    command += ["--report-name", JSCPD_REPORT_NAME, "--silent"]
    command += ["--ignore", ",".join(JSCPD_IGNORE_PATTERNS), str(repo_root)]
    return command


def build_jscpd_command(
    repo_root: Path, clones_directory: Path, min_tokens: int, npx_path: str
) -> list[str]:
    """构造 jscpd 命令；Windows 的 npx.cmd 经 cmd /d /s /c 启动，不用 shell=True。"""
    arguments = _jscpd_arguments(repo_root, clones_directory, min_tokens)
    if os.name == "nt" and Path(npx_path).suffix.lower() in {".cmd", ".bat"}:
        comspec = os.environ.get("COMSPEC") or shutil.which("cmd.exe") or "cmd.exe"
        return [comspec, "/d", "/s", "/c", npx_path, *arguments]
    return [npx_path, *arguments]


def _resolve_timeout_seconds() -> float:
    """读取 jscpd 超时上限：环境变量 LIYUNIAN_REVIEW_JSCPD_TIMEOUT，默认 300 秒。"""
    raw_value = os.environ.get(JSCPD_TIMEOUT_ENV_VAR)
    if raw_value is None or not raw_value.strip():
        return DEFAULT_JSCPD_TIMEOUT_SECONDS
    try:
        timeout_seconds = float(raw_value)
    except ValueError as error:
        raise RuntimeError(
            f"环境变量 {JSCPD_TIMEOUT_ENV_VAR} 必须是正数秒数，当前值：{raw_value!r}"
        ) from error
    if not math.isfinite(timeout_seconds) or timeout_seconds <= 0:
        raise RuntimeError(
            f"环境变量 {JSCPD_TIMEOUT_ENV_VAR} 必须是正数秒数，当前值：{raw_value!r}"
        )
    return timeout_seconds


def _run_jscpd_command(command: list[str], repo_root: Path, timeout_seconds: float) -> None:
    """执行 jscpd 命令；非零退出、超时或无法启动时抛出带 stderr 的 RuntimeError。"""
    try:
        completed = subprocess.run(
            command,
            cwd=str(repo_root),
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout_seconds,
            check=False,
        )
    except subprocess.TimeoutExpired as error:
        raise RuntimeError(
            f"jscpd 执行超时（{timeout_seconds:g} 秒）；"
            f"可用环境变量 {JSCPD_TIMEOUT_ENV_VAR} 提高上限"
        ) from error
    except OSError as error:
        raise RuntimeError(f"无法启动 npx/jscpd：{error}") from error
    if completed.returncode != 0:
        stderr_tail = (completed.stderr or "").strip()[-4000:]
        stdout_tail = (completed.stdout or "").strip()[-2000:]
        detail = "\n".join(part for part in (stderr_tail, stdout_tail) if part)
        raise RuntimeError(f"jscpd 退出码 {completed.returncode}：{detail or '没有输出'}")


def _load_jscpd_report(report_path: Path, command: list[str]) -> dict:
    """读取 jscpd 写出的原始 JSON 报告；缺失或非法时抛出 RuntimeError。"""
    try:
        report_text = report_path.read_text(encoding="utf-8")
    except OSError as error:
        raise RuntimeError(
            f"jscpd 未写出报告文件 {report_path}（命令：{' '.join(command)}）：{error}"
        ) from error
    try:
        parsed = json.loads(report_text)
    except json.JSONDecodeError as error:
        raise RuntimeError(f"jscpd 报告 {report_path} 不是有效 JSON：{error}") from error
    if not isinstance(parsed, dict):
        raise RuntimeError(f"jscpd 报告 {report_path} 的顶层必须是 JSON 对象")
    return parsed


def run_clone_scan(repo_root: Path, output_dir: Path, min_tokens: int = 50) -> dict:
    """运行 jscpd 并写出 clones/jscpd-report.json、clones/report.json 与 clones/index.html。

    返回值是顶层汇总 dict：含 summary 里的全部指标（clone_group_count、
    cloned_instance_count、duplicated_token_occurrences、duplicated_line_occurrences、
    token_duplication_ratio、line_duplication_ratio、involved_file_count、
    largest_clone_group、top_files 等），以及 parameters、summary、skipped_window_count
    与 clones。jscpd 退出码非零、超时或报告缺失时抛出 RuntimeError。
    """
    if min_tokens < 1:
        raise ValueError("min_tokens 必须至少为 1")
    started_at = time.perf_counter()
    repo_root = Path(repo_root)
    output_dir = Path(output_dir)
    if not repo_root.is_dir():
        raise FileNotFoundError(f"仓库根目录不存在：{repo_root}")
    clones_directory = output_dir / "clones"
    clones_directory.mkdir(parents=True, exist_ok=True)
    raw_report_path = clones_directory / JSCPD_JSON_REPORT_NAME
    if raw_report_path.exists():
        raw_report_path.unlink()
    npx_path = find_npx_executable()
    command = build_jscpd_command(
        repo_root.resolve(), clones_directory.resolve(), min_tokens, npx_path
    )
    _run_jscpd_command(command, repo_root.resolve(), _resolve_timeout_seconds())
    raw_report = _load_jscpd_report(raw_report_path, command)
    report = map_jscpd_report(raw_report, repo_root, min_tokens)
    elapsed_seconds = time.perf_counter() - started_at
    summary = report["summary"]
    summary["elapsed_seconds"] = round(elapsed_seconds, 3)
    report_path = clones_directory / "report.json"
    report_path.write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n",
        encoding="utf-8",
        newline="\n",
    )
    html_document = render_clone_report_html(report, repo_root)
    (clones_directory / "index.html").write_text(html_document, encoding="utf-8", newline="\n")
    result = dict(summary)
    result["parameters"] = report["parameters"]
    result["summary"] = summary
    result["skipped_window_count"] = report["skipped_window_count"]
    result["clones"] = report["clones"]
    return result
