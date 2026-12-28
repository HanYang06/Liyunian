"""提交级行数曲线工具：逐提交统计 .rs 与 .md 文件的行数并产出可追踪的曲线报告。

统计口径：
- 提交范围：git rev-list --reverse --topo-order <ref> 列出的全部可达提交（含合并提交），
  按历史顺序排列，父提交先于子提交。
- 文件范围：每个提交树中路径以 .rs 或 .md 结尾的 blob；子模块等其他对象不计。
  后缀匹配区分大小写，因此 UPPER.RS 不算 Rust 文件。
- 行数按字节统计：空文件为 0 行；否则等于换行字节 b"\\n" 的个数，内容不以换行字节
  结尾时再加 1。不解码文本，所以 UTF-8、CRLF 或其他编码都不影响结果。
- mean_lines_per_file = 总行数 / 总文件数；没有文件时为 0.0。
- median_lines_per_file：把所有文件的行数升序排列，奇数个取中间值，偶数个取中间两数的
  算术平均；没有文件时为 0.0。
- p90_lines_per_file：线性插值（与 numpy 默认的 linear 方法、R 的 type 7 相同）。设升序
  行数为 x[0..n-1]，rank = 0.9 * (n - 1)，用 floor(rank) 与 ceil(rank) 两个下标的值按
  小数部分线性插值；n 为 0 时取 0.0，n 为 1 时取唯一的值。
- files_over_500、files_over_1000、files_over_2000、files_over_5000 按单个文件行数
  严格大于阈值计数（恰好等于阈值不计）。
- max_file_path 取行数最大的文件路径；并列时取字典序最小的路径，保证结果稳定。
- blob 行数按 git object id 在全部提交之间缓存；内容通过常驻的 git cat-file --batch
  子进程批量读取，不会为每个文件单独启动进程。

输出文件（run_history 写入 <output_dir>/history/）：metrics.csv（提交级明细）、
summary.json（汇总）与 index.html（自包含中文报告，内联 CSS/JS 与手写 SVG 折线图）。
"""

from __future__ import annotations

import csv
import html
import json
import math
import os
import subprocess
from collections.abc import Callable, Iterable, Sequence
from dataclasses import dataclass, fields
from pathlib import Path
from types import TracebackType
from typing import cast

# 纳入统计的文件后缀（区分大小写）。
RUST_FILE_SUFFIX = ".rs"
MARKDOWN_FILE_SUFFIX = ".md"

# 单文件行数的四个阈值；files_over_* 统计严格大于阈值的文件个数。
FILE_LINE_THRESHOLDS = (500, 1000, 2000, 5000)

# summary.json 与 HTML 表格里最大文件列表的条数与最近提交表的条数。
LARGEST_FILES_LIMIT = 30
RECENT_COMMIT_LIMIT = 10


class HistoryMetricsError(RuntimeError):
    """历史行数统计失败时抛出的错误，消息包含失败的 git 命令与 git 的原始提示。"""


@dataclass(frozen=True, slots=True)
class CommitMetrics:
    """单个提交中 .rs 与 .md 文件的行数统计。

    commit 是完整提交 sha（SHA-256 仓库为 64 位），short_commit 是 git 的缩写形式；
    authored_at 与 committed_at 是 git 的严格 ISO 8601（%aI 与 %cI，带时区偏移）。
    平均、中位数与 p90 为浮点数，其余行数、文件数与阈值计数为整数。
    """

    commit: str
    short_commit: str
    authored_at: str
    committed_at: str
    subject: str
    rust_files: int
    rust_lines: int
    markdown_files: int
    markdown_lines: int
    total_files: int
    total_lines: int
    mean_lines_per_file: float
    median_lines_per_file: float
    p90_lines_per_file: float
    max_lines_in_file: int
    max_file_path: str
    files_over_500: int
    files_over_1000: int
    files_over_2000: int
    files_over_5000: int

    def as_dict(self) -> dict[str, object]:
        """按字段声明顺序返回普通字典（键为 snake_case 字段名），便于写 CSV 或 JSON。"""
        return {field.name: getattr(self, field.name) for field in fields(self)}


@dataclass(frozen=True, slots=True)
class _CommitMetadata:
    """从 git log 一次读出的单个提交元数据：完整 sha、短 sha、根树 sha、日期与标题。"""

    commit: str
    short_commit: str
    tree: str
    authored_at: str
    committed_at: str
    subject: str


@dataclass(frozen=True, slots=True)
class _SourceTreeEntry:
    """提交树中的一个源文件条目：仓库内路径、blob 的 object id 与类别（rust/markdown）。"""

    path: str
    object_id: str
    kind: str


@dataclass(frozen=True, slots=True)
class _ChartSeries:
    """折线图的一条数据系列：图例标签、颜色、逐提交数值、所属纵轴与悬停提示写法。"""

    label: str
    color: str
    values: tuple[float | int, ...]
    axis: str
    is_integer: bool
    point_value_label: str
    extra_title_from_row: Callable[[CommitMetrics], str] | None = None


def collect_commit_metrics(repo_root: Path, ref: str = "HEAD") -> list[CommitMetrics]:
    """按历史顺序统计 ref 可达的每个提交中所有 .rs 与 .md 文件的行数。

    提交顺序来自 git rev-list --reverse --topo-order（含合并提交）。每个提交用
    git ls-tree --full-tree -r -z 列出树中的 blob，只保留 .rs 与 .md 结尾的路径；
    同一棵树只列一次。文件内容经一个常驻的 git cat-file --batch 子进程批量读取，
    行数按 object id 缓存。引用非法、仓库目录不存在或 git 命令失败时抛出
    HistoryMetricsError，消息里包含具体的 git 提示。
    """
    repository = _normalize_repository_root(repo_root)
    resolved_commit = _resolve_commit_sha(repository, ref)
    commit_hashes = _list_commit_hashes_in_history_order(repository, resolved_commit)
    metadata_by_commit = _read_commit_metadata(repository, commit_hashes)

    # 相同的根树可能被多个提交共用（例如空提交或合并提交），列出一次即可。
    entries_by_tree: dict[str, list[_SourceTreeEntry]] = {}
    rows: list[CommitMetrics] = []
    with _BatchBlobReader(repository) as blob_reader:
        for commit_hash in commit_hashes:
            metadata = metadata_by_commit[commit_hash]
            entries = entries_by_tree.get(metadata.tree)
            if entries is None:
                entries = _list_source_files_in_commit_tree(repository, commit_hash)
                entries_by_tree[metadata.tree] = entries
            blob_reader.prefetch(entry.object_id for entry in entries)
            rows.append(_build_commit_metrics(metadata, entries, blob_reader))
    return rows


def summarize_metrics(
    rows: Sequence[CommitMetrics],
    ref: str = "HEAD",
    *,
    repo_root: Path | None = None,
) -> dict[str, object]:
    """把逐提交指标汇总成可 JSON 序列化的字典。

    返回键：ref、commit_count、first、last、mean_peak、max_file_peak、largest_files、
    per_day。first 与 last 同时提供完整字段名（如 mean_lines_per_file）与简写
    （mean/median/p90/max）；峰值在并列时取历史顺序中最早的提交。

    largest_files 要在 ref 处的文件树上重新计算，因此需要仓库位置：优先使用关键字参数
    repo_root，未提供时以当前工作目录作为仓库（根目录或仓库内子目录均可）。rows 为空时
    不访问仓库，largest_files 为空列表。ref 无法解析时抛出 HistoryMetricsError。
    """
    ordered_rows = list(rows)
    largest_files: list[dict[str, object]] = []
    if ordered_rows:
        repository = _normalize_repository_root(repo_root if repo_root is not None else Path.cwd())
        largest_files = _largest_files_at_reference(repository, ref)

    mean_peak_found = _find_peak_commit(ordered_rows, lambda row: row.mean_lines_per_file)
    mean_peak = (
        _build_peak_entry(
            mean_peak_found[0],
            mean_peak_found[1],
            "mean_lines_per_file",
            mean_lines_per_file=mean_peak_found[1],
        )
        if mean_peak_found is not None
        else None
    )
    max_file_peak_found = _find_peak_commit(ordered_rows, lambda row: row.max_lines_in_file)
    max_file_peak = (
        _build_peak_entry(
            max_file_peak_found[0],
            max_file_peak_found[1],
            "max_lines_in_file",
            max_lines_in_file=max_file_peak_found[1],
            max_file_path=max_file_peak_found[0].max_file_path,
        )
        if max_file_peak_found is not None
        else None
    )
    return {
        "ref": ref,
        "commit_count": len(ordered_rows),
        "first": _describe_commit_totals(ordered_rows[0]) if ordered_rows else None,
        "last": _describe_commit_totals(ordered_rows[-1]) if ordered_rows else None,
        "mean_peak": mean_peak,
        "max_file_peak": max_file_peak,
        "largest_files": largest_files,
        "per_day": _aggregate_metrics_by_day(ordered_rows),
    }


