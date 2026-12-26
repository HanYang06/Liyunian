//! 类型化 token API 的编译失败检查。

/// `ThemeSnapshot::get` 要求句柄类型与返回值类型一致，类型不符必须编译失败。
#[test]
fn typed_get_rejects_a_mismatched_value_type() {
    let tests = trybuild::TestCases::new();
    tests.compile_fail("tests/ui/typed_get_mismatch.rs");
}
