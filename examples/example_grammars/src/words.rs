#![allow(dead_code)]
use rust_sitter::{Language, Rule};

#[derive(Debug, Rule, Language)]
#[language(extras = [re(r"\s")], word = Ident)]
pub struct Words {
    #[leaf("if")]
    keyword: (),
    #[leaf(Ident)]
    word: String,
}

#[derive(Debug, Rule)]
#[leaf(pattern(r"[a-z_]+"))]
pub struct Ident;

#[cfg(test)]
mod tests {
    use super::*;
    use rust_sitter::language::Language;

    #[test]
    fn words_grammar() {
        insta::assert_debug_snapshot!(Words::get_grammar());
    }
}