def run_history(repo_root: Path, output_dir: Path, ref: str = "HEAD") -> dict[str, object]:
    """收集提交级指标并写出 CSV、JSON 汇总与自包含 HTML 报告，返回 summary 字典。

    输出位于 <output_dir>/history/：metrics.csv 每个提交一行（表头为 CommitMetrics 的
    全部字段名），summary.json 为 summarize_metrics 的结果，index.html 为中文报告。
    目录不存在时自动创建，同名文件会被覆盖。
    """
    repository = _normalize_repository_root(repo_root)
    rows = collect_commit_metrics(repository, ref)
    summary = summarize_metrics(rows, ref, repo_root=repository)

    history_directory = Path(output_dir) / "history"
    history_directory.mkdir(parents=True, exist_ok=True)
    _write_metrics_csv(history_directory / "metrics.csv", rows)
    summary_json = json.dumps(summary, ensure_ascii=False, indent=2) + "\n"
    (history_directory / "summary.json").write_text(summary_json, encoding="utf-8")
    report_html = _render_history_report(rows, summary, ref)
    (history_directory / "index.html").write_text(report_html, encoding="utf-8")
    return summary


def _normalize_repository_root(repo_root: Path) -> Path:
    """把传入的仓库路径解析为绝对路径，并确认它是存在的目录。"""
    repository = Path(repo_root).resolve()
    if not repository.is_dir():
        raise HistoryMetricsError(f"仓库目录不存在或不是目录：{repo_root}")
    return repository


def _git_environment() -> dict[str, str]:
    """构造只读 git 子进程的环境变量：禁止可选锁写入，并在未设置时固定英文错误信息。"""
    environment = os.environ.copy()
    environment["GIT_OPTIONAL_LOCKS"] = "0"
    environment.setdefault("LC_ALL", "C")
    return environment


def _capture_git_command(
    repository: Path,
    arguments: Sequence[str],
    *,
    input_bytes: bytes | None = None,
) -> subprocess.CompletedProcess[bytes]:
    """执行只读 git 命令并原样返回结果（不检查退出码），供调用方按场景解释错误。"""
    try:
        return subprocess.run(
            ["git", "-C", str(repository), *arguments],
            input=input_bytes,
            stdout=subprocess.PIPE,
            stderr=subprocess.PIPE,
            check=False,
            env=_git_environment(),
        )
    except OSError as error:
        raise HistoryMetricsError(
            f"无法启动 git 进程（请确认 git 已安装并在 PATH 中）：{error}"
        ) from error


def _run_git_command(
    repository: Path,
    arguments: Sequence[str],
    *,
    input_bytes: bytes | None = None,
) -> bytes:
    """执行只读 git 命令并返回标准输出；非零退出时抛出带原始 stderr 的 HistoryMetricsError。"""
    completed = _capture_git_command(repository, arguments, input_bytes=input_bytes)
    if completed.returncode != 0:
        stderr_text = completed.stderr.decode("utf-8", errors="replace").strip()
        stdout_text = completed.stdout.decode("utf-8", errors="replace").strip()
        detail = stderr_text or stdout_text or "git 没有输出错误信息"
        command_text = " ".join(arguments)
        raise HistoryMetricsError(
            f"git {command_text} 执行失败（退出码 {completed.returncode}）：{detail}"
        )
    return completed.stdout


def _resolve_commit_sha(repository: Path, ref: str) -> str:
    """把 ref 解析成完整提交 sha；引用非法时抛出带 git 原始提示的 HistoryMetricsError。"""
    arguments = ["rev-parse", "--verify", f"{ref}^{{commit}}"]
    completed = _capture_git_command(repository, arguments)
    if completed.returncode != 0:
        stderr_text = completed.stderr.decode("utf-8", errors="replace").strip()
        stdout_text = completed.stdout.decode("utf-8", errors="replace").strip()
        hint = stderr_text or stdout_text or "该引用不存在、不是提交，或仓库还没有任何提交"
        raise HistoryMetricsError(f"无法解析 git 引用 {ref!r}：{hint}")
    resolved_sha = completed.stdout.decode("utf-8", errors="replace").strip()
    if not resolved_sha:
        raise HistoryMetricsError(f"无法解析 git 引用 {ref!r}：git 没有返回提交 sha")
    return resolved_sha


def _list_commit_hashes_in_history_order(repository: Path, resolved_commit: str) -> list[str]:
    """用 git rev-list --reverse --topo-order 按历史顺序列出全部可达提交（含合并提交）。"""
    output = _run_git_command(
        repository, ["rev-list", "--reverse", "--topo-order", resolved_commit]
    )
    commit_hashes = [
        line.strip()
        for line in output.decode("ascii", errors="replace").splitlines()
        if line.strip()
    ]
    if not commit_hashes:
        raise HistoryMetricsError(f"提交 {resolved_commit} 的可达历史为空")
    return commit_hashes


def _read_commit_metadata(
    repository: Path, commit_hashes: Sequence[str]
) -> dict[str, _CommitMetadata]:
    """一次读取全部提交的元数据，保持 rev-list 的历史顺序并返回按完整 sha 索引的映射。"""
    if not commit_hashes:
        return {}
    request = ("\n".join(commit_hashes) + "\n").encode("ascii")
    output = _run_git_command(
        repository,
        [
            "log",
            "--no-walk=unsorted",
            "--stdin",
            "-z",
            "--format=%H%x1f%h%x1f%T%x1f%aI%x1f%cI%x1f%s",
        ],
        input_bytes=request,
    )
    metadata_by_commit: dict[str, _CommitMetadata] = {}
    for raw_record in output.split(b"\0"):
        if not raw_record:
            continue
        # 前五个字段固定，最后一个字段是提交标题，允许其中包含分隔符。
        metadata_fields = raw_record.split(b"\x1f", 5)
        if len(metadata_fields) != 6:
            raise HistoryMetricsError(f"无法解析 git log 输出的提交元数据：{raw_record!r}")
        commit, short_commit, tree, authored_at, committed_at, subject = (
            field.decode("utf-8", errors="replace") for field in metadata_fields
        )
        metadata_by_commit[commit] = _CommitMetadata(
            commit=commit,
            short_commit=short_commit,
            tree=tree,
            authored_at=authored_at,
            committed_at=committed_at,
            subject=subject,
        )
    missing_commits = [sha for sha in commit_hashes if sha not in metadata_by_commit]
    if missing_commits:
        raise HistoryMetricsError(
            "git log 没有返回以下提交的元数据：" + "、".join(missing_commits[:5])
        )
    return metadata_by_commit


def _list_source_files_in_commit_tree(repository: Path, commit_sha: str) -> list[_SourceTreeEntry]:
    """用 git ls-tree --full-tree -r -z 列出提交树中的 .rs/.md blob，按路径升序返回。"""
    output = _run_git_command(repository, ["ls-tree", "--full-tree", "-r", "-z", commit_sha])
    entries: list[_SourceTreeEntry] = []
    for record in output.split(b"\0"):
        if not record:
            continue
        metadata, separator, raw_path = record.partition(b"\t")
        if not separator:
            raise HistoryMetricsError(f"无法解析 git ls-tree 的输出记录：{record!r}")
        metadata_parts = metadata.split(b" ")
        if len(metadata_parts) != 3:
            raise HistoryMetricsError(f"无法解析 git ls-tree 的条目属性：{metadata!r}")
        _mode, object_type, object_id = metadata_parts
        # 子模块等非 blob 对象不计入行数统计。
        if object_type != b"blob":
            continue
        if raw_path.endswith(b".rs"):
            kind = "rust"
        elif raw_path.endswith(b".md"):
            kind = "markdown"
        else:
            continue
        entries.append(
            _SourceTreeEntry(
                path=raw_path.decode("utf-8", errors="replace"),
                object_id=object_id.decode("ascii"),
                kind=kind,
            )
        )
    # 路径升序排列让最大文件的并列取值固定取字典序最小的路径。
    entries.sort(key=lambda entry: entry.path)
    return entries


