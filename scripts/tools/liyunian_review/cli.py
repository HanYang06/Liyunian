"""liyunian-review 命令行入口：串联历史行数曲线、关系图谱、死代码与重复代码检查。"""

from __future__ import annotations

import argparse
import html
import io
import json
import sys
import traceback
from datetime import datetime
from pathlib import Path
from typing import Any, Callable

from tools.liyunian_review.scip_support import DEFAULT_RUST_ANALYZER

# 默认以仓库根为准，不依赖当前工作目录；本文件位于 scripts/tools/liyunian_review/。
DEFAULT_REPOSITORY_ROOT = Path(__file__).resolve().parents[3]
DEFAULT_OUTPUT_DIR = Path("artifacts") / "liyunian-review"
STAGE_ORDER = ("history", "graph", "dead-code", "clones")
STAGE_LABELS = {
    "history": "提交级行数曲线",
    "graph": "Rust 代码关系图谱",
    "dead-code": "死代码候选",
    "clones": "重复代码检查",
}
STAGE_REPORTS = {
    "history": "history/index.html",
    "graph": "graph/index.html",
    "dead-code": "dead-code/index.html",
    "clones": "clones/index.html",
}


def _first_number(mapping: Any, keys: tuple[str, ...], default: float = 0.0) -> float:
    """从汇总字典里取第一个存在的数值键，容忍各阶段汇总字段名的小差异。"""
    if not isinstance(mapping, dict):
        return default
    for key in keys:
        value = mapping.get(key)
        if isinstance(value, (int, float)) and not isinstance(value, bool):
            return float(value)
    return default


def _nested(mapping: Any, *keys: str) -> Any:
    """按路径取嵌套字典字段，取不到返回 None。"""
    current = mapping
    for key in keys:
        if not isinstance(current, dict):
            return None
        current = current.get(key)
    return current


def _format_number(value: float, digits: int = 1) -> str:
    """整数不带小数，非整数保留指定位数。"""
    if value == int(value):
        return f"{int(value):,}"
    return f"{value:,.{digits}f}"


def _format_ratio(value: float) -> str:
    """把 0~1 的比例显示为百分比。"""
    return f"{value * 100:.1f}%"


def _card(title: str, value: str, note: str) -> str:
    """生成一张摘要卡片。"""
    return (
        '<div class="card"><div class="card-title">'
        + html.escape(title)
        + '</div><div class="card-value">'
        + html.escape(value)
        + '</div><div class="card-note">'
        + html.escape(note)
        + "</div></div>"
    )


