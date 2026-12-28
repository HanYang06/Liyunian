"""sort_note 的时间戳解析、分组、移动与链接改写测试。"""

from __future__ import annotations

import io
import tempfile
import unittest
from contextlib import redirect_stderr, redirect_stdout
from datetime import date
from pathlib import Path

from rich.console import Console

from tools.sort_note import (
    group_note_paths_by_date,
    main,
    organize_notes,
    parse_leading_date,
)


def write_text(path: Path, text: str) -> None:
    """以 UTF-8 和原样换行写文件，父目录不存在时创建。"""
    path.parent.mkdir(parents=True, exist_ok=True)
    with path.open("w", encoding="utf-8", newline="") as stream:
        stream.write(text)


def read_text(path: Path) -> str:
    """按原样读取文本（保留换行符）。"""
    with path.open("r", encoding="utf-8", newline="") as stream:
        return stream.read()


def make_capture_consoles() -> tuple[Console, Console, io.StringIO, io.StringIO]:
    """创建把输出写进 StringIO 的 Rich 控制台，便于检查纯文本输出。"""
    stdout = io.StringIO()
    stderr = io.StringIO()
    console = Console(
        file=stdout, force_terminal=False, color_system=None, highlight=False, width=300
    )
    error_console = Console(
        file=stderr, force_terminal=False, color_system=None, highlight=False, width=300
    )
    return console, error_console, stdout, stderr


def build_link_fixture(root: Path) -> Path:
    """建一个小仓库：根 README、设计文档、notes 索引、两篇互链的笔记、图片与代码里的路径引用。"""
    notes = root / "docs" / "notes"
    write_text(
        root / "README.md",
        "\n".join(
            [
                "# root",
                "",
                "- [first note](docs/notes/2026-12-26-first.md)",
                "- [second note](docs/notes/2026-12-27-second.md#part)",
                "- [overview](docs/design/overview.md)",
                "- [missing](docs/notes/missing.md)",
                "- [external](https://example.com/x.md)",
                "- path mention in code: `docs/notes/2026-12-26-first.md`",
            ]
        )
        + "\n",
    )
    write_text(
        root / "docs" / "design" / "overview.md",
        "\n".join(
            [
                "# overview",
                "",
                "- [first](../notes/2026-12-26-first.md)",
                "- [second](../notes/2026-12-27-second.md#part)",
                "- [external](https://example.com/y.md)",
                "- example in code: `[first](../notes/2026-12-26-first.md)`",
            ]
        )
        + "\n",
    )
    write_text(
        notes / "README.md",
        "\n".join(
            [
                "# notes",
                "",
                "- [first](2026-12-26-first.md)",
                "- [second](2026-12-27-second.md)",
                "- [first section](./2026-12-26-first.md#section)",
                "- [readme](README.md)",
                "- path before: `docs/notes/2026-12-27-second.md`",
            ]
        )
        + "\n",
    )
    write_text(
        notes / "2026-12-26-first.md",
        "\n".join(
            [
                "# first",
                "",
                "- sibling [second](2026-12-27-second.md)",
                "- sibling fragment [second part](2026-12-27-second.md#part)",
                "- design [overview](../design/overview.md)",
                "- index [notes index](README.md)",
                "- self [first](2026-12-26-first.md)",
                "- external [site](https://example.com/a.md)",
                "- image ![pic](../../assets/pic.png)",
                "- code span `[second](2026-12-27-second.md)` stays",
                "",
                "```md",
                "[second](2026-12-27-second.md)",
                "[overview](../design/overview.md)",
                "```",
                "",
                "[reference link][the-second]",
                "",
                "[the-second]: 2026-12-27-second.md",
            ]
        )
        + "\n",
    )
    write_text(
        notes / "2026-12-27-second.md",
        "\n".join(
            [
                "# second",
                "",
                "- [first](2026-12-26-first.md)",
                "- [index](README.md)",
            ]
        )
        + "\n",
    )
    write_text(root / "assets" / "pic.png", "png")
    write_text(
        root / "src" / "tool.rs",
        "//! 说明见 docs/notes/2026-12-26-first.md。\n"
        + "//! Windows 写法 docs\\notes\\2026-12-27-second.md。\n",
    )
    write_text(root / "scripts" / "tool.ps1", "# 说明见 docs/notes/2026-12-27-second.md\n")
    write_text(root / "themes" / "base.css", "/* docs/notes/2026-12-26-first.md */\n")
    return notes