class _BatchBlobReader:
    """常驻 git cat-file --batch 子进程，按 object id 批量读取 blob 内容并统计行数。

    同一个 blob 出现在多个提交或多个路径时只读取一次。缺失的 object id 逐个写入并立即读回
    响应，避免一次写入过多请求时 stdin 写满、子进程又因 stdout 写满而双方互相等待。
    子进程在全部提交的处理期间保持常驻。
    """

    def __init__(self, repository: Path) -> None:
        try:
            self._process: subprocess.Popen[bytes] = subprocess.Popen(
                ["git", "-C", str(repository), "cat-file", "--batch"],
                stdin=subprocess.PIPE,
                stdout=subprocess.PIPE,
                stderr=subprocess.PIPE,
                env=_git_environment(),
            )
        except OSError as error:
            raise HistoryMetricsError(
                f"无法启动 git cat-file --batch 进程（请确认 git 已安装并在 PATH 中）：{error}"
            ) from error
        self._line_count_by_object_id: dict[str, int] = {}

    def __enter__(self) -> _BatchBlobReader:
        """进入 with 块时返回自身。"""
        return self

    def __exit__(
        self,
        exception_type: type[BaseException] | None,
        exception_value: BaseException | None,
        traceback: TracebackType | None,
    ) -> None:
        """离开 with 块时关闭子进程；清理过程不覆盖块内抛出的原始异常。"""
        self.close()

    def prefetch(self, object_ids: Iterable[str]) -> None:
        """确保给定 object id 的行数都已读入缓存；只请求尚未缓存的 id。"""
        missing_object_ids = [
            object_id
            for object_id in dict.fromkeys(object_ids)
            if object_id not in self._line_count_by_object_id
        ]
        if missing_object_ids:
            self._fill_line_counts(missing_object_ids)

    def line_count(self, object_id: str) -> int:
        """返回已缓存 object id 的行数；调用前必须先用 prefetch 读入它。"""
        try:
            return self._line_count_by_object_id[object_id]
        except KeyError as error:
            raise HistoryMetricsError(f"object {object_id} 的行数尚未读入缓存") from error

    def _fill_line_counts(self, object_ids: list[str]) -> None:
        """逐个把 object id 写入 cat-file 子进程并立即读回响应、登记行数缓存。"""
        process = self._process
        if process.stdin is None or process.stdout is None:
            raise HistoryMetricsError("git cat-file --batch 子进程缺少可用的输入输出管道")
        for object_id in object_ids:
            request = f"{object_id}\n".encode("ascii")
            try:
                process.stdin.write(request)
                process.stdin.flush()
            except OSError as error:
                raise HistoryMetricsError(
                    f"无法向 git cat-file --batch 发送请求：{error}"
                    f"{self._describe_process_failure()}"
                ) from error
            header = process.stdout.readline()
            if not header:
                raise HistoryMetricsError(
                    f"git cat-file --batch 在读取 {object_id} 时意外结束"
                    f"{self._describe_process_failure()}"
                )
            response_parts = header.rstrip(b"\n").split(b" ")
            if len(response_parts) == 2 and response_parts[1] == b"missing":
                raise HistoryMetricsError(f"git 对象 {object_id} 不存在，仓库对象库可能已损坏")
            if len(response_parts) != 3:
                raise HistoryMetricsError(f"无法解析 git cat-file --batch 的响应头：{header!r}")
            _response_id, object_type, size_text = response_parts
            if object_type != b"blob":
                type_name = object_type.decode("ascii", errors="replace")
                raise HistoryMetricsError(f"git 对象 {object_id} 的类型为 {type_name}，预期是 blob")
            size = int(size_text)
            content = self._read_exactly(size)
            terminator = self._read_exactly(1)
            if terminator != b"\n":
                raise HistoryMetricsError("git cat-file --batch 的响应在 blob 内容后缺少换行符")
            self._line_count_by_object_id[object_id] = _count_lines_in_bytes(content)

    def _read_exactly(self, byte_count: int) -> bytes:
        """从子进程标准输出精确读取指定字节数，分片到达时循环累积。"""
        if self._process.stdout is None:
            raise HistoryMetricsError("git cat-file --batch 子进程缺少可用的标准输出")
        chunks: list[bytes] = []
        remaining = byte_count
        while remaining > 0:
            chunk = self._process.stdout.read(remaining)
            if not chunk:
                raise HistoryMetricsError(
                    f"git cat-file --batch 输出提前结束（还差 {remaining} 字节）"
                    f"{self._describe_process_failure()}"
                )
            chunks.append(chunk)
            remaining -= len(chunk)
        return b"".join(chunks)

    def _describe_process_failure(self) -> str:
        """子进程已经退出时读取 stderr，拼成附加在错误消息后的 git 提示。"""
        process = self._process
        if process.poll() is None or process.stderr is None:
            return ""
        detail = process.stderr.read().decode("utf-8", errors="replace").strip()
        return f"；git 提示：{detail}" if detail else ""

    def close(self) -> None:
        """关闭子进程的标准输入并等待退出，超时则强制结束，避免遗留 git 进程。"""
        process = self._process
        if process.stdin is not None and not process.stdin.closed:
            try:
                process.stdin.close()
            except OSError:
                pass
        try:
            process.wait(timeout=10)
        except subprocess.TimeoutExpired:
            process.kill()
            process.wait()
        for stream in (process.stdout, process.stderr):
            if stream is not None and not stream.closed:
                stream.close()


def _count_lines_in_bytes(content: bytes) -> int:
    """按约定统计字节内容行数：空内容 0 行，否则换行符个数，末尾无换行时再加 1。"""
    if not content:
        return 0
    return content.count(b"\n") + (0 if content.endswith(b"\n") else 1)


def _median_of_sorted_line_counts(sorted_line_counts: Sequence[int]) -> float:
    """计算中位数：奇数取中间值，偶数取中间两数的算术平均；空序列返回 0.0。"""
    count = len(sorted_line_counts)
    if count == 0:
        return 0.0
    middle = count // 2
    if count % 2 == 1:
        return float(sorted_line_counts[middle])
    return (sorted_line_counts[middle - 1] + sorted_line_counts[middle]) / 2.0


def _linear_interpolated_percentile_of_sorted_line_counts(
    sorted_line_counts: Sequence[int], percentile_fraction: float
) -> float:
    """按线性插值计算百分位：rank = fraction * (n - 1)，在相邻秩之间按小数部分插值。"""
    count = len(sorted_line_counts)
    if count == 0:
        return 0.0
    rank = percentile_fraction * (count - 1)
    lower_index = math.floor(rank)
    upper_index = math.ceil(rank)
    if lower_index == upper_index:
        return float(sorted_line_counts[lower_index])
    weight = rank - lower_index
    lower_value = sorted_line_counts[lower_index]
    upper_value = sorted_line_counts[upper_index]
    return lower_value + (upper_value - lower_value) * weight


def _build_commit_metrics(
    metadata: _CommitMetadata,
    entries: Sequence[_SourceTreeEntry],
    blob_reader: _BatchBlobReader,
) -> CommitMetrics:
    """根据提交元数据与按路径升序排列的文件条目计算一行 CommitMetrics。"""
    rust_files = 0
    rust_lines = 0
    markdown_files = 0
    markdown_lines = 0
    file_line_counts: list[int] = []
    max_lines_in_file = 0
    max_file_path = ""
    counts_over_threshold = {threshold: 0 for threshold in FILE_LINE_THRESHOLDS}
    for entry in entries:
        line_count = blob_reader.line_count(entry.object_id)
        file_line_counts.append(line_count)
        if entry.kind == "rust":
            rust_files += 1
            rust_lines += line_count
        else:
            markdown_files += 1
            markdown_lines += line_count
        # 条目已按路径升序排列，只在严格更大时更新，因此并列时保留字典序最小的路径。
        if line_count > max_lines_in_file:
            max_lines_in_file = line_count
            max_file_path = entry.path
        for threshold in FILE_LINE_THRESHOLDS:
            if line_count > threshold:
                counts_over_threshold[threshold] += 1

    sorted_line_counts = sorted(file_line_counts)
    total_files = len(entries)
    total_lines = rust_lines + markdown_lines
    mean_lines_per_file = total_lines / total_files if total_files else 0.0
    return CommitMetrics(
        commit=metadata.commit,
        short_commit=metadata.short_commit,
        authored_at=metadata.authored_at,
        committed_at=metadata.committed_at,
        subject=metadata.subject,
        rust_files=rust_files,
        rust_lines=rust_lines,
        markdown_files=markdown_files,
        markdown_lines=markdown_lines,
        total_files=total_files,
        total_lines=total_lines,
        mean_lines_per_file=mean_lines_per_file,
        median_lines_per_file=_median_of_sorted_line_counts(sorted_line_counts),
        p90_lines_per_file=_linear_interpolated_percentile_of_sorted_line_counts(
            sorted_line_counts, 0.9
        ),
        max_lines_in_file=max_lines_in_file,
        max_file_path=max_file_path,
        files_over_500=counts_over_threshold[500],
        files_over_1000=counts_over_threshold[1000],
        files_over_2000=counts_over_threshold[2000],
        files_over_5000=counts_over_threshold[5000],
    )


def _describe_commit_totals(row: CommitMetrics) -> dict[str, object]:
    """把提交的总体指标整理成 summary 中 first/last 使用的字典（含完整字段名与简写）。"""
    return {
        "commit": row.commit,
        "short_commit": row.short_commit,
        "date": row.authored_at,
        "authored_at": row.authored_at,
        "committed_at": row.committed_at,
        "subject": row.subject,
        "rust_files": row.rust_files,
        "rust_lines": row.rust_lines,
        "markdown_files": row.markdown_files,
        "markdown_lines": row.markdown_lines,
        "total_files": row.total_files,
        "total_lines": row.total_lines,
        "mean_lines_per_file": row.mean_lines_per_file,
        "median_lines_per_file": row.median_lines_per_file,
        "p90_lines_per_file": row.p90_lines_per_file,
        "max_lines_in_file": row.max_lines_in_file,
        "max_file_path": row.max_file_path,
        "mean": row.mean_lines_per_file,
        "median": row.median_lines_per_file,
        "p90": row.p90_lines_per_file,
        "max": row.max_lines_in_file,
    }


def _find_peak_commit(
    rows: Sequence[CommitMetrics], value_of: Callable[[CommitMetrics], float | int]
) -> tuple[CommitMetrics, float | int] | None:
    """返回指标值最大的提交及其数值；并列时保留历史顺序中最早出现的提交。"""
    best_row: CommitMetrics | None = None
    best_value: float | int | None = None
    for row in rows:
        value = value_of(row)
        if best_value is None or value > best_value:
            best_row = row
            best_value = value
    if best_row is None or best_value is None:
        return None
    return best_row, best_value


def _build_peak_entry(
    row: CommitMetrics,
    value: float | int,
    metric_name: str,
    **extra_fields: object,
) -> dict[str, object]:
    """构造峰值字典：提交标识、作者日期、提交信息、指标名、最大值与附加字段。"""
    entry: dict[str, object] = {
        "commit": row.commit,
        "short_commit": row.short_commit,
        "date": row.authored_at,
        "authored_at": row.authored_at,
        "subject": row.subject,
        "metric": metric_name,
        "value": value,
        "total_files": row.total_files,
        "total_lines": row.total_lines,
    }
    entry.update(extra_fields)
    return entry


