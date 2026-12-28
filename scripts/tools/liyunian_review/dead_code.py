"""死代码启发式候选报告。

引用关系来自 rust-analyzer SCIP 语义索引的 reference 边（visibility、attributes、
test 上下文由 tree-sitter-rust 语法树补全）。没有来自其他条目的引用、且不属于
测试/入口/trait 实现成员的条目列为候选，并单独列出显式 #[allow(dead_code)]
标记。它只给出需要人工确认的候选，不是自动删除依据；启发式说明与已知局限会
同时写入 report.json 与自包含的中文 HTML 报告。

公开函数：
    collect_dead_code_candidates(graph): 从图字典得到 (candidates, markers, excluded)。
    build_dead_code_report(graph): 生成 report 字典。
    render_dead_code_html_page(report): 渲染自包含中文 HTML。
    run_dead_code(repo_root, output_dir): 扫描并写出 dead-code/report.json 与
        dead-code/index.html，返回汇总字典。
"""

from __future__ import annotations

import html
import json
from collections import Counter
from pathlib import Path
from typing import Any

from .rust_graph import CANDIDATE_KINDS, build_repository_graph
from .scip_support import DEFAULT_RUST_ANALYZER

SCHEMA_VERSION = 1

# 外部可见/运行时入口属性：带这些属性的条目可能被外部代码或链接器使用，启发式排除。
EXTERNAL_VISIBILITY_ATTRIBUTES = frozenset(
    {
        "no_mangle",
        "export_name",
        "used",
        "link_name",
        "macro_export",
        "proc_macro",
        "proc_macro_derive",
        "proc_macro_attribute",
        "global_allocator",
        "panic_handler",
        "alloc_error_handler",
        "lang",
        "start",
        "rustc_std_internal_symbol",
    }
)

# 报告里使用的启发式判定说明（中文），同时写进 JSON 与页面。
HEURISTIC_NOTES = [
    "候选只考虑 fn/struct/enum/trait/type/const/static/union/macro/method 这些条目类别；mod 条目只是命名空间，不参与候选。",
    "引用关系来自 rust-analyzer SCIP 的引用出现：来自其他条目的引用边（item 到 item）与文件级引用边（文件到条目）都算已引用；同一符号的 definition 出现与来自自身的引用不计。contains 边不算引用。",
    "条目位于 #[cfg(test)] 模块内、带 #[test] 属性（含 tokio::test 这类路径），或属于 test/bench/example 路径的文件，视为测试代码并排除。",
    "名为 main 的条目、trait impl 的成员（方法/关联常量/关联类型）被启发式排除：trait 实现可能通过动态分发被调用。",
    "带 no_mangle、export_name、used、link_name、macro_export、proc_macro*、global_allocator、panic_handler、lang 等外部可见属性的条目被排除（属性来自 tree-sitter-rust 语法树）。",
    "pub 条目仍然列入候选，但 visibility 标注为 pub：从内部工具视角，外部 crate 可能使用它们。",
    "带 #[allow(dead_code)] 或 #[expect(dead_code)] 的条目仍然按同一规则检查，但会在 allow_dead_code_markers 中单独列出。",
    "宏生成或语法树未匹配到、visibility 为 unknown 的条目不进入候选，避免把无法确认来源的生成符号误报为死代码。",
]

# 报告中列出的已知局限（中文）。
LIMITATIONS = [
    "SCIP 覆盖 rust-analyzer 解析到的符号与引用；宏生成的条目没有对应的 tree-sitter 语法节点时 visibility 为 unknown，不进入候选。宏体里字符串/反射式名称不产生引用。",
    "cfg 条件按 rust-analyzer 的默认工作区配置解析（含 test 目标）；非测试 feature/平台分支的行为取决于索引生成时的配置。",
    "trait impl 成员被排除以防动态分发误报；trait 声明方法、默认方法按普通方法检查；trait 对象与宏派生代码可能仍带来少量候选噪声。",
    "测试条目对生产条目的引用仍然算引用，因此只在测试中使用的函数/类型不会被列为候选（偏保守）。",
    "通过 serde 名称、构建脚本、动态库导出或外部 crate 使用的 pub 条目无法判断，公开条目仍需人工确认。",
    "结果基于当前工作树生成的 SCIP 索引；未跟踪的 .rs 文件、被 gitignore 的文件不参与。索引比源码旧时按缓存规则重建，可用 --rebuild-index 强制重建。",
    "外部可见属性只检查条目级属性；#[cfg_attr(..., no_mangle)]、模块/文件级 #![allow(dead_code)] 不会挂到条目上。",
]


