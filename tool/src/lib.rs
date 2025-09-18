// TODO: Switch on which version we are using specifically.

const GENERATED_SEMANTIC_VERSION: Option<(u8, u8, u8)> = Some((0, 26, 0));

use std::io::Write;
use std::path::{Path, PathBuf};

use rust_sitter::language::Language;
use tree_sitter_generate::generate_parser_for_grammar;

/// Using the `cc` crate, generates and compiles a C parser with Tree Sitter
/// for every Rust Sitter grammar found in the given module and recursive
/// submodules.
pub fn build_parser<L: Language>() {
    ParserBuilder::default().build::<L>();
}

#[derive(Default)]
pub struct ParserBuilder {
    pub output: Option<PathBuf>,
}

impl ParserBuilder {
    pub fn output(mut self, output: impl Into<PathBuf>) -> Self {
        self.output = Some(output.into());
        self
    }

    pub fn build<Lang: Language>(self) {
        let grammar = serde_json::to_value(Lang::get_grammar()).unwrap();
        // TODO: We want to generate better errors here as well. However, it isn't really
        // possible to generate it until we can produce a full grammar, which we also can't do
        // if we derive on Rule.
        if let Err(e) = generate_parser(&grammar, self.output.as_deref()) {
            panic!("{e}");
        }
    }
}

// TODO: Rewrite this function to support specifying the out dir and target manually, to allow
// generating the parser to a local folder for easier integration with external text editors.
fn generate_parser(grammar: &serde_json::Value, out_dir: Option<&Path>) -> Result<(), String> {
    let grammar_string = grammar.to_string();
    let (grammar_name, grammar_c) =
        match generate_parser_for_grammar(&grammar_string, GENERATED_SEMANTIC_VERSION) {
            Ok(o) => o,
            Err(e) => {
                // Doing it this way produces a clean error from tree-sitter on failure.
                return Err(format!("generation error: {e}"));
            }
        };
    let temp_file = tempfile::Builder::new()
        .prefix("grammar")
        .tempdir()
        .unwrap();

    let dir = if let Some(out) = out_dir {
        out
    } else {
        temp_file.path()
    };
    let _sysroot_dir = write_grammar_and_c_to_dir(&grammar_name, grammar, &grammar_c, &dir);
    // Check if we have an additional output directory.
    if let Ok(output) = std::env::var("RUST_SITTER_PARSER_OUTPUT") {
        let output: &Path = output.as_ref();
        write_grammar_and_c_to_dir(&grammar_name, grammar, &grammar_c, output);
    }

    let mut c_config = cc::Build::new();
    c_config.std("c11").include(dir);
    c_config
        .flag_if_supported("-Wno-unused-label")
        .flag_if_supported("-Wno-unused-parameter")
        .flag_if_supported("-Wno-unused-but-set-variable")
        .flag_if_supported("-Wno-trigraphs")
        .flag_if_supported("-Wno-everything");
    // c_config.link_lib_modifier()
    c_config.file(dir.join("parser.c"));
    c_config.compile(&grammar_name);
    Ok(())
}

fn write_grammar_and_c_to_dir(
    grammar_name: &str,
    grammar: &serde_json::Value,
    grammar_c: &str,
    dir: &Path,
) -> PathBuf {
    let grammar_file = dir.join("parser.c");
    let mut f = std::fs::File::create(grammar_file).unwrap();

    f.write_all(grammar_c.as_bytes()).unwrap();
    drop(f);

    // emit grammar into the build out_dir
    let mut grammar_json_file =
        std::fs::File::create(dir.join(format!("{grammar_name}.json"))).unwrap();
    grammar_json_file
        .write_all(serde_json::to_string_pretty(grammar).unwrap().as_bytes())
        .unwrap();
    drop(grammar_json_file);

    let header_dir = dir.join("tree_sitter");
    std::fs::create_dir_all(&header_dir).unwrap();
    let mut parser_file = std::fs::File::create(header_dir.join("parser.h")).unwrap();
    parser_file
        .write_all(tree_sitter::PARSER_HEADER.as_bytes())
        .unwrap();
    drop(parser_file);

    let sysroot_dir = dir.join("sysroot");
    // if std::env::var("TARGET").unwrap().starts_with("wasm32") {
    //     std::fs::create_dir(&sysroot_dir).unwrap();
    //     let mut stdint = std::fs::File::create(sysroot_dir.join("stdint.h")).unwrap();
    //     stdint
    //         .write_all(include_bytes!("wasm-sysroot/stdint.h"))
    //         .unwrap();
    //     drop(stdint);

    //     let mut stdlib = std::fs::File::create(sysroot_dir.join("stdlib.h")).unwrap();
    //     stdlib
    //         .write_all(include_bytes!("wasm-sysroot/stdlib.h"))
    //         .unwrap();
    //     drop(stdlib);

    //     let mut stdio = std::fs::File::create(sysroot_dir.join("stdio.h")).unwrap();
    //     stdio
    //         .write_all(include_bytes!("wasm-sysroot/stdio.h"))
    //         .unwrap();
    //     drop(stdio);

    //     let mut stdbool = std::fs::File::create(sysroot_dir.join("stdbool.h")).unwrap();
    //     stdbool
    //         .write_all(include_bytes!("wasm-sysroot/stdbool.h"))
    //         .unwrap();
    //     drop(stdbool);
    // }

    sysroot_dir
}