def _largest_files_at_reference(repository: Path, ref: str) -> list[dict[str, object]]:
    """重新读取 ref 处的文件树，返回行数最大的至多 30 个 .rs/.md 文件（路径、行数、类别）。"""
    resolved_commit = _resolve_commit_sha(repository, ref)
    entries = _list_source_files_in_commit_tree(repository, resolved_commit)
    if not entries:
        return []
    with _BatchBlobReader(repository) as blob_reader:
        blob_reader.prefetch(entry.object_id for entry in entries)
        ranked_files = sorted(
            (
                (entry.path, entry.kind, blob_reader.line_count(entry.object_id))
                for entry in entries
            ),
            key=lambda ranked_file: (-ranked_file[2], ranked_file[0]),
        )
    return [
        {"path": path, "lines": line_count, "kind": kind}
        for path, kind, line_count in ranked_files[:LARGEST_FILES_LIMIT]
    ]


def _aggregate_metrics_by_day(rows: Sequence[CommitMetrics]) -> list[dict[str, object]]:
    """按 authored_at 的日期部分聚合：每天的提交数，以及该日历史顺序中最后一个提交的指标。"""
    rows_by_day: dict[str, list[CommitMetrics]] = {}
    for row in rows:
        day = row.authored_at[:10]
        rows_by_day.setdefault(day, []).append(row)
    per_day: list[dict[str, object]] = []
    for day in sorted(rows_by_day):
        day_rows = rows_by_day[day]
        last_row = day_rows[-1]
        per_day.append(
            {
                "date": day,
                "commits": len(day_rows),
                "first_commit": day_rows[0].commit,
                "first_short_commit": day_rows[0].short_commit,
                "last_commit": last_row.commit,
                "last_short_commit": last_row.short_commit,
                "last_total_files": last_row.total_files,
                "last_total_lines": last_row.total_lines,
                "last_mean_lines_per_file": last_row.mean_lines_per_file,
                "last_median_lines_per_file": last_row.median_lines_per_file,
                "last_p90_lines_per_file": last_row.p90_lines_per_file,
                "last_max_lines_in_file": last_row.max_lines_in_file,
            }
        )
    return per_day


def _write_metrics_csv(output_path: Path, rows: Sequence[CommitMetrics]) -> None:
    """把逐提交指标写成 UTF-8 CSV：表头是 CommitMetrics 的全部字段名（snake_case）。"""
    field_names = [field.name for field in fields(CommitMetrics)]
    with output_path.open("w", encoding="utf-8", newline="") as handle:
        writer = csv.DictWriter(handle, fieldnames=field_names, lineterminator="\n")
        writer.writeheader()
        for row in rows:
            writer.writerow(row.as_dict())


def _render_history_report(
    rows: Sequence[CommitMetrics], summary: dict[str, object], ref: str
) -> str:
    """生成自包含的中文 HTML 报告：摘要卡片、四张 SVG 折线图与三张数据表。"""
    first = cast(dict[str, object] | None, summary["first"])
    last = cast(dict[str, object] | None, summary["last"])
    date_range = ""
    if first is not None and last is not None:
        date_range = (
            f" · 作者日期范围 {_escape_html(str(first['date'])[:10])} → "
            f"{_escape_html(str(last['date'])[:10])}"
        )
    header_html = (
        '<header class="page-header">'
        '<p class="eyebrow">LIYUNIAN · 代码治理</p>'
        "<h1>提交级行数曲线报告</h1>"
        '<p class="lead">基于每一个提交的完整文件树，统计所有 <code>.rs</code> 与 '
        f"<code>.md</code> 文件的行数。统计引用为 <code>{_escape_html(ref)}</code>，"
        f"共 {len(rows):,} 个可达提交{date_range}。</p>"
        '<p class="meta">行数按字节中的换行符计数：空文件 0 行，末尾无换行符时加 1。'
        "p90 采用线性插值（rank = 0.9 × (n − 1)）。超过阈值的文件数按单个文件行数严格大于阈值统计。"
        "完整数据见同目录的 metrics.csv 与 summary.json。</p>"
        "</header>"
    )

    threshold_fields = (
        (500, "files_over_500", "#0ea5e9"),
        (1000, "files_over_1000", "#16a34a"),
        (2000, "files_over_2000", "#d97706"),
        (5000, "files_over_5000", "#dc2626"),
    )
    threshold_series: list[_ChartSeries] = []
    for threshold, field_name, color in threshold_fields:
        threshold_values = tuple(int(getattr(row, field_name)) for row in rows)
        threshold_series.append(
            _ChartSeries(
                label=f"超过 {threshold} 行",
                color=color,
                values=threshold_values,
                axis="left",
                is_integer=True,
                point_value_label=f"超过 {threshold} 行的文件数",
            )
        )

    mean_series = (
        _ChartSeries(
            label="每文件平均行数（均值）",
            color="#2563eb",
            values=tuple(row.mean_lines_per_file for row in rows),
            axis="left",
            is_integer=False,
            point_value_label="每文件平均行数",
        ),
        _ChartSeries(
            label="中位数",
            color="#0d9488",
            values=tuple(row.median_lines_per_file for row in rows),
            axis="left",
            is_integer=False,
            point_value_label="中位数",
        ),
        _ChartSeries(
            label="p90",
            color="#d97706",
            values=tuple(row.p90_lines_per_file for row in rows),
            axis="left",
            is_integer=False,
            point_value_label="p90",
        ),
    )
    volume_series = (
        _ChartSeries(
            label="总行数",
            color="#2563eb",
            values=tuple(row.total_lines for row in rows),
            axis="left",
            is_integer=True,
            point_value_label="总行数",
        ),
        _ChartSeries(
            label="文件数",
            color="#7c3aed",
            values=tuple(row.total_files for row in rows),
            axis="right",
            is_integer=True,
            point_value_label="文件数",
        ),
    )
    max_file_series = (
        _ChartSeries(
            label="单文件最大行数",
            color="#dc2626",
            values=tuple(row.max_lines_in_file for row in rows),
            axis="left",
            is_integer=True,
            point_value_label="单文件最大行数",
            extra_title_from_row=_format_max_file_path_suffix,
        ),
    )

    charts_html = "\n".join(
        (
            _render_line_chart(
                chart_id="chart-mean-lines",
                heading="① 每文件平均行数曲线",
                description=(
                    "主曲线为每个提交的每文件平均行数，中位数与 p90 作为参考线；"
                    "横轴是历史顺序中的提交序号，纵轴是每个文件的行数。"
                ),
                rows=rows,
                series=mean_series,
                left_axis_label="行数 / 文件",
                left_axis_is_integer=False,
            ),
            _render_line_chart(
                chart_id="chart-total-volume",
                heading="② 总行数与文件数",
                description=(
                    "左轴是 .rs 与 .md 的总行数，右轴是这两类文件的总数（双纵轴）；"
                    "两条曲线共用横轴的提交序号。"
                ),
                rows=rows,
                series=volume_series,
                left_axis_label="总行数（行）",
                right_axis_label="文件数（个）",
                left_axis_is_integer=True,
                right_axis_is_integer=True,
            ),
            _render_line_chart(
                chart_id="chart-max-file",
                heading="③ 单文件最大行数",
                description="每个提交中行数最多的单个 .rs 或 .md 文件的行数；悬停提示附带该文件路径。",
                rows=rows,
                series=max_file_series,
                left_axis_label="行数（行）",
                left_axis_is_integer=True,
            ),
            _render_line_chart(
                chart_id="chart-thresholds",
                heading="④ 超过阈值的文件数",
                description=(
                    "分别统计单个文件行数严格大于 500、1000、2000、5000 的文件个数；"
                    "恰好等于阈值的文件不计入。"
                ),
                rows=rows,
                series=threshold_series,
                left_axis_label="文件数（个）",
                left_axis_is_integer=True,
            ),
        )
    )

    recent_table_html = _render_recent_commits_table(rows)
    day_table_html = _render_day_table(cast(list[dict[str, object]], summary["per_day"]))
    largest_table_html = _render_largest_files_table(
        cast(list[dict[str, object]], summary["largest_files"]), ref
    )
    payload_json = _json_for_script(_build_report_payload(rows))
    document_parts = (
        "<!DOCTYPE html>",
        '<html lang="zh-CN">',
        "<head>",
        '<meta charset="utf-8">',
        '<meta name="viewport" content="width=device-width, initial-scale=1">',
        "<title>提交级行数曲线报告 · Liyunian</title>",
        "<style>",
        _REPORT_STYLES,
        "</style>",
        "</head>",
        "<body>",
        '<div class="page">',
        header_html,
        _render_summary_cards(rows, summary),
        charts_html,
        recent_table_html,
        day_table_html,
        largest_table_html,
        '<footer class="page-footer">由 scripts/tools/liyunian_review/history_metrics.py 生成 · '
        '<a href="metrics.csv">metrics.csv</a> · '
        '<a href="summary.json">summary.json</a></footer>',
        "</div>",
        '<div id="chart-tooltip" class="chart-tooltip" role="status" aria-live="off" hidden></div>',
        f'<script type="application/json" id="history-report-data">{payload_json}</script>',
        f"<script>{_REPORT_SCRIPT}</script>",
        "</body>",
        "</html>",
        "",
    )
    return "\n".join(document_parts)


