"""MkDocs 构建 Hook：把指向 docs/ 之外的相对链接改成 GitHub 上的地址。"""

from __future__ import annotations

import re
from pathlib import Path
from urllib.parse import quote, urlparse

from tools.sort_note import mask_code_regions

# 行内链接与图片；第 1 组是图片标记 !，第 2 组是括号里的目标部分。
INLINE_LINK_PATTERN = re.compile(r"(!?)\[[^\]\r\n]*\]\(([^)\r\n]+)\)")
REFERENCE_DEFINITION_PATTERN = re.compile(
    r"^([ \t]{0,3}\[[^\]\r\n]+\]:[ \t]*)(?:<([^>\r\n]+)>|([^\s\r\n]+))",
    re.MULTILINE,
)
EXTERNAL_LINK_PATTERN = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*:")
IMAGE_SUFFIXES = {".png", ".jpg", ".jpeg", ".gif", ".svg", ".webp", ".bmp", ".ico"}


def split_repo_url(repo_url: str) -> tuple[str, str, str] | None:
    """从 https://github.com/owner/repo 解析 owner、repo 与站点根地址。"""
    parsed = urlparse(repo_url.rstrip("/"))
    segments = [segment for segment in parsed.path.split("/") if segment]
    if len(segments) < 2 or not parsed.netloc:
        return None
    owner = segments[0]
    repository = segments[1].removesuffix(".git")
    base_url = f"{parsed.scheme or 'https'}://{parsed.netloc}/{owner}/{repository}"
    return owner, repository, base_url


def build_repository_url(
    link_path: str,
    *,
    source_path: Path,
    docs_root: Path,
    repo_url: str,
    branch: str,
    is_image: bool,
) -> str | None:
    """把相对 docs 根目录之外的本地路径转成 GitHub 链接；不需要改写时返回 None。"""
    if not link_path or link_path.startswith(("/", "#", "\\")):
        return None
    if link_path.startswith("//") or EXTERNAL_LINK_PATTERN.match(link_path) is not None:
        return None
    path_part, fragment_separator, fragment = link_path.partition("#")
    if not path_part:
        return None
    repository_root = docs_root.parent
    target_path = Path(os_path_join(source_path.parent, path_part))
    if not target_path.exists():
        return None
    try:
        target_path.resolve().relative_to(docs_root.resolve())
    except ValueError:
        pass
    else:
        # 留在 docs/ 内的链接由 MkDocs 自己处理。
        return None
    try:
        relative_path = target_path.resolve().relative_to(repository_root.resolve())
    except ValueError:
        return None
    parsed_repo = split_repo_url(repo_url)
    if parsed_repo is None:
        return None
    owner, repository, base_url = parsed_repo
    quoted_path = quote(relative_path.as_posix(), safe="/")
    if target_path.is_dir():
        url = f"{base_url}/tree/{branch}/{quoted_path}"
    elif is_image or target_path.suffix.lower() in IMAGE_SUFFIXES:
        url = (
            f"https://raw.githubusercontent.com/{owner}/{repository}/{branch}/{quoted_path}"
        )
    else:
        url = f"{base_url}/blob/{branch}/{quoted_path}"
    if fragment_separator:
        url += fragment_separator + fragment
    return url


def os_path_join(directory: Path, path_part: str) -> str:
    """拼出目标路径字符串（不要求目标存在）。"""
    return str(Path(directory, *path_part.split("/")))


def rewrite_destination(
    raw_destination: str,
    *,
    source_path: Path,
    docs_root: Path,
    repo_url: str,
    branch: str,
    is_image: bool,
) -> str | None:
    """改写一个链接括号里的目标文本，保留空白、尖括号与标题。"""
    stripped_left = raw_destination.lstrip()
    if not stripped_left:
        return None
    leading = raw_destination[: len(raw_destination) - len(stripped_left)]
    stripped_right = raw_destination.rstrip()
    trailing = raw_destination[len(stripped_right) :]
    core = stripped_right.lstrip()
    if core.startswith("<") and ">" in core:
        close_index = core.index(">")
        link_path = core[1:close_index]
        tail = core[close_index + 1 :]
        new_url = build_repository_url(
            link_path,
            source_path=source_path,
            docs_root=docs_root,
            repo_url=repo_url,
            branch=branch,
            is_image=is_image,
        )
        if new_url is None:
            return None
        return f"{leading}<{new_url}>{tail}{trailing}"
    path_match = re.match(r"\S+", core)
    if path_match is None:
        return None
    link_path = path_match.group(0)
    tail = core[len(link_path) :]
    new_url = build_repository_url(
        link_path,
        source_path=source_path,
        docs_root=docs_root,
        repo_url=repo_url,
        branch=branch,
        is_image=is_image,
    )
    if new_url is None:
        return None
    return f"{leading}{new_url}{tail}{trailing}"


def rewrite_repository_links(
    markdown: str,
    *,
    source_path: Path,
    docs_root: Path,
    repo_url: str,
    branch: str = "main",
) -> str:
    """改写页面 Markdown 中跳出 docs/ 的相对链接。"""
    if not repo_url:
        return markdown
    docs_root = docs_root.resolve()
    source_path = Path(source_path).resolve()
    masked_text = mask_code_regions(markdown)
    edits: list[tuple[int, int, str]] = []
    for match in INLINE_LINK_PATTERN.finditer(masked_text):
        start, end = match.span(2)
        raw_destination = markdown[start:end]
        new_destination = rewrite_destination(
            raw_destination,
            source_path=source_path,
            docs_root=docs_root,
            repo_url=repo_url,
            branch=branch,
            is_image=match.group(1) == "!",
        )
        if new_destination is not None:
            edits.append((start, end, new_destination))
    for match in REFERENCE_DEFINITION_PATTERN.finditer(masked_text):
        group_number = 2 if match.group(2) is not None else 3
        start, end = match.span(group_number)
        raw_destination = markdown[start:end]
        new_destination = rewrite_destination(
            raw_destination,
            source_path=source_path,
            docs_root=docs_root,
            repo_url=repo_url,
            branch=branch,
            is_image=False,
        )
        if new_destination is not None:
            edits.append((start, end, new_destination))
    for start, end, replacement in sorted(edits, key=lambda edit: edit[0], reverse=True):
        markdown = markdown[:start] + replacement + markdown[end:]
    return markdown


def on_page_markdown(markdown, *, page, config, files=None, **kwargs):
    """MkDocs 页面级 Hook：在转换 Markdown 前改写外部相对链接。"""
    docs_dir = Path(config["docs_dir"])
    config_file = getattr(config, "config_file_path", None)
    if not docs_dir.is_absolute():
        base = Path(config_file).resolve().parent if config_file else Path.cwd()
        docs_dir = (base / docs_dir).resolve()
    extra = config.get("extra") or {}
    branch = str(extra.get("repo_branch", "main"))
    return rewrite_repository_links(
        markdown,
        source_path=Path(page.file.abs_src_path),
        docs_root=docs_dir,
        repo_url=str(config.get("repo_url") or ""),
        branch=branch,
    )