#[cfg(test)]
mod tests {
    use std::io::Error;
    use syn::{ItemMod, parse_quote};

    use super::GENERATED_SEMANTIC_VERSION;
    // use rust_sitter_common::expansion::generate_grammar;
    use rust_sitter::language::Language;
    use tree_sitter_generate::generate_parser_for_grammar;

    mod enum_with_named_field_mod {

        pub struct Lang {}

        #[derive(rust_sitter::Rule, rust_sitter::Language)]
        #[language(name = "test_lang")]
        pub enum Expr {
            Number(#[leaf(pattern(r"\d+"))] u32),
            Neg {
                #[leaf("!")]
                _bang: (),
                value: Box<Expr>,
            },
        }
    }

    mod enum_transformed_fields {
        #[derive(rust_sitter::Rule, rust_sitter::Language)]
        pub enum Expression {
            Number(
                #[leaf(pattern(r"\d+"))]
                #[transform(|v: &str| v.parse::<i32>().unwrap())]
                i32,
            ),
        }
    }

    mod recursive_enum {
        #[derive(rust_sitter::Rule, rust_sitter::Language)]
        pub enum Expression {
            Number(#[leaf(pattern(r"\d+"))] i32),
            Neg(#[leaf("-")] (), Box<Expression>),
        }
    }

    #[test]
    fn enum_with_named_field() -> Result<(), Error> {
        let grammar = <enum_with_named_field_mod::Expr as Language>::get_grammar();
        let grammar = &serde_json::to_string(&grammar)?;
        insta::assert_snapshot!(grammar);

        generate_parser_for_grammar(grammar, GENERATED_SEMANTIC_VERSION).unwrap();
        Ok(())
    }

    #[test]
    fn enum_transformed_fields() -> Result<(), Error> {
        let grammar = <enum_transformed_fields::Expression as Language>::get_grammar();
        let grammar = &serde_json::to_string(&grammar)?;
        insta::assert_snapshot!(grammar);
        generate_parser_for_grammar(&grammar.to_string(), GENERATED_SEMANTIC_VERSION).unwrap();
        Ok(())
    }

    #[test]
    fn enum_recursive() -> Result<(), Error> {
        let grammar = <recursive_enum::Expression as Language>::get_grammar();
        let grammar = &serde_json::to_string(&grammar)?;
        insta::assert_snapshot!(grammar);
        generate_parser_for_grammar(&grammar.to_string(), GENERATED_SEMANTIC_VERSION).unwrap();
        Ok(())
    }

    mod enum_prec_left_grammar {
        #[derive(rust_sitter::Rule, rust_sitter::Language)]
        pub enum Expression {
            Number(#[leaf(pattern(r"\d+"))] i32),
            #[prec_left(1)]
            Sub(Box<Expression>, #[leaf("-")] (), Box<Expression>),
        }
    }

    #[test]
    fn enum_prec_left() -> Result<(), Error> {
        let grammar = <enum_prec_left_grammar::Expression as Language>::get_grammar();
        let grammar = &serde_json::to_string(&grammar)?;
        insta::assert_snapshot!(grammar);
        generate_parser_for_grammar(&grammar.to_string(), GENERATED_SEMANTIC_VERSION).unwrap();
        Ok(())
    }

    mod enum_conflicts_prec_dynamic_grammar {
        #[derive(rust_sitter::Rule, rust_sitter::Language)]
        #[language(word = Identifier)]
        pub struct Program(pub Vec<Statement>);

        #[derive(rust_sitter::Rule)]
        pub enum Statement {
            ExpressionStatement(ExpressionStatement),
            IfStatement(Box<IfStatement>),
        }