def _render_summary_cards(rows: Sequence[CommitMetrics], summary: dict[str, object]) -> str:
    """渲染顶部摘要卡片：提交数、当前均值/中位数/最大、峰值平均行数与当前总量。"""
    cards: list[tuple[str, str, str, str]] = [
        (
            "提交数",
            f"{len(rows):,}",
            "按 rev-list 历史顺序排列的可达提交（含合并提交）",
            "#2563eb",
        )
    ]
    mean_peak = cast(dict[str, object] | None, summary["mean_peak"])
    max_file_peak = cast(dict[str, object] | None, summary["max_file_peak"])
    if rows:
        last = rows[-1]
        cards.append(
            (
                "当前平均行数",
                f"{_format_display_number(last.mean_lines_per_file, is_integer=False)} 行/文件",
                "中位数 "
                f"{_format_display_number(last.median_lines_per_file, is_integer=False)} · "
                f"p90 {_format_display_number(last.p90_lines_per_file, is_integer=False)}",
                "#0d9488",
            )
        )
        cards.append(
            (
                "当前单文件最大",
                f"{_format_display_number(last.max_lines_in_file, is_integer=True)} 行",
                f"<code>{_escape_html(last.max_file_path or '—')}</code>",
                "#dc2626",
            )
        )
        cards.append(
            (
                "当前总行数 / 文件数",
                f"{_format_display_number(last.total_lines, is_integer=True)} 行",
                f"{_format_display_number(last.total_files, is_integer=True)} 个文件"
                f"（Rust {last.rust_files:,} 个 / Markdown {last.markdown_files:,} 个）",
                "#7c3aed",
            )
        )
    else:
        cards.append(("当前平均行数", "—", "当前没有提交数据", "#0d9488"))
        cards.append(("当前单文件最大", "—", "当前没有提交数据", "#dc2626"))
        cards.append(("当前总行数 / 文件数", "—", "当前没有提交数据", "#7c3aed"))
    cards.append(_describe_peak_card("峰值平均行数", "mean_lines_per_file", mean_peak, "#d97706"))
    cards.append(
        _describe_peak_card("峰值单文件最大", "max_lines_in_file", max_file_peak, "#be123c")
    )
    card_html = "".join(
        f'<article class="summary-card" style="--card-accent: {accent_color}">'
        f'<p class="card-label">{_escape_html(label)}</p>'
        f'<p class="card-value">{value}</p>'
        f'<p class="card-detail">{detail}</p>'
        "</article>"
        for label, value, detail, accent_color in cards
    )
    return f'<section class="summary-grid" aria-label="摘要指标">{card_html}</section>'


def _describe_peak_card(
    label: str,
    metric_key: str,
    peak: dict[str, object] | None,
    accent_color: str,
) -> tuple[str, str, str, str]:
    """把峰值字典转成摘要卡片元组（标题、主值、说明、强调色）；没有峰值时显示占位符。"""
    if peak is None:
        return (label, "—", "没有提交数据", accent_color)
    value = float(cast(float, peak["value"]))
    is_integer = metric_key == "max_lines_in_file"
    value_text = _format_display_number(value, is_integer=is_integer)
    unit = " 行" if is_integer else " 行/文件"
    detail_parts = [
        f"<code>{_escape_html(str(peak['short_commit']))}</code>",
        _escape_html(str(peak["date"])[:10]),
        _escape_html(str(peak["subject"])),
    ]
    max_file_path = str(peak.get("max_file_path", ""))
    if is_integer and max_file_path:
        detail_parts.append(f"<code>{_escape_html(max_file_path)}</code>")
    return (label, f"{value_text}{unit}", " · ".join(detail_parts), accent_color)


def _render_line_chart(
    *,
    chart_id: str,
    heading: str,
    description: str,
    rows: Sequence[CommitMetrics],
    series: Sequence[_ChartSeries],
    left_axis_label: str,
    right_axis_label: str | None = None,
    left_axis_is_integer: bool = True,
    right_axis_is_integer: bool = True,
) -> str:
    """生成一张手写内联 SVG 折线图面板；每个数据点都带 title 悬停提示与十字线提示。"""
    dual_axis = right_axis_label is not None
    legend_items: list[str] = []
    for chart_series in series:
        axis_note = ""
        if dual_axis:
            axis_note = "（左轴）" if chart_series.axis == "left" else "（右轴）"
        legend_items.append(
            '<li><span class="legend-swatch" style="background: '
            f'{chart_series.color}"></span><span>{_escape_html(chart_series.label)}'
            f"{axis_note}</span></li>"
        )
    panel_start = (
        f'<section class="panel chart-card" id="{_escape_html(chart_id)}">'
        '<div class="panel-header"><div>'
        f"<h2>{_escape_html(heading)}</h2>"
        f'<p class="panel-description">{_escape_html(description)}</p>'
        "</div></div>"
        f'<ul class="legend">{"".join(legend_items)}</ul>'
    )
    if not rows or not series:
        return panel_start + '<p class="empty-state">没有可绘制的提交数据。</p></section>'
    for chart_series in series:
        if len(chart_series.values) != len(rows):
            raise HistoryMetricsError("折线图数据系列的长度与提交数量不一致")

    left_maximum = max(
        (
            float(value)
            for chart_series in series
            if chart_series.axis == "left"
            for value in chart_series.values
        ),
        default=0.0,
    )
    right_maximum = max(
        (
            float(value)
            for chart_series in series
            if chart_series.axis == "right"
            for value in chart_series.values
        ),
        default=0.0,
    )
    left_axis_max, left_step, left_tick_count = _nice_axis_scale(
        left_maximum, integer_only=left_axis_is_integer
    )
    left_decimals = _decimals_needed_for_axis_step(left_step)
    if right_axis_label is not None:
        right_axis_max, right_step, right_tick_count = _nice_axis_scale(
            right_maximum, integer_only=right_axis_is_integer
        )
        right_decimals = _decimals_needed_for_axis_step(right_step)
    else:
        right_axis_max, right_step, right_tick_count, right_decimals = 1.0, 1.0, 0, 0

    plot_right_x = CHART_VIEWBOX_WIDTH - CHART_PLOT_RIGHT
    plot_bottom_y = CHART_VIEWBOX_HEIGHT - CHART_PLOT_BOTTOM
    commit_count = len(rows)
    svg_parts: list[str] = []

    for tick_index in range(left_tick_count + 1):
        tick_value = tick_index * left_step
        y = _chart_value_to_y(tick_value, left_axis_max)
        grid_class = "grid-line grid-line-zero" if tick_index == 0 else "grid-line"
        svg_parts.append(
            f'<line class="{grid_class}" x1="{CHART_PLOT_LEFT}" y1="{y:.2f}" '
            f'x2="{plot_right_x}" y2="{y:.2f}" />'
        )
        svg_parts.append(
            f'<text class="tick-label" x="{CHART_PLOT_LEFT - 10}" y="{y + 4:.2f}" '
            f'text-anchor="end">{_format_axis_tick(tick_value, left_decimals)}</text>'
        )

    svg_parts.append(
        f'<line class="axis-line" x1="{CHART_PLOT_LEFT}" y1="{CHART_PLOT_TOP}" '
        f'x2="{CHART_PLOT_LEFT}" y2="{plot_bottom_y}" />'
    )
    svg_parts.append(
        f'<line class="axis-line" x1="{CHART_PLOT_LEFT}" y1="{plot_bottom_y}" '
        f'x2="{plot_right_x}" y2="{plot_bottom_y}" />'
    )
    svg_parts.append(
        f'<text class="axis-label" transform="translate(18 '
        f'{CHART_PLOT_TOP + CHART_PLOT_HEIGHT / 2:.1f}) rotate(-90)" '
        f'text-anchor="middle">{_escape_html(left_axis_label)}</text>'
    )

    if right_axis_label is not None:
        for tick_index in range(right_tick_count + 1):
            tick_value = tick_index * right_step
            y = _chart_value_to_y(tick_value, right_axis_max)
            svg_parts.append(
                f'<line class="axis-line" x1="{plot_right_x}" y1="{y:.2f}" '
                f'x2="{plot_right_x + 5}" y2="{y:.2f}" />'
            )
            svg_parts.append(
                f'<text class="tick-label" x="{plot_right_x + 10}" y="{y + 4:.2f}" '
                f'text-anchor="start">{_format_axis_tick(tick_value, right_decimals)}</text>'
            )
        svg_parts.append(
            f'<line class="axis-line" x1="{plot_right_x}" y1="{CHART_PLOT_TOP}" '
            f'x2="{plot_right_x}" y2="{plot_bottom_y}" />'
        )
        svg_parts.append(
            f'<text class="axis-label" transform="translate({CHART_VIEWBOX_WIDTH - 16} '
            f'{CHART_PLOT_TOP + CHART_PLOT_HEIGHT / 2:.1f}) rotate(90)" text-anchor="middle">'
            f"{_escape_html(right_axis_label)}</text>"
        )

    for index in _choose_x_tick_indices(commit_count):
        x = _chart_index_to_x(index, commit_count)
        svg_parts.append(
            f'<line class="axis-line" x1="{x:.2f}" y1="{plot_bottom_y}" '
            f'x2="{x:.2f}" y2="{plot_bottom_y + 5}" />'
        )
        svg_parts.append(
            f'<text class="tick-label" x="{x:.2f}" y="{plot_bottom_y + 20}" '
            f'text-anchor="middle">#{index}</text>'
        )
        svg_parts.append(
            f'<text class="tick-label tick-date" x="{x:.2f}" y="{plot_bottom_y + 35}" '
            f'text-anchor="middle">{_escape_html(rows[index].authored_at[:10])}</text>'
        )
    svg_parts.append(
        f'<text class="axis-label" x="{(CHART_PLOT_LEFT + plot_right_x) / 2:.1f}" '
        f'y="{CHART_VIEWBOX_HEIGHT - 8}" text-anchor="middle">'
        "提交序号（历史顺序；刻度下方为作者日期）</text>"
    )

    marker_radius = 2.0 if commit_count > 250 else 2.8
    for chart_series in series:
        axis_maximum = left_axis_max if chart_series.axis == "left" else right_axis_max
        coordinates = tuple(
            (
                _chart_index_to_x(index, commit_count),
                _chart_value_to_y(float(value), axis_maximum),
            )
            for index, value in enumerate(chart_series.values)
        )
        points_text = " ".join(f"{x:.2f},{y:.2f}" for x, y in coordinates)
        svg_parts.append(
            f'<g class="chart-series" data-series="{_escape_html(chart_series.label)}">'
        )
        svg_parts.append(
            f'<polyline fill="none" stroke="{chart_series.color}" stroke-width="2.2" '
            f'stroke-linejoin="round" stroke-linecap="round" points="{points_text}" />'
        )
        svg_parts.append(f'<g fill="{chart_series.color}">')
        for index, (x, y) in enumerate(coordinates):
            row = rows[index]
            point_title = _format_chart_point_title(row, chart_series, chart_series.values[index])
            svg_parts.append(
                f'<circle cx="{x:.2f}" cy="{y:.2f}" r="{marker_radius}">'
                f"<title>{_escape_html(point_title)}</title></circle>"
            )
        svg_parts.append("</g></g>")

    svg_parts.append(
        f'<line class="crosshair-line" x1="0" y1="{CHART_PLOT_TOP}" x2="0" '
        f'y2="{plot_bottom_y}" visibility="hidden" />'
    )
    svg_html = (
        f'<svg class="chart-svg" viewBox="0 0 {CHART_VIEWBOX_WIDTH} {CHART_VIEWBOX_HEIGHT}" '
        f'role="img" aria-label="{_escape_html(heading)}" '
        f'data-plot-left="{CHART_PLOT_LEFT}" data-plot-width="{CHART_PLOT_WIDTH}" '
        f'data-commit-count="{commit_count}">' + "".join(svg_parts) + "</svg>"
    )
    return panel_start + f'<div class="chart-wrap">{svg_html}</div></section>'