def _escape_html(value: Any) -> str:
    """HTML 转义。"""
    return html.escape(str(value), quote=True)


def _attribute_base_name(attribute_text: str) -> str:
    """取属性名（去掉参数与 unsafe(...) 包装），用于识别外部可见属性。"""
    text = attribute_text.strip()
    if text.startswith("unsafe(") and text.endswith(")"):
        text = text[len("unsafe(") : -1].strip()
    for separator in ("(", "=", " "):
        position = text.find(separator)
        if position >= 0:
            text = text[:position]
    return text.strip()


def _attribute_is_allow_dead_code(attribute_text: str) -> bool:
    """判断一条属性是否为显式 allow(dead_code) 或 expect(dead_code)（可同时列多个 lint）。"""
    text = attribute_text.strip()
    for attribute_name in ("allow", "expect"):
        prefix = attribute_name + "("
        if not text.startswith(prefix) or not text.endswith(")"):
            continue
        inner = text[len(prefix) : -1]
        if any(entry.strip() == "dead_code" for entry in inner.split(",")):
            return True
    return False


def _has_external_visibility_attribute(attributes: list[str]) -> bool:
    """条目是否带有外部可见/运行时入口属性。"""
    return any(
        _attribute_base_name(attribute) in EXTERNAL_VISIBILITY_ATTRIBUTES
        for attribute in attributes
    )


def _has_allow_dead_code(attributes: list[str]) -> bool:
    """条目是否显式写了 #[allow(dead_code)]。"""
    return any(_attribute_is_allow_dead_code(attribute) for attribute in attributes)


def _empty_excluded_counts() -> dict[str, int]:
    """排除原因计数的初始字典。"""
    return {
        "not_candidate_kind": 0,
        "unknown_visibility": 0,
        "test": 0,
        "main": 0,
        "trait_impl_member": 0,
        "external_visibility_attribute": 0,
        "referenced_by_other_item": 0,
    }


def collect_dead_code_candidates(
    graph: dict[str, Any],
) -> tuple[list[dict[str, Any]], list[dict[str, Any]], dict[str, int]]:
    """从图字典筛出死代码候选、allow(dead_code) 标记以及排除原因计数。"""
    referenced_by_other: set[str] = set()
    for edge in graph["edges"]:
        if edge["kind"] != "reference":
            continue
        if edge["source"] == edge["target"]:
            continue
        referenced_by_other.add(edge["target"])

    candidates: list[dict[str, Any]] = []
    markers: list[dict[str, Any]] = []
    excluded = _empty_excluded_counts()
    for item in graph["items"]:
        attributes = list(item.get("attributes", []))
        has_allow = _has_allow_dead_code(attributes)
        if has_allow:
            markers.append(
                {
                    "id": item["id"],
                    "item": item["qualified_name"],
                    "qualified_name": item["qualified_name"],
                    "name": item["name"],
                    "kind": item["kind"],
                    "file": item["file"],
                    "line": item["line"],
                    "end_line": item["end_line"],
                    "lines": item["lines"],
                    "visibility": item["visibility"],
                    "crate": item["crate"],
                    "attributes": attributes,
                }
            )
        if item["kind"] not in CANDIDATE_KINDS:
            excluded["not_candidate_kind"] += 1
            continue
        if item.get("visibility") == "unknown":
            excluded["unknown_visibility"] += 1
            continue
        if item.get("is_test"):
            excluded["test"] += 1
            continue
        if item["name"] == "main":
            excluded["main"] += 1
            continue
        if item.get("is_trait_impl_member") or item.get("is_trait_impl_method"):
            excluded["trait_impl_member"] += 1
            continue
        if _has_external_visibility_attribute(attributes):
            excluded["external_visibility_attribute"] += 1
            continue
        if item["id"] in referenced_by_other:
            excluded["referenced_by_other_item"] += 1
            continue
        candidates.append(
            {
                "id": item["id"],
                "qualified_name": item["qualified_name"],
                "name": item["name"],
                "kind": item["kind"],
                "file": item["file"],
                "line": item["line"],
                "end_line": item["end_line"],
                "lines": item["lines"],
                "visibility": item["visibility"],
                "crate": item["crate"],
                "module": item.get("module", ""),
                "attributes": attributes,
                "has_allow_dead_code": has_allow,
            }
        )
    candidates.sort(
        key=lambda entry: (-entry["lines"], entry["file"], entry["line"], entry["qualified_name"])
    )
    markers.sort(key=lambda entry: (entry["file"], entry["line"], entry["item"]))
    return candidates, markers, excluded


