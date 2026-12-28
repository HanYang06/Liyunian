"""按文件名开头的时间戳整理笔记目录：按日期建子目录、移入笔记并修正相对链接。"""

from __future__ import annotations

import argparse
import os
import re
import sys
from collections import defaultdict
from collections.abc import Iterable, Iterator
from dataclasses import dataclass
from datetime import date
from pathlib import Path

from rich.console import Console
from rich.markup import escape

# 笔记文件名以 YYYY-MM-DD 开头，日期后面只能是 -、. 或文件名结束；
# 这样 2026-12-281-xxx.md 这类多出一位数字的文件名不会被误判。
LEADING_DATE_PATTERN = re.compile(
    r"^(?P<year>\d{4})-(?P<month>\d{2})-(?P<day>\d{2})(?:-|\.|$)"
)

# 行内 Markdown 链接（含图片）的 (...) 部分；引用式链接的地址在定义行里。
INLINE_LINK_PATTERN = re.compile(r"\]\(([^)\r\n]+)\)")
REFERENCE_DEFINITION_PATTERN = re.compile(
    r"^([ \t]{0,3}\[[^\]\r\n]+\]:[ \t]*)(?:<([^>\r\n]+)>|([^\s\r\n]+))",
    re.MULTILINE,
)
FENCE_OPEN_PATTERN = re.compile(r"^[ \t]{0,3}(`{3,}|~{3,})")
EXTERNAL_LINK_PATTERN = re.compile(r"^[A-Za-z][A-Za-z0-9+.-]*:")
EXCLUDED_DIRECTORY_NAMES = {".git", "target", ".venv", "node_modules", "__pycache__"}
# 除了 Markdown，只改 Rust、PowerShell 与主题 CSS 注释里直接写出的仓库相对路径；不碰其他文本。
PATH_MENTION_FILE_SUFFIXES = {".rs", ".ps1", ".css"}

# 默认以本仓库为准，不依赖当前工作目录。
DEFAULT_REPOSITORY_ROOT = Path(__file__).resolve().parents[2]


@dataclass
class FileRewrite:
    """一次链接或路径改写的写回计划。"""

    old_path: Path
    new_path: Path
    new_text: str
    link_count: int
    path_mention_count: int


def parse_leading_date(file_name: str) -> date | None:
    """取文件名开头的时间戳；没有时间戳或日期不合法时返回 None。"""
    match = LEADING_DATE_PATTERN.match(file_name)
    if match is None:
        return None
    try:
        return date(
            int(match.group("year")),
            int(match.group("month")),
            int(match.group("day")),
        )
    except ValueError:
        # 正则只能保证是八个数字加连字符，2026-02-30 这种不存在的日期要靠 date 校验。
        return None


def group_note_paths_by_date(note_paths: Iterable[Path]) -> dict[date, list[Path]]:
    """把带时间戳的笔记按日期分组；日期升序，同一天内按文件名升序。"""
    groups: dict[date, list[Path]] = defaultdict(list)
    for path in note_paths:
        if not path.is_file():
            continue
        day = parse_leading_date(path.name)
        if day is None:
            continue
        groups[day].append(path)
    return {
        day: sorted(groups[day], key=lambda path: path.name)
        for day in sorted(groups)
    }


def absolute_path_key(path: Path) -> str:
    """返回用于比较和查表的绝对路径键；Windows 下大小写不敏感。"""
    return os.path.normcase(os.path.abspath(str(path)))


def mask_inline_code(line: str) -> str:
    """把一行里成对反引号包住的行内代码替换成空格，长度不变。"""
    characters = list(line)
    index = 0
    while index < len(line):
        if line[index] != "`":
            index += 1
            continue
        run_length = 1
        while index + run_length < len(line) and line[index + run_length] == "`":
            run_length += 1
        search_index = index + run_length
        close_start = -1
        while search_index < len(line):
            if line[search_index] == "`":
                closing_length = 1
                while (
                    search_index + closing_length < len(line)
                    and line[search_index + closing_length] == "`"
                ):
                    closing_length += 1
                if closing_length == run_length:
                    close_start = search_index
                    break
                search_index += closing_length
            else:
                search_index += 1
        if close_start < 0:
            index += run_length
            continue
        for position in range(index, close_start + run_length):
            characters[position] = " "
        index = close_start + run_length
    return "".join(characters)