def _format_max_file_path_suffix(row: CommitMetrics) -> str:
    """单文件最大行数序列的悬停提示后缀：附上最大文件的路径（没有文件时为空）。"""
    return f"（{row.max_file_path}）" if row.max_file_path else ""


def _format_chart_point_title(
    row: CommitMetrics, chart_series: _ChartSeries, value: float | int
) -> str:
    """构造单个数据点的悬停标题：短 sha、作者日期、提交信息与该项指标的数值。"""
    extra = (
        chart_series.extra_title_from_row(row)
        if chart_series.extra_title_from_row is not None
        else ""
    )
    value_text = _format_display_number(value, is_integer=chart_series.is_integer)
    return (
        f"{row.short_commit} · {row.authored_at[:10]} · {row.subject} · "
        f"{chart_series.point_value_label}：{value_text}{extra}"
    )


def _render_recent_commits_table(rows: Sequence[CommitMetrics]) -> str:
    """渲染最近 10 个提交的指标表（历史顺序倒序，最新在前）。"""
    recent_rows = list(rows)[-RECENT_COMMIT_LIMIT:][::-1]
    header_cells = (
        "<th>提交</th><th>日期</th><th>提交信息</th>"
        '<th class="num">文件数</th><th class="num">总行数</th>'
        '<th class="num">平均</th><th class="num">中位数</th><th class="num">p90</th>'
        '<th class="num">最大单文件</th><th class="num">&gt;500</th>'
        '<th class="num">&gt;1000</th><th class="num">&gt;2000</th>'
        '<th class="num">&gt;5000</th>'
    )
    body_rows: list[str] = []
    for row in recent_rows:
        body_rows.append(
            "<tr>"
            f'<td title="{_escape_html(row.commit)}"><code>'
            f"{_escape_html(row.short_commit)}</code></td>"
            f"<td>{_escape_html(row.authored_at[:10])}</td>"
            f'<td class="subject">{_escape_html(row.subject)}</td>'
            f'<td class="num">{row.total_files:,}</td>'
            f'<td class="num">{row.total_lines:,}</td>'
            f'<td class="num">{_format_display_number(row.mean_lines_per_file, is_integer=False)}</td>'
            f'<td class="num">{_format_display_number(row.median_lines_per_file, is_integer=False)}</td>'
            f'<td class="num">{_format_display_number(row.p90_lines_per_file, is_integer=False)}</td>'
            f'<td class="num">{row.max_lines_in_file:,}</td>'
            f'<td class="num">{row.files_over_500:,}</td>'
            f'<td class="num">{row.files_over_1000:,}</td>'
            f'<td class="num">{row.files_over_2000:,}</td>'
            f'<td class="num">{row.files_over_5000:,}</td>'
            "</tr>"
        )
    if not body_rows:
        body_rows.append('<tr><td class="empty-cell" colspan="13">没有提交数据。</td></tr>')
    return (
        '<section class="panel" id="recent-commits">'
        '<div class="panel-header"><div>'
        "<h2>最近 10 个提交的指标</h2>"
        '<p class="panel-description">按历史顺序倒序展示最近 10 个提交（最新在前）；'
        "完整明细见 metrics.csv。</p>"
        "</div></div>"
        f'<div class="table-scroll"><table><thead><tr>{header_cells}</tr></thead>'
        f"<tbody>{''.join(body_rows)}</tbody></table></div>"
        "</section>"
    )


def _render_day_table(per_day: Sequence[dict[str, object]]) -> str:
    """渲染按作者日期聚合的表格：每天提交数与该日最后一个提交的累计指标。"""
    header_cells = (
        "<th>日期</th>"
        '<th class="num">提交数</th>'
        '<th class="num">日末文件数</th>'
        '<th class="num">日末总行数</th>'
        '<th class="num">日末平均</th>'
        '<th class="num">日末中位数</th>'
        '<th class="num">日末 p90</th>'
        '<th class="num">日末单文件最大</th>'
    )
    body_rows: list[str] = []
    for day in per_day:
        body_rows.append(
            "<tr>"
            f"<td>{_escape_html(str(day['date']))}</td>"
            f'<td class="num">{int(cast(int, day["commits"])):,}</td>'
            f'<td class="num">{int(cast(int, day["last_total_files"])):,}</td>'
            f'<td class="num">{int(cast(int, day["last_total_lines"])):,}</td>'
            f'<td class="num">{_format_display_number(float(cast(float, day["last_mean_lines_per_file"])), is_integer=False)}</td>'
            f'<td class="num">{_format_display_number(float(cast(float, day["last_median_lines_per_file"])), is_integer=False)}</td>'
            f'<td class="num">{_format_display_number(float(cast(float, day["last_p90_lines_per_file"])), is_integer=False)}</td>'
            f'<td class="num">{int(cast(int, day["last_max_lines_in_file"])):,}</td>'
            "</tr>"
        )
    if not body_rows:
        body_rows.append('<tr><td class="empty-cell" colspan="8">没有按天聚合的数据。</td></tr>')
    return (
        '<section class="panel" id="per-day">'
        '<div class="panel-header"><div>'
        "<h2>按天聚合</h2>"
        '<p class="panel-description">按 authored_at 的日期部分聚合：提交数为当天提交数，'
        "其余列取当天历史顺序中最后一个提交的累计指标。</p>"
        "</div></div>"
        f'<div class="table-scroll"><table><thead><tr>{header_cells}</tr></thead>'
        f"<tbody>{''.join(body_rows)}</tbody></table></div>"
        "</section>"
    )


def _render_largest_files_table(largest_files: Sequence[dict[str, object]], ref: str) -> str:
    """渲染 ref 处最大文件前 30 的表格：排名、路径、类别与行数。"""
    kind_labels = {"rust": "Rust（.rs）", "markdown": "Markdown（.md）"}
    header_cells = '<th class="num">排名</th><th>路径</th><th>类型</th><th class="num">行数</th>'
    body_rows: list[str] = []
    for rank, file_record in enumerate(largest_files, start=1):
        kind = str(file_record["kind"])
        body_rows.append(
            "<tr>"
            f'<td class="num">{rank}</td>'
            f'<td class="path-cell"><code>{_escape_html(str(file_record["path"]))}</code></td>'
            f"<td>{_escape_html(kind_labels.get(kind, kind))}</td>"
            f'<td class="num">{int(cast(int, file_record["lines"])):,}</td>'
            "</tr>"
        )
    if not body_rows:
        body_rows.append('<tr><td class="empty-cell" colspan="4">没有文件数据。</td></tr>')
    return (
        '<section class="panel" id="largest-files">'
        '<div class="panel-header"><div>'
        f"<h2>{_escape_html(ref)} 处最大文件前 30</h2>"
        '<p class="panel-description">在统计引用对应的文件树中重新计算，按行数从大到小排列；'
        "行数并列时按路径字典序排列。</p>"
        "</div></div>"
        f'<div class="table-scroll"><table><thead><tr>{header_cells}</tr></thead>'
        f"<tbody>{''.join(body_rows)}</tbody></table></div>"
        "</section>"
    )