def build_dead_code_report(graph: dict[str, Any]) -> dict[str, Any]:
    """根据图字典生成完整的死代码报告字典。"""
    candidates, markers, excluded = collect_dead_code_candidates(graph)
    by_kind = Counter(entry["kind"] for entry in candidates)
    by_visibility = Counter(entry["visibility"] for entry in candidates)
    graph_summary = graph.get("summary", {})
    summary: dict[str, Any] = {
        "candidate_count": len(candidates),
        "candidate_lines": sum(entry["lines"] for entry in candidates),
        "candidate_files": len({entry["file"] for entry in candidates}),
        "by_kind": dict(sorted(by_kind.items())),
        "by_visibility": dict(sorted(by_visibility.items())),
        "allow_dead_code_count": len(markers),
        "excluded_counts": excluded,
        "scanned_file_count": graph_summary.get("file_count", len(graph.get("files", []))),
        "scanned_item_count": graph_summary.get("item_count", len(graph.get("items", []))),
        "reference_edge_count": graph_summary.get("reference_edge_count", 0),
    }
    return {
        "schema_version": SCHEMA_VERSION,
        "tool": "liyunian-review/dead-code",
        "summary": summary,
        "parameters": {
            "scan_scope": "git ls-files -- '*.rs'（当前工作树）；引用来自 rust-analyzer SCIP 索引",
            "candidate_kinds": sorted(CANDIDATE_KINDS),
            "sort": "lines 降序，然后 file、line 升序",
            "excluded_attributes": sorted(EXTERNAL_VISIBILITY_ATTRIBUTES),
            "public_items_are_candidates": True,
            "allow_dead_code_items_are_candidates": True,
        },
        "heuristics": list(HEURISTIC_NOTES),
        "limitations": list(LIMITATIONS),
        "candidates": candidates,
        "allow_dead_code_markers": markers,
    }