        #[derive(rust_sitter::Rule)]
        pub enum Expression {
            Identifier(Identifier),
            Number(Number),
            BinaryExpression(Box<BinaryExpression>),
        }

        #[derive(rust_sitter::Rule)]
        #[prec_left(1)]
        pub struct BinaryExpression {
            pub expression: Expression,
            pub binary_expression_inner: BinaryExpressionInner,
            pub expression2: Expression,
        }

        #[derive(rust_sitter::Rule)]
        pub enum BinaryExpressionInner {
            String(#[leaf("+")] ()),
            String2(#[leaf("-")] ()),
            String3(#[leaf("*")] ()),
            String4(#[leaf("/")] ()),
        }

        #[derive(rust_sitter::Rule)]
        pub struct ExpressionStatement {
            pub expression: Expression,
            #[leaf(";")]
            pub _semicolon: (),
        }

        #[derive(rust_sitter::Rule)]
        #[prec_dynamic(1)]
        pub struct IfStatement {
            #[leaf("if")]
            pub _if: (),
            #[leaf("(")]
            pub _lparen: (),
            pub expression: Expression,
            #[leaf(")")]
            pub _rparen: (),
            #[leaf("{")]
            pub _lbrace: (),
            pub statement: Statement,
            #[leaf("}")]
            pub _rbrace: (),
            pub if_statement_inner: Option<IfStatementElse>,
        }

        #[derive(rust_sitter::Rule)]
        pub struct IfStatementElse {
            #[leaf("else")]
            pub _else: (),
            #[leaf("{")]
            pub _lbrace: (),
            pub statement: Statement,
            #[leaf("}")]
            pub _rbrace: (),
        }

        #[derive(rust_sitter::Rule)]
        #[leaf(pattern("[a-zA-Z_][a-zA-Z0-9_]*"))]
        pub struct Identifier;

        #[derive(rust_sitter::Rule)]
        pub struct Number(#[leaf(pattern("\\d+"))] ());
    }

    #[test]
    fn enum_conflicts_prec_dynamic() -> Result<(), Error> {
        let grammar = <enum_conflicts_prec_dynamic_grammar::Program as Language>::get_grammar();
        let grammar = &serde_json::to_string(&grammar)?;
        insta::assert_snapshot!(grammar);
        generate_parser_for_grammar(&grammar.to_string(), GENERATED_SEMANTIC_VERSION).unwrap();
        Ok(())
    }

    mod grammar_with_extras_grammar {
        #[derive(rust_sitter::Rule, rust_sitter::Language)]
        #[language(extras = [re(r"\s")])]
        pub enum Expression {
            Number(#[leaf(re(r"\d+"))] i32),
        }
    }

    #[test]
    fn grammar_with_extras() -> Result<(), Error> {
        let grammar = <grammar_with_extras_grammar::Expression as Language>::get_grammar();
        let grammar = &serde_json::to_string(&grammar)?;
        insta::assert_snapshot!(grammar);
        generate_parser_for_grammar(&grammar.to_string(), GENERATED_SEMANTIC_VERSION).unwrap();
        Ok(())
    }

    mod unboxed_field_grammar {
        #[derive(rust_sitter::Rule, rust_sitter::Language)]
        pub struct Language {
            e: Expression,
        }

        #[derive(rust_sitter::Rule)]
        pub enum Expression {
            Number(#[leaf(re(r"\d+"))] i32),
        }
    }

    #[test]
    fn grammar_unboxed_field() {
        let m = if let syn::Item::Mod(m) = parse_quote! {} {
            m
        } else {
            panic!()
        };

        let grammar = unboxed_field_grammar::Language::get_grammar();
        let grammar = serde_json::to_string(&grammar).unwrap();
        insta::assert_snapshot!(grammar);
        generate_parser_for_grammar(&grammar.to_string(), GENERATED_SEMANTIC_VERSION).unwrap();
    }

    pub mod repeat_grammar {
        #[derive(rust_sitter::Rule, rust_sitter::Language)]
        #[language(extras = [
            re(r"\s")
        ])]
        pub struct NumberList {
            #[sep_by(",")]
            numbers: Vec<Number>,
        }

        #[derive(rust_sitter::Rule)]
        pub struct Number {
            #[leaf(re(r"\d+"))]
            v: i32,
        }
    }

    #[test]
    fn grammar_repeat() {
        let grammar = repeat_grammar::NumberList::get_grammar();
        let grammar = serde_json::to_string(&grammar).unwrap();
        insta::assert_snapshot!(grammar);
        generate_parser_for_grammar(&grammar.to_string(), GENERATED_SEMANTIC_VERSION).unwrap();
    }

    mod repeat_no_delimiter_grammar {
        #[derive(rust_sitter::Rule, rust_sitter::Language)]
        #[language(extras = [
            re(r"\s")
        ])]
        pub struct NumberList {
            numbers: Vec<Number>,
        }

