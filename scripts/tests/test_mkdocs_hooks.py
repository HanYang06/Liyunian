"""MkDocs 文档站链接 Hook 测试。"""

from __future__ import annotations

import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace

from tools.mkdocs_hooks import on_page_markdown, rewrite_repository_links


def write_text(path: Path, text: str) -> None:
    """建父目录并写入文本。"""
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_text(text, encoding="utf-8")


class RewriteRepositoryLinksTests(unittest.TestCase):
    def setUp(self) -> None:
        self._temporary_directory = tempfile.TemporaryDirectory()
        self.root = Path(self._temporary_directory.name)
        self.docs = self.root / "docs"
        self.page = self.docs / "guide.md"
        write_text(self.page, "# guide\n")
        write_text(self.docs / "sub" / "other.md", "# other\n")
        write_text(self.root / "README.md", "# root\n")
        write_text(self.root / "src" / "lib.rs", "pub fn main() {}\n")
        write_text(self.root / "assets" / "pic.png", "png")
        write_text(self.root / "experiments" / "evidence.txt", "evidence\n")
        self.repo_url = "https://github.com/Owner/Repo"

    def tearDown(self) -> None:
        self._temporary_directory.cleanup()

    def rewrite(self, markdown: str) -> str:
        return rewrite_repository_links(
            markdown,
            source_path=self.page,
            docs_root=self.docs,
            repo_url=self.repo_url,
            branch="main",
        )

    def test_leaves_internal_links_external_links_anchors_and_code_unchanged(self) -> None:
        markdown = "\n".join(
            [
                "[internal](sub/other.md)",
                "[web](https://example.com/x.md)",
                "[anchor](#section)",
                "`[root](../README.md)`",
                "```",
                "[root](../README.md)",
                "```",
                "[missing](../missing.md)",
            ]
        )
        self.assertEqual(self.rewrite(markdown), markdown)

    def test_rewrites_outside_links_to_github_urls(self) -> None:
        markdown = "\n".join(
            [
                "[root](../README.md)",
                "[source](../src/lib.rs#L10)",
                "![pic](../assets/pic.png)",
                "[exp](../experiments)",
                "[titled](../README.md \"标题\")",
                "[angled](<../README.md>)",
            ]
        )
        expected = "\n".join(
            [
                "[root](https://github.com/Owner/Repo/blob/main/README.md)",
                "[source](https://github.com/Owner/Repo/blob/main/src/lib.rs#L10)",
                "![pic](https://raw.githubusercontent.com/Owner/Repo/main/assets/pic.png)",
                "[exp](https://github.com/Owner/Repo/tree/main/experiments)",
                "[titled](https://github.com/Owner/Repo/blob/main/README.md \"标题\")",
                "[angled](<https://github.com/Owner/Repo/blob/main/README.md>)",
            ]
        )
        self.assertEqual(self.rewrite(markdown), expected)

    def test_rewrites_reference_definitions(self) -> None:
        markdown = "[root]: ../README.md\n[img]: ../assets/pic.png\n"
        expected = (
            "[root]: https://github.com/Owner/Repo/blob/main/README.md\n"
            "[img]: https://raw.githubusercontent.com/Owner/Repo/main/assets/pic.png\n"
        )
        self.assertEqual(self.rewrite(markdown), expected)

    def test_on_page_markdown_reads_config(self) -> None:
        page = SimpleNamespace(file=SimpleNamespace(abs_src_path=str(self.page)))
        config = {
            "docs_dir": str(self.docs),
            "repo_url": self.repo_url,
            "extra": {"repo_branch": "main"},
        }
        result = on_page_markdown("[root](../README.md)\n", page=page, config=config)
        self.assertEqual(
            result,
            "[root](https://github.com/Owner/Repo/blob/main/README.md)\n",
        )


if __name__ == "__main__":
    unittest.main()
