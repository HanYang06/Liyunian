"""关系图谱的自包含中文 HTML 页面渲染。"""

from __future__ import annotations

import html
import json
from collections import Counter
from typing import Any


def _escape(value: Any) -> str:
    """HTML 转义。"""
    return html.escape(str(value), quote=True)


def _json_for_script(data: Any) -> str:
    """把数据写成可内嵌到 <script> 的 JSON，避免 </script> 提前结束。"""
    return json.dumps(data, ensure_ascii=False).replace("</", "<\\/")


def _file_level_payload(graph: dict[str, Any]) -> dict[str, Any]:
    """抽取文件级图与排行数据，减小页面内嵌 JSON 的体积。"""
    files = graph["files"]
    path_by_id = {entry["id"]: entry["path"] for entry in files}
    index_by_file = {entry["id"]: index for index, entry in enumerate(files)}
    file_edges: list[dict[str, Any]] = []
    incoming: Counter[int] = Counter()
    outgoing: Counter[int] = Counter()
    for edge in graph["edges"]:
        if edge["kind"] != "reference":
            continue
        source_index = index_by_file.get(edge["source"])
        target_index = index_by_file.get(edge["target"])
        if source_index is None or target_index is None or source_index == target_index:
            continue
        file_edges.append({"source": source_index, "target": target_index, "count": edge["count"]})
        outgoing[source_index] += edge["count"]
        incoming[target_index] += edge["count"]
    nodes = [
        {
            "index": index,
            "id": entry["id"],
            "path": entry["path"],
            "lines": entry["lines"],
            "crate": entry.get("crate") or "未分类",
            "itemCount": entry.get("item_count", 0),
            "isTest": bool(entry.get("is_test_file")),
            "incoming": incoming.get(index, 0),
            "outgoing": outgoing.get(index, 0),
        }
        for index, entry in enumerate(files)
    ]
    return {"nodes": nodes, "edges": file_edges, "pathById": path_by_id}


def _table(headers: list[str], rows: list[list[str]], empty_text: str) -> str:
    """生成简单 HTML 表格（单元格已经转义）。"""
    if not rows:
        return f'<p class="muted">{_escape(empty_text)}</p>'
    head = "".join(f"<th>{_escape(header)}</th>" for header in headers)
    body = "".join("<tr>" + "".join(f"<td>{cell}</td>" for cell in row) + "</tr>" for row in rows)
    return f"<table><thead><tr>{head}</tr></thead><tbody>{body}</tbody></table>"


_STYLE = """
:root { color-scheme: dark; }
* { box-sizing: border-box; }
body { margin: 0; background: #0f172a; color: #e2e8f0; font-family: "Segoe UI", "Microsoft YaHei", sans-serif; }
a { color: #7dd3fc; }
header { padding: 22px 28px 10px; display: flex; justify-content: space-between; gap: 16px; align-items: flex-end; flex-wrap: wrap; }
header h1 { margin: 0; font-size: 26px; }
header p { margin: 6px 0 0; color: #94a3b8; font-size: 13px; }
nav a { margin-left: 14px; font-size: 13px; }
main { padding: 12px 28px 48px; max-width: 1500px; margin: 0 auto; }
.cards { display: grid; grid-template-columns: repeat(auto-fit, minmax(180px, 1fr)); gap: 12px; margin-bottom: 18px; }
.card { background: #172033; border: 1px solid #263449; border-radius: 10px; padding: 14px 16px; }
.card .label { color: #94a3b8; font-size: 12px; }
.card .value { font-size: 24px; font-weight: 700; margin-top: 4px; word-break: break-all; }
.card .note { color: #94a3b8; font-size: 12px; margin-top: 4px; }
.layout { display: grid; grid-template-columns: minmax(0, 1fr) 320px; gap: 14px; align-items: start; }
@media (max-width: 1000px) { .layout { grid-template-columns: 1fr; } }
.panel { background: #172033; border: 1px solid #263449; border-radius: 10px; padding: 14px 16px; margin-bottom: 14px; }
.panel h2 { margin: 0 0 10px; font-size: 17px; }
.toolbar { display: flex; flex-wrap: wrap; gap: 10px; align-items: center; margin-bottom: 8px; font-size: 13px; }
.toolbar input { background: #0f172a; color: #e2e8f0; border: 1px solid #334155; border-radius: 6px; padding: 5px 8px; width: 240px; }
.toolbar label { color: #94a3b8; display: flex; gap: 5px; align-items: center; }
#graph-canvas { width: 100%; height: 520px; display: block; background: #0b1220; border: 1px solid #1e293b; border-radius: 8px; cursor: grab; }
#detail { font-size: 13px; line-height: 1.6; }
#detail .muted, .muted { color: #94a3b8; }
#detail ul { padding-left: 18px; margin: 6px 0; }
table { width: 100%; border-collapse: collapse; font-size: 12px; }
th, td { text-align: left; padding: 6px 8px; border-bottom: 1px solid #263449; vertical-align: top; }
th { color: #94a3b8; font-weight: 600; }
code { font-family: Consolas, monospace; font-size: 12px; color: #cbd5e1; }
.legend { display: flex; gap: 14px; flex-wrap: wrap; font-size: 12px; color: #94a3b8; margin-top: 6px; }
.legend i { display: inline-block; width: 10px; height: 10px; border-radius: 50%; margin-right: 4px; }
"""

