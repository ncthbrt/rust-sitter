use crate::expansion::{RuleDerive, RuleMacroDef, to_snake_case};
use crate::inputs::{
    LanguageExpr, RuleExpr, TsInput, filter_inner_type, sitter_attr_matches,
    try_extract_inner_type, type_is_unit,
};
use itertools::Itertools;
use proc_macro2::Span;
use quote::ToTokens;
use std::collections::HashSet;
use std::vec::Vec;
use syn::spanned::Spanned;
use syn::*;

pub enum ParamOrField {
    Param(Expr),
    Field(FieldValue),
}

impl ToTokens for ParamOrField {
    fn to_tokens(&self, tokens: &mut proc_macro2::TokenStream) {
        match self {
            ParamOrField::Param(expr) => expr.to_tokens(tokens),
            ParamOrField::Field(field) => field.to_tokens(tokens),
        }
    }
}

/// Returns an [Expr] representing a [RuleDef] for this derived [Rule].
pub fn gen_rule_def(input: &RuleDerive) -> Result<Expr> {
    let ident = input.ident.to_owned();
    let rule_expr = input.params.rule.clone();
    let rule_expr = rule_expr.unwrap_or_else(RuleExpr::new);
    let name = rule_expr
        .name
        .map(|(_, name)| name)
        .unwrap_or_else(|| to_snake_case(&ident.to_string()));

    if rule_expr.external.unwrap_or(false) {
        Ok(parse_quote!(RuleDef::SYMBOL { name: &#name }))
    } else {
        match &input.data {
            Data::Struct(DataStruct { fields, .. }) => {
                gen_struct_or_variant_rule_def(&input.attrs, fields.clone(), false)
            }
            Data::Enum(DataEnum { variants, .. }) => {
                let rules: Vec<Expr> = variants
                    .iter()
                    .map(|v| gen_struct_or_variant_rule_def(&v.attrs, v.fields.clone(), true))
                    .try_collect()?;

                let mut members: ExprArray = parse_quote!([]);
                for (variant, expr) in variants.iter().zip(rules) {
                    let ident = &variant.ident;
                    let field_name = to_snake_case(&ident.to_string());
                    members
                        .elems
                        .push(parse_quote!(::rust_sitter::grammar::RuleDef::FIELD {
                                name: &#field_name,
                                content: ::std::boxed::Box::new(#expr)
                        }));
                }

                let rule_def: Expr = parse_quote!(::rust_sitter::grammar::RuleDef::CHOICE { members: ::std::vec::Vec::from(&#members) });

                input.params.apply(rule_def)
            }
            Data::Union(_) => Err(Error::new(ident.span(), "Union not supported")),
        }
    }
}

fn gen_field_rule_def(
    ident_str: &str,
    leaf_type: Option<Type>,
    attrs: Vec<Attribute>,
) -> Result<(Expr, bool)> {
    let params = RuleMacroDef::new(attrs.as_slice())?;
    let leaf_attr = attrs.iter().find(|attr| sitter_attr_matches(attr, "leaf"));

    let text_attr = attrs.iter().find(|attr| sitter_attr_matches(attr, "text"));

    if let Some(leaf_attr) = leaf_attr
        && text_attr.is_some()
    {
        return Err(Error::new(
            leaf_attr.span(),
            "Cannot specify leaf and text at the same time",
        ));
    }

    if let Some(text) = text_attr {
        let input: TsInput = text.parse_args()?;
        return Ok((params.apply(input.evaluate()?)?, false));
    }

    let leaf_input: Option<TsInput> = leaf_attr.map(|a| a.parse_args()).transpose()?;

    let leaf_type = match leaf_type {
        Some(ty) => ty,
        None => {
            let Some(leaf_input) = leaf_input else {
                // TODO: Narrow the span
                return Err(Error::new(
                    Span::call_site(),
                    "Empty types must have a leaf or text attribute",
                ));
            };
            return Ok((params.apply(leaf_input.evaluate()?)?, false));
        }
    };
    let skip_over = HashSet::from(["Spanned", "Box", "Result"]);
    if type_is_unit(&leaf_type) {
        return if let Some(leaf_input) = leaf_input {
            Ok((params.apply(leaf_input.evaluate()?)?, true))
        } else {
            Err(Error::new(
                leaf_type.span(),
                "Expected a unit tuple to have a leaf",
            ))
        };
    }
    let (inner_type_vec, is_vec) = try_extract_inner_type(&leaf_type, "Vec", &skip_over);
    let (inner_type_vec, is_vec_1) = if is_vec {
        (inner_type_vec, false)
    } else {
        try_extract_inner_type(&leaf_type, "Vec1", &skip_over)
    };
    let inner_type_vec_is_unit = type_is_unit(&inner_type_vec);
    let (inner_type_option, is_option) = try_extract_inner_type(&leaf_type, "Option", &skip_over);
    let option_inner_type_is_unit = type_is_unit(&inner_type_option);
    if !is_vec_1 && !is_option && !is_vec {
        if let Some(input) = leaf_input {
            let result = input.evaluate()?;
            Ok((params.apply(result)?, is_option))
        } else {
            let symbol_name: Expr = match filter_inner_type(&leaf_type, &skip_over) {
                Type::Path(p) => {
                    Ok(parse_quote!(<#p as ::rust_sitter::rule::NamedRule>::RULE_NAME))
                }
                t => Err(Error::new(t.span(), "Expected a path")),
            }?;
            Ok((
                params.apply(
                    parse_quote!(::rust_sitter::grammar::RuleDef::SYMBOL { name: &#symbol_name }),
                )?,
                false,
            ))
        }
    } else if is_vec_1 || is_vec {
        let (field_expr, is_field_required) = gen_field_rule_def(
            ident_str,
            Some(inner_type_vec),
            leaf_attr.cloned().into_iter().collect(),
        )?;

        let (delimited_param, repeat_non_empty) = attrs
            .iter()
            .find_map(|attr| {
                if sitter_attr_matches(attr, "sep_by") {
                    Some((Some(attr), false))
                } else if sitter_attr_matches(attr, "sep_by1") {
                    Some((Some(attr), true))
                } else if sitter_attr_matches(attr, "repeat1") {
                    Some((None, true))
                } else {
                    None
                }
            })
            .unwrap_or((None, false));
        let delimited_param = delimited_param
            .map(|a| a.parse_args::<TsInput>())
            .transpose()?;

        let delimited_expr = delimited_param
            .as_ref()
            .map(|p| params.apply(p.evaluate()?))
            .transpose()?;

        let field_expr: Expr = if is_field_required {
            field_expr
        } else {
            parse_quote!(::rust_sitter::grammar::RuleDef::CHOICE {
                members: ::std::vec::Vec::from(&[::rust_sitter::grammar::RuleDef::BLANK, #field_expr])
            })
        };

        let vec_contents = if let Some(delimited_expr) = delimited_expr {
            let content: Expr = parse_quote!(::std::boxed::Box::new(
                ::rust_sitter::grammar::RuleDef::SEQ {
                    members: ::std::vec::Vec::from(&[#delimited_expr, #field_expr]),
                }
            ));
            let delimiter_rule: Expr = if is_field_required {
                parse_quote!(::rust_sitter::grammar::RuleDef::REPEAT1 { content: #content })
            } else {
                parse_quote!(::rust_sitter::grammar::RuleDef::REPEAT { content: #content })
            };
            parse_quote!(::rust_sitter::grammar::RuleDef::SEQ {
                members: ::std::vec::Vec::from([#field_expr, #delimiter_rule]),
            })
        } else {
            parse_quote!(
                ::rust_sitter::grammar::RuleDef::REPEAT1 {
                    // This FIELD is used only for the macro generation phase to distinguish between
                    // the two different types of REPEAT1.
                    content: ::std::boxed::Box::new(::rust_sitter::grammar::RuleDef::FIELD {
                        name: &#ident_str,
                        content: ::std::boxed::Box::new(#field_expr),
                    }),
                }
            )
        };
        let vec_contents = params.apply(vec_contents)?;

        Ok((vec_contents, !repeat_non_empty))
    } else {
        // is_option
        let (field_json, field_optional) =
            gen_field_rule_def(ident_str, Some(inner_type_option), attrs)?;

        if field_optional {
            return Err(Error::new(
                Span::call_site(),
                "Option<Option<_>> is not supported",
            ));
        }

        Ok((params.apply(field_json)?, true))
    }
}

fn gen_struct_or_variant_rule_def(
    attrs: &[Attribute],
    fields: Fields,
    is_variant: bool,
) -> Result<Expr> {
    fn gen_optional_field_rule_def(field: &Field, ident_str: String) -> Result<Expr> {
        let (field_contents, is_option) =
            gen_field_rule_def(&ident_str, Some(field.ty.clone()), field.attrs.clone())?;

        let core: Expr = parse_quote!(::rust_sitter::grammar::RuleDef::FIELD {
            name: &#ident_str,
            content: ::std::boxed::Box::new(#field_contents),
        });

        Ok(if is_option {
            parse_quote!(::rust_sitter::grammar::RuleDef::CHOICE {
                members: ::std::vec::Vec::from([::rust_sitter::grammar::RuleDef::BLANK, #core]),
            })
        } else {
            core
        })
    }

    let (children, errs): (Vec<_>, Vec<_>) = fields
        .iter()
        .enumerate()
        .filter_map(|(i, field)| {
            if field
                .attrs
                .iter()
                .any(|attr| sitter_attr_matches(attr, "skip"))
            {
                None
            } else {
                let ident_str = field
                    .ident
                    .as_ref()
                    .map(|v| v.to_string())
                    .unwrap_or(format!("item_{i}"));
                Some(gen_optional_field_rule_def(field, ident_str))
            }
        })
        .partition_result();
    let err = errs.into_iter().reduce(|mut acc, e| {
        acc.combine(e);
        acc
    });
    if let Some(err) = err {
        return Err(err);
    }

    let base_rule = match fields {
        Fields::Unit => {
            let (field_contents, _is_option) = gen_field_rule_def("unit", None, attrs.to_owned())?;
            if is_variant {
                parse_quote!(::rust_sitter::grammar::RuleDef::FIELD {
                    name: &"unit",
                    content: ::std::boxed::Box::new(#field_contents),
                })
            } else {
                field_contents
            }
        }
        _ => {
            let mut children_expr: ExprArray = parse_quote!([]);
            for child in children {
                children_expr.elems.push(child);
            }
            parse_quote!(::rust_sitter::grammar::RuleDef::SEQ { members: ::std::vec::Vec::from(&#children_expr) })
        }
    };

    RuleMacroDef::new(attrs)?.apply(base_rule)
}

#[derive(Debug)]
pub struct LanguageParams {
    pub language_expr: Option<LanguageExpr>,
}

impl LanguageParams {
    pub fn new(attrs: &[Attribute]) -> Result<Self> {
        let language_expr = attrs
            .iter()
            .find(|a| sitter_attr_matches(a, "language"))
            .map(LanguageExpr::from_attr)
            .transpose()?;

        Ok(Self { language_expr })
    }
}