class ParseLeadingDateTests(unittest.TestCase):
    def test_reads_date_prefix(self) -> None:
        self.assertEqual(
            parse_leading_date("2026-12-28-docs-governance.md"),
            date(2026, 12, 28),
        )

    def test_accepts_date_only_file_name(self) -> None:
        self.assertEqual(parse_leading_date("2026-12-28.md"), date(2026, 12, 28))

    def test_rejects_name_without_date(self) -> None:
        self.assertIsNone(parse_leading_date("README.md"))

    def test_rejects_date_with_extra_digit(self) -> None:
        self.assertIsNone(parse_leading_date("2026-12-281-docs.md"))

    def test_rejects_impossible_calendar_date(self) -> None:
        self.assertIsNone(parse_leading_date("2026-13-40-docs.md"))
        self.assertIsNone(parse_leading_date("2026-02-30-docs.md"))

    def test_rejects_date_in_middle(self) -> None:
        self.assertIsNone(parse_leading_date("docs-2026-12-28.md"))


class GroupNotePathsTests(unittest.TestCase):
    def test_groups_and_orders_by_date_then_name(self) -> None:
        with tempfile.TemporaryDirectory() as temp_directory:
            directory = Path(temp_directory)
            paths = [
                write_text(directory / name, "") or (directory / name)
                for name in [
                    "2026-12-27-b.md",
                    "2026-12-26-b.md",
                    "2026-12-27-a.md",
                    "2026-12-26-a.md",
                    "README.md",
                ]
            ]
            groups = group_note_paths_by_date(paths)
            self.assertEqual(list(groups), [date(2026, 12, 26), date(2026, 12, 27)])
            self.assertEqual(
                [path.name for path in groups[date(2026, 12, 26)]],
                ["2026-12-26-a.md", "2026-12-26-b.md"],
            )
            self.assertEqual(
                [path.name for path in groups[date(2026, 12, 27)]],
                ["2026-12-27-a.md", "2026-12-27-b.md"],
            )

    def test_skips_directories(self) -> None:
        with tempfile.TemporaryDirectory() as temp_directory:
            directory = Path(temp_directory)
            directory.joinpath("2026-12-26-folder.md").mkdir()
            self.assertEqual(group_note_paths_by_date(directory.iterdir()), {})


