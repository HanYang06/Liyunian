"""rust-analyzer SCIP 索引的生成、缓存与读取。

rust-analyzer 是 Rust 官方的语义分析引擎，`scip` 子命令把整个 workspace 的
定义、引用与符号信息导出成 SCIP 索引（`index.scip`）。本模块只负责调用它、
判断索引是否比源码旧、读取 protobuf，不解析 Rust 源码本身。生成的 SCIP 索引
比逐文件重新分析慢，所以默认按源码和 Cargo.toml 的修改时间缓存。
"""

from __future__ import annotations

import subprocess
from pathlib import Path

from . import scip_pb2

DEFAULT_RUST_ANALYZER = "rust-analyzer"
DEFAULT_INDEX_TIMEOUT_SECONDS = 900
SCIP_INDEX_FILE_NAME = "index.scip"


class ScipIndexError(RuntimeError):
    """rust-analyzer 不可用、执行失败、超时或索引文件无法读取时抛出。"""


def scip_index_path(output_dir: Path) -> Path:
    """SCIP 索引固定放在输出目录的 graph/ 下，供图谱与死代码两个阶段复用。"""
    return output_dir / "graph" / SCIP_INDEX_FILE_NAME


def _tracked_source_files(repo_root: Path) -> list[Path]:
    """列出会影响 Rust 语义索引的受跟踪文件：.rs、Cargo.toml 与 Rust 工具链配置。"""
    completed = subprocess.run(
        ["git", "ls-files", "-z"],
        cwd=repo_root,
        capture_output=True,
        check=False,
    )
    if completed.returncode != 0:
        raise ScipIndexError(
            "git ls-files 失败：" + completed.stderr.decode("utf-8", "replace").strip()
        )
    paths: list[Path] = []
    for raw in completed.stdout.split(b"\0"):
        if not raw:
            continue
        relative = raw.decode("utf-8", "replace")
        name = relative.rsplit("/", 1)[-1]
        if (
            relative.endswith(".rs")
            or name == "Cargo.toml"
            or relative == "rust-toolchain.toml"
            or relative.startswith(".cargo/")
        ):
            paths.append(repo_root / relative)
    return paths


def newest_source_mtime(repo_root: Path) -> float:
    """返回受跟踪的 Rust 源码与清单文件里最新的修改时间；没有文件时返回 0。"""
    newest = 0.0
    for path in _tracked_source_files(repo_root):
        try:
            newest = max(newest, path.stat().st_mtime)
        except OSError:
            # git 里有但工作树里删掉的文件不影响索引新旧判断。
            continue
    return newest


def is_scip_index_fresh(index_path: Path, repo_root: Path) -> bool:
    """索引存在、非空且不早于任何受跟踪的 .rs/.toml 文件时算新鲜。"""
    if not index_path.is_file() or index_path.stat().st_size == 0:
        return False
    return index_path.stat().st_mtime >= newest_source_mtime(repo_root)


def generate_scip_index(
    repo_root: Path,
    index_path: Path,
    *,
    rust_analyzer: str = DEFAULT_RUST_ANALYZER,
    timeout_seconds: int = DEFAULT_INDEX_TIMEOUT_SECONDS,
    rebuild: bool = False,
) -> Path:
    """确保 index.scip 存在且不比源码旧，返回索引路径。

    只有 rebuild=True 或索引缺失/过期时才真正调用 rust-analyzer。
    """
    if not rebuild and is_scip_index_fresh(index_path, repo_root):
        return index_path
    index_path.parent.mkdir(parents=True, exist_ok=True)
    command = [rust_analyzer, "scip", "--output", str(index_path), str(repo_root)]
    try:
        completed = subprocess.run(
            command,
            cwd=repo_root,
            capture_output=True,
            text=True,
            encoding="utf-8",
            errors="replace",
            timeout=timeout_seconds,
        )
    except FileNotFoundError as error:
        raise ScipIndexError(
            f"找不到 {rust_analyzer}，请安装 rust-analyzer 或用 --rust-analyzer 指定路径"
        ) from error
    except subprocess.TimeoutExpired as error:
        raise ScipIndexError(
            f"rust-analyzer scip 超过 {timeout_seconds} 秒仍未完成；可用 --rebuild-index 重试"
        ) from error
    if completed.returncode != 0:
        detail = (completed.stderr or completed.stdout or "").strip()[-1500:]
        raise ScipIndexError(f"rust-analyzer scip 失败（exit {completed.returncode}）：{detail}")
    if not index_path.is_file() or index_path.stat().st_size == 0:
        raise ScipIndexError(f"rust-analyzer scip 没有产出索引文件：{index_path}")
    return index_path


def load_scip_index(index_path: Path) -> scip_pb2.Index:
    """读取并解析 index.scip；格式错误时抛出带路径的 ScipIndexError。"""
    index = scip_pb2.Index()
    try:
        index.ParseFromString(index_path.read_bytes())
    except OSError as error:
        raise ScipIndexError(f"无法读取 SCIP 索引 {index_path}：{error}") from error
    except Exception as error:  # protobuf 的解析错误类型随版本变化，统一包装
        raise ScipIndexError(f"无法解析 SCIP 索引 {index_path}：{error}") from error
    return index