def render_index_html(
    summaries: dict[str, dict[str, Any]],
    ref: str,
    generated_at: str,
    errors: dict[str, str],
) -> str:
    """生成顶层报告页：每个阶段的摘要卡片、报告链接与错误信息。"""
    history = summaries.get("history") or {}
    graph = summaries.get("graph") or {}
    dead = summaries.get("dead-code") or {}
    clones = summaries.get("clones") or {}
    cards: list[str] = []
    cards.append(
        _card(
            "纳入统计的提交",
            _format_number(_first_number(history, ("commit_count",))),
            f"引用 {ref}",
        )
    )
    last = history.get("last") if isinstance(history.get("last"), dict) else {}
    cards.append(
        _card(
            "当前总行数（RS + MD）",
            _format_number(_first_number(last, ("total_lines",))),
            f"{_format_number(_first_number(last, ('total_files',)))} 个文件",
        )
    )
    cards.append(
        _card(
            "当前每文件平均行数",
            _format_number(_first_number(last, ("mean_lines_per_file",))),
            f"中位数 {_format_number(_first_number(last, ('median_lines_per_file',)))}",
        )
    )
    peak_candidate = history.get("mean_peak")
    peak: dict[str, Any] = peak_candidate if isinstance(peak_candidate, dict) else {}
    cards.append(
        _card(
            "平均行数峰值",
            _format_number(_first_number(peak, ("value",))),
            str(peak.get("short_commit") or peak.get("commit") or ""),
        )
    )
    cards.append(
        _card(
            "关系图谱文件 / 条目 / 边",
            f"{_format_number(_first_number(graph, ('file_count', 'files')))} / {_format_number(_first_number(graph, ('item_count', 'items')))} / {_format_number(_first_number(graph, ('edge_count', 'edges')))}",
            "rust-analyzer SCIP + tree-sitter-rust",
        )
    )
    cards.append(
        _card(
            "死代码候选",
            f"{_format_number(_first_number(dead, ('candidate_count', 'candidates')))} 项",
            f"约 {_format_number(_first_number(dead, ('candidate_lines',)))} 行，需人工确认",
        )
    )
    cards.append(
        _card(
            "重复代码组",
            _format_number(_first_number(clones, ("clone_group_count",))),
            f"重复 token 占比 {_format_ratio(_first_number(clones, ('token_duplication_ratio',)))}",
        )
    )
    links: list[str] = []
    for stage in STAGE_ORDER:
        if stage in errors:
            links.append(
                '<div class="stage failed"><h2>'
                + html.escape(STAGE_LABELS[stage] + "（失败）")
                + "</h2><pre>"
                + html.escape(errors[stage])
                + "</pre></div>"
            )
            continue
        links.append(
            '<div class="stage"><h2><a href="'
            + STAGE_REPORTS[stage]
            + '">'
            + html.escape(STAGE_LABELS[stage])
            + "</a></h2></div>"
        )
    style = """
    :root { color-scheme: light dark; }
    * { box-sizing: border-box; }
    body { margin: 0; padding: 32px; font-family: "Segoe UI", "Microsoft YaHei", sans-serif;
           background: #10151d; color: #e7edf5; }
    h1 { margin: 0 0 4px; font-size: 28px; }
    .subtitle { color: #8fa0b5; margin-bottom: 24px; }
    .cards { display: grid; grid-template-columns: repeat(auto-fill, minmax(240px, 1fr)); gap: 14px; }
    .card { background: #182130; border: 1px solid #263449; border-radius: 10px; padding: 16px; }
    .card-title { color: #8fa0b5; font-size: 13px; }
    .card-value { font-size: 26px; font-weight: 600; margin: 8px 0 4px; }
    .card-note { color: #8fa0b5; font-size: 12px; min-height: 16px; }
    .stages { display: grid; grid-template-columns: repeat(auto-fill, minmax(260px, 1fr)); gap: 14px; margin-top: 28px; }
    .stage { background: #182130; border: 1px solid #263449; border-radius: 10px; padding: 18px; }
    .stage h2 { margin: 0; font-size: 18px; }
    .stage a { color: #7cc4ff; text-decoration: none; }
    .stage a:hover { text-decoration: underline; }
    .stage.failed { border-color: #8a3b3b; }
    .stage pre { white-space: pre-wrap; color: #ffb4b4; font-size: 12px; margin: 10px 0 0; }
    .footer { margin-top: 28px; color: #8fa0b5; font-size: 12px; line-height: 1.7; }
    """
    body = [
        "<!DOCTYPE html>",
        '<html lang="zh-CN"><head><meta charset="utf-8">',
        '<meta name="viewport" content="width=device-width, initial-scale=1">',
        "<title>理与念项目代码治理报告</title>",
        "<style>" + style + "</style></head><body>",
        "<h1>理与念项目代码治理报告</h1>",
        '<div class="subtitle">统计引用：'
        + html.escape(ref)
        + " · 生成时间："
        + html.escape(generated_at)
        + "</div>",
        '<div class="cards">' + "".join(cards) + "</div>",
        '<div class="stages">' + "".join(links) + "</div>",
        '<div class="footer">行数曲线统计每个提交树中的全部 .rs 与 .md 文件；关系图谱基于 rust-analyzer SCIP 语义索引与 tree-sitter-rust 语法树，死代码为基于 SCIP 引用边的启发式候选，需人工确认；重复代码由 jscpd 做 token 级克隆检测。</div>',
        "</body></html>",
    ]
    return "\n".join(body)


def _run_history(repo_root: Path, output_dir: Path, ref: str) -> dict[str, Any]:
    """执行历史行数曲线阶段。"""
    from tools.liyunian_review.history_metrics import run_history

    return run_history(repo_root, output_dir, ref)


def _run_graph(
    repo_root: Path,
    output_dir: Path,
    rust_analyzer: str,
    rebuild_index: bool,
) -> dict[str, Any]:
    """执行关系图谱阶段。"""
    from tools.liyunian_review.rust_graph import run_graph

    return run_graph(
        repo_root, output_dir, rust_analyzer=rust_analyzer, rebuild_index=rebuild_index
    )


def _run_dead_code(
    repo_root: Path,
    output_dir: Path,
    rust_analyzer: str,
    rebuild_index: bool,
) -> dict[str, Any]:
    """执行死代码检查阶段。"""
    from tools.liyunian_review.dead_code import run_dead_code

    return run_dead_code(
        repo_root, output_dir, rust_analyzer=rust_analyzer, rebuild_index=rebuild_index
    )


def _run_clones(repo_root: Path, output_dir: Path, min_tokens: int) -> dict[str, Any]:
    """执行重复代码检查阶段。"""
    from tools.liyunian_review.clone_scan import run_clone_scan

    return run_clone_scan(repo_root, output_dir, min_tokens=min_tokens)