_SCRIPT = """
(function () {
  const data = JSON.parse(document.getElementById("graph-data").textContent);
  const canvas = document.getElementById("graph-canvas");
  const context = canvas.getContext("2d");
  const detail = document.getElementById("detail");
  const search = document.getElementById("search");
  const showTests = document.getElementById("show-tests");
  const status = document.getElementById("filter-status");
  const nodes = data.nodes;
  const edges = data.edges;
  const neighbors = nodes.map(function () { return new Set(); });
  edges.forEach(function (edge) { neighbors[edge.source].add(edge.target); neighbors[edge.target].add(edge.source); });
  const palette = ["#38bdf8", "#f472b6", "#fbbf24", "#34d399", "#a78bfa", "#fb7185", "#22d3ee", "#f97316", "#84cc16", "#e879f9"];
  const crateColor = {};
  let colorIndex = 0;
  nodes.forEach(function (node) { if (!(node.crate in crateColor)) { crateColor[node.crate] = palette[colorIndex % palette.length]; colorIndex += 1; } });
  const position = nodes.map(function (node, index) {
    const angle = (index / Math.max(1, nodes.length)) * Math.PI * 2;
    const radius = 120 + (index % 11) * 22;
    return { x: Math.cos(angle) * radius, y: Math.sin(angle) * radius, vx: 0, vy: 0 };
  });
  let selected = -1;
  let zoom = 1;
  let offsetX = 0;
  let offsetY = 0;
  let transform = { scale: 1, x: 0, y: 0 };
  const filtered = new Set();
  function maxLines() { return Math.max.apply(null, nodes.map(function (node) { return node.lines; }).concat([1])); }
  const lineMax = maxLines();
  function nodeRadius(node) { return 3 + Math.sqrt(node.lines / lineMax) * 22; }
  function matches(node) {
    const query = search.value.trim().toLowerCase();
    if (!query) { return true; }
    return node.path.toLowerCase().indexOf(query) >= 0;
  }
  function isVisible(node) { return (showTests.checked || !node.isTest) && filtered.has(node.index); }
  function applyFilter() {
    filtered.clear();
    nodes.forEach(function (node) { if (matches(node)) { filtered.add(node.index); } });
    const visibleCount = nodes.filter(isVisible).length;
    status.textContent = "显示 " + visibleCount + " / " + nodes.length + " 个文件";
    draw();
  }
  function simulate(iterations) {
    const count = nodes.length;
    const delta = 0.35;
    for (let step = 0; step < iterations; step += 1) {
      const cooling = 0.94;
      for (let i = 0; i < count; i += 1) { position[i].vx *= 0.82; position[i].vy *= 0.82; }
      for (let i = 0; i < count; i += 1) {
        for (let j = i + 1; j < count; j += 1) {
          let dx = position[i].x - position[j].x;
          let dy = position[i].y - position[j].y;
          let distance = Math.sqrt(dx * dx + dy * dy) || 0.01;
          if (distance < 260) {
            const force = (260 - distance) * 0.012 * delta / distance * cooling;
            dx *= force; dy *= force;
            position[i].vx += dx; position[i].vy += dy;
            position[j].vx -= dx; position[j].vy -= dy;
          }
        }
      }
      edges.forEach(function (edge) {
        const a = position[edge.source]; const b = position[edge.target];
        const dx = b.x - a.x; const dy = b.y - a.y;
        const distance = Math.sqrt(dx * dx + dy * dy) || 0.01;
        const force = (distance - 120) * 0.006 * delta;
        const fx = dx / distance * force; const fy = dy / distance * force;
        a.vx += fx; a.vy += fy; b.vx -= fx; b.vy -= fy;
      });
      for (let i = 0; i < count; i += 1) { position[i].x += position[i].vx; position[i].y += position[i].vy; }
    }
  }
  simulate(180);
  function resize() {
    const ratio = window.devicePixelRatio || 1;
    const rectangle = canvas.getBoundingClientRect();
    canvas.width = Math.max(1, Math.floor(rectangle.width * ratio));
    canvas.height = Math.max(1, Math.floor(rectangle.height * ratio));
    context.setTransform(ratio, 0, 0, ratio, 0, 0);
    draw();
  }
  function visibleRanges() {
    const rectangle = canvas.getBoundingClientRect();
    return { width: rectangle.width, height: rectangle.height };
  }
  function draw() {
    const size = visibleRanges();
    context.clearRect(0, 0, size.width, size.height);
    const xs = position.map(function (point) { return point.x; });
    const ys = position.map(function (point) { return point.y; });
    const minX = Math.min.apply(null, xs), maxX = Math.max.apply(null, xs);
    const minY = Math.min.apply(null, ys), maxY = Math.max.apply(null, ys);
    const spanX = Math.max(1, maxX - minX), spanY = Math.max(1, maxY - minY);
    const scale = Math.min((size.width - 80) / spanX, (size.height - 60) / spanY) * zoom;
    transform = { scale: scale, x: (size.width - spanX * scale) / 2 - minX * scale + offsetX, y: (size.height - spanY * scale) / 2 - minY * scale + offsetY };
    const positionOnCanvas = position.map(function (point) { return { x: point.x * scale + transform.x, y: point.y * scale + transform.y }; });
    const focus = selected >= 0 ? selected : -1;
    edges.forEach(function (edge) {
      if (!isVisible(nodes[edge.source]) || !isVisible(nodes[edge.target])) { return; }
      const active = focus < 0 || edge.source === focus || edge.target === focus;
      const a = positionOnCanvas[edge.source]; const b = positionOnCanvas[edge.target];
      context.strokeStyle = active ? "rgba(125,211,252," + Math.min(0.85, 0.25 + Math.log(edge.count + 1) / 8) + ")" : "rgba(71,85,105,0.18)";
      context.lineWidth = active ? Math.min(3, 0.6 + Math.log(edge.count + 1) / 3) : 0.5;
      context.beginPath(); context.moveTo(a.x, a.y); context.lineTo(b.x, b.y); context.stroke();
    });
    nodes.forEach(function (node) {
      const point = positionOnCanvas[node.index];
      const visible = isVisible(node);
      const related = focus < 0 || node.index === focus || neighbors[focus].has(node.index);
      context.globalAlpha = visible ? (related ? 1 : 0.15) : 0.04;
      context.beginPath();
      context.arc(point.x, point.y, nodeRadius(node), 0, Math.PI * 2);
      context.fillStyle = crateColor[node.crate];
      context.fill();
      if (node.index === selected) { context.lineWidth = 2; context.strokeStyle = "#ffffff"; context.stroke(); }
    });
    context.globalAlpha = 1;
  }
  function hitNode(event) {
    const rectangle = canvas.getBoundingClientRect();
    const mouseX = event.clientX - rectangle.left; const mouseY = event.clientY - rectangle.top;
    for (let index = nodes.length - 1; index >= 0; index -= 1) {
      if (!isVisible(nodes[index])) { continue; }
      const point = { x: position[index].x * transform.scale + transform.x, y: position[index].y * transform.scale + transform.y };
      const radius = nodeRadius(nodes[index]) + 4;
      if (Math.hypot(mouseX - point.x, mouseY - point.y) <= radius) { return index; }
    }
    return -1;
  }
  function renderDetail(index) {
    if (index < 0) { detail.innerHTML = '<p class="muted">点击节点查看文件详情；悬停高亮相邻节点。</p>'; return; }
    const node = nodes[index];
    const inbound = []; const outbound = [];
    edges.forEach(function (edge) { if (edge.target === index) { inbound.push(edge.source + " (" + edge.count + ")"); } if (edge.source === index) { outbound.push(edge.target + " (" + edge.count + ")"); } });
    function list(items) { return items.length ? "<ul>" + items.map(function (item) { return "<li>" + pathOf(item.split(" (")[0]) + "</li>"; }).join("") + "</ul>" : '<p class="muted">无</p>'; }
    detail.innerHTML = "<h2>" + escapeHtml(node.path) + "</h2><p>" + node.lines + " 行 · " + node.itemCount + " 个条目 · " + escapeHtml(node.crate) + "</p><p><strong>被引用次数：</strong>" + node.incoming + " · <strong>引用其他文件：</strong>" + node.outgoing + "</p><p><strong>引用它的文件</strong></p>" + list(inbound) + "<p><strong>它引用的文件</strong></p>" + list(outbound);
  }
  function pathOf(index) { return escapeHtml(nodes[Number(index)].path); }
  function escapeHtml(value) {
    return value.replace(/[&<>"']/g, function (ch) {
      if (ch === "&") { return "&amp;"; }
      if (ch === "<") { return "&lt;"; }
      if (ch === ">") { return "&gt;"; }
      if (ch === '"') { return "&quot;"; }
      return "&#39;";
    });
  }
  canvas.addEventListener("mousemove", function (event) { const hit = hitNode(event); canvas.style.cursor = hit >= 0 ? "pointer" : "grab"; });
  canvas.addEventListener("click", function (event) { selected = hitNode(event); draw(); renderDetail(selected); });
  canvas.addEventListener("wheel", function (event) { event.preventDefault(); zoom = Math.min(3, Math.max(0.4, zoom * (event.deltaY < 0 ? 1.1 : 0.9))); draw(); }, { passive: false });
  let drag = null;
  canvas.addEventListener("mousedown", function (event) { drag = { x: event.clientX, y: event.clientY, ox: offsetX, oy: offsetY }; });
  window.addEventListener("mouseup", function () { drag = null; });
  window.addEventListener("mousemove", function (event) { if (!drag) { return; } offsetX = drag.ox + event.clientX - drag.x; offsetY = drag.oy + event.clientY - drag.y; draw(); });
  search.addEventListener("input", applyFilter);
  showTests.addEventListener("change", applyFilter);
  window.addEventListener("resize", resize);
  resize();
  applyFilter();
  renderDetail(-1);
})();
"""


