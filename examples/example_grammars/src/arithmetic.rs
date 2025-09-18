#![allow(dead_code)]
use rust_sitter::{Language, Rule};

#[derive(Language)]
#[language(extras = [re(r"\s")], translation_unit = Expression)]
pub struct Lang {}

#[derive(PartialEq, Eq, Debug, Rule)]
pub enum Expression {
    Number(#[leaf(pattern(r"\d+"))] i32),
    // #[prec_left(1)]
    // Sub(Box<Expression>, #[leaf("-")] (), Box<Expression>),
    // #[prec_left(2)]
    // Mul(Box<Expression>, #[leaf("*")] (), Box<Expression>),
    // Let(LetExpression),
    // Complex(ComplexExpression),
    // Print(PrintExpression),
    // Vec(VecExpression),
    // Table(NewTable, #[leaf(";")] (), VecExpression),
}

#[derive(Debug, Clone, PartialEq, Eq, Rule)]
#[leaf(seq("table", "(", ")"))]
pub struct NewTable;

#[derive(PartialEq, Eq, Debug, Rule)]
pub struct LetExpression {
    #[text("let")]
    _let: (),
    pub var: Ident,
    #[text("=")]
    _eq: (),
    pub val: Box<Expression>,
}

#[derive(PartialEq, Eq, Debug, Rule)]
pub enum LogLevel {
    #[leaf("info")]
    Info,
    #[leaf("debug")]
    Debug,
    #[leaf("trace")]
    Trace,
    Custom(CustomLevel),
}

#[derive(PartialEq, Eq, Debug, Rule)]
pub enum Other {
    #[leaf("info")]
    Info,
    #[leaf("debug")]
    Debug,
    #[leaf("trace")]
    Trace,
}

#[derive(PartialEq, Eq, Debug, Rule)]
pub struct CustomLevel {
    #[text("custom")]
    _custom: (),
    #[text("::")]
    _co: (),
    pub value: Other,
}

#[derive(PartialEq, Eq, Debug, Rule)]
pub struct ComplexExpression {
    #[text("log")]
    _log: (),
    #[leaf("optional")]
    optional: Option<()>,
    pub level: LogLevel,
    #[leaf(seq("(", optional(Expression), ")"))]
    pub ex: Option<((), Option<Box<Expression>>, ())>,
    // #[leaf(seq(LogLevel, "(", optional(Expression), ")"))]
    // pub ident_ex: Option<(LogLevel, (), Option<Box<Expression>>, ())>,
    #[leaf(";")]
    _semi: Option<()>,
}

#[derive(PartialEq, Eq, Debug, Rule)]
pub struct VecExpression {
    #[text("[")]
    _vec: (),
    #[sep_by(",")]
    #[leaf(seq(Ident, ":", Expression))]
    things: Vec<(String, (), Expression)>,
    #[text("]")]
    _vec_close: (),
    other: Box<Expression>,
}

#[derive(PartialEq, Eq, Debug, Rule)]
pub struct PrintExpression {
    #[text("print")]
    _print: (),
    #[text("(")]
    _lparen: (),
    #[sep_by(",")]
    inputs: Vec<Expression>,
    #[text(")")]
    _rparen: (),
}

#[derive(PartialEq, Eq, Debug, Rule)]
pub struct Ident(#[leaf(re(r"[a-zA-Z_][a-zA-Z_0-9]*"))] String);

#[cfg(test)]
mod tests {
    use rust_sitter::language::Language;
    #[wasm_bindgen_test::wasm_bindgen_test]
    #[test]
    fn arithmetic_grammar() {
        insta::assert_debug_snapshot!(super::Lang::get_grammar());
    }
}
