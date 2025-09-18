use std::ops::Index;

#[cfg(feature = "grammar")]
use crate::grammar::PrecedenceValue;

pub trait NamedPrecedence: Sized {
    /// Returns a list of the possible precedence values ordered by their precedence
    fn ordered_values() -> Vec<Self>;
    /// Gets the name of the precedence value as used by tree-sitter
    fn get_name(&self) -> &'static str;
}

#[cfg(feature = "grammar")]
impl<NamedPrec: NamedPrecedence> From<NamedPrec> for PrecedenceValue {
    fn from(value: NamedPrec) -> Self {
        Self::Name(value.get_name().to_string())
    }
}
