use super::Node;
pub mod field;
pub use crate::error::ExtractError;
use crate::grammar::RuleDef;
use crate::rule::Rule;
pub use field::{ExtractFieldContext, ExtractFieldIterator, ExtractFieldState};

/// Structs which can perform extractions. This allows an extractor to carry additional state
/// around the extraction (see for example_grammars, `WithLeafExtractor`).
pub trait Extractor<'tree, E: Extract<'tree>> {
    fn do_extract(
        self,
        ctx: &mut ExtractContext,
        node: Option<Node>,
        source: &[u8],
        leaf_fn: E::LeafFn,
    ) -> Result<E::Output, ExtractError<'tree>>;

    fn do_extract_field<'cursor>(
        self,
        ctx: &mut ExtractContext,
        it: &mut ExtractFieldIterator<'cursor, 'tree>,
        source: &[u8],
        leaf_fn: E::LeafFn,
    ) -> Result<E::Output, ExtractError<'tree>>
    where
        'tree: 'cursor;

    fn map<F, O>(self, next: F) -> MapExtractor<E, Self, F>
    where
        F: FnOnce(E) -> O,
        Self: Sized,
    {
        MapExtractor::new(self, next)
    }
}

/// Defines the logic used to convert a node in a Tree Sitter tree to
/// the corresponding Rust type.
pub trait Extract<'tree>: Sized {
    type LeafFn;
    type Output;
    fn extract(
        ctx: &mut ExtractContext,
        node: Option<Node>,
        source: &[u8],
        leaf_fn: Self::LeafFn,
    ) -> Result<Self::Output, ExtractError<'tree>>;

    fn extract_field<'cursor>(
        ctx: &mut ExtractContext,
        it: &mut ExtractFieldIterator<'cursor, 'tree>,
        source: &[u8],
        leaf_fn: Self::LeafFn,
    ) -> Result<Self::Output, ExtractError<'tree>>
    where
        'tree: 'cursor,
    {
        let node = it.next_node()?;
        Self::extract(ctx, node, source, leaf_fn)
    }
}

pub struct ExtractContext {
    pub(crate) last_idx: usize,
    pub(crate) last_pt: tree_sitter::Point,
    pub(crate) field_name: &'static str,
    pub(crate) rule_name: &'static str,
}

/// Default extractor which simply delegates to the `Extract` implementation.
#[derive(Default)]
pub struct BaseExtractor {}

impl<'tree, E: Extract<'tree>> Extractor<'tree, E> for BaseExtractor {
    fn do_extract(
        self,
        ctx: &mut ExtractContext,
        node: Option<Node>,
        source: &[u8],
        leaf_fn: E::LeafFn,
    ) -> Result<E::Output, ExtractError<'tree>> {
        E::extract(ctx, node, source, leaf_fn)
    }

    fn do_extract_field<'cursor>(
        self,
        ctx: &mut ExtractContext,
        it: &mut ExtractFieldIterator<'cursor, 'tree>,
        source: &[u8],
        leaf_fn: E::LeafFn,
    ) -> Result<E::Output, ExtractError<'tree>>
    where
        'tree: 'cursor,
    {
        E::extract_field(ctx, it, source, leaf_fn)
    }
}

impl<'tree, E: Extract<'tree, Output = E>> Extract<'tree> for Result<E, ExtractError<'tree>> {
    type LeafFn = E::LeafFn;
    type Output = Result<E, ExtractError<'tree>>;

    fn extract(
        ctx: &mut ExtractContext,
        node: Option<Node>,
        source: &[u8],
        leaf_fn: Self::LeafFn,
    ) -> Result<Self::Output, ExtractError<'tree>> {
        match E::extract(ctx, node, source, leaf_fn) {
            Ok(ok) => Ok(Ok(ok)),
            Err(err) => Ok(Err(err)),
        }
    }

    fn extract_field<'cursor>(
        ctx: &mut ExtractContext,
        it: &mut ExtractFieldIterator<'cursor, 'tree>,
        source: &[u8],
        leaf_fn: Self::LeafFn,
    ) -> Result<Self::Output, ExtractError<'tree>>
    where
        'tree: 'cursor,
    {
        Ok(E::extract_field(ctx, it, source, leaf_fn))
    }
}

/// Transforms leaf nodes from one Output type to another.
pub struct MapExtractor<E, B, F> {
    _e: std::marker::PhantomData<E>,
    base: B,
    f: F,
}

