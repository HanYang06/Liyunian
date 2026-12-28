"""rust_tokens 分词器的注释、字符串、生命周期与符号测试。"""

from __future__ import annotations

import unittest

from tools.gelv_review.rust_tokens import Token, tokenize_rust


def texts(source: str) -> list[str]:
    """取 token 文本序列，便于断言。"""
    return [token.text for token in tokenize_rust(source)]


class TokenizeRustTest(unittest.TestCase):
    def test_basic_tokens_drop_whitespace(self) -> None:
        tokens = tokenize_rust("fn main() { let x = 1 + 2; }")
        self.assertEqual(
            [(token.kind, token.text) for token in tokens],
            [
                ("ident", "fn"),
                ("ident", "main"),
                ("punct", "("),
                ("punct", ")"),
                ("punct", "{"),
                ("ident", "let"),
                ("ident", "x"),
                ("punct", "="),
                ("number", "1"),
                ("punct", "+"),
                ("number", "2"),
                ("punct", ";"),
                ("punct", "}"),
            ],
        )

    def test_comments_are_dropped_and_nested_block_comments_skip(self) -> None:
        source = "/// doc\n// line\n/* outer /* inner */ still */\nfn f() {}"
        tokens = tokenize_rust(source)
        self.assertEqual(tokens[0].text, "fn")
        self.assertEqual(tokens[0].line, 4)
        self.assertEqual(tokens[0].column, 1)
        self.assertEqual(texts(source), ["fn", "f", "(", ")", "{", "}"])

    def test_string_forms_and_raw_strings(self) -> None:
        source = 'let a = r#"he said "hi""#; let b = b"\\x00"; let c = c"abc"; let d = r"raw";'
        strings = [token.text for token in tokenize_rust(source) if token.kind == "string"]
        self.assertEqual(strings, ['r#"he said "hi""#', 'b"\\x00"', 'c"abc"', 'r"raw"'])

    def test_lifetime_is_not_character_literal(self) -> None:
        tokens = tokenize_rust("fn f<'a>(x: &'a str) -> char { 'x' }")
        lifetimes = [token.text for token in tokens if token.kind == "lifetime"]
        chars = [token.text for token in tokens if token.kind == "char"]
        self.assertEqual(lifetimes, ["'a", "'a"])
        self.assertEqual(chars, ["'x'"])

    def test_escaped_characters(self) -> None:
        tokens = tokenize_rust("'\\n' '\\x7f' '\\u{1F600}' '\\'' b'a'")
        self.assertEqual(
            [token.text for token in tokens], ["'\\n'", "'\\x7f'", "'\\u{1F600}'", "'\\''", "b'a'"]
        )
        self.assertTrue(all(token.kind == "char" for token in tokens))

    def test_raw_identifier_is_one_ident(self) -> None:
        self.assertEqual(texts("let r#type = r#match;"), ["let", "r#type", "=", "r#match", ";"])

    def test_multi_character_punctuation(self) -> None:
        self.assertEqual(
            texts("a..=b; x <<= 2; ::core"),
            ["a", "..=", "b", ";", "x", "<<=", "2", ";", "::", "core"],
        )
        self.assertEqual(texts("1..=2"), ["1", "..=", "2"])

    def test_multiline_string_and_comment_update_line_numbers(self) -> None:
        source = 'let a = "line1\nline2\nline3";\nlet b = 1;\n/* x\ny */ fn z() {}'
        tokens = tokenize_rust(source)
        let_b = next(token for token in tokens if token.text == "b")
        self.assertEqual(let_b.line, 4)
        fn_z = next(token for token in tokens if token.text == "z")
        self.assertEqual(fn_z.line, 6)

    def test_unterminated_literals_do_not_crash(self) -> None:
        self.assertEqual(tokenize_rust('r#"abc')[-1].kind, "string")
        self.assertEqual(tokenize_rust('"abc')[-1].kind, "string")
        self.assertEqual(tokenize_rust("/* open"), [])

    def test_single_quote_token_falls_back_to_punct(self) -> None:
        self.assertEqual(texts("'"), ["'"])
        self.assertEqual(tokenize_rust("'")[0], Token("punct", "'", 1, 1))


if __name__ == "__main__":
    unittest.main()