def _build_report_payload(rows: Sequence[CommitMetrics]) -> list[dict[str, object]]:
    """构造供内联 JS 悬停提示使用的逐提交数据（键名短小，减少页面体积）。"""
    return [
        {
            "short": row.short_commit,
            "date": row.authored_at[:10],
            "subject": row.subject,
            "mean": round(row.mean_lines_per_file, 4),
            "median": round(row.median_lines_per_file, 4),
            "p90": round(row.p90_lines_per_file, 4),
            "max": row.max_lines_in_file,
            "maxFile": row.max_file_path,
            "totalLines": row.total_lines,
            "totalFiles": row.total_files,
            "rustFiles": row.rust_files,
            "markdownFiles": row.markdown_files,
            "over500": row.files_over_500,
            "over1000": row.files_over_1000,
            "over2000": row.files_over_2000,
            "over5000": row.files_over_5000,
        }
        for row in rows
    ]


def _escape_html(value: object) -> str:
    """转义放进 HTML 文本或属性中的内容，避免提交信息与路径破坏页面结构。"""
    return html.escape(str(value), quote=True)


def _json_for_script(data: object) -> str:
    """把数据编码成可安全嵌入 script 标签的 JSON：把 &、<、> 与行分隔符转义成 Unicode 转义。"""
    encoded = json.dumps(data, ensure_ascii=False, separators=(",", ":"))
    return (
        encoded.replace("&", "\\u0026")
        .replace("<", "\\u003c")
        .replace(">", "\\u003e")
        .replace("\u2028", "\\u2028")
        .replace("\u2029", "\\u2029")
    )


# 内联 SVG 折线图的画布与绘图区尺寸（viewBox 坐标）。
CHART_VIEWBOX_WIDTH = 960
CHART_VIEWBOX_HEIGHT = 360
CHART_PLOT_LEFT = 72
CHART_PLOT_RIGHT = 72
CHART_PLOT_TOP = 28
CHART_PLOT_BOTTOM = 62
CHART_PLOT_WIDTH = CHART_VIEWBOX_WIDTH - CHART_PLOT_LEFT - CHART_PLOT_RIGHT
CHART_PLOT_HEIGHT = CHART_VIEWBOX_HEIGHT - CHART_PLOT_TOP - CHART_PLOT_BOTTOM


def _nice_axis_scale(maximum_value: float, *, integer_only: bool) -> tuple[float, float, int]:
    """为纵轴选取 1/2/2.5/5×10^n 的整齐步长，返回（轴上限、步长、刻度间隔数）。

    integer_only 为真时步长至少为 1 的整数，用于文件数、行数这类计数指标；
    最大值为 0 时退化为 0 到 1 的轴，保证空指标也能画出网格。
    """
    if maximum_value <= 0:
        maximum_value = 1.0
    raw_step = maximum_value / 5.0
    exponent = math.floor(math.log10(raw_step)) if raw_step > 0 else 0
    magnitude = 10.0**exponent
    multipliers = (1.0, 2.0, 5.0, 10.0) if integer_only else (1.0, 2.0, 2.5, 5.0, 10.0)
    step = multipliers[-1] * magnitude
    for multiplier in multipliers:
        candidate = multiplier * magnitude
        if candidate >= raw_step - 1e-12:
            step = candidate
            break
    if integer_only:
        step = max(1.0, float(math.ceil(step - 1e-12)))
    axis_max = math.ceil(maximum_value / step - 1e-9) * step
    tick_count = max(1, int(round(axis_max / step)))
    return axis_max, step, tick_count


def _decimals_needed_for_axis_step(step: float) -> int:
    """判断刻度步长至少需要几位小数才能精确显示（最多 6 位）。"""
    if step <= 0:
        return 0
    for decimals in range(7):
        if abs(round(step, decimals) - step) <= 1e-9 * max(1.0, abs(step)):
            return decimals
    return 6


def _format_axis_tick(value: float, decimals: int) -> str:
    """把坐标轴刻度格式化为易读文本：整数刻度加千分位，非整数刻度按所需小数位显示。"""
    if decimals == 0:
        return f"{int(round(value)):,}"
    text = f"{value:,.{decimals}f}"
    if "." in text:
        text = text.rstrip("0").rstrip(".")
    return "0" if text in ("", "-0") else text


def _format_display_number(value: float | int, *, is_integer: bool, decimals: int = 2) -> str:
    """格式化页面与悬停提示里的指标数值：整数加千分位，浮点数保留固定小数位。"""
    if is_integer:
        return f"{int(round(float(value))):,}"
    return f"{float(value):,.{decimals}f}"


def _choose_x_tick_indices(commit_count: int, maximum_tick_count: int = 6) -> list[int]:
    """在 0..commit_count-1 中均匀挑选至多 6 个不重复的提交序号作为横轴刻度。"""
    if commit_count <= 0:
        return []
    if commit_count <= maximum_tick_count:
        return list(range(commit_count))
    return sorted(
        {
            round(position * (commit_count - 1) / (maximum_tick_count - 1))
            for position in range(maximum_tick_count)
        }
    )


def _chart_index_to_x(index: int, commit_count: int) -> float:
    """把提交序号映射为绘图区横坐标；只有一个提交时放在绘图区正中。"""
    if commit_count <= 1:
        return CHART_PLOT_LEFT + CHART_PLOT_WIDTH / 2
    return CHART_PLOT_LEFT + (index / (commit_count - 1)) * CHART_PLOT_WIDTH


def _chart_value_to_y(value: float, axis_maximum: float) -> float:
    """把纵轴数值映射为绘图区纵坐标（y 向下增大），轴上限对应绘图区顶部。"""
    plot_bottom_y = CHART_VIEWBOX_HEIGHT - CHART_PLOT_BOTTOM
    return plot_bottom_y - (value / axis_maximum) * CHART_PLOT_HEIGHT