impl<E, B, F> MapExtractor<E, B, F> {
    pub fn new(base: B, f: F) -> MapExtractor<E, B, F> {
        MapExtractor {
            _e: std::marker::PhantomData,
            base,
            f,
        }
    }
}

impl<'tree, B, E, F, O> Extractor<'tree, O> for MapExtractor<E, B, F>
where
    B: Extractor<'tree, E>,
    E: Extract<'tree>,
    O: Extract<'tree, LeafFn = E::LeafFn>,
    F: Fn(E::Output) -> O::Output,
{
    fn do_extract(
        self,
        ctx: &mut ExtractContext,
        node: Option<Node>,
        source: &[u8],
        leaf_fn: O::LeafFn,
    ) -> Result<O::Output, ExtractError<'tree>> {
        Ok((self.f)(self.base.do_extract(ctx, node, source, leaf_fn)?))
    }

    fn do_extract_field<'cursor>(
        self,
        ctx: &mut ExtractContext,
        it: &mut ExtractFieldIterator<'cursor, 'tree>,
        source: &[u8],
        leaf_fn: E::LeafFn,
    ) -> Result<O::Output, ExtractError<'tree>>
    where
        'tree: 'cursor,
    {
        todo!()
    }
}

/// Map for `#[with(...)]`
pub struct WithLeaf<L, F> {
    _phantom: std::marker::PhantomData<L>,
    _f: std::marker::PhantomData<F>,
}

impl<'tree, L: 'static, F> Extract<'tree> for WithLeaf<L, F>
where
    F: FnOnce(&str) -> L,
{
    type LeafFn = F;
    type Output = L;

    fn extract(
        ctx: &mut ExtractContext,
        node: Option<Node>,
        source: &[u8],
        leaf_fn: Self::LeafFn,
    ) -> Result<Self::Output, ExtractError<'tree>> {
        let node = match node {
            Some(n) => n,
            None => return Err(ExtractError::missing_node(ctx)),
        };
        let text = node.utf8_text(source).unwrap();
        Ok(leaf_fn(text))
    }
}

// Common implementations for various types.

impl<'tree> Extract<'tree> for () {
    type LeafFn = ();
    type Output = ();
    fn extract(
        _ctx: &mut ExtractContext,
        _node: Option<Node>,
        _source: &[u8],
        _l: (),
    ) -> Result<(), ExtractError<'tree>> {
        Ok(())
    }
}

impl<'tree, T: Extract<'tree>> Extract<'tree> for Option<T> {
    type LeafFn = T::LeafFn;
    type Output = Option<T::Output>;
    fn extract(
        ctx: &mut ExtractContext,
        node: Option<Node>,
        source: &[u8],
        l: T::LeafFn,
    ) -> Result<Option<T::Output>, ExtractError<'tree>> {
        node.map(|n| T::extract(ctx, Some(n), source, l))
            .transpose()
    }

    fn extract_field<'cursor>(
        ctx: &mut ExtractContext,
        it: &mut ExtractFieldIterator<'cursor, 'tree>,
        source: &[u8],
        l: T::LeafFn,
    ) -> Result<Option<T::Output>, ExtractError<'tree>>
    where
        'tree: 'cursor,
    {
        if it.current_node().is_some() {
            Ok(Some(T::extract_field(ctx, it, source, l)?))
        } else {
            it.advance_state()?;
            Ok(None)
        }
    }
}

impl<'tree, T: Extract<'tree>> Extract<'tree> for Box<T> {
    type LeafFn = T::LeafFn;
    type Output = Box<T::Output>;
    fn extract(
        ctx: &mut ExtractContext,
        node: Option<Node>,
        source: &[u8],
        l: Self::LeafFn,
    ) -> Result<Self::Output, ExtractError<'tree>> {
        Ok(Box::new(T::extract(ctx, node, source, l)?))
    }

    fn extract_field<'cursor>(
        ctx: &mut ExtractContext,
        it: &mut ExtractFieldIterator<'cursor, 'tree>,
        source: &[u8],
        l: Self::LeafFn,
    ) -> Result<Self::Output, ExtractError<'tree>>
    where
        'tree: 'cursor,
    {
        Ok(Box::new(T::extract_field(ctx, it, source, l)?))
    }
}

