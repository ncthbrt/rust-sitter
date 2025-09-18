use itertools::Itertools;
use proc_macro2::Ident;
use quote::quote;
use syn::spanned::Spanned;
use syn::{
    DeriveInput, Error, Expr, ExprArray, ExprLit, ExprMacro, ExprMatch, ImplItemFn, ItemEnum,
    ItemImpl, Token, parse_macro_input, parse_quote, parse2,
};

mod errors;
pub(crate) mod expansion;
mod inputs;

use crate::expansion::{RuleDerive, expand_language, to_snake_case};

/// Constructs a new vec1
#[proc_macro]
pub fn vec1(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let expr: ExprMacro = parse_macro_input!(input);
    let inner: ExprArray = parse2(expr.mac.tokens)
        .map_err(|err| err.into_compile_error())
        .unwrap();
    if inner.elems.is_empty() {
        return Error::new(
            inner.span(),
            "Expected at least one element to create a vec1",
        )
        .into_compile_error()
        .into();
    }

    let fst = inner.elems[0].clone();
    let rest = inner.elems.into_iter().skip(1);
    let mut punc: syn::punctuated::Punctuated<Expr, Token![,]> = syn::punctuated::Punctuated::new();
    for item in rest.into_iter() {
        punc.push(item);
    }
    quote!(::rust_sitter::vec_1::Vec1::from_items(#fst,std::vec::Vec::from(#punc))).into()
}
// // TODO: Make a direct grammar function...
// This would allow us to write something like:
// struct Function {
//      name: String,
//      inputs: Vec<Input>,
// }
// grammar! {
//  rule: seq("function", $.ident, "(", repeat($.input), ")") -> |id, inputs| Function { name,
//  inputs: inputs.into() };
//
//  ident: /re/;
//  input: seq($.ident, ":", $.ident);
//
// }
// #[proc_macro]
// pub fn grammar(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
//     grammar::parse_grammar_macro(input)
// }

#[proc_macro_derive(NamedPrecedence)]
pub fn derive_named_precedence(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let item: ItemEnum = parse_macro_input!(input as ItemEnum);
    let ident = item.ident;
    let (variant_idents_and_names, errs): (Vec<(Ident, String)>, Vec<Error>) = item
        .variants
        .iter()
        .map(|variant| {
            if variant.fields.len() > 0 {
                return Err(Error::new(
                    variant.span(),
                    "To derive a `NamedPrecedence`, please specify variants with zero fields",
                ));
            };
            Ok((
                variant.ident.clone(),
                to_snake_case(&variant.ident.to_string()),
            ))
        })
        .partition_result();
    if errs.len() > 0 {
        return errs[0].clone().into_compile_error().into();
    };

    let mut variants_arr_expr: ExprArray = parse_quote!([]);
    let mut match_variant_name_expr: ExprMatch = parse_quote!(match self {});
    let mut item_impl: ItemImpl = parse_quote!(
        impl #ident {
        }
    );
    for (variant_ident, name) in variant_idents_and_names {
        let const_name_ident = Ident::new(
            &format!("VALUE_{}", &name.to_uppercase()),
            variant_ident.span(),
        );
        let name: ExprLit = parse_quote!(#name);
        item_impl
            .items
            .push(parse_quote!(const #const_name_ident: &'static str = &#name;));
        variants_arr_expr
            .elems
            .push(parse_quote!(Self::#variant_ident));
        let match_arm = parse_quote!(Self::#variant_ident => Self::#const_name_ident);
        match_variant_name_expr.arms.push(match_arm);
    }
    item_impl
        .items
        .push(parse_quote!(const VALUES: ::std::vec::Vec<Self> = ::std::vec::Vec::from(&#variants_arr_expr);));

    quote! {
        #item_impl

        impl ::rust_sitter::named_precedence::NamedPrecedence for #ident {
            fn ordered_values() -> &Vec<Self> {
                Self::VALUES
            }

            fn get_name(&self) -> &'static str {
                #match_variant_name_expr
            }
        }
    }
    .into()
}

#[proc_macro_derive(
    Rule,
    attributes(
        rule,
        // Child
        leaf,
        text,
        prec,
        prec_left,
        prec_right,
        prec_dynamic,
        with,
        transform,
        sep_by,
        // Helper!
        sep_by1,
        skip,
    )
)]
pub fn derive_rule(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input: DeriveInput = parse_macro_input!(input);
    fn _derive(input: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
        let mut derive = RuleDerive::from_derive_input_known(input.clone())?;
        let rule_def = expansion::rule_def::gen_rule_def(&mut derive)?;
        let ident = input.ident;
        let name = &derive
            .params
            .rule
            .and_then(|x| x.name)
            .map(|x| x.1)
            .unwrap_or_else(|| to_snake_case(&ident.to_string()));

        let mut discover_fn: ImplItemFn = parse_quote!(
            fn discover_named_child_rule_definitions(
                mut result: ::rust_sitter::grammar::IndexMap<
                    &'static str,
                    ::rust_sitter::grammar::RuleDef,
                >,
            ) -> ::rust_sitter::grammar::IndexMap<&'static str, ::rust_sitter::grammar::RuleDef>
            {
                result
            }
        );
        let named_rule_impl: ItemImpl = parse_quote!(
            impl ::rust_sitter::rule::NamedRule for #ident {
                const RULE_NAME: &'static str = &#name;

                fn get_rule_name() -> Option<&'static str> {
                    Some(<Self as ::rust_sitter::rule::NamedRule>::RULE_NAME)
                }

                fn get_rule_definitions(
                    mut result: ::rust_sitter::grammar::IndexMap<&'static str, ::rust_sitter::grammar::RuleDef>,
                ) -> ::rust_sitter::grammar::IndexMap<&'static str, ::rust_sitter::grammar::RuleDef> {
                    let definition: ::rust_sitter::grammar::RuleDef = <Self as ::rust_sitter::rule::Rule>::get_rule_definition();
                    if let None = result.insert(<Self as ::rust_sitter::rule::NamedRule>::RULE_NAME, definition.clone()) {
                        <Self as ::rust_sitter::rule::Rule>::discover_named_child_rule_definitions(result)
                    } else {
                        result
                    }
                }
            }
        );
        let rule_impl: ItemImpl = parse_quote!(
            impl ::rust_sitter::rule::Rule for #ident {
                #[cfg(feature = "grammar")]
                fn get_rule_definition() -> ::rust_sitter::grammar::RuleDef {
                    #rule_def
                }

                #[cfg(feature = "grammar")]
                #discover_fn
            }
        );
        // let extract_impl: syn::Result<ItemImpl> = match input.data {
        //     Data::Struct(DataStruct { fields, .. }) => {
        //         // let extract_expr = expansion::extract::gen_struct_or_variant_extract(
        //         //     fields.clone(),
        //         //     None,
        //         //     ident.clone(),
        //         //     attrs.clone(),
        //         // )?;
        //
        //         let extract_expr: Expr =
        //             parse_quote!(Err(::rust_sitter::error::ExtractError::empty()));
        //         let extract_impl: ItemImpl = parse_quote!(
        //             impl ::rust_sitter::Extract for #ident {
        //                 type Output = Self;
        //                 type LeafFn = ();
        //                 #[allow(non_snake_case)]
        //                 fn extract<'tree>(
        //                     ctx: &mut ::rust_sitter::extract::ExtractContext,
        //                     node: ::std::option::Option<::rust_sitter::tree_sitter::Node<'tree>>,
        //                     source: &[u8],
        //                     _l: Self::LeafFn,
        //                 ) -> Result<Self, ::rust_sitter::extract::ExtractError<'tree>> {
        //                     let node = node.ok_or_else(|| {
        //                         ::rust_sitter::error::ExtractError::missing_node(ctx)
        //                     })?;
        //                     #extract_expr
        //                 }
        //             }
        //         );
        //         Ok(extract_impl)
        //     }
        //     Data::Enum(DataEnum { variants, .. }) => {
        //         let match_cases: Vec<Arm> = variants
        //             .iter()
        //             .map(|v| {
        //                 let variant_path = format!("{}_{}", ident, v.ident);
        //
        //                 let extract_expr = expansion::extract::gen_struct_or_variant_extract(
        //                     v.fields.clone(),
        //                     Some(v.ident.clone()),
        //                     ident.clone(),
        //                     v.attrs.clone(),
        //                 )?;
        //                 Ok(parse_quote!(
        //                     #variant_path => return #extract_expr
        //                 ))
        //             })
        //             .sift::<Vec<Arm>>()?;
        //
        //         let enum_name = &ident;
        //         let extract_impl: ItemImpl = parse_quote! {
        //             impl ::rust_sitter::Extract for #enum_name {
        //                 type Output = Self;
        //                 type LeafFn = ();
        //                 #[allow(non_snake_case)]
        //                 fn extract<'tree>(
        //                     ctx: &mut ::rust_sitter::extract::ExtractContext,
        //                     node: Option<::rust_sitter::tree_sitter::Node<'tree>>,
        //                     source: &[u8],
        //                     _l: Self::LeafFn,
        //                 ) -> Result<Self, ::rust_sitter::extract::ExtractError<'tree>> {
        //                     let node = node.ok_or_else(|| {
        //                         ::rust_sitter::error::ExtractError::missing_node(ctx)
        //                     })?;
        //
        //                     let mut cursor = node.walk();
        //                     if !cursor.goto_first_child() {
        //                         return Err(::rust_sitter::error::ExtractError::missing_node(ctx));
        //                     }
        //                     loop {
        //                         let node = cursor.node();
        //                         match node.kind() {
        //                             #(#match_cases),*,
        //                             k => if !cursor.goto_next_sibling() {
        //                                 return Err(::rust_sitter::error::ExtractError::missing_enum(ctx));
        //                             }
        //                         }
        //                     };
        //                 }
        //             }
        //         };
        //         Ok(extract_impl)
        //     }
        //     Data::Union(_) => return Err(Error::new(ident.span(), "Union types not supported")),
        // };
        // let extract_impl = extract_impl?;
        // #extract_impl
        Ok(quote!(
            #rule_impl

            #named_rule_impl
        ))
    }

    _derive(input)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[proc_macro_derive(Language, attributes(language))]
pub fn derive_language(input: proc_macro::TokenStream) -> proc_macro::TokenStream {
    let input: DeriveInput = parse_macro_input!(input);
    expand_language(input.clone())
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[cfg(test)]
mod tests {
    use std::fs::File;
    use std::io::{Read, Write};
    use std::process::Command;

    use quote::ToTokens;
    use syn::{ItemMod, ItemType, Result, parse_macro_input, parse_quote};
    use tempfile::tempdir;

    fn rustfmt_code(code: &str) -> String {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("temp.rs");
        let mut file = File::create(file_path.clone()).unwrap();

        writeln!(file, "{code}").unwrap();
        drop(file);

        Command::new("rustfmt")
            .arg(file_path.to_str().unwrap())
            .spawn()
            .unwrap()
            .wait()
            .unwrap();

        let mut file = File::open(file_path).unwrap();
        let mut data = String::new();
        file.read_to_string(&mut data).unwrap();
        drop(file);
        dir.close().unwrap();
        data
    }

    #[test]
    fn enum_transformed_fields() -> Result<()> {
        let items: ItemMod = parse_quote! {
            mod language {
                    #[derive(rust_sitter::Rule)]
                    #[derive(rust_sitter::Language)]
                    pub enum Expression {
                        Number(
                            #[leaf(re(r"\d+"))]
                            i32
                        ),
                    }
            }
        };
        insta::assert_snapshot!(rustfmt_code(&items.to_token_stream().to_string()));

        Ok(())
    }

    #[test]
    fn enum_recursive() -> Result<()> {
        let items: ItemMod = (parse_quote! {
            mod grammar {
                #[derive(rust_sitter::Rule)]
                #[derive(rust_sitter::Language)]
                pub enum Expression {
                    Number(
                        #[leaf(re(r"\d+"))]
                        i32
                    ),
                    Neg(
                        #[leaf("-")]
                        (),
                        Box<Expression>
                    ),
                }
            }
        });
        insta::assert_snapshot!(rustfmt_code(&items.to_token_stream().to_string()));

        Ok(())
    }

    #[test]
    fn enum_prec_left() -> Result<()> {
        let items: ItemMod = parse_quote! {
            mod grammar {
                #[derive(rust_sitter::Rule)]
                #[derive(rust_sitter::Language)]
                pub enum Expression {
                    Number(
                        #[leaf(pattern(r"\d+"))]
                        i32
                    ),
                    #[prec_left(1)]
                    Sub(
                        Box<Expression>,
                        #[leaf("-")]
                        (),
                        Box<Expression>
                    ),
                }
            }
        };
        insta::assert_snapshot!(rustfmt_code(&items.to_token_stream().to_string()));

        Ok(())
    }

    #[test]
    fn struct_extra() -> Result<()> {
        let items: ItemMod = parse_quote! {
            mod grammar {
                #[derive(rust_sitter::Rule)]
                #[derive(rust_sitter::Language)]
                pub enum Expression {
                    Number(
                        #[leaf(re(r"\d+"))] i32,
                    ),
                }

                #[derive(Rule)]
                #[extra]
                struct Whitespace {
                    #[leaf(pattern(r"\s"))]
                    _whitespace: (),
                }
            }
        };
        insta::assert_snapshot!(rustfmt_code(&items.to_token_stream().to_string()));

        Ok(())
    }

    #[test]
    fn grammar_unboxed_field() -> Result<()> {
        let items: ItemMod = parse_quote! {
            mod grammar {
                #[derive(rust_sitter::Rule)]
                #[derive(rust_sitter::Language)]
                pub struct Language {
                    e: Expression,
                }

                #[derive(rust_sitter::Rule)]
                pub enum Expression {
                    Number(
                        #[leaf(re(r"\d+"))]
                        i32
                    ),
                }
            }
        };
        insta::assert_snapshot!(rustfmt_code(&items.to_token_stream().to_string()));

        Ok(())
    }

    #[test]
    fn struct_repeat() -> Result<()> {
        let items: ItemMod = parse_quote! {
            mod grammar {
                #[derive(rust_sitter::Rule)]
                #[language]
                pub struct NumberList {
                    numbers: Vec<Number>,
                }

                #[derive(rust_sitter::Rule)]
                pub struct Number {
                    #[leaf(re(r"\d+"))]
                    v: i32
                }

                #[derive(rust_sitter::Rule)]
                #[extra]
                struct Whitespace {
                    #[leaf(pattern(r"\s"))]
                    _whitespace: (),
                }
            }
        };
        insta::assert_snapshot!(rustfmt_code(&items.to_token_stream().to_string()));
        Ok(())
    }

    #[test]
    fn struct_optional() -> Result<()> {
        let items: ItemMod = parse_quote! {
            mod grammar {
                #[derive(rust_sitter::Rule)]
                #[language]
                pub struct Language {
                    #[leaf(re(r"\d+"))]
                    v: Option<i32>,
                    t: Option<Number>,
                }

                #[derive(rust_sitter::Rule)]
                pub struct Number {
                    #[leaf(re(r"\d+"))]
                    v: i32
                }
            }
        };
        insta::assert_snapshot!(rustfmt_code(&items.to_token_stream().to_string()));

        Ok(())
    }

    #[test]
    fn enum_with_unamed_vector() -> Result<()> {
        let items: ItemMod = parse_quote! {
            mod grammar {
                #[derive(rust_sitter::Rule)]
                pub struct Number {
                        #[leaf(re(r"\d+"))]
                        value: u32
                }

                #[derive(rust_sitter::Rule)]
                #[language]
                pub enum Expr {
                    Numbers(
                        #[repeat1]
                        Vec<Number>
                    )
                }
            }
        };
        insta::assert_snapshot!(rustfmt_code(&items.to_token_stream().to_string()));

        Ok(())
    }

    #[test]
    fn enum_with_named_field() -> Result<()> {
        let items: ItemMod = parse_quote! {
            mod grammar {
                #[derive(rust_sitter::Rule)]
                #[language]
                pub enum Expr {
                    Number(
                            #[leaf(pattern(r"\d+"))]
                            u32
                    ),
                    Neg {
                        #[leaf("!")]
                        _bang: (),
                        value: Box<Expr>,
                    }
                }
            }
        };
        insta::assert_snapshot!(rustfmt_code(&items.to_token_stream().to_string()));

        Ok(())
    }

    #[test]
    fn spanned_in_vec() -> Result<()> {
        let items: ItemMod = parse_quote! {
            mod grammar {
                use rust_sitter::{Rule, Spanned};

                #[derive(Rule)]
                #[derive(Language)]
                pub struct NumberList {
                    numbers: Vec<Spanned<Number>>,
                }

                #[derive(Rule)]
                pub struct Number {
                    #[leaf(re(r"\d+"))]
                    v: i32
                }

                #[derive(Rule)]
                #[extra]
                struct Whitespace {
                    #[leaf(pattern(r"\s"))]
                    _whitespace: (),
                }
            }
        };
        insta::assert_snapshot!(rustfmt_code(&items.to_token_stream().to_string()));

        Ok(())
    }
}