def mask_code_regions(text: str) -> str:
    """把围栏代码块和行内代码替换成空格并保持长度不变，供跳过其中的“链接”。"""
    masked_lines: list[str] = []
    fence_character = ""
    fence_length = 0
    for line in text.splitlines(keepends=True):
        content = line.rstrip("\r\n")
        line_ending = line[len(content) :]
        match = FENCE_OPEN_PATTERN.match(content)
        in_code = fence_length > 0
        if fence_length > 0:
            if match is not None:
                sequence = match.group(1)
                rest = content[match.end() :]
                if (
                    sequence[0] == fence_character
                    and len(sequence) >= fence_length
                    and not rest.strip()
                ):
                    fence_length = 0
        elif match is not None:
            fence_character = match.group(1)[0]
            fence_length = len(match.group(1))
            in_code = True
        if in_code:
            masked_content = " " * len(content)
        else:
            masked_content = mask_inline_code(content)
        masked_lines.append(masked_content + line_ending)
    return "".join(masked_lines)


def recompute_relative_link(
    link_path: str,
    *,
    old_file: Path,
    new_file: Path,
    moved_targets: dict[str, Path],
) -> str | None:
    """按目标与链接文件的新位置重算相对链接；不需要改写时返回 None。"""
    if not link_path or link_path.startswith(("/", "#", "\\")):
        return None
    if link_path.startswith("//") or EXTERNAL_LINK_PATTERN.match(link_path) is not None:
        return None
    path_part, fragment_separator, fragment = link_path.partition("#")
    if not path_part:
        return None
    old_file_directory = os.path.dirname(os.path.abspath(str(old_file)))
    target_path = Path(os.path.normpath(os.path.join(old_file_directory, path_part)))
    if not target_path.exists():
        # 原本就断掉的链接不去猜它想指向哪里。
        return None
    target_key = absolute_path_key(target_path)
    if (
        absolute_path_key(old_file) == absolute_path_key(new_file)
        and target_key not in moved_targets
    ):
        return None
    new_target = moved_targets.get(target_key, target_path)
    new_file_directory = os.path.dirname(os.path.abspath(str(new_file)))
    new_relative = Path(os.path.relpath(new_target, new_file_directory)).as_posix()
    if path_part.startswith("./") and not new_relative.startswith("."):
        new_relative = "./" + new_relative
    if path_part.endswith("/") and not new_relative.endswith("/"):
        new_relative += "/"
    new_link = new_relative
    if fragment_separator:
        new_link += fragment_separator + fragment
    if new_link == link_path:
        return None
    return new_link


def rewrite_inline_destination(
    raw_destination: str,
    *,
    old_file: Path,
    new_file: Path,
    moved_targets: dict[str, Path],
) -> tuple[str, bool]:
    """改写一个行内链接的括号内容，保留首尾空白、尖括号和标题。"""
    stripped_left = raw_destination.lstrip()
    if not stripped_left:
        return raw_destination, False
    leading = raw_destination[: len(raw_destination) - len(stripped_left)]
    stripped_right = raw_destination.rstrip()
    trailing = raw_destination[len(stripped_right) :]
    core = stripped_right.lstrip()
    if core.startswith("<") and ">" in core:
        close_index = core.index(">")
        link_path = core[1:close_index]
        new_link_path = recompute_relative_link(
            link_path, old_file=old_file, new_file=new_file, moved_targets=moved_targets
        )
        if new_link_path is None:
            return raw_destination, False
        new_core = "<" + new_link_path + ">" + core[close_index + 1 :]
    else:
        path_match = re.match(r"\S+", core)
        if path_match is None:
            return raw_destination, False
        link_path = path_match.group(0)
        new_link_path = recompute_relative_link(
            link_path, old_file=old_file, new_file=new_file, moved_targets=moved_targets
        )
        if new_link_path is None:
            return raw_destination, False
        new_core = new_link_path + core[len(link_path) :]
    return leading + new_core + trailing, True