_DEAD_CODE_STYLE = """
:root { color-scheme: light; }
* { box-sizing: border-box; }
body { margin: 0; font-family: "Segoe UI", "Microsoft YaHei", "PingFang SC", sans-serif; background: #f5f6fa; color: #1e293b; }
a { color: #2563eb; }
.page-header { display: flex; justify-content: space-between; align-items: flex-end; gap: 16px; padding: 24px 32px 12px; }
.page-header h1 { margin: 0; font-size: 26px; letter-spacing: 1px; }
.subtitle { margin: 6px 0 0; color: #64748b; font-size: 13px; }
.nav-link { display: inline-block; padding: 8px 14px; border-radius: 8px; background: #1e293b; color: #f8fafc; text-decoration: none; font-size: 13px; white-space: nowrap; }
main { max-width: 1400px; margin: 0 auto; padding: 12px 24px 48px; }
.metric-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(170px, 1fr)); gap: 12px; margin-bottom: 16px; }
.metric-card { background: #ffffff; border: 1px solid #e2e8f0; border-radius: 12px; padding: 14px 16px; box-shadow: 0 1px 2px rgba(15,23,42,0.04); }
.metric-label { color: #64748b; font-size: 12px; }
.metric-value { font-size: 24px; font-weight: 700; margin-top: 4px; overflow-wrap: anywhere; }
.metric-detail { color: #64748b; font-size: 12px; margin-top: 4px; overflow-wrap: anywhere; }
.warning { background: #fff7ed; border: 1px solid #fdba74; color: #9a3412; border-radius: 12px; padding: 12px 16px; font-size: 13px; line-height: 1.7; margin-bottom: 16px; }
.warning strong { font-size: 14px; }
.card { background: #ffffff; border: 1px solid #e2e8f0; border-radius: 12px; padding: 14px; margin-bottom: 16px; }
.card h2 { font-size: 16px; margin: 0 0 10px; }
.toolbar { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; margin-bottom: 10px; font-size: 13px; }
.toolbar select, .toolbar input[type=search] { border: 1px solid #cbd5e1; border-radius: 8px; padding: 6px 10px; font-size: 13px; background: #ffffff; }
.toolbar input[type=search] { min-width: 240px; }
.toolbar button { border: 1px solid #cbd5e1; background: #f8fafc; border-radius: 8px; padding: 6px 12px; cursor: pointer; font-size: 13px; }
.toolbar .spacer { flex: 1; }
.table-scroll { overflow-x: auto; }
table { width: 100%; border-collapse: collapse; font-size: 12px; }
th { text-align: left; color: #475569; font-weight: 600; border-bottom: 1px solid #cbd5e1; padding: 7px 8px; white-space: nowrap; }
th.sortable { cursor: pointer; user-select: none; }
th.sortable:hover { color: #2563eb; }
td { border-bottom: 1px solid #eef2f7; padding: 7px 8px; vertical-align: top; overflow-wrap: anywhere; }
td.num, th.num { text-align: right; white-space: nowrap; }
tr:hover td { background: #f8fafc; }
.code { font-family: Consolas, "Cascadia Mono", monospace; font-size: 11px; }
.visibility { display: inline-block; padding: 1px 6px; border-radius: 999px; font-size: 11px; background: #e2e8f0; color: #334155; }
.visibility-pub { background: #dbeafe; color: #1d4ed8; }
.visibility-pubcrate { background: #fef3c7; color: #92400e; }
.badge-warn { display: inline-block; padding: 1px 6px; border-radius: 999px; font-size: 11px; background: #fee2e2; color: #b91c1c; margin-left: 4px; }
.badge-kind { display: inline-block; padding: 1px 6px; border-radius: 999px; font-size: 11px; background: #e0e7ff; color: #3730a3; }
.muted { color: #64748b; }
.note-list { margin: 8px 0 0; padding-left: 20px; color: #475569; font-size: 12px; line-height: 1.8; }
.attr-list { color: #475569; }
.pager-note { margin-top: 8px; color: #64748b; font-size: 12px; }
"""

