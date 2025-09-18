#[cfg(feature = "grammar")]
use crate::grammar::Grammar;
use crate::rule::NamedRule;

/// This trait is intended to encapsulate a structured representation of a tree-sitter language.
/// A [Language] may commonly also be a [Rule], though this is not strictly required.
pub trait Language {
    /// The name of the grammar as used in tree-sitter.
    const GRAMMAR_NAME: &'static str;

    /// The root node in the [Language].
    type TranslationUnit: NamedRule;

    /// Returns the grammar data needed to produce a tree-sitter parser.
    #[cfg(feature = "grammar")]
    fn get_grammar() -> Grammar;

    // fn extract<'tree, 'source>(
    //     tree: &'tree Tree,
    //     input: &'source str,
    // ) -> Result<<Self::TranslationUnit<'tree> as Extract<'tree>>::Output, ExtractError<'tree>> {
    //     assert_eq!(tree.language().name(), Some(Self::GRAMMAR_NAME));
    //     let root_node: tree_sitter::Node<'_> = tree.root_node();
    //
    //     let mut ctx: ExtractContext = ExtractContext {
    //         last_idx: 0,
    //         last_pt: Default::default(),
    //         field_name: "root",
    //         rule_name: <Self::TranslationUnit<'_> as Rule>::RULE_NAME,
    //     };
    //
    //     <Self::TranslationUnit<'_> as Extract>::extract(
    //         &mut ctx,
    //         Some(root_node),
    //         input.as_bytes(),
    //         (),
    //     )
    // }
}