        #[derive(rust_sitter::Rule)]
        pub struct Number {
            #[leaf(re(r"\d+"))]
            v: i32,
        }
    }

    #[test]
    fn grammar_repeat_no_delimiter() {
        let grammar = repeat_no_delimiter_grammar::NumberList::get_grammar();
        let grammar = serde_json::to_string(&grammar).unwrap();
        insta::assert_snapshot!(grammar);
        generate_parser_for_grammar(&grammar.to_string(), GENERATED_SEMANTIC_VERSION).unwrap();
    }

    mod repeat1_grammar {
        use rust_sitter::vec_1::Vec1;

        #[derive(rust_sitter::Rule, rust_sitter::Language)]
        #[language(extras = [
            re(r"\s")
        ])]
        pub struct NumberList {
            numbers: Vec1<(Number, #[text(",")]())>,
        }

        #[derive(rust_sitter::Rule)]
        pub struct Number {
            #[leaf(re(r"\d+"))]
            v: i32,
        }
    }

    #[test]
    fn grammar_repeat1() {
        let grammar = repeat1_grammar::NumberList::get_grammar();
        let grammar = serde_json::to_string(&grammar).unwrap();
        insta::assert_snapshot!(grammar);
        generate_parser_for_grammar(&grammar.to_string(), GENERATED_SEMANTIC_VERSION).unwrap();
    }

    mod struct_optional_grammar {
        #[derive(rust_sitter::Rule, rust_sitter::Language)]
        pub struct Language {
            #[leaf(re(r"\d+"))]
            v: Option<i32>,
            #[leaf(re(r" "))]
            space: (),
            t: Option<Number>,
        }

        #[derive(rust_sitter::Rule)]
        pub struct Number {
            #[leaf(re(r"\d+"))]
            v: i32,
        }
    }

    #[test]
    fn struct_optional() {
        let grammar = struct_optional_grammar::Language::get_grammar();
        let grammar = serde_json::to_string(&grammar).unwrap();
        insta::assert_snapshot!(grammar);
        generate_parser_for_grammar(&grammar.to_string(), GENERATED_SEMANTIC_VERSION).unwrap();
    }

    mod enum_with_unnamed_vector_grammar {
        #[derive(rust_sitter::Rule)]
        pub struct Number {
            #[leaf(re(r"\d+"))]
            value: u32,
        }

        #[derive(rust_sitter::Rule, rust_sitter::Language)]
        pub enum Expr {
            Numbers(#[repeat1] Vec<Number>),
        }
    }

    #[test]
    fn enum_with_unnamed_vector() {
        let grammar = enum_with_unnamed_vector_grammar::Expr::get_grammar();
        let grammar = serde_json::to_string(&grammar).unwrap();
        insta::assert_snapshot!(grammar);
        generate_parser_for_grammar(&grammar.to_string(), GENERATED_SEMANTIC_VERSION).unwrap();
    }

    mod spanned_in_vec_grammar {
        use rust_sitter::Spanned;

        #[derive(rust_sitter::Rule, rust_sitter::Language)]
        #[language(extras = [
            re(r"\s")
        ])]
        pub struct NumberList {
            #[leaf(re(r"\d+"))]
            numbers: Vec<Spanned<i32>>,
        }
    }

    #[test]
    fn spanned_in_vec() {
        let grammar = spanned_in_vec_grammar::NumberList::get_grammar();
        let grammar = serde_json::to_string(&grammar).unwrap();
        insta::assert_snapshot!(grammar);
        generate_parser_for_grammar(&grammar.to_string(), GENERATED_SEMANTIC_VERSION).unwrap();
    }

    mod immediate_grammar {
        #[derive(rust_sitter::Rule, rust_sitter::Language)]
        #[language(extras = [
            re(r"\s")
        ])]
        pub struct StringFragment {
            #[prec(1)]
            #[leaf(immediate(pattern(r#"[^"\\]+"#)))]
            _a: (),
        }
    }

    #[test]
    fn immediate() {
        let grammar = immediate_grammar::StringFragment::get_grammar();
        let grammar = serde_json::to_string(&grammar).unwrap();
        insta::assert_snapshot!(grammar);
        generate_parser_for_grammar(&grammar.to_string(), GENERATED_SEMANTIC_VERSION).unwrap();
    }
}