_DEAD_CODE_SCRIPT = r"""
(function () {
  var DATA = window.__DEAD_CODE_DATA__;
  var candidates = DATA.candidates || [];
  var markers = DATA.markers || [];
  var state = { kind: '', visibility: '', query: '', sortKey: 'lines', sortDirection: 'desc' };
  var kindSelect = document.getElementById('kind-filter');
  var visibilitySelect = document.getElementById('visibility-filter');
  var searchInput = document.getElementById('search-input');
  var resetButton = document.getElementById('reset-button');
  var tableBody = document.getElementById('candidate-body');
  var tableHead = document.getElementById('candidate-head');
  var countLabel = document.getElementById('candidate-count-label');
  var markerBody = document.getElementById('marker-body');

  function escapeHtml(text) {
    return String(text).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;');
  }
  function compareValues(a, b) {
    if (typeof a === 'number' && typeof b === 'number') { return a - b; }
    var sa = String(a).toLowerCase();
    var sb = String(b).toLowerCase();
    if (sa < sb) { return -1; }
    if (sa > sb) { return 1; }
    return 0;
  }
  function filtered() {
    var q = state.query.toLowerCase();
    return candidates.filter(function (c) {
      if (state.kind && c.kind !== state.kind) { return false; }
      if (state.visibility && c.visibility !== state.visibility) { return false; }
      if (!q) { return true; }
      return c.qualified_name.toLowerCase().indexOf(q) !== -1 || c.file.toLowerCase().indexOf(q) !== -1 || (c.attributes || []).join(' ').toLowerCase().indexOf(q) !== -1;
    });
  }
  function sorted(list) {
    var key = state.sortKey;
    var direction = state.sortDirection === 'asc' ? 1 : -1;
    return list.slice().sort(function (a, b) {
      var result = compareValues(a[key], b[key]);
      if (result === 0) { result = compareValues(a.qualified_name, b.qualified_name); }
      return result * direction;
    });
  }
  function renderHeader() {
    if (!tableHead) { return; }
    var columns = [
      { key: 'qualified_name', label: '条目' },
      { key: 'kind', label: '类型' },
      { key: 'visibility', label: '可见性' },
      { key: 'file', label: '文件:行' },
      { key: 'lines', label: '行数', numeric: true }
    ];
    var markup = '<tr>';
    columns.forEach(function (col) {
      var arrow = state.sortKey === col.key ? (state.sortDirection === 'asc' ? ' ▲' : ' ▼') : '';
      markup += '<th class="sortable' + (col.numeric ? ' num' : '') + '" data-key="' + col.key + '">' + col.label + arrow + '</th>';
    });
    markup += '<th>属性</th></tr>';
    tableHead.innerHTML = markup;
    Array.prototype.forEach.call(tableHead.querySelectorAll('th.sortable'), function (th) {
      th.addEventListener('click', function () {
        var key = th.getAttribute('data-key');
        if (state.sortKey === key) {
          state.sortDirection = state.sortDirection === 'asc' ? 'desc' : 'asc';
        } else {
          state.sortKey = key;
          state.sortDirection = key === 'lines' ? 'desc' : 'asc';
        }
        render();
      });
    });
  }
  function render() {
    if (!tableBody) { return; }
    var list = sorted(filtered());
    var markup = '';
    for (var i = 0; i < list.length; i++) {
      var c = list[i];
      var visibilityClass = c.visibility === 'pub' ? 'visibility-pub' : (c.visibility === 'pub(crate)' ? 'visibility-pubcrate' : '');
      var attrs = (c.attributes || []).map(escapeHtml).join(', ');
      var allowBadge = c.has_allow_dead_code ? '<span class="badge-warn">allow(dead_code)</span>' : '';
      markup += '<tr><td><span class="code">' + escapeHtml(c.qualified_name) + '</span>' + allowBadge + '</td>' +
        '<td><span class="badge-kind">' + escapeHtml(c.kind) + '</span></td>' +
        '<td><span class="visibility ' + visibilityClass + '">' + escapeHtml(c.visibility) + '</span></td>' +
        '<td><span class="code">' + escapeHtml(c.file + ':' + c.line + '-' + c.end_line) + '</span></td>' +
        '<td class="num">' + c.lines + '</td>' +
        '<td class="attr-list">' + (attrs || '<span class="muted">—</span>') + '</td></tr>';
    }
    if (!markup) {
      markup = '<tr><td colspan="6" class="muted">没有符合当前筛选条件的候选。</td></tr>';
    }
    tableBody.innerHTML = markup;
    if (countLabel) {
      countLabel.textContent = '当前显示 ' + list.length + ' / ' + candidates.length + ' 条候选';
    }
  }
  function renderMarkers() {
    if (!markerBody) { return; }
    if (!markers.length) {
      markerBody.innerHTML = '<tr><td colspan="5" class="muted">没有发现显式的 #[allow(dead_code)] 条目属性。</td></tr>';
      return;
    }
    var markup = '';
    for (var i = 0; i < markers.length; i++) {
      var m = markers[i];
      markup += '<tr><td><span class="code">' + escapeHtml(m.item) + '</span></td>' +
        '<td><span class="badge-kind">' + escapeHtml(m.kind) + '</span></td>' +
        '<td><span class="code">' + escapeHtml(m.file + ':' + m.line) + '</span></td>' +
        '<td class="num">' + m.lines + '</td>' +
        '<td>' + escapeHtml(m.visibility) + '</td></tr>';
    }
    markerBody.innerHTML = markup;
  }
  if (kindSelect) {
    kindSelect.addEventListener('change', function () { state.kind = kindSelect.value; render(); });
  }
  if (visibilitySelect) {
    visibilitySelect.addEventListener('change', function () { state.visibility = visibilitySelect.value; render(); });
  }
  if (searchInput) {
    searchInput.addEventListener('input', function () { state.query = searchInput.value.trim(); render(); });
  }
  if (resetButton) {
    resetButton.addEventListener('click', function () {
      state.kind = '';
      state.visibility = '';
      state.query = '';
      state.sortKey = 'lines';
      state.sortDirection = 'desc';
      if (kindSelect) { kindSelect.value = ''; }
      if (visibilitySelect) { visibilitySelect.value = ''; }
      if (searchInput) { searchInput.value = ''; }
      renderHeader();
      render();
    });
  }
  renderHeader();
  render();
  renderMarkers();
})();
"""