def rewrite_markdown_links(
    text: str,
    *,
    old_file: Path,
    new_file: Path,
    moved_targets: dict[str, Path],
) -> tuple[str, int]:
    """改写 Markdown 文本里的相对链接；返回新文本与改写的链接数。"""
    masked_text = mask_code_regions(text)
    edits: list[tuple[int, int, str]] = []
    link_count = 0
    for match in INLINE_LINK_PATTERN.finditer(masked_text):
        raw_destination = text[match.start(1) : match.end(1)]
        new_destination, changed = rewrite_inline_destination(
            raw_destination,
            old_file=old_file,
            new_file=new_file,
            moved_targets=moved_targets,
        )
        if changed:
            edits.append((match.start(1), match.end(1), new_destination))
            link_count += 1
    for match in REFERENCE_DEFINITION_PATTERN.finditer(masked_text):
        group_number = 2 if match.group(2) is not None else 3
        start, end = match.span(group_number)
        old_link_path = text[start:end]
        new_link_path = recompute_relative_link(
            old_link_path, old_file=old_file, new_file=new_file, moved_targets=moved_targets
        )
        if new_link_path is not None:
            edits.append((start, end, new_link_path))
            link_count += 1
    for start, end, replacement in sorted(edits, key=lambda edit: edit[0], reverse=True):
        text = text[:start] + replacement + text[end:]
    return text, link_count


class RepositoryPathMentions:
    """把文本里直接写出的仓库相对路径改到移动后的位置。"""

    def __init__(self, replacements: dict[str, str]) -> None:
        normalized: dict[str, str] = {}
        for old_relative, new_relative in replacements.items():
            normalized[old_relative.replace("\\", "/")] = new_relative.replace("\\", "/")
        self._replacements = normalized
        if normalized:
            alternatives = "|".join(
                re.escape(old_relative).replace(r"/", r"[\\\\/]")
                for old_relative in sorted(normalized, key=len, reverse=True)
            )
            self._pattern: re.Pattern[str] | None = re.compile(
                r"(?<![A-Za-z0-9_.-])(?:" + alternatives + r")(?![A-Za-z0-9_.-])"
            )
        else:
            self._pattern = None

    def rewrite(self, text: str) -> tuple[str, int]:
        """替换所有命中的仓库相对路径；返回新文本与替换次数。"""
        if self._pattern is None:
            return text, 0
        count = 0

        def replace(match: re.Match[str]) -> str:
            nonlocal count
            matched_text = match.group(0)
            new_relative = self._replacements.get(matched_text.replace("\\", "/"))
            if new_relative is None:
                return matched_text
            count += 1
            if "\\" in matched_text:
                return new_relative.replace("/", "\\")
            return new_relative

        return self._pattern.sub(replace, text), count


def iter_repository_files(repository_root: Path, suffixes: set[str]) -> Iterator[Path]:
    """遍历仓库内指定后缀的文件，跳过构建输出、虚拟环境与旧工作树。"""
    for current_directory, directory_names, file_names in os.walk(repository_root):
        current_path = Path(current_directory)
        relative_current = current_path.relative_to(repository_root)
        directory_names[:] = sorted(
            name
            for name in directory_names
            if name not in EXCLUDED_DIRECTORY_NAMES
            and not (relative_current == Path(".agents") and name == "worktrees")
        )
        for file_name in sorted(file_names):
            if Path(file_name).suffix in suffixes:
                yield current_path / file_name


def read_text_file(path: Path) -> str | None:
    """按原样读取文本（保留换行符）；读不了时返回 None。"""
    try:
        with path.open("r", encoding="utf-8", newline="") as stream:
            return stream.read()
    except (OSError, UnicodeDecodeError):
        return None