# 报告页面的内联样式：浅色卡片布局、响应式网格、可粘性表头与悬停提示样式。
_REPORT_STYLES = r"""
:root {
  --page-background: #f2f5fa;
  --surface: #ffffff;
  --surface-soft: #f8fafc;
  --surface-strong: #eef2f7;
  --border: #e2e8f0;
  --border-strong: #cbd5e1;
  --text-primary: #0f172a;
  --text-secondary: #475569;
  --text-muted: #64748b;
  --accent: #2563eb;
  --accent-soft: #eff6ff;
  --shadow: 0 24px 60px -42px rgba(15, 23, 42, 0.55);
  --radius-large: 18px;
  --radius-medium: 12px;
}
* { box-sizing: border-box; }
html { scroll-behavior: smooth; }
body {
  margin: 0;
  min-height: 100vh;
  color: var(--text-primary);
  background:
    radial-gradient(circle at top left, rgba(37, 99, 235, 0.08), transparent 38rem),
    linear-gradient(180deg, #f7f9fc 0%, var(--page-background) 55%, #eef2f8 100%);
  font-family: "Microsoft YaHei", "PingFang SC", "Hiragino Sans GB", "Noto Sans CJK SC", "Source Han Sans SC", system-ui, -apple-system, "Segoe UI", sans-serif;
  font-size: 14px;
  line-height: 1.6;
}
code {
  font-family: "Cascadia Code", "JetBrains Mono", Consolas, "Courier New", monospace;
  font-size: 0.92em;
  background: var(--surface-strong);
  border: 1px solid var(--border);
  border-radius: 6px;
  padding: 1px 5px;
}
.page { width: min(1180px, 100%); margin: 0 auto; padding: 36px 24px 56px; }
.page-header { margin-bottom: 24px; }
.eyebrow {
  display: inline-flex;
  align-items: center;
  gap: 8px;
  margin: 0 0 10px;
  padding: 4px 12px;
  border-radius: 999px;
  background: var(--accent-soft);
  color: var(--accent);
  font-size: 12px;
  font-weight: 700;
  letter-spacing: 0.08em;
}
.page-header h1 {
  margin: 0 0 10px;
  font-size: clamp(28px, 4vw, 38px);
  line-height: 1.2;
  letter-spacing: -0.01em;
}
.page-header .lead { margin: 0 0 10px; max-width: 900px; color: var(--text-secondary); font-size: 15px; }
.page-header .meta { margin: 0; color: var(--text-muted); font-size: 12.5px; }
.summary-grid {
  display: grid;
  grid-template-columns: repeat(auto-fit, minmax(210px, 1fr));
  gap: 14px;
  margin-bottom: 20px;
}
.summary-card {
  background: var(--surface);
  border: 1px solid var(--border);
  border-top: 3px solid var(--card-accent, var(--accent));
  border-radius: 16px;
  padding: 16px 18px 15px;
  box-shadow: var(--shadow);
}
.summary-card .card-label {
  margin: 0 0 4px;
  color: var(--text-muted);
  font-size: 12.5px;
  font-weight: 600;
  letter-spacing: 0.02em;
}
.summary-card .card-value {
  margin: 0;
  font-size: clamp(22px, 2.6vw, 28px);
  font-weight: 750;
  line-height: 1.25;
  font-variant-numeric: tabular-nums;
  overflow-wrap: anywhere;
}
.summary-card .card-detail {
  margin: 6px 0 0;
  color: var(--text-muted);
  font-size: 12px;
  line-height: 1.5;
  overflow-wrap: anywhere;
}
.panel {
  margin-top: 18px;
  padding: 20px 22px 18px;
  background: var(--surface);
  border: 1px solid var(--border);
  border-radius: var(--radius-large);
  box-shadow: var(--shadow);
}
.panel h2 { margin: 0; font-size: 18px; line-height: 1.35; }
.panel .panel-description { margin: 6px 0 0; color: var(--text-muted); font-size: 12.5px; }
.panel-header {
  display: flex;
  flex-wrap: wrap;
  align-items: flex-start;
  justify-content: space-between;
  gap: 16px;
  margin-bottom: 12px;
}
.legend {
  display: flex;
  flex-wrap: wrap;
  gap: 8px 16px;
  margin: 10px 0 6px;
  padding: 0;
  list-style: none;
  color: var(--text-secondary);
  font-size: 12.5px;
}
.legend li { display: inline-flex; align-items: center; gap: 7px; }
.legend .legend-swatch { flex: none; width: 16px; height: 4px; border-radius: 999px; }
.chart-wrap { position: relative; margin-top: 2px; }
.chart-svg { display: block; width: 100%; height: auto; overflow: visible; cursor: crosshair; touch-action: pan-y; }
.chart-svg text { fill: var(--text-muted); font-family: inherit; font-size: 11px; }
.chart-svg .axis-label { fill: var(--text-secondary); font-size: 11.5px; font-weight: 600; }
.chart-svg .tick-label { font-variant-numeric: tabular-nums; }
.chart-svg .tick-date { font-size: 10px; }
.chart-svg .grid-line { stroke: #e6ebf2; stroke-width: 1; }
.chart-svg .grid-line-zero { stroke: #cbd5e1; }
.chart-svg .axis-line { stroke: #94a3b8; stroke-width: 1; }
.chart-svg .crosshair-line { stroke: #64748b; stroke-width: 1; stroke-dasharray: 4 4; pointer-events: none; }
.chart-svg .chart-series circle { transition: r 0.12s ease; }
.chart-tooltip {
  position: fixed;
  z-index: 50;
  max-width: min(380px, calc(100vw - 24px));
  padding: 12px 14px;
  border-radius: 12px;
  background: #0f172a;
  color: #f8fafc;
  box-shadow: 0 18px 40px -12px rgba(15, 23, 42, 0.6);
  font-size: 12px;
  line-height: 1.5;
  pointer-events: none;
}
.chart-tooltip[hidden] { display: none; }
.chart-tooltip .tooltip-head { color: #bfdbfe; font-size: 12.5px; font-weight: 700; }
.chart-tooltip .tooltip-subject { margin: 2px 0 8px; color: #e2e8f0; overflow-wrap: anywhere; }
.chart-tooltip .tooltip-grid {
  display: grid;
  grid-template-columns: repeat(2, minmax(0, 1fr));
  gap: 4px 14px;
}
.chart-tooltip .tooltip-grid div { display: flex; justify-content: space-between; gap: 8px; }
.chart-tooltip .tooltip-grid span { color: #94a3b8; white-space: nowrap; }
.chart-tooltip .tooltip-grid b { font-weight: 600; font-variant-numeric: tabular-nums; }
.chart-tooltip .tooltip-wide { grid-column: 1 / -1; }
.chart-tooltip .tooltip-wide b { overflow-wrap: anywhere; text-align: right; }
.table-scroll {
  margin-top: 12px;
  max-height: 560px;
  overflow: auto;
  border: 1px solid var(--border);
  border-radius: var(--radius-medium);
}
table { width: 100%; border-collapse: collapse; font-size: 12.5px; }
thead th {
  position: sticky;
  top: 0;
  z-index: 1;
  padding: 9px 12px;
  background: var(--surface-strong);
  border-bottom: 1px solid var(--border-strong);
  color: var(--text-secondary);
  font-weight: 700;
  text-align: left;
  white-space: nowrap;
}
tbody td {
  padding: 8px 12px;
  border-bottom: 1px solid #eef2f6;
  color: var(--text-secondary);
  white-space: nowrap;
}
tbody tr:nth-child(even) td { background: var(--surface-soft); }
tbody tr:hover td { background: var(--accent-soft); }
tbody tr:last-child td { border-bottom: none; }
td.num, th.num { text-align: right; font-variant-numeric: tabular-nums; }
td.subject { min-width: 220px; max-width: 420px; color: var(--text-primary); white-space: normal; }
td.path-cell { min-width: 240px; white-space: normal; overflow-wrap: anywhere; }
td.path-cell code { padding: 0; background: transparent; border: none; }
.empty-cell { padding: 18px; color: var(--text-muted); text-align: center; }
.empty-state { padding: 28px; color: var(--text-muted); text-align: center; }
.page-footer { margin-top: 24px; color: var(--text-muted); font-size: 12px; text-align: center; }
.page-footer a { color: var(--accent); text-decoration: none; }
.page-footer a:hover { text-decoration: underline; }
@media (max-width: 720px) {
  .page { padding: 24px 14px 40px; }
  .panel { padding: 16px 14px 14px; }
  .panel-header { margin-bottom: 8px; }
}
"""


# 报告页面的内联脚本：读取内嵌 JSON，在折线图上显示十字线与逐提交指标提示框。
_REPORT_SCRIPT = r"""
(function () {
  "use strict";
  var dataElement = document.getElementById("history-report-data");
  var tooltip = document.getElementById("chart-tooltip");
  if (!dataElement || !tooltip) {
    return;
  }
  var commits = JSON.parse(dataElement.textContent || "[]");
  var integerFormatter = new Intl.NumberFormat("zh-CN", { maximumFractionDigits: 0 });
  var decimalFormatter = new Intl.NumberFormat("zh-CN", {
    minimumFractionDigits: 2,
    maximumFractionDigits: 2
  });
  function escapeHtml(value) {
    return String(value).replace(/[&<>"']/g, function (character) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[character];
    });
  }
  function tooltipMarkup(item) {
    return [
      '<div class="tooltip-head">' + escapeHtml(item.short) + " · " + escapeHtml(item.date) + "</div>",
      '<div class="tooltip-subject">' + escapeHtml(item.subject) + "</div>",
      '<div class="tooltip-grid">',
      '<div><span>总行数</span><b>' + integerFormatter.format(item.totalLines) + "</b></div>",
      '<div><span>文件数</span><b>' + integerFormatter.format(item.totalFiles) + "</b></div>",
      '<div><span>平均行数</span><b>' + decimalFormatter.format(item.mean) + "</b></div>",
      '<div><span>中位数</span><b>' + decimalFormatter.format(item.median) + "</b></div>",
      '<div><span>p90</span><b>' + decimalFormatter.format(item.p90) + "</b></div>",
      '<div><span>单文件最大</span><b>' + integerFormatter.format(item.max) + "</b></div>",
      '<div><span>超过 500</span><b>' + integerFormatter.format(item.over500) + "</b></div>",
      '<div><span>超过 1000</span><b>' + integerFormatter.format(item.over1000) + "</b></div>",
      '<div><span>超过 2000</span><b>' + integerFormatter.format(item.over2000) + "</b></div>",
      '<div><span>超过 5000</span><b>' + integerFormatter.format(item.over5000) + "</b></div>",
      '<div class="tooltip-wide"><span>最大文件</span><b>' + escapeHtml(item.maxFile || "—") + "</b></div>",
      "</div>"
    ].join("");
  }
  function placeTooltip(event) {
    var offset = 16;
    var left = event.clientX + offset;
    var top = event.clientY + offset;
    var box = tooltip.getBoundingClientRect();
    if (left + box.width > window.innerWidth - 8) {
      left = event.clientX - box.width - offset;
    }
    if (top + box.height > window.innerHeight - 8) {
      top = event.clientY - box.height - offset;
    }
    tooltip.style.left = Math.max(8, left) + "px";
    tooltip.style.top = Math.max(8, top) + "px";
  }
  Array.prototype.forEach.call(document.querySelectorAll("svg.chart-svg"), function (svg) {
    var plotLeft = parseFloat(svg.getAttribute("data-plot-left") || "72");
    var plotWidth = parseFloat(svg.getAttribute("data-plot-width") || "0");
    var commitCount = parseInt(svg.getAttribute("data-commit-count") || "0", 10);
    var crosshair = svg.querySelector(".crosshair-line");
    function indexForClientX(clientX) {
      var rect = svg.getBoundingClientRect();
      var viewWidth = svg.viewBox.baseVal.width || 960;
      var viewX = ((clientX - rect.left) / rect.width) * viewWidth;
      var clamped = Math.min(Math.max(viewX, plotLeft), plotLeft + plotWidth);
      var ratio = plotWidth > 0 ? (clamped - plotLeft) / plotWidth : 0;
      if (commitCount <= 1) {
        return 0;
      }
      return Math.round(ratio * (commitCount - 1));
    }
    svg.addEventListener("mousemove", function (event) {
      if (!commitCount || !commits.length) {
        return;
      }
      var index = indexForClientX(event.clientX);
      var item = commits[index];
      if (!item) {
        return;
      }
      if (crosshair) {
        var offsetX = commitCount > 1 ? (index / (commitCount - 1)) * plotWidth : plotWidth / 2;
        var x = plotLeft + offsetX;
        crosshair.setAttribute("x1", x.toFixed(2));
        crosshair.setAttribute("x2", x.toFixed(2));
        crosshair.setAttribute("visibility", "visible");
      }
      tooltip.innerHTML = tooltipMarkup(item);
      tooltip.hidden = false;
      placeTooltip(event);
    });
    svg.addEventListener("mouseleave", function () {
      if (crosshair) {
        crosshair.setAttribute("visibility", "hidden");
      }
      tooltip.hidden = true;
    });
  });
})();
"""