def render_dead_code_html_page(report: dict[str, Any]) -> str:
    """把死代码报告字典渲染成自包含的中文 HTML 页面。"""
    summary = report["summary"]
    candidates = report["candidates"]
    markers = report["allow_dead_code_markers"]
    by_kind = summary.get("by_kind", {})
    by_visibility = summary.get("by_visibility", {})
    excluded = summary.get("excluded_counts", {})

    def metric_card(label: str, value: str, detail: str = "") -> str:
        """生成一张指标卡片。"""
        detail_html = f'<div class="metric-detail">{_escape_html(detail)}</div>' if detail else ""
        return (
            f'<div class="metric-card"><div class="metric-label">{_escape_html(label)}</div>'
            f'<div class="metric-value">{_escape_html(value)}</div>{detail_html}</div>'
        )

    kind_options = "".join(
        f'<option value="{_escape_html(kind)}">{_escape_html(kind)}（{count}）</option>'
        for kind, count in sorted(by_kind.items())
    )
    visibility_options = "".join(
        f'<option value="{_escape_html(vis)}">{_escape_html(vis)}（{count}）</option>'
        for vis, count in sorted(by_visibility.items())
    )
    metric_cards = [
        metric_card("候选条目数", str(summary["candidate_count"]), "按启发式规则筛出，需人工确认"),
        metric_card("候选总行数", str(summary["candidate_lines"]), "按条目自身行范围累加"),
        metric_card(
            "涉及文件数",
            str(summary["candidate_files"]),
            f"扫描文件 {summary['scanned_file_count']} 个",
        ),
        metric_card(
            "allow(dead_code) 标记", str(summary["allow_dead_code_count"]), "显式标注的条目属性"
        ),
        metric_card(
            "公开候选数", str(by_visibility.get("pub", 0)), "外部 crate 可能使用，需重点复核"
        ),
        metric_card(
            "排除的已引用条目",
            str(excluded.get("referenced_by_other_item", 0)),
            "存在其他条目的 reference 边",
        ),
    ]
    excluded_detail = "，".join(
        f"{_escape_html(label)} {count}"
        for label, count in [
            ("已引用", excluded.get("referenced_by_other_item", 0)),
            ("测试", excluded.get("test", 0)),
            ("trait impl 成员", excluded.get("trait_impl_member", 0)),
            ("外部可见属性", excluded.get("external_visibility_attribute", 0)),
            ("main", excluded.get("main", 0)),
            ("非候选类别", excluded.get("not_candidate_kind", 0)),
        ]
    )
    heuristic_items = "".join(
        f"<li>{_escape_html(note)}</li>" for note in report.get("heuristics", [])
    )
    limitation_items = "".join(
        f"<li>{_escape_html(note)}</li>" for note in report.get("limitations", [])
    )
    embedded = json.dumps(
        {
            "candidates": candidates,
            "markers": markers,
            "summary": summary,
        },
        ensure_ascii=False,
        separators=(",", ":"),
    ).replace("</", "<\\/")
    return (
        "<!DOCTYPE html>\n"
        '<html lang="zh-CN">\n<head>\n<meta charset="utf-8">\n'
        '<meta name="viewport" content="width=device-width, initial-scale=1">\n'
        "<title>死代码候选报告 · 理与念</title>\n"
        f"<style>{_DEAD_CODE_STYLE}</style>\n</head>\n<body>\n"
        '<header class="page-header"><div><h1>死代码候选报告</h1>'
        '<p class="subtitle">基于 rust-analyzer SCIP 引用边与 tree-sitter 语法信息的启发式检查 · 仅作为人工确认清单</p></div>'
        '<nav><a class="nav-link" href="../graph/index.html">返回关系图谱</a></nav></header>\n'
        "<main>\n"
        '<div class="warning"><strong>启发式候选，需人工确认。</strong> '
        "本页根据 rust-analyzer SCIP 的引用关系筛出疑似无人引用的条目，不是自动删除依据。"
        "宏生成的来源不可确认、cfg 分支、动态分发、外部 crate 使用等都无法完全判断；"
        "请先阅读下方说明与局限，再逐条确认（尤其是 visibility 为 pub 的条目）。</div>\n"
        '<section class="metric-grid">' + "".join(metric_cards) + "</section>\n"
        '<div class="card"><h2>候选过滤与排序</h2>'
        '<div class="toolbar">'
        f'<select id="kind-filter" aria-label="按类型过滤"><option value="">全部类型</option>{kind_options}</select>'
        f'<select id="visibility-filter" aria-label="按可见性过滤"><option value="">全部可见性</option>{visibility_options}</select>'
        '<input id="search-input" type="search" placeholder="搜索条目 / 文件 / 属性">'
        '<button id="reset-button" type="button">重置筛选</button><span class="spacer"></span>'
        '<span class="muted" id="candidate-count-label"></span></div>'
        '<div class="table-scroll"><table><thead id="candidate-head"></thead><tbody id="candidate-body"></tbody></table></div>'
        '<p class="pager-note">点击表头可按列排序（默认按行数降序）；可见性 pub 的条目可能被外部 crate 使用。</p></div>\n'
        '<div class="card"><h2>#[allow(dead_code)] 标记列表</h2>'
        '<p class="muted">显式写了 #[allow(dead_code)] 的条目（与候选列表独立列出；这些条目仍参与候选判定）。</p>'
        '<div class="table-scroll"><table><thead><tr><th>条目</th><th>类型</th><th>文件:行</th><th class="num">行数</th><th>可见性</th></tr></thead>'
        '<tbody id="marker-body"></tbody></table></div></div>\n'
        '<div class="card"><h2>启发式说明</h2><ul class="note-list">'
        + heuristic_items
        + "</ul></div>\n"
        '<div class="card"><h2>排除统计</h2><p class="muted">' + excluded_detail + "</p></div>\n"
        '<div class="card"><h2>已知局限</h2><ul class="note-list">'
        + limitation_items
        + "</ul></div>\n"
        "</main>\n"
        f"<script>window.__DEAD_CODE_DATA__ = {embedded};</script>\n"
        f"<script>{_DEAD_CODE_SCRIPT}</script>\n"
        "</body>\n</html>\n"
    )


def run_dead_code(
    repo_root: Path,
    output_dir: Path,
    *,
    rust_analyzer: str = DEFAULT_RUST_ANALYZER,
    rebuild_index: bool = False,
) -> dict[str, Any]:
    """扫描仓库并写出 dead-code/report.json 与 dead-code/index.html，返回汇总与产物相对路径。"""
    graph = build_repository_graph(
        Path(repo_root),
        output_dir=Path(output_dir),
        rust_analyzer=rust_analyzer,
        rebuild_index=rebuild_index,
    )
    report = build_dead_code_report(graph)
    destination = Path(output_dir) / "dead-code"
    destination.mkdir(parents=True, exist_ok=True)
    (destination / "report.json").write_text(
        json.dumps(report, ensure_ascii=False, indent=2) + "\n", encoding="utf-8"
    )
    (destination / "index.html").write_text(render_dead_code_html_page(report), encoding="utf-8")
    summary = dict(report["summary"])
    summary["output_dir"] = str(output_dir)
    summary["report_json"] = "dead-code/report.json"
    summary["report_html"] = "dead-code/index.html"
    return summary