def render_graph_html_page(graph: dict[str, Any]) -> str:
    """把图字典渲染成自包含的中文 HTML 页面（内联 CSS/JS，无外部资源）。"""
    summary = graph["summary"]
    files = graph["files"]
    items = graph["items"]
    payload = _file_level_payload(graph)
    largest = max(files, key=lambda entry: (entry["lines"], entry["path"]), default=None)
    most_referenced_file = max(
        payload["nodes"],
        key=lambda node: (node["incoming"], node["outgoing"], node["path"]),
        default=None,
    )
    cards = [
        ("文件数", str(summary["file_count"]), f"{summary.get('crate_count', 0)} 个包"),
        ("条目数", str(summary["item_count"]), "来自 rust-analyzer SCIP"),
        ("节点 / 边", f"{summary['node_count']} / {summary['edge_count']}", "文件节点 + 条目节点"),
        ("总行数", str(summary["total_lines"]), "git 跟踪的 .rs 文件"),
        (
            "最大文件",
            largest["path"] if largest else "—",
            f"{largest['lines']} 行" if largest else "",
        ),
        (
            "被引用最多的文件",
            most_referenced_file["path"] if most_referenced_file else "—",
            f"{most_referenced_file['incoming']} 次引用" if most_referenced_file else "",
        ),
    ]
    card_html = "".join(
        f'<div class="card"><div class="label">{_escape(label)}</div><div class="value">{_escape(value)}</div><div class="note">{_escape(note)}</div></div>'
        for label, value, note in cards
    )
    top_files = sorted(files, key=lambda entry: (-entry["lines"], entry["path"]))[:20]
    top_file_rows = [
        [
            _escape(entry["path"]),
            str(entry["lines"]),
            str(entry.get("item_count", 0)),
            _escape(entry.get("crate") or "—"),
        ]
        for entry in top_files
    ]
    top_items = sorted(
        items,
        key=lambda item: (
            -item.get("reference_count", 0),
            -item["lines"],
            item["file"],
            item["line"],
        ),
    )[:20]
    top_item_rows = [
        [
            _escape(item["name"]),
            _escape(item["kind"]),
            f"<code>{_escape(item['file'])}:{item['line']}</code>",
            str(item.get("reference_count", 0)),
            str(item["lines"]),
        ]
        for item in top_items
    ]
    body = [
        "<!DOCTYPE html>",
        '<html lang="zh-CN"><head><meta charset="utf-8">',
        '<meta name="viewport" content="width=device-width, initial-scale=1">',
        "<title>理与念项目代码关系图谱</title>",
        f"<style>{_STYLE}</style></head><body>",
        "<header>",
        "<div><h1>理与念项目代码关系图谱</h1>",
        f"<p>语义来源：{_escape(summary.get('scip_tool', 'rust-analyzer'))} {_escape(summary.get('scip_tool_version', ''))} · 语法信息：tree-sitter-rust</p></div>",
        '<nav><a href="../history/index.html">行数曲线</a><a href="../dead-code/index.html">死代码候选</a><a href="../clones/index.html">重复代码</a></nav>',
        "</header><main>",
        f'<div class="cards">{card_html}</div>',
        '<div class="layout"><div>',
        '<div class="panel"><h2>文件级引用关系</h2>',
        '<div class="toolbar"><input id="search" placeholder="按路径搜索文件…">',
        '<label><input id="show-tests" type="checkbox" checked>显示测试文件</label>',
        '<span id="filter-status" class="muted"></span></div>',
        '<canvas id="graph-canvas"></canvas>',
        '<div class="legend">节点大小 = 文件行数，颜色 = 所属包，连线 = 文件之间的引用；滚轮缩放，拖拽平移，点击查看详情。</div></div>',
        f'<div class="panel"><h2>最大的 {len(top_file_rows)} 个文件</h2>{_table(["路径", "行数", "条目数", "包"], top_file_rows, "没有文件")}</div>',
        f'<div class="panel"><h2>被引用最多的 {len(top_item_rows)} 个条目</h2>{_table(["名称", "类型", "位置", "引用次数", "行数"], top_item_rows, "没有条目")}</div>',
        '</div><div><div class="panel"><h2>文件详情</h2><div id="detail"></div></div>',
        '<div class="panel"><h2>说明</h2><p class="muted">文件与条目来自 SCIP 定义；引用边来自 SCIP 引用出现并按最内层条目归属，文件级边按跨文件引用聚合。未展开宏生成的引用由 rust-analyzer 负责，扫描器本身不解析 Rust 源码。死代码候选需要人工确认，详见死代码报告。</p></div>',
        "</div></div>",
        '<script id="graph-data" type="application/json">'
        + _json_for_script(payload)
        + "</script>",
        f"<script>{_SCRIPT}</script>",
        "</main></body></html>",
    ]
    return "\n".join(body)