def write_text_file(path: Path, text: str) -> None:
    """按原样写回文本，不做平台换行符转换。"""
    with path.open("w", encoding="utf-8", newline="") as stream:
        stream.write(text)


def plan_link_rewrites(
    repository_root: Path,
    moves: list[tuple[Path, Path]],
) -> list[FileRewrite]:
    """计算移动后所有需要改写的 Markdown 链接与文本路径，不写盘。"""
    moved_targets = {
        absolute_path_key(source): destination for source, destination in moves
    }
    moved_files = {absolute_path_key(source): destination for source, destination in moves}
    replacements: dict[str, str] = {}
    for source, destination in moves:
        try:
            old_relative = source.relative_to(repository_root).as_posix()
            new_relative = destination.relative_to(repository_root).as_posix()
        except ValueError:
            continue
        replacements[old_relative] = new_relative
    path_mentions = RepositoryPathMentions(replacements)

    rewrites: list[FileRewrite] = []
    for markdown_file in iter_repository_files(repository_root, {".md"}):
        old_path = Path(os.path.abspath(str(markdown_file)))
        new_path = moved_files.get(absolute_path_key(old_path), old_path)
        old_text = read_text_file(old_path)
        if old_text is None:
            continue
        new_text, link_count = rewrite_markdown_links(
            old_text, old_file=old_path, new_file=new_path, moved_targets=moved_targets
        )
        new_text, mention_count = path_mentions.rewrite(new_text)
        if new_text != old_text:
            rewrites.append(
                FileRewrite(old_path, new_path, new_text, link_count, mention_count)
            )

    for text_file in iter_repository_files(repository_root, PATH_MENTION_FILE_SUFFIXES):
        path = Path(os.path.abspath(str(text_file)))
        old_text = read_text_file(path)
        if old_text is None:
            continue
        new_text, mention_count = path_mentions.rewrite(old_text)
        if new_text != old_text:
            rewrites.append(FileRewrite(path, path, new_text, 0, mention_count))
    return rewrites


