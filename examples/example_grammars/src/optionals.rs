#![allow(dead_code)]

use rust_sitter::Spanned;
use rust_sitter::{Language, Rule};

#[derive(Debug, Rule, Language)]
#[language(name = "optionals")]
pub struct Language {
    v: Option<Number>,
    #[leaf("_")]
    _s: (),
    t: Spanned<Option<Number>>,
    #[leaf(".")]
    _d: Option<()>,
}

#[derive(Debug, Rule)]
pub struct Number {
    #[leaf(re(r"\d+"))]
    v: i32,
}

#[cfg(test)]
mod tests {
    use rust_sitter::language::Language;

    #[test]
    fn optional_grammar() {
        insta::assert_debug_snapshot!(super::Language::get_grammar());
    }
}
