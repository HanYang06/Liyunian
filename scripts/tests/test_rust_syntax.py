"""tree-sitter 语法层测试：条目、可见性、属性、测试上下文与路径判定。"""

from __future__ import annotations

import subprocess
import tempfile
import unittest
from pathlib import Path

from tools.liyunian_review.rust_syntax import (
    SyntaxItem,
    is_test_file,
    list_tracked_rust_files,
    scan_rust_syntax,
)

FIXTURE = """#[derive(Debug)]
pub struct Foo { field: u32 }

#[allow(dead_code)]
pub(crate) fn bar() -> u32 { 1 }

impl Foo {
    pub fn new() -> Self { Foo { field: 0 } }
    fn private(&self) {}
}

impl Clone for Foo {
    fn clone(&self) -> Self { Foo { field: self.field } }
}

pub trait Tr {
    fn required(&self);
    fn provided(&self) {}
}

#[cfg(test)]
mod tests {
    #[test]
    fn t() {}
}

const C: u32 = 1;
static S: u32 = 2;
type Alias = u32;
union U { a: u32 }
macro_rules! mac { () => {}; }
"""


def _by_name(items: list[SyntaxItem], name: str) -> SyntaxItem:
    """按名字取唯一语法条目，找不到或重复都让测试失败。"""
    matches = [item for item in items if item.name == name]
    if len(matches) != 1:
        raise AssertionError(f"{name}: {matches}")
    return matches[0]


class ScanRustSyntaxTest(unittest.TestCase):
    def setUp(self) -> None:
        self._temporary = tempfile.TemporaryDirectory()
        self.repo = Path(self._temporary.name)
        (self.repo / "src").mkdir()
        (self.repo / "src" / "lib.rs").write_text(FIXTURE, encoding="utf-8")
        self.items = scan_rust_syntax(self.repo, ["src/lib.rs"])

    def tearDown(self) -> None:
        self._temporary.cleanup()

    def test_struct_attributes_and_line_range(self) -> None:
        foo = _by_name(self.items, "Foo")
        self.assertEqual(foo.kind, "struct")
        self.assertEqual(foo.visibility, "pub")
        self.assertIn("derive(Debug)", foo.attributes)
        self.assertEqual((foo.start_line, foo.end_line), (2, 2))
        self.assertFalse(foo.is_test)

    def test_allow_dead_code_and_crate_visibility(self) -> None:
        bar = _by_name(self.items, "bar")
        self.assertEqual(bar.kind, "fn")
        self.assertEqual(bar.visibility, "pub(crate)")
        self.assertTrue(bar.allow_dead_code)
        self.assertIn("allow(dead_code)", bar.attributes)
        self.assertEqual((bar.name_line, bar.start_line, bar.end_line), (5, 5, 5))

    def test_impl_methods_and_trait_impl_members(self) -> None:
        new = _by_name(self.items, "new")
        self.assertEqual(new.kind, "method")
        self.assertEqual(new.visibility, "pub")
        self.assertFalse(new.is_trait_impl_member)
        private = _by_name(self.items, "private")
        self.assertEqual(private.visibility, "private")
        clone = _by_name(self.items, "clone")
        self.assertTrue(clone.is_trait_impl_member)
        self.assertEqual(clone.kind, "method")

    def test_trait_methods_are_public_and_not_trait_impl(self) -> None:
        required = _by_name(self.items, "required")
        provided = _by_name(self.items, "provided")
        self.assertEqual((required.kind, required.visibility), ("method", "pub"))
        self.assertEqual((provided.kind, provided.visibility), ("method", "pub"))
        self.assertFalse(required.is_trait_impl_member)
        self.assertFalse(provided.is_trait_impl_member)

    def test_cfg_test_module_and_test_attribute(self) -> None:
        tests = _by_name(self.items, "tests")
        test_function = _by_name(self.items, "t")
        self.assertEqual(tests.kind, "mod")
        self.assertTrue(tests.is_test)
        self.assertTrue(test_function.is_test)
        self.assertIn("test", test_function.attributes)
        self.assertFalse(_by_name(self.items, "bar").is_test)

    def test_item_kinds_cover_const_static_type_union_macro(self) -> None:
        kinds = {item.name: item.kind for item in self.items}
        self.assertEqual(kinds["C"], "const")
        self.assertEqual(kinds["S"], "static")
        self.assertEqual(kinds["Alias"], "type")
        self.assertEqual(kinds["U"], "union")
        self.assertEqual(kinds["mac"], "macro")


class TrackedRustFilesTest(unittest.TestCase):
    def test_is_test_file(self) -> None:
        self.assertTrue(is_test_file("gelv/ui/tests/view.rs"))
        self.assertTrue(is_test_file("gelv/ui/benches/scroll.rs"))
        self.assertFalse(is_test_file("gelv/ui/src/runtime.rs"))

    def test_git_ls_files_filters_and_normalizes(self) -> None:
        with tempfile.TemporaryDirectory() as temporary:
            repo = Path(temporary)
            subprocess.run(["git", "init", "-q"], cwd=repo, check=True)
            (repo / "sub").mkdir()
            (repo / "a.rs").write_text("fn a() {}", encoding="utf-8")
            (repo / "sub" / "b.rs").write_text("fn b() {}", encoding="utf-8")
            (repo / "notes.md").write_text("# notes", encoding="utf-8")
            subprocess.run(["git", "add", "-A"], cwd=repo, check=True)
            self.assertEqual(list_tracked_rust_files(repo), ["a.rs", "sub/b.rs"])


if __name__ == "__main__":
    unittest.main()