def organize_notes(
    directory: Path,
    *,
    dry_run: bool,
    repository_root: Path,
    console: Console,
    error_console: Console,
) -> int:
    """扫描目录顶层文件，按文件名开头的日期建子目录并移入，同时修正相对链接。"""
    if not directory.is_dir():
        error_console.print(f"[bold red]目录不存在：{escape(str(directory))}[/bold red]")
        return 1
    if not repository_root.is_dir():
        error_console.print(
            f"[bold red]仓库根目录不存在：{escape(str(repository_root))}[/bold red]"
        )
        return 1

    top_level_paths = sorted(
        (path for path in directory.iterdir() if path.is_file()),
        key=lambda path: path.name,
    )
    groups = group_note_paths_by_date(top_level_paths)
    unmatched_names = [
        path.name for path in top_level_paths if parse_leading_date(path.name) is None
    ]

    moves: list[tuple[Path, Path]] = []
    planned_directory_count = 0
    for day in sorted(groups):
        day_text = day.isoformat()
        target_directory = directory / day_text
        if target_directory.exists() and not target_directory.is_dir():
            error_console.print(
                f"[red]跳过 {day_text}：{escape(day_text)} 已存在但不是目录。[/red]"
            )
            continue

        movable_files: list[Path] = []
        for note_path in groups[day]:
            destination = target_directory / note_path.name
            # 不覆盖已有文件：目标存在时留在原处，交给使用者自己处理。
            if destination.exists():
                error_console.print(
                    f"[yellow]跳过已存在的目标：{day_text}/{escape(note_path.name)}[/yellow]"
                )
                continue
            movable_files.append(note_path)
        if not movable_files:
            continue

        if not target_directory.exists():
            planned_directory_count += 1
        if dry_run:
            console.print(
                f"[bold cyan]{day_text}[/bold cyan] [dim]（{len(movable_files)} 篇 → 将移入 {day_text}/）[/dim]"
            )
        else:
            console.print(
                f"[bold cyan]{day_text}[/bold cyan] [dim]（{len(movable_files)} 篇 → {day_text}/）[/dim]"
            )
        file_style = "yellow" if dry_run else "green"
        for note_path in movable_files:
            console.print(f"  [{file_style}]{escape(note_path.name)}[/{file_style}]")
            moves.append((note_path, target_directory / note_path.name))

    rewrites = plan_link_rewrites(repository_root, moves) if moves else []
    link_change_count = sum(rewrite.link_count for rewrite in rewrites)
    mention_change_count = sum(rewrite.path_mention_count for rewrite in rewrites)

    if dry_run:
        if moves:
            console.print(
                f"[bold yellow]试运行：将移动 {len(moves)} 篇，将创建 {planned_directory_count} 个目录；"
                f"将更新 {link_change_count} 处链接、{mention_change_count} 处路径引用，涉及 {len(rewrites)} 个文件。[/bold yellow]"
            )
        else:
            console.print("[dim]没有可按时间戳整理的笔记。[/dim]")
        if unmatched_names:
            error_console.print(
                "[yellow]跳过没有时间戳开头的文件："
                + escape("，".join(unmatched_names))
                + "[/yellow]"
            )
        return 0

    created_directories: set[Path] = set()
    for source, destination in moves:
        if not destination.parent.exists():
            destination.parent.mkdir()
            created_directories.add(destination.parent)
        source.rename(destination)
    for rewrite in rewrites:
        write_text_file(rewrite.new_path, rewrite.new_text)

    if moves:
        console.print(
            f"[bold green]已移动 {len(moves)} 篇，创建 {len(created_directories)} 个目录。[/bold green]"
        )
    else:
        console.print("[dim]没有可按时间戳整理的笔记。[/dim]")
    if link_change_count or mention_change_count:
        console.print(
            f"[green]已更新 {link_change_count} 处链接、{mention_change_count} 处路径引用，涉及 {len(rewrites)} 个文件。[/green]"
        )
    if unmatched_names:
        error_console.print(
            "[yellow]跳过没有时间戳开头的文件："
            + escape("，".join(unmatched_names))
            + "[/yellow]"
        )
    return 0


def main(argv: list[str] | None = None) -> int:
    """命令行入口：解析参数后整理目录。"""
    # Windows 下 stdout 被重定向时 Python 默认用 GBK 编码，PowerShell 管道会解成乱码；
    # 统一按 UTF-8 输出中文，交互式控制台本身仍走 Windows 控制台 Unicode 接口。
    for stream in (sys.stdout, sys.stderr):
        if hasattr(stream, "reconfigure"):
            stream.reconfigure(encoding="utf-8")

    parser = argparse.ArgumentParser(
        prog="sort-note",
        description="扫描笔记目录，按文件名开头的时间戳建子目录并移入，同时修正相对链接。",
    )
    parser.add_argument(
        "directory",
        nargs="?",
        type=Path,
        default=None,
        help="要整理的笔记目录（默认：仓库根目录下的 docs/notes）",
    )
    parser.add_argument(
        "--repository-root",
        type=Path,
        default=DEFAULT_REPOSITORY_ROOT,
        help="仓库根目录，用来查找并改写相对链接（默认：当前仓库）",
    )
    parser.add_argument(
        "-n",
        "--dry-run",
        action="store_true",
        help="只显示将要移动的文件与链接改动，不创建目录、不移动、不修改文件",
    )
    args = parser.parse_args(argv)
    directory = (
        args.directory
        if args.directory is not None
        else args.repository_root / "docs" / "notes"
    )
    return organize_notes(
        directory,
        dry_run=args.dry_run,
        repository_root=args.repository_root,
        console=Console(highlight=False),
        error_console=Console(stderr=True, highlight=False),
    )


if __name__ == "__main__":
    raise SystemExit(main())
