pub mod __private;

pub mod error;
pub mod extract;

pub mod language;
pub mod named_precedence;
pub mod rule;

/// Module to produce a tree sitter grammar file
#[cfg(feature = "grammar")]
pub mod grammar;
pub mod vec_1;

pub use extract::{Extract, ExtractContext, Extractor};
use serde::{Deserialize, Serialize};

use std::ops::Deref;

pub use rust_sitter_macro::*;
pub use tree_sitter;

use crate::error::ExtractError;
use tree_sitter::Node;

/// The result of a parse. Parses can return errors and potentially still produce a valid result
/// partial result.
pub struct ParseResult<T> {
    /// The tree-sitter parse tree
    pub tree: tree_sitter::Tree,
    /// The parse result, if it managed to get one. This can `Some` even if there are errors.
    pub result: Option<T>,
    /// All errors that were found during parsing.
    pub errors: Vec<error::ParseError>,
}

impl<T> ParseResult<T> {
    /// Only return the result if there are no errors.
    pub fn into_result(self) -> Result<T, Vec<error::ParseError>> {
        if self.errors.is_empty() {
            // It shouldn't be possible to have an empty result with no parse errors.
            self.result.ok_or_else(Vec::new)
        } else {
            Err(self.errors)
        }
    }
}

impl<T: std::fmt::Debug> std::fmt::Debug for ParseResult<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ParseResult")
            .field("result", &self.result)
            .field("errors", &self.errors)
            .finish()
    }
}

pub struct NodeParseResult<'a, T> {
    pub result: Result<T, extract::ExtractError<'a>>,
    pub errors: Vec<error::NodeError<'a>>,
}

/// A wrapper around a value that also contains the span of the value in the translation unit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Spanned<T> {
    /// The underlying parsed node.
    pub value: T,
    /// The position where the node is located.
    pub position: Position,
}

impl<T> Deref for Spanned<T> {
    type Target = T;

    fn deref(&self) -> &T {
        &self.value
    }
}

/// A position in a multi-line text document, in terms of rows and columns.
///
/// Rows and columns are zero-based.
#[derive(
    Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
)]
pub struct Point {
    pub row: usize,
    pub column: usize,
}

impl From<tree_sitter::Point> for Point {
    fn from(value: tree_sitter::Point) -> Self {
        Point {
            column: value.column,
            row: value.row,
        }
    }
}
/// Position in a file, used by errors and `Spanned`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Position {
    /// Byte range.
    pub bytes: core::ops::Range<usize>,
    /// row + column start point.
    pub start: Point,
    /// row + column end point.
    pub end: Point,
}

impl Position {
    fn new(bytes: core::ops::Range<usize>, (start, end): (Point, Point)) -> Self {
        Self { bytes, start, end }
    }

    pub fn from_node(node: Node<'_>) -> Self {
        let bytes = node.byte_range();
        let start = node.start_position().into();
        let end = node.end_position().into();
        Self { bytes, start, end }
    }

    pub fn point_range(&self) -> (Point, Point) {
        (self.start, self.end)
    }

    fn extend_from(&mut self, other: Position) {
        self.bytes = self.bytes.start..other.bytes.end;
        self.end = other.end;
    }
}

impl PartialOrd for Position {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Position {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        (self.bytes.start, self.bytes.end).cmp(&(other.bytes.start, other.bytes.end))
    }
}

impl<'tree, T: Extract<'tree, Output = T>> Extract<'tree> for Spanned<T> {
    type LeafFn = T::LeafFn;
    type Output = Spanned<T::Output>;
    fn extract(
        ctx: &mut ExtractContext,
        node: Option<Node>,
        source: &[u8],
        l: Self::LeafFn,
    ) -> Result<Self::Output, ExtractError<'tree>> {
        let extracted: Result<T, ExtractError<'tree>> = T::extract(ctx, node, source, l);
        Ok(Spanned {
            value: extracted?,
            position: node.map(Position::from_node).unwrap_or_else(|| Position {
                bytes: ctx.last_idx..ctx.last_idx,
                start: ctx.last_pt.into(),
                end: ctx.last_pt.into(),
            }),
        })
    }

    fn extract_field<'cursor>(
        ctx: &mut ExtractContext,
        it: &mut extract::ExtractFieldIterator<'cursor, 'tree>,
        source: &[u8],
        l: Self::LeafFn,
    ) -> Result<Self::Output, ExtractError<'tree>>
    where
        'tree: 'cursor,
    {
        let mut start = it.position();
        let value = T::extract_field(ctx, it, source, l)?;
        let end = it.final_position();
        start.extend_from(end);
        Ok(Spanned {
            value,
            position: start,
        })
    }
}
