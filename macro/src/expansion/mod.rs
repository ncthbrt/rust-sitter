use crate::expansion::rule_def::LanguageParams;
use crate::inputs::{LanguageExpr, NameValueExpr, RuleExpr, TsInput, sitter_attr_matches};
use itertools::Itertools;
use proc_macro2::Ident;
use quote::{ToTokens, quote};
use std::fmt::Debug;
use syn::parse::Parse;
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::token::Token;
use syn::{
    Attribute, Data, DeriveInput, Error, Expr, ExprArray, ExprAssign, ExprLit, ExprMacro,
    ExprMethodCall, ExprTuple, ImplItem, ItemImpl, Lit, LitInt, Macro, Meta, MetaNameValue, Path,
    PathArguments, PathSegment, Token, parse_macro_input, parse_quote, parse2,
};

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
    pub ident: Ident,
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

#[derive(Debug, Clone)]
pub enum RuleMacroDef {
    Precedence {
        value: Expr,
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
    PrecedenceDynamic {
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
    Immediate(Box<RuleMacroDef>),
    Token(Box<RuleMacroDef>),
    Unit, // Terminates this rule macro def, deferring to the type of the item
}

impl RuleMacroDef {
    fn parse_name_value(expr: &Punctuated<Expr, Token![,]>) -> syn::Result<Expr> {
        let assign: ExprAssign = parse_quote!(#expr);
        Ok(assign.right.as_ref().clone())
    }
    fn parse_rule(
        path: &Path,
        punctuated: &Punctuated<Expr, Token![,]>,
    ) -> syn::Result<Option<RuleMacroDef>> {
        let segments = path.segments.clone();
        if segments.len() > 1 {
            return Ok(None);
        }
        let fst_segment = segments.first().unwrap();

        match fst_segment.ident.to_string().as_str() {
            "text" => {
                let arg = if punctuated.len() == 1 {
                    Ok(punctuated.first().unwrap())
                } else {
                    Err(Error::new(
                        punctuated.span(),
                        "Expected string expression as only argument",
                    ))
                }?;
                Ok(Some(RuleMacroDef::Text(arg.clone())))
            }
            "re" => {
                let arg = if punctuated.len() == 1 {
                    Ok(punctuated.first().unwrap())
                } else {
                    Err(Error::new(
                        punctuated.span(),
                        "Expected string expression as only argument",
                    ))
                }?;
                Ok(Some(RuleMacroDef::Regex(arg.clone())))
            }
            "prec" => {
                let arg = if punctuated.len() >= 1 {
                    Ok(punctuated.first().unwrap())
                } else {
                    Err(Error::new(
                        punctuated.span(),
                        "Expected precedence expression as first argument",
                    ))
                }?;
                let rule_macro_def = if punctuated.len() > 1 {
                    let item = &punctuated[1];
                    let (path, args) = RuleMacroDef::parse_func_call(item)?;
                    Self::parse_rule(&path, &args)?.unwrap()
                } else {
                    RuleMacroDef::Unit
                };
                Ok(Some(RuleMacroDef::Precedence {
                    value: arg.clone(),
                    rule: rule_macro_def.into(),
                }))
            }
            "prec_left" => {
                let (value, rule) = Self::parse_directional_prec(punctuated)?;
                Ok(Some(RuleMacroDef::PrecedenceLeft {
                    value,
                    rule: rule.into(),
                }))
            }
            "prec_right" => {
                let (value, rule) = Self::parse_directional_prec(punctuated)?;
                Ok(Some(RuleMacroDef::PrecedenceRight {
                    value,
                    rule: rule.into(),
                }))
            }
            "prec_dynamic" => {
                let (value, rule) = Self::parse_directional_prec(punctuated)?;
                Ok(Some(RuleMacroDef::PrecedenceDynamic {
                    value,
                    rule: rule.into(),
                }))
            }
            "optional" => {
                let rule = if punctuated.len() == 1 {
                    let item = &punctuated[0];
                    let (path, args) = Self::parse_func_call(item)?;
                    Self::parse_rule(&path, &args)?.unwrap()
                } else {
                    RuleMacroDef::Unit
                };
                Ok(Some(RuleMacroDef::Optional(rule.into())))
            }
            "seq" => Ok(None),
            "choice" => Ok(None),
            "rule" => Ok(None),
            "repeat" => {
                let rule = if punctuated.len() == 1 {
                    let item = &punctuated[0];
                    let (path, args) = Self::parse_func_call(item)?;
                    Self::parse_rule(&path, &args)?.unwrap()
                } else {
                    RuleMacroDef::Unit
                };
                Ok(Some(RuleMacroDef::Repeat(rule.into())))
            }
            "repeat1" => {
                let rule = if punctuated.len() == 1 {
                    let item = &punctuated[0];
                    let (path, args) = Self::parse_func_call(item)?;
                    Self::parse_rule(&path, &args)?.unwrap()
                } else {
                    RuleMacroDef::Unit
                };
                Ok(Some(RuleMacroDef::Repeat1(rule.into())))
            }
            "alias" => Ok(None),
            "immediate" => {
                let rule = if punctuated.len() == 1 {
                    let item = &punctuated[0];
                    let (path, args) = Self::parse_func_call(item)?;
                    Self::parse_rule(&path, &args)?.unwrap()
                } else {
                    RuleMacroDef::Unit
                };
                Ok(Some(RuleMacroDef::Immediate(rule.into())))
            }
            "token" => {
                let rule = if punctuated.len() == 1 {
                    let item = &punctuated[0];
                    let (path, args) = Self::parse_func_call(item)?;
                    Self::parse_rule(&path, &args)?.unwrap()
                } else {
                    RuleMacroDef::Unit
                };
                Ok(Some(RuleMacroDef::Token(rule.into())))
            }
            "field" => Ok(None),
            _ => Ok(None),
        }
    }

    fn parse_func_call(func: &Expr) -> syn::Result<(Path, Punctuated<Expr, Token![,]>)> {
        match func.clone() {
            Expr::Call(syn::ExprCall { func, args, .. }) => {
                if let Expr::Path(syn::ExprPath { path, .. }) = func.as_ref() {
                    Ok((path.clone(), args.clone()))
                } else {
                    Err(Error::new(
                        func.span(),
                        "Expected valid tree-sitter rule at this point",
                    ))
                }
            }
            Expr::Path(path) => Ok((path.path.clone(), Punctuated::new())),
            _ => Err(Error::new(func.span(), "Expected ")),
        }
    }
    fn parse_directional_prec(
        punctuated: &Punctuated<Expr, Token![,]>,
    ) -> syn::Result<(Option<Expr>, RuleMacroDef)> {
        let value = if punctuated.len() > 1 {
            Some(punctuated.first().unwrap())
        } else {
            None
        };
        let rule_macro_def = if punctuated.len() > 1 {
            let rule_expr = if punctuated.len() > 1 {
                Ok(&punctuated[1])
            } else if punctuated.len() == 1 {
                Ok(&punctuated[0])
            } else {
                Err(Error::new(
                    punctuated.span(),
                    "Expected 1 or 2 arguments at this point",
                ))
            }?;
            let (path, args) = RuleMacroDef::parse_func_call(rule_expr)?;
            RuleMacroDef::parse_rule(&path, &args)?.unwrap()
        } else {
            RuleMacroDef::Unit
        };
        Ok((value.cloned(), rule_macro_def))
    }

    pub fn new(attrs: &[Attribute]) -> syn::Result<Option<Self>> {
        for attr in attrs {
            if let Meta::List(meta_list) = &attr.meta {
                let expr_tuple: ExprTuple = parse2(meta_list.tokens.to_token_stream())?;
                return RuleMacroDef::parse_rule(&meta_list.path, &expr_tuple.elems);
            } else if let Meta::Path(path) = &attr.meta {
                return RuleMacroDef::parse_rule(&path, &Punctuated::new());
            }
        }
        Ok(None)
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
