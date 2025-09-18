use std::fmt::Debug;
use crate::expansion::rule_def::LanguageParams;
use crate::inputs::{LanguageExpr, RuleExpr, TsInput, sitter_attr_matches, NameValueExpr};
use itertools::Itertools;
use proc_macro2::Ident;
use quote::{ToTokens, quote};
use syn::parse::Parse;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{Attribute, Data, DeriveInput, Error, Expr, ExprArray, ExprLit, ImplItem, ItemImpl, Lit, LitInt, Meta, Path, PathArguments, PathSegment, Token, parse_quote, parse2, ExprMacro, Macro, parse_macro_input, MetaNameValue, ExprAssign};
use syn::token::Token;

pub mod extract;
pub mod rule_def;

pub fn to_snake_case(str: &str) -> String {
    let mut result = String::with_capacity(2 * str.len());
    let chars = str.chars();
    for either_or_both in chars.zip_longest(str.chars().skip(1)) {
        let current = either_or_both.as_ref().left().unwrap();
        let maybe_next = either_or_both.as_ref().right();
        let next_is_uppercase = if let Some(maybe_next) = maybe_next {
            maybe_next.is_ascii_uppercase()
        } else {
            false
        };

        result.push(current.to_ascii_lowercase());
        if next_is_uppercase {
            result.push('_');
        }
    }
    result
}