class OrganizeNotesTests(unittest.TestCase):
    def test_moves_notes_into_date_directories(self) -> None:
        with tempfile.TemporaryDirectory() as temp_directory:
            root = Path(temp_directory)
            notes = root / "docs" / "notes"
            write_text(notes / "2026-12-27-second.md", "second")
            write_text(notes / "2026-12-26-first.md", "first")
            write_text(notes / "2026-12-26-second.md", "second")
            write_text(notes / "README.md", "index")
            console, error_console, stdout, stderr = make_capture_consoles()
            exit_code = organize_notes(
                notes,
                dry_run=False,
                repository_root=root,
                console=console,
                error_console=error_console,
            )
            self.assertEqual(exit_code, 0)
            self.assertEqual(
                sorted(path.name for path in notes.iterdir()),
                ["2026-12-26", "2026-12-27", "README.md"],
            )
            self.assertEqual(
                (notes / "2026-12-26" / "2026-12-26-first.md").read_text(encoding="utf-8"),
                "first",
            )
            self.assertEqual(
                (notes / "2026-12-26" / "2026-12-26-second.md").read_text(
                    encoding="utf-8"
                ),
                "second",
            )
            self.assertEqual(
                (notes / "2026-12-27" / "2026-12-27-second.md").read_text(
                    encoding="utf-8"
                ),
                "second",
            )
            self.assertEqual((notes / "README.md").read_text(encoding="utf-8"), "index")
            self.assertIn("已移动 3 篇，创建 2 个目录", stdout.getvalue())
            self.assertIn("README.md", stderr.getvalue())

    def test_dry_run_reports_plan_without_changing_files(self) -> None:
        with tempfile.TemporaryDirectory() as temp_directory:
            root = Path(temp_directory)
            notes = root / "docs" / "notes"
            write_text(notes / "2026-12-26-first.md", "[second](2026-12-27-second.md)\n")
            write_text(notes / "2026-12-27-second.md", "# second\n")
            write_text(root / "README.md", "[first](docs/notes/2026-12-26-first.md)\n")
            console, error_console, stdout, stderr = make_capture_consoles()
            exit_code = organize_notes(
                notes,
                dry_run=True,
                repository_root=root,
                console=console,
                error_console=error_console,
            )
            self.assertEqual(exit_code, 0)
            self.assertEqual(
                sorted(path.name for path in notes.iterdir()),
                ["2026-12-26-first.md", "2026-12-27-second.md"],
            )
            self.assertEqual(
                read_text(root / "README.md"),
                "[first](docs/notes/2026-12-26-first.md)\n",
            )
            self.assertEqual(
                read_text(notes / "2026-12-26-first.md"),
                "[second](2026-12-27-second.md)\n",
            )
            self.assertIn(
                "试运行：将移动 2 篇，将创建 2 个目录；将更新 2 处链接、0 处路径引用，涉及 2 个文件",
                stdout.getvalue(),
            )
            self.assertEqual(stderr.getvalue(), "")

    def test_moves_notes_and_rewrites_links_and_path_mentions(self) -> None:
        with tempfile.TemporaryDirectory() as temp_directory:
            root = Path(temp_directory)
            notes = build_link_fixture(root)
            console, error_console, stdout, stderr = make_capture_consoles()
            exit_code = organize_notes(
                notes,
                dry_run=False,
                repository_root=root,
                console=console,
                error_console=error_console,
            )
            self.assertEqual(exit_code, 0)
            self.assertEqual(
                sorted(path.name for path in notes.iterdir()),
                ["2026-12-26", "2026-12-27", "README.md"],
            )
            root_readme = read_text(root / "README.md")
            self.assertIn("(docs/notes/2026-12-26/2026-12-26-first.md)", root_readme)
            self.assertIn("(docs/notes/2026-12-27/2026-12-27-second.md#part)", root_readme)
            self.assertIn("(docs/design/overview.md)", root_readme)
            self.assertIn("(docs/notes/missing.md)", root_readme)
            self.assertIn("(https://example.com/x.md)", root_readme)
            self.assertIn("`docs/notes/2026-12-26/2026-12-26-first.md`", root_readme)

            overview = read_text(root / "docs" / "design" / "overview.md")
            self.assertIn("(../notes/2026-12-26/2026-12-26-first.md)", overview)
            self.assertIn("(../notes/2026-12-27/2026-12-27-second.md#part)", overview)
            self.assertIn("`[first](../notes/2026-12-26-first.md)`", overview)

            notes_readme = read_text(notes / "README.md")
            self.assertIn("(2026-12-26/2026-12-26-first.md)", notes_readme)
            self.assertIn("(2026-12-27/2026-12-27-second.md)", notes_readme)
            self.assertIn("(./2026-12-26/2026-12-26-first.md#section)", notes_readme)
            self.assertIn("(README.md)", notes_readme)
            self.assertIn("`docs/notes/2026-12-27/2026-12-27-second.md`", notes_readme)

            first = read_text(notes / "2026-12-26" / "2026-12-26-first.md")
            self.assertIn("[second](../2026-12-27/2026-12-27-second.md)", first)
            self.assertIn("[second part](../2026-12-27/2026-12-27-second.md#part)", first)
            self.assertIn("[overview](../../design/overview.md)", first)
            self.assertIn("[notes index](../README.md)", first)
            self.assertIn("[first](2026-12-26-first.md)", first)
            self.assertIn("(https://example.com/a.md)", first)
            self.assertIn("![pic](../../../assets/pic.png)", first)
            self.assertIn("`[second](2026-12-27-second.md)`", first)
            self.assertIn(
                "```md\n[second](2026-12-27-second.md)\n[overview](../design/overview.md)\n```",
                first,
            )
            self.assertIn("[the-second]: ../2026-12-27/2026-12-27-second.md", first)

            second = read_text(notes / "2026-12-27" / "2026-12-27-second.md")
            self.assertIn("[first](../2026-12-26/2026-12-26-first.md)", second)
            self.assertIn("[index](../README.md)", second)

            tool_rs = read_text(root / "src" / "tool.rs")
            self.assertIn("docs/notes/2026-12-26/2026-12-26-first.md", tool_rs)
            self.assertIn("docs\\notes\\2026-12-27\\2026-12-27-second.md", tool_rs)
            self.assertIn(
                "docs/notes/2026-12-27/2026-12-27-second.md",
                read_text(root / "scripts" / "tool.ps1"),
            )
            self.assertIn(
                "/* docs/notes/2026-12-26/2026-12-26-first.md */",
                read_text(root / "themes" / "base.css"),
            )

            self.assertIn("已移动 2 篇，创建 2 个目录", stdout.getvalue())
            self.assertIn("已更新 15 处链接、6 处路径引用，涉及 8 个文件", stdout.getvalue())
            self.assertIn("README.md", stderr.getvalue())

    def test_skips_existing_destination_without_overwriting(self) -> None:
        with tempfile.TemporaryDirectory() as temp_directory:
            root = Path(temp_directory)
            notes = root / "docs" / "notes"
            write_text(notes / "2026-12-26-first.md", "new")
            write_text(notes / "2026-12-26-second.md", "second")
            write_text(notes / "2026-12-26" / "2026-12-26-first.md", "old")
            console, error_console, stdout, stderr = make_capture_consoles()
            exit_code = organize_notes(
                notes,
                dry_run=False,
                repository_root=root,
                console=console,
                error_console=error_console,
            )
            self.assertEqual(exit_code, 0)
            self.assertEqual(read_text(notes / "2026-12-26-first.md"), "new")
            self.assertEqual(
                read_text(notes / "2026-12-26" / "2026-12-26-first.md"), "old"
            )
            self.assertFalse((notes / "2026-12-26-second.md").exists())
            self.assertEqual(
                read_text(notes / "2026-12-26" / "2026-12-26-second.md"), "second"
            )
            self.assertIn("跳过已存在的目标", stderr.getvalue())
            self.assertIn("已移动 1 篇，创建 0 个目录", stdout.getvalue())

    def test_second_run_finds_nothing_to_move(self) -> None:
        with tempfile.TemporaryDirectory() as temp_directory:
            root = Path(temp_directory)
            notes = root / "docs" / "notes"
            write_text(notes / "2026-12-26-first.md", "# first\n")
            console, error_console, _stdout, stderr = make_capture_consoles()
            self.assertEqual(
                organize_notes(
                    notes,
                    dry_run=False,
                    repository_root=root,
                    console=console,
                    error_console=error_console,
                ),
                0,
            )
            second_console, second_error_console, second_stdout, _second_stderr = (
                make_capture_consoles()
            )
            exit_code = organize_notes(
                notes,
                dry_run=False,
                repository_root=root,
                console=second_console,
                error_console=second_error_console,
            )
            self.assertEqual(exit_code, 0)
            self.assertIn("没有可按时间戳整理的笔记", second_stdout.getvalue())
            self.assertTrue((notes / "2026-12-26" / "2026-12-26-first.md").is_file())
            self.assertEqual(stderr.getvalue(), "")

    def test_preserves_crlf_line_endings_when_rewriting_links(self) -> None:
        with tempfile.TemporaryDirectory() as temp_directory:
            root = Path(temp_directory)
            notes = root / "docs" / "notes"
            write_text(notes / "2026-12-26-first.md", "# first\r\n")
            write_text(
                root / "README.md",
                "# root\r\n\r\n[first](docs/notes/2026-12-26-first.md)\r\n",
            )
            console, error_console, _stdout, _stderr = make_capture_consoles()
            exit_code = organize_notes(
                notes,
                dry_run=False,
                repository_root=root,
                console=console,
                error_console=error_console,
            )
            self.assertEqual(exit_code, 0)
            self.assertEqual(
                read_text(root / "README.md"),
                "# root\r\n\r\n[first](docs/notes/2026-12-26/2026-12-26-first.md)\r\n",
            )

    def test_reports_missing_directory(self) -> None:
        with tempfile.TemporaryDirectory() as temp_directory:
            root = Path(temp_directory)
            missing = root / "does-not-exist"
            console, error_console, stdout, stderr = make_capture_consoles()
            exit_code = organize_notes(
                missing,
                dry_run=False,
                repository_root=root,
                console=console,
                error_console=error_console,
            )
            self.assertEqual(exit_code, 1)
            self.assertEqual(stdout.getvalue(), "")
            self.assertIn("目录不存在", stderr.getvalue())

    def test_reports_missing_repository_root(self) -> None:
        with tempfile.TemporaryDirectory() as temp_directory:
            root = Path(temp_directory)
            notes = root / "notes"
            notes.mkdir()
            console, error_console, stdout, stderr = make_capture_consoles()
            exit_code = organize_notes(
                notes,
                dry_run=False,
                repository_root=root / "missing-root",
                console=console,
                error_console=error_console,
            )
            self.assertEqual(exit_code, 1)
            self.assertEqual(stdout.getvalue(), "")
            self.assertIn("仓库根目录不存在", stderr.getvalue())

    def test_output_uses_color_without_boxes(self) -> None:
        with tempfile.TemporaryDirectory() as temp_directory:
            root = Path(temp_directory)
            notes = root / "docs" / "notes"
            write_text(notes / "2026-12-26-first.md", "# first\n")
            stdout = io.StringIO()
            stderr = io.StringIO()
            console = Console(
                file=stdout,
                force_terminal=True,
                color_system="truecolor",
                highlight=False,
                width=300,
            )
            error_console = Console(
                file=stderr,
                force_terminal=True,
                color_system="truecolor",
                highlight=False,
                width=300,
            )
            exit_code = organize_notes(
                notes,
                dry_run=True,
                repository_root=root,
                console=console,
                error_console=error_console,
            )
            self.assertEqual(exit_code, 0)
            text = stdout.getvalue()
            self.assertIn("\x1b[", text)
            for box_character in "╭╮╰╯│─┌┐└┘":
                self.assertNotIn(box_character, text)


