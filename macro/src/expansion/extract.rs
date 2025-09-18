use crate::errors::IteratorExt;
use crate::expansion::rule_def::ParamOrField;
use crate::expansion::to_snake_case;
use crate::inputs::{TsInput, sitter_attr_matches, wrap_leaf_type};
use proc_macro2::{Ident, Span};
use quote::quote;
use std::collections::HashSet;
use syn::spanned::Spanned;
use syn::{
    Attribute, Error, Expr, Field, FieldMutability, FieldValue, Fields, Member, Token, Type,
    Visibility, parse_quote,
};

fn gen_field_extract(ident_str: Option<&str>, leaf: Field) -> syn::Result<Expr> {
    let leaf_type = &leaf.ty;

    let leaf_attr = leaf
        .attrs
        .iter()
        .find(|attr| sitter_attr_matches(attr, "leaf"));

    let transform = leaf
        .attrs
        .iter()
        .find(|attr| sitter_attr_matches(attr, "transform") || sitter_attr_matches(attr, "with"));

    if transform.is_some() && leaf_attr.is_none() {
        return Err(Error::new(leaf.span(), "Cannot transform non-leaf nodes"));
    }

    let (ident_str, mut should_skip) = match ident_str {
        Some(n) => (n, false),
        None => ("", true),
    };

    let text_attr = leaf
        .attrs
        .iter()
        .find(|attr| sitter_attr_matches(attr, "text"));
    if let Some(text_attr) = text_attr {
        if let Some(attr) = leaf_attr {
            return Err(Error::new(
                attr.span(),
                "Cannot use leaf and text at the same time",
            ));
        }
        let text_input = text_attr.parse_args::<TsInput>()?;
        text_input.evaluate()?;
        should_skip = true;
    }

    if should_skip {
        // TODO: Handle this correctly.
        return Ok(parse_quote!({
            ::rust_sitter::__private::skip_text(state, #ident_str)?;
            Ok::<_, ::rust_sitter::extract::ExtractError>(())
        }));
    }

    let leaf_input = leaf_attr.map(|a| a.parse_args::<TsInput>()).transpose()?;
    // But for now, we just evaluate it to make sure it works correctly.
    if let Some(leaf_input) = leaf_input {
        leaf_input.evaluate()?;
    }

    let extractor: Expr = parse_quote!(::rust_sitter::extract::BaseExtractor::default());

    let (leaf_type, leaf_fn): (Type, Expr) = match transform {
        Some(closure) => {
            let closure = closure.parse_args::<Expr>()?;
            let non_leaf = HashSet::from(["Spanned", "Box", "Option", "Result"]);
            let ty = wrap_leaf_type(leaf_type, &non_leaf);
            (ty, closure)
        }
        None => (leaf_type.clone(), parse_quote!(())),
    };

    // let extract_state = rule_def_to_extract(rule)?;


    let extract_state: Expr = parse_quote!(::rust_sitter::__private::ExtractStructState {
        struct_name,
        cursor: Some(parent_cursor),
        has_children,
        last_idx: node.start_byte(),
        last_pt: node.start_position(),
        // error: ExtractError::empty(),
    });

    let field_context: Expr = parse_quote!(::rust_sitter::__private::ExtractFieldContext::new(0,
        false,
        |_| #extract_state)
    );

    // extractor: E,
    // leaf_fn: T::LeafFn,
    // state: &mut ExtractStructState<'tree>,
    // field_context: ExtractFieldContext,
    // source: &'tree [u8],
    // field_name: &'static str,
    Ok(parse_quote! {
        ::rust_sitter::__private::extract_field::<#leaf_type, _>(#extractor, #leaf_fn, &mut #extract_state, #field_context,  source, #ident_str)
    })
}

pub fn gen_struct_or_variant_extract(
    fields: Fields,
    variant_ident: Option<Ident>,
    containing_type: Ident,
    container_attrs: Vec<Attribute>,
) -> syn::Result<Expr> {
    let children_parsed = if fields == Fields::Unit {
        let expr = {
            let dummy_field = Field {
                attrs: container_attrs,
                vis: Visibility::Inherited,
                mutability: FieldMutability::None,
                ident: None,
                colon_token: None,
                ty: Type::Verbatim(quote!(())), // unit type.
            };
            let ident_str = if variant_ident.is_some() {
                Some("unit")
            } else {
                None
            };
            gen_field_extract(ident_str, dummy_field)?
        };
        vec![ParamOrField::Param(expr)]
    } else {
        fields
            .iter()
            .enumerate()
            .map(|(i, field)| {
                let expr = if let Some(skip_attrs) = field
                    .attrs
                    .iter()
                    .find(|attr| sitter_attr_matches(attr, "skip"))
                {
                    skip_attrs.parse_args::<Expr>()?
                } else {
                    let ident_str = field
                        .ident
                        .as_ref()
                        .map(|v| to_snake_case(&v.to_string()))
                        .unwrap_or(format!("field_{i}"));
                    gen_field_extract(Some(&ident_str), field.clone())?
                };

                let field = if let Some(field_name) = &field.ident {
                    ParamOrField::Field(FieldValue {
                        attrs: vec![],
                        member: Member::Named(field_name.clone()),
                        colon_token: Some(Token![:](Span::call_site())),
                        expr,
                    })
                } else {
                    ParamOrField::Param(expr)
                };
                Ok(field)
            })
            .sift::<Vec<ParamOrField>>()?
    };

    let construct_name = match variant_ident {
        Some(ident) => quote! {
            #containing_type::#ident
        },
        None => quote! {
            #containing_type
        },
    };

    match &fields {
        Fields::Unit => {
            let ParamOrField::Param(ref expr) = children_parsed[0] else {
                unreachable!()
            };

            Ok(parse_quote! {
                {
                    #expr?;
                    Ok(#construct_name)
                }
            })
        }
        Fields::Named(_) => Ok(parse_quote! {
            Ok(#construct_name {
                #(#children_parsed?),*
            })
        }),
        Fields::Unnamed(_) => Ok(parse_quote! {
            Ok(#construct_name(
                #(#children_parsed?),*
            ))
        }),
    }
}

// fn rule_def_to_extract(def: &RuleDef) -> syn::Result<proc_macro2::TokenStream> {
//     let mut states = vec![];
//     // Handle if the top level rule is itself optional.
//     let optional = if let Some(def) = def.as_optional() {
//         // Don't propagate the optional to all the inner states.
//         rule_def_add_state(def, false, &mut states);
//         true
//     } else {
//         rule_def_add_state(def, false, &mut states);
//         false
//     };
//     let num_states = states.len() as u32;
//     let states = states.into_iter().enumerate().map(|(state, value)| {
//         let state = state as u32;
//         quote! {
//             #state => #value,
//         }
//     });
//     Ok(quote! {
//         ::rust_sitter::extract::ExtractFieldContext::new(#num_states, #optional, |state| {
//             match state {
//                 #(#states)*
//                 #num_states => ::rust_sitter::extract::ExtractFieldState::Complete,
//                 _ => ::rust_sitter::extract::ExtractFieldState::Overflow,
//             }
//         })
//     })
// }

// fn rule_def_add_state(def: &RuleDef, optional: bool, states: &mut Vec<proc_macro2::TokenStream>) {
//     let s = match def {
//         RuleDef::SYMBOL { name } => {
//             // This `grammar` is local to the particular macro expansion and does not include other
//             // grammars. If it exists here, then we need to return a special state which embeds the
//             // inner state within it.
//             quote! {
//                 ::rust_sitter::extract::ExtractFieldState::Str(#name, true, #optional)
//             }
//         }
//         RuleDef::STRING { value } => {
//             quote! {
//                 ::rust_sitter::extract::ExtractFieldState::Str(#value, false, #optional)
//             }
//         }
//         RuleDef::BLANK => return,
//         // Not sure what we get here, let's just assume the string is enough though.
//         RuleDef::PATTERN { .. } => {
//             // It is not possible to have these in direct field extractions, actually. A quirk of
//             // tree-sitter, they are always set to `.visible = false`. Maybe we can create a PR
//             // where PATTERNs can be exposed if they are wrapped in a FIELD.
//             return;
//         }
//         RuleDef::CHOICE { members } => {
//             // Special handle the optional case.
//             if let Some(value) = def.as_optional() {
//                 return rule_def_add_state(value, true, states);
//             } else {
//                 // Returns all choice values in a set.
//                 // Note, that so far this works, however, I think it will fail if we have a tuple
//                 // embedded in here from a local `grammar` rule.
//                 let strs = members.iter().map(|s| match s {
//                     RuleDef::STRING { value } => quote! { (#value, false) },
//                     RuleDef::SYMBOL { name } => quote! { (#name, true) },
//                     _ => panic!("CHOICE cannot use {s:#?} currently"),
//                 });
//                 quote! {
//                     ::rust_sitter::extract::ExtractFieldState::Choice(&[#(#strs),*], #optional)
//                 }
//             }
//         }
//         // TODO: Handle subfields appropriately?
//         RuleDef::FIELD { name: _, content } => {
//             return rule_def_add_state(content, optional, states);
//         }
//         RuleDef::SEQ { members } => {
//             return members
//                 .iter()
//                 .for_each(|def| rule_def_add_state(def, optional, states));
//         }
//         RuleDef::PREC_DYNAMIC { value: _, content }
//         | RuleDef::PREC_LEFT { value: _, content }
//         | RuleDef::PREC_RIGHT { value: _, content }
//         | RuleDef::PREC { value: _, content }
//         | RuleDef::TOKEN { content }
//         | RuleDef::IMMEDIATE_TOKEN { content } => {
//             return rule_def_add_state(content, optional, states);
//         }
//         RuleDef::ALIAS { .. } => unreachable!("ALIAS not supported in this context"),
//         RuleDef::REPEAT { content } => {
//             // In the REPEAT case we only ever generate a rule that looks like this:
//             // seq($.rule, repeat($.sep, $.rule)),
//             // so we will have pushed all of the elements of `$.rule` already into the extraction
//             // state. We just need to insert a `REPEAT` then on the first token.
//             let seq = content.as_seq().expect("REPEAT was not a sequence");
//             let repeat_rule = match seq {
//                 [rule, _] => rule,
//                 _ => panic!("REPEAT had more than two rules"),
//             };
//             // Technically we support anything here as the first rule - it could be a sequence,
//             // etc. but practically it is only ever literal strings. Maybe SYMBOL. So we will only
//             // support those for now.
//             let (value, named) = match repeat_rule {
//                 RuleDef::SYMBOL { name } => (name, true),
//                 RuleDef::STRING { value } => (value, false),
//                 _ => panic!("sep_by can only use SYMBOL or STRING currently"),
//             };
//             quote! {
//                 ::rust_sitter::extract::ExtractFieldState::Repeat(#value, #named)
//             }
//         }
//         RuleDef::REPEAT1 { content } => match &**content {
//             RuleDef::SEQ { members } => {
//                 let repeat_rule = match members.as_slice() {
//                     [rule, _] => rule,
//                     _ => panic!("REPEAT1 had more than two rules"),
//                 };
//                 let (value, named) = match repeat_rule {
//                     RuleDef::SYMBOL { name } => (name, true),
//                     RuleDef::STRING { value } => (value, false),
//                     _ => panic!("sep_by can only use SYMBOL or STRING currently"),
//                 };
//                 quote! {
//                     ::rust_sitter::extract::ExtractFieldState::Repeat(#value, #named)
//                 }
//             }
//             RuleDef::FIELD { name: _, content } => {
//                 // Add all the inner states of the REPEAT1, then conclude with a repeat state.
//                 // Note, that currently we don't support inner repeats, although we could, it would
//                 // look like a tuple (e.g. `(u32, Vec<Expr>, ())`), and to support that we just
//                 // need the repeat enum to hold the state it should return to instead of just
//                 // returning to zero. It also will need to know when the field ends - that is, it
//                 // would need to check that the first value isn't the repeat value.
//                 rule_def_add_state(content, optional, states);
//                 quote! {
//                     ::rust_sitter::extract::ExtractFieldState::Repeat1
//                 }
//             }
//             _ => panic!("Unsupported input in REPEAT1"),
//         },
//         RuleDef::RESERVED { .. } => unreachable!("RESERVED not supported in this context"),
//     };
//
//     states.push(s);
// }