pub fn expand_language(input: DeriveInput) -> syn::Result<proc_macro2::TokenStream> {
    let LanguageDerive { ident, params, .. } = LanguageDerive::from_derive_input_known(&input)?;

    let language_expr = params.language_expr.unwrap_or_else(LanguageExpr::new);
    let name = language_expr
        .name
        .map(|x| x.1)
        .unwrap_or_else(|| to_snake_case(&input.ident.to_string()));

    let name: ImplItem = parse_quote!(
        const GRAMMAR_NAME: &'static str = #name;
    );
    let translation_unit = language_expr.translation_unit.unwrap_or_else(|| {
        Path::from(PathSegment {
            ident: Ident::new("Self", input.span()),
            arguments: PathArguments::None,
        })
    });

    let translation_unit: ImplItem = parse_quote!(
        type TranslationUnit = #translation_unit;
    );

    let word: Expr = language_expr
        .word
        .map(|word| {
            parse_quote!(
                ::std::option::Option::Some(<#word as ::rust_sitter::rule::NamedRule>::RULE_NAME)
            )
        })
        .unwrap_or_else(|| parse_quote!(::std::option::Option::None));

    fn map_nested_paths_array_into_nested_string_arr_expr(items: Option<Vec<Vec<Path>>>) -> Expr {
        items
            .map(|items| {
                let items: Vec<Expr> = items
                    .iter()
                    .map(|items| {
                        let mut inner_result: ExprArray = parse_quote!([]);
                        for item in items {
                            inner_result.elems.push(parse_quote!(
                                <#item as ::rust_sitter::rule::NamedRule>::RULE_NAME
                            ));
                        }
                        inner_result.into()
                    })
                    .collect();
                let mut result: ExprArray = parse_quote!([]);
                for conflict in items {
                    result.elems.push(conflict)
                }
                parse_quote!(::std::vec::Vec::from(&#result))
            })
            .unwrap_or_else(|| parse_quote!(::std::vec::Vec::new()))
    }

    fn map_paths_array_into_string_arr_expr(items: Option<Vec<Path>>) -> Expr {
        items
            .map(|items| {
                let mut result: ExprArray = parse_quote!([]);
                for item in items {
                    result.elems.push(parse_quote!(
                        <#item as ::rust_sitter::rule::NamedRule>::RULE_NAME
                    ));
                }
                parse_quote!(::std::vec::Vec::from(&#result))
            })
            .unwrap_or_else(|| parse_quote!(::std::vec::Vec::new()))
    }

    fn map_paths_array_into_symbol_rule_def_expr(items: Option<Vec<Path>>) -> Expr {
        items
            .map(|items| {
                let mut result: ExprArray = parse_quote!([]);
                for item in items {
                    result.elems.push(parse_quote!(
                         ::rust_sitter::grammar::RuleDef::SYMBOL {
                            name: <#item as ::rust_sitter::rule::NamedRule>::RULE_NAME
                        }
                    ));
                }
                parse_quote!(::std::vec::Vec::from(&#result))
            })
            .unwrap_or_else(|| parse_quote!(::std::vec::Vec::new()))
    }

    fn map_paths_array_into_array_of_arrays_of_strings_expr(items: Option<Vec<Path>>) -> Expr {
        items
            .map(|items| {
                let mut result: ExprArray = parse_quote!([]);
                for item in items {
                    result.elems.push(parse_quote!(
                        #item::get_values().map(|x| x.get_name()).collect()
                    ));
                }
                parse_quote!(::std::vec::Vec::from(&#result))
            })
            .unwrap_or_else(|| parse_quote!(::std::vec::Vec::new()))
    }

    fn map_token_array_into_rule_def_expr(items: Option<Vec<TsInput>>) -> syn::Result<Expr> {
        items
            .map(|items| {
                let mut result: ExprArray = parse_quote!([]);
                for item in items {
                    let item = item.evaluate()?;
                    result.elems.push(item);
                }
                Ok(parse_quote!(::std::vec::Vec::from(&#result)))
            })
            .unwrap_or_else(|| Ok(parse_quote!(::std::vec::Vec::new())))
    }

    let extras = map_token_array_into_rule_def_expr(language_expr.extras)?;

    let conflicts = map_nested_paths_array_into_nested_string_arr_expr(language_expr.conflicts);

    let precedences: Expr = if let Some(precedences) = language_expr.precedences {
        let mut intermediate: ExprArray = parse_quote!([]);
        for precedence in precedences.iter() {
            let expr: Expr = parse_quote!(#precedence::ordered_values().iter().map(|x| x.get_name().to_string()).collect());
            intermediate.elems.push(expr);
        }

        parse_quote!(::std::vec::Vec::from(&#intermediate))
    } else {
        parse_quote!(::std::vec::Vec::new())
    };

    let externals = map_paths_array_into_symbol_rule_def_expr(language_expr.externals);

    let inline = map_paths_array_into_string_arr_expr(language_expr.inline);
    let supertypes = map_paths_array_into_string_arr_expr(language_expr.supertypes);

    Ok(quote! {
        impl ::rust_sitter::language::Language for #ident {
            #name
            #translation_unit
            #[cfg(feature="grammar")]
            fn get_grammar() -> ::rust_sitter::grammar::Grammar {
                ::rust_sitter::grammar::Grammar {
                    schema: ::rust_sitter::grammar::Grammar::SCHEMA,
                    name: Some(<Self as ::rust_sitter::language::Language>::GRAMMAR_NAME),
                    word: #word,
                    rules: <<Self as rust_sitter::language::Language>::TranslationUnit as ::rust_sitter::rule::NamedRule>::get_rule_definitions(::rust_sitter::grammar::IndexMap::new()),
                    extras: #extras,
                    conflicts: #conflicts,
                    precedences: #precedences,
                    externals: #externals,
                    inline: #inline,
                    supertypes: #supertypes,
                    reserved: ::rust_sitter::grammar::IndexMap::new(),
                }
            }
        }
    })
}

#[derive(Debug)]
pub struct LanguageDerive {
    pub ident: syn::Ident,
    pub attrs: Vec<Attribute>,
    pub params: LanguageParams,
    pub data: Data,
}

impl LanguageDerive {
    pub fn from_derive_input(d: &DeriveInput) -> syn::Result<Option<Self>> {
        if d.attrs.iter().any(|a| {
            let Ok(list) = a.meta.require_list() else {
                return false;
            };
            let Some(derives) = list
                .parse_args_with(Punctuated::<Path, Token![,]>::parse_terminated)
                .ok()
            else {
                // Should be infallible to parse derive tokens
                return false;
            };
            derives
                .iter()
                .any(|p| p == &parse_quote!(rust_sitter::Language) || p == &parse_quote!(Language))
        }) {
            Ok(Some(Self::from_derive_input_known(d)?))
        } else {
            Ok(None)
        }
    }

    // Used by the proc macro directly.
    pub fn from_derive_input_known(d: &DeriveInput) -> syn::Result<Self> {
        let params = LanguageParams::new(&d.attrs)?;
        Ok(Self {
            ident: d.ident.clone(),
            attrs: d.attrs.clone(),
            params,
            data: d.data.clone(),
        })
    }
}

#[derive(Debug)]
pub struct RuleDerive {
    pub ident: Ident,
    pub rule_def: Option<RuleMacroDef>,
    pub data: Data,
}

#[derive(Debug, Default)]
pub enum RuleDeriveType {
    #[default]
    Named,
    Inline,
    External,
}

#[derive(Debug)]
pub struct NamedRuleDerive {
    pub derive: RuleDerive,
    pub name: String,
    pub derive_type: RuleDeriveType,
    pub supertype: Option<Expr>,
}

impl NamedRuleDerive {
    pub fn from_derive_input(d: &DeriveInput) -> syn::Result<Option<Self>> {
        if d.attrs.iter().any(|a| {
            let path = a.meta.path().get_ident().unwrap();

            let Ok(list) = a.meta.require_list() else {
                return false;
            };
            let Some(derives) = list
                .parse_args_with(Punctuated::<Path, Token![,]>::parse_terminated)
                .ok()
            else {
                // Should be infallible to parse derive tokens
                return false;
            };
            derives
                .iter()
                .any(|p| p == &parse_quote!(rust_sitter::Rule) || p == &parse_quote!(Rule))
        }) {
            Ok(Some(Self::from_derive_input_known(d.clone())?))
        } else {
            Ok(None)
        }
    }
}

#[derive(Debug, Clone)]
pub enum RuleMacroDef {
    Precedence {
        value: Option<Expr>,
        rule: Box<RuleMacroDef>,
    },
    PrecedenceLeft {
        value: Option<Expr>,
        rule: Box<RuleMacroDef>,
    },
    PrecedenceRight {
        value: Option<Expr>,
        rule: Box<RuleMacroDef>,
    },
    Seq(Vec<RuleMacroDef>),
    Choice(Vec<RuleMacroDef>),
    Repeat(Box<RuleMacroDef>),
    Repeat1(Box<RuleMacroDef>),
    Optional(Box<RuleMacroDef>),
    Text(Expr),
    Regex(Expr),
    Field {
        name: Expr,
        inner: Box<RuleMacroDef>,
    },
    Symbol(syn::ExprPath),
    Alias(syn::ExprPath, Expr),
    Immediate(Expr),
    Token(Expr),
}

impl RuleMacroDef {
    pub fn new(attrs: &[Attribute]) -> syn::Result<Self> {
        let rule = attrs
            .iter()
            .find(|attr| sitter_attr_matches(attr, "rule"))
            .map(|x| x.parse_args_with(RuleExpr::parse))
            .transpose()?;

        for attr in attrs.iter() {
            fn parse_name_value(expr: &Punctuated<Expr, Token![,]>) -> syn::Result<Expr> {
                let assign: ExprAssign = parse_quote!(#expr);
                Ok(assign.right.as_ref().clone())
            }
            fn parse_expr_and_nested(path: &Path, args: &Punctuated<Box<Expr>, Token![,]>) -> syn::Result<(Expr, RuleMacroDef)> {
                if args.len() != 2 {
                    let path = path.segments.iter().map(|x| x.ident.to_string()).join("::");
                    Err(Error::new(args.span(), format!("Expected attribute {} to have exactly two arguments", path)))
                } else {
                    let fst = args[0];
                    let second = args[1];
                    if let Expr::Call(call) = second.as_ref() {
                        let func = &call.func;
                        let path: Path = parse_quote!(#func);
                        Ok((fst.as_ref().clone(), parse_rule(&path, call.args)?.unwrap()))
                    } else if let Expr::Assign(assign) = second.as_ref() {
                        let path: Path = parse_quote!(#assign.left);
                        let mut punc: Punctuated<Box<Expr>, Token![,]> = Punctuated::new();
                        punc.push(assign.right.clone());
                        Ok((fst.as_ref().clone(), parse_rule(&path, &punc)?.unwrap()))
                    } else {
                        Err(Error::new(fst.span(), "Expected a call or named expression"))
                    }
                }
            }
            fn parse_rule(path: &Path, punctuated: &Punctuated<Expr, Token![,]>) -> syn::Result<Option<RuleMacroDef>> {
                let segments = path.segments;
                if segments.len() > 1 {
                    return Ok(None);
                }
                match &segments.first().unwrap().ident.to_string().as_str() {
                    &"text" => Ok(Some(RuleMacroDef::Text(parse_name_value(&punctuated)?))),
                    &"re" => Ok(Some(RuleMacroDef::Regex(parse_name_value(&punctuated)?))),
                    &"prec" => Ok(Self::Precedence {}),
                    &"prec_left" => Ok(None),
                    &"prec_right" => Ok(None),
                    &"prec_dynamic" => Ok(None),
                    &"optional" => Ok(None),
                    &"seq" => Ok(None),
                    &"choice" => Ok(None),
                    &"rule" => Ok(None),
                    &"repeat" => Ok(None),
                    &"repeat1" => Ok(None),
                    &"alias" => Ok(None),
                    &"immediate" => Ok(None),
                    &"token" => Ok(None),
                    &"field" => Ok(None),
                    &_ => Ok(None),
                }
            }
            fn parse_root(attr: &Attribute) -> syn::Result<Option<RuleMacroDef>> {
                parse_rule(&attr.meta.path(), attr.meta)
            }



            fn parse_nested(attribute: &Attribute) {}
            let item = ;
        }

        fn parse_prec_args(attr: &Option<&Attribute>) -> syn::Result<Option<Option<Expr>>> {
            attr.map(|a| -> syn::Result<Option<Expr>> {
                match &a.meta {
                    Meta::Path(_) => Ok(None),
                    Meta::List(syn::MetaList { tokens, .. }) => {
                        let expr: Expr = parse2(tokens.into_token_stream())?;
                        if let Expr::Path(p) = &expr {
                            Ok(Some(parse_quote!(#p.into())))
                        } else {
                            Ok(Some(expr))
                        }
                    }
                    Meta::NameValue(syn::MetaNameValue { value: expr, .. }) => {
                        if let Expr::Path(p) = expr {
                            Ok(Some(parse_quote!(#p.into())))
                        } else {
                            Ok(Some(expr.to_owned()))
                        }
                    }
                }
            })
            .transpose()
        }

        let prec_attr = attrs.iter().find(|attr| sitter_attr_matches(attr, "prec"));

        let prec_param = parse_prec_args(&prec_attr)?;
        if let Some(None) = &prec_param {
            return Err(Error::new(
                prec_attr.span(),
                "The `prec` attribute requires a precedence value to be specified.",
            ));
        }
        let prec_param = prec_param.flatten();

        let prec_left_attr = attrs
            .iter()
            .find(|attr| sitter_attr_matches(attr, "prec_left"));

        let prec_left_param: Option<Option<Expr>> = parse_prec_args(&prec_left_attr)?;

        let prec_right_attr = attrs
            .iter()
            .find(|attr| sitter_attr_matches(attr, "prec_right"));

        let prec_right_param: Option<Option<Expr>> = parse_prec_args(&prec_right_attr)?;

        let prec_dynamic_attr = attrs
            .iter()
            .find(|attr| sitter_attr_matches(attr, "prec_dynamic"));

        let prec_dynamic_param: Result<Option<LitInt>, Error> = match &prec_dynamic_attr {
            None => Ok(None),
            Some(attr) => Ok(Some(attr.parse_args::<LitInt>()?)),
        };
        let prec_dynamic_param = prec_dynamic_param?;

        if let (Some(left), Some(_right)) = (prec_left_attr, prec_right_attr) {
            return Err(Error::new(
                left.span(),
                "only one of prec, prec_left, and prec_right can be specified",
            ));
        }

        Ok(Self {
            prec_param,
            prec_left_param,
            prec_right_param,
            prec_dynamic_param,
            rule,
        })
    }

    fn apply(&self, rule_def: Expr) -> syn::Result<Expr> {
        let Self {
            prec_param,
            prec_left_param,
            prec_right_param,
            prec_dynamic_param,
            rule: _,
        } = self;

        fn precedence_to_value_expr(expr: &Option<Expr>) -> syn::Result<Expr> {
            if let Some(expr) = expr {
                if let Expr::Lit(expr) = expr {
                    if let Lit::Int(i) = &expr.lit {
                        Ok(parse_quote!(::rust_sitter::grammar::PrecedenceValue::Integer(#i)))
                    } else {
                        Err(Error::new(
                            expr.span(),
                            "Expected integer literal for precedence",
                        ))
                    }
                } else if let Expr::Path(path) = expr {
                    Ok(
                        parse_quote!(::rust_sitter::grammar::PrecedenceValue::Name(<#path as ::rust_sitter::named_precedence::NamedPrecedence>::get_name())),
                    )
                } else {
                    Err(Error::new(
                        expr.span(),
                        "Expected integer or string literal for precedence",
                    ))
                }
            } else {
                Ok(parse_quote!(
                    ::rust_sitter::grammar::PrecedenceValue::Integer(0)
                ))
            }
        }

        if let Some(arg) = prec_param {
            let prec = precedence_to_value_expr(&Some(arg.to_owned()))?;
            let rule_def: Expr = parse_quote!(::rust_sitter::grammar::RuleDef::PREC {
                value: #prec,
                content: ::std::boxed:Box::new(#rule_def),
            });
            Ok(rule_def)
        } else if let Some(expr) = prec_left_param {
            let prec = precedence_to_value_expr(expr)?;
            let rule_def: Expr = parse_quote!(::rust_sitter::grammar::RuleDef::PREC_LEFT {
                    value: #prec,
                    content: ::std::boxed::Box::new(#rule_def),
            });
            Ok(rule_def)
        } else if let Some(expr) = prec_right_param {
            let prec = precedence_to_value_expr(expr)?;
            let rule_def: Expr = parse_quote!(::rust_sitter::grammar::RuleDef::PREC_RIGHT {
                value: #prec,
                content: ::std::boxed::Box::new(#rule_def),
            });
            Ok(rule_def)
        } else if let Some(prec) = prec_dynamic_param {
            let rule_def = parse_quote!(::rust_sitter::grammar::RuleDef::PREC_DYNAMIC {
                value: #prec,
                content: ::std::boxed::Box::new(#rule_def),
            });
            Ok(rule_def)
        } else {
            Ok(rule_def)
        }
    }
}