class MainTests(unittest.TestCase):
    def test_main_moves_files_by_default(self) -> None:
        with tempfile.TemporaryDirectory() as temp_directory:
            root = Path(temp_directory)
            notes = root / "docs" / "notes"
            write_text(notes / "2026-12-26-first.md", "first")
            stdout = io.StringIO()
            stderr = io.StringIO()
            with redirect_stdout(stdout), redirect_stderr(stderr):
                exit_code = main(["--repository-root", str(root)])
            self.assertEqual(exit_code, 0)
            self.assertTrue((notes / "2026-12-26" / "2026-12-26-first.md").is_file())
            self.assertFalse((notes / "2026-12-26-first.md").exists())

    def test_main_dry_run_keeps_files_in_place(self) -> None:
        with tempfile.TemporaryDirectory() as temp_directory:
            root = Path(temp_directory)
            notes = root / "docs" / "notes"
            write_text(notes / "2026-12-26-first.md", "first")
            stdout = io.StringIO()
            stderr = io.StringIO()
            with redirect_stdout(stdout), redirect_stderr(stderr):
                exit_code = main(["--dry-run", "--repository-root", str(root)])
            self.assertEqual(exit_code, 0)
            self.assertTrue((notes / "2026-12-26-first.md").is_file())
            self.assertFalse((notes / "2026-12-26").exists())


if __name__ == "__main__":
    unittest.main()