def run_stage(
    stage: str,
    repo_root: Path,
    output_dir: Path,
    ref: str,
    min_tokens: int,
    rust_analyzer: str = DEFAULT_RUST_ANALYZER,
    rebuild_index: bool = False,
) -> dict[str, Any]:
    """按阶段名分派到对应模块。"""
    runners: dict[str, Callable[[], dict[str, Any]]] = {
        "history": lambda: _run_history(repo_root, output_dir, ref),
        "graph": lambda: _run_graph(repo_root, output_dir, rust_analyzer, rebuild_index),
        "dead-code": lambda: _run_dead_code(repo_root, output_dir, rust_analyzer, rebuild_index),
        "clones": lambda: _run_clones(repo_root, output_dir, min_tokens),
    }
    return runners[stage]()


def _compact_summary(summary: dict[str, Any], *, size_limit: int = 20_000) -> dict[str, Any]:
    """压缩顶层 index_summary.json：丢弃超大的明细列表，只保留汇总与指向完整报告的路径。"""
    compact: dict[str, Any] = {}
    for key, value in summary.items():
        try:
            serialized_size = len(json.dumps(value, ensure_ascii=False))
        except TypeError:
            continue
        if serialized_size <= size_limit:
            compact[key] = value
        else:
            compact[key] = {
                "omitted": True,
                "type": type(value).__name__,
                "count": len(value) if hasattr(value, "__len__") else None,
            }
    return compact


def _print_stage_summary(stage: str, summary: dict[str, Any]) -> None:
    """把阶段汇总压成一行关键数字打印出来。"""
    print(f"[{STAGE_LABELS[stage]}] 完成：{json.dumps(summary, ensure_ascii=False)[:400]}")


def main(argv: list[str] | None = None) -> int:
    """命令行主入口：解析阶段、仓库根与输出目录，运行并汇总。"""
    for stream in (sys.stdout, sys.stderr):
        if isinstance(stream, io.TextIOWrapper):
            stream.reconfigure(encoding="utf-8")
    parser = argparse.ArgumentParser(
        prog="liyunian-review",
        description="理与念项目代码治理度量：历史行数曲线、Rust 关系图谱、死代码与重复代码检查。",
    )
    parser.add_argument(
        "stage",
        choices=(*STAGE_ORDER, "all"),
        help="要运行的阶段；all 依次运行全部并生成顶层 index.html",
    )
    parser.add_argument("--repo", type=Path, default=DEFAULT_REPOSITORY_ROOT, help="仓库根目录")
    parser.add_argument(
        "--out", type=Path, default=None, help="输出目录，默认 <repo>/artifacts/liyunian-review"
    )
    parser.add_argument("--ref", default="HEAD", help="历史行数统计的 git 引用，默认 HEAD")
    parser.add_argument(
        "--min-tokens", type=int, default=50, help="重复代码检测的最少 token 数，默认 50"
    )
    parser.add_argument(
        "--rust-analyzer",
        default=DEFAULT_RUST_ANALYZER,
        help="rust-analyzer 可执行文件，默认从 PATH 查找",
    )
    parser.add_argument(
        "--rebuild-index",
        action="store_true",
        help="强制重新生成 SCIP 索引（默认按源码修改时间复用缓存）",
    )
    args = parser.parse_args(argv)
    repo_root = args.repo.resolve()
    if not (repo_root / ".git").exists() and not (repo_root / "Cargo.toml").exists():
        print(f"错误：{repo_root} 看起来不是仓库根目录", file=sys.stderr)
        return 2
    output_dir = (args.out if args.out is not None else repo_root / DEFAULT_OUTPUT_DIR).resolve()
    stages = list(STAGE_ORDER) if args.stage == "all" else [args.stage]
    summaries: dict[str, dict[str, Any]] = {}
    errors: dict[str, str] = {}
    for stage in stages:
        try:
            stage_rebuild = args.rebuild_index and not (
                args.stage == "all" and stage == "dead-code"
            )
            summary = run_stage(
                stage,
                repo_root,
                output_dir,
                args.ref,
                args.min_tokens,
                rust_analyzer=args.rust_analyzer,
                rebuild_index=stage_rebuild,
            )
        except Exception as error:  # 单个阶段失败不应吞掉其他阶段的报告
            errors[stage] = f"{type(error).__name__}: {error}"
            print(f"[{STAGE_LABELS[stage]}] 失败：{errors[stage]}", file=sys.stderr)
            traceback.print_exc()
            continue
        summaries[stage] = summary
        _print_stage_summary(stage, summary)
    if args.stage == "all":
        generated_at = datetime.now().astimezone().strftime("%Y-%m-%d %H:%M:%S %z")
        output_dir.mkdir(parents=True, exist_ok=True)
        (output_dir / "index.html").write_text(
            render_index_html(summaries, args.ref, generated_at, errors), encoding="utf-8"
        )
        compact_summaries = {
            stage: _compact_summary(summary) for stage, summary in summaries.items()
        }
        (output_dir / "index_summary.json").write_text(
            json.dumps(
                {"summaries": compact_summaries, "errors": errors}, ensure_ascii=False, indent=2
            ),
            encoding="utf-8",
        )
        print(f"顶层报告：{output_dir / 'index.html'}")
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
