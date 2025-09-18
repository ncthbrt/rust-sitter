use rust_sitter_example_grammars::*;
fn main() {
    rust_sitter_tool::build_parser::<repetitions::Repetitions>();
    rust_sitter_tool::build_parser::<arithmetic::Lang>();
    rust_sitter_tool::build_parser::<optionals::Language>();
    rust_sitter_tool::build_parser::<words::Words>();
}