impl<'tree, T: Extract<'tree>> Extract<'tree> for Vec<T>
where
    T::LeafFn: Clone,
{
    type LeafFn = T::LeafFn;
    type Output = Vec<T::Output>;
    fn extract(
        _ctx: &mut ExtractContext,
        node: Option<Node>,
        _source: &[u8],
        _l: Self::LeafFn,
    ) -> Result<Self::Output, ExtractError<'tree>> {
        match node {
            None => Ok(vec![]),
            _ => panic!("Cannot be implemented on Vec"),
        }
    }

    fn extract_field<'cursor>(
        ctx: &mut ExtractContext,
        it: &mut ExtractFieldIterator<'cursor, 'tree>,
        source: &[u8],
        leaf_fn: Self::LeafFn,
    ) -> Result<Self::Output, ExtractError<'tree>>
    where
        'tree: 'cursor,
    {
        let mut out = vec![];
        let mut error = ExtractError::empty();
        while it.is_valid() {
            let n = it.current_node();
            // Try and parse the error specially.
            match T::extract_field(ctx, it, source, leaf_fn.clone()) {
                Ok(t) => out.push(t),
                Err(e) => error.merge(e),
            }
            if let Some(n) = n {
                ctx.last_idx = n.end_byte();
                ctx.last_pt = n.end_position();
            }
        }
        error.prop()?;
        Ok(out)
    }
}

macro_rules! extract_from_str {
    ($t:ty) => {
        impl<'tree> Extract<'tree> for $t {
            type LeafFn = ();
            type Output = $t;
            fn extract(
                ctx: &mut ExtractContext,
                node: Option<Node>,
                source: &[u8],
                _l: (),
            ) -> Result<Self, ExtractError<'tree>> {
                let node = match node {
                    Some(n) => n,
                    None => {
                        return Err(ExtractError::missing_node(ctx));
                    }
                };
                let text = node.utf8_text(source).expect("No text found for node");
                match text.parse() {
                    Ok(t) => Ok(t),
                    Err(e) => Err(ExtractError::type_conversion(ctx, node, e)),
                }
            }
        }
    };
}

extract_from_str!(u8);
extract_from_str!(i8);
extract_from_str!(u16);
extract_from_str!(i16);
extract_from_str!(u32);
extract_from_str!(i32);
extract_from_str!(u64);
extract_from_str!(i64);
// NOTE: These two may not work as intended due to rounding issues.
extract_from_str!(f32);
extract_from_str!(f64);
// Sort of silly, but keeps it general.
extract_from_str!(String);

macro_rules! extract_for_tuple {
    ($($t:ident),*) => {
       impl<'tree, $($t: Extract<'tree, Output = $t>),*> Extract<'tree> for ($($t),*)
           where
               $(<$t as Extract<'tree>>::LeafFn: Default),*
       {
           type LeafFn = ();
           type Output = Self;
           fn extract(
               _ctx: &mut ExtractContext,
               _node: Option<Node>,
               _source: &[u8],
               _l: (),
           ) -> Result<Self, ExtractError<'tree>> {
               panic!("Cannot be implemented on tuples")
           }

           fn extract_field<'cursor>(
               ctx: &mut ExtractContext,
               it: &mut ExtractFieldIterator<'cursor, 'tree>,
               source: &[u8], _l: ()
           ) -> Result<Self, ExtractError<'tree>>
                where 'tree: 'cursor {
               // NOTE: Nested tuples are not supported as it stands.
               log::debug!("extract_field on tuple");
               Ok((
                   $(
                       $t::extract_field(ctx, it, source, Default::default())?
                    ),*
               ))
           }
       }
    };
}

extract_for_tuple!(T1, T2);
extract_for_tuple!(T1, T2, T3);
extract_for_tuple!(T1, T2, T3, T4);
extract_for_tuple!(T1, T2, T3, T4, T5);
extract_for_tuple!(T1, T2, T3, T4, T5, T6);
extract_for_tuple!(T1, T2, T3, T4, T5, T6, T7);
extract_for_tuple!(T1, T2, T3, T4, T5, T6, T7, T8);

// Good enough, can maybe generate all of these with a macro if we are clever enough.

// Would like this to extract optionals specifically if they exist - probably means if a node is
// present then it is true. Might be too magic though.
// impl Extract<bool> for bool {
//     type LeafFn = ();
//     fn extract(
//             node: Option<tree_sitter::Node>,
//             source: &[u8],
//             last_idx: usize,
//             leaf_fn: Option<&Self::LeafFn>,
//         ) -> bool {
//     }
// }
