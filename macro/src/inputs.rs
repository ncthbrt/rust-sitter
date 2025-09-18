use proc_macro2::{Ident, Span, TokenStream};
use quote::ToTokens;
use std::collections::HashSet;
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::spanned::Spanned;
use syn::{
    Attribute, Error, Expr, ExprArray, ExprCall, ExprLit, ExprPath, GenericArgument, Lit, LitBool,
    LitStr, Path, PathArguments, PathSegment, Token, Type, TypeTuple, parse_quote, parse2,
};

/// [LanguageExpr] is parsed from a `language` attribute.
///
/// The attribute can contain the following named arguments:
/// - `name`: The name of the grammar, expressed as a string literal.
/// - `extras`: An array of paths to rules that may appear anywhere in the language. This is often used for whitespace and comments. The default value of extras is to accept whitespace. To control whitespace explicitly, set `extras` to []` in your grammar.
/// - `word`: A path to a rule that will match keywords to the [keyword extraction](https://tree-sitter.github.io/tree-sitter/creating-parsers/3-writing-the-grammar.html#keyword-extraction) optimization.
/// - `externals`: A list of paths to rules which can be returned by an [external scanner](https://tree-sitter.github.io/tree-sitter/creating-parsers/4-external-scanners.html). External scanners allow you to write custom C code which runs during the lexing process to handle lexical rules (e.g. Python's indentation tokens) that cannot be described by regular expressions.
/// - `conflicts`:  Nested lists of paths to rules. Each inner array represents a set of rules that's involved in an _LR(1) conflict_ that is _intended to exist_ in the grammar. When these conflicts occur at runtime, Tree-sitter will use the GLR algorithm to explore all the possible interpretations. If multiple parses end up succeeding, Tree-sitter will pick the subtree whose corresponding rule has the highest total dynamic precedence
/// - `precedences`: Lists of [rust_sitter::named_precedence::NamedPrecedence] types, where each type defines a set of named precedence levels in descending order. These names can be used in the prec functions to define precedence relative only to other names in the array, rather than globally. Can only be used with parse precedence, not lexical precedence.
/// - `inline`: A list paths to rules that should be automatically removed from the grammar by replacing all of their usages with a copy of their definition. This is useful for rules that are used in multiple places but for which you don't want to create syntax tree nodes at runtime.
/// - `supertypes`: An array of hidden rule names which should be considered to be 'supertypes' in the generated [node-types](https://tree-sitter.github.io/tree-sitter/using-parsers/6-static-node-types.html) file.
/// - `reserved`: similar in structure to the main `rules` property, an object of reserved word sets associated with an array of reserved rules. The reserved rule in the array must be a terminal token meaning it must be a string, regex, token, or terminal rule. The reserved rule must also exist and be used in the grammar, specifying arbitrary tokens will not work. The first reserved word set in the object is the global word set, meaning it applies to every rule in every parse state. However, certain keywords are contextual, depending on the rule. For example_grammars, in JavaScript, keywords are typically not allowed as ordinary variables, however, they can be used as a property name. In this situation, the reserved function would be used, and the word set to pass in would be the name of the word set that is declared in the reserved object that corresponds to an empty array, signifying no keywords are reserved.
///
/// ## Example
/// This example_grammars shows the use of the language attribute:
/// ```rust
/// #[derive(Rule)]
/// enum Expression {
///     Number(#[leaf(re(r"\d+"))] i32)
/// }
///
/// #[derive(Rule)]
/// #[leaf(re(r"\d+"))]
/// struct WhiteSpace;
///
/// #[derive(Rule)]
/// #[derive(Language)]
/// #[language(name = "expression_lang", extras = [WhiteSpace])]
/// enum MyTranslationUnit {
///     Expression(Expression)
/// }
/// ```
#[derive(Debug, Clone)]
pub struct LanguageExpr {
    pub name: Option<(Span, String)>,
    pub extras: Option<Vec<TsInput>>,
    pub word: Option<Path>,
    pub externals: Option<Vec<Path>>,
    pub inline: Option<Vec<Path>>,
    pub conflicts: Option<Vec<Vec<Path>>>,
    pub precedences: Option<Vec<Path>>,
    pub supertypes: Option<Vec<Path>>,
    pub translation_unit: Option<Path>,
}

impl LanguageExpr {
    pub fn new() -> Self {
        Self {
            name: None,
            extras: None,
            word: None,
            externals: None,
            inline: None,
            conflicts: None,
            precedences: None,
            supertypes: None,
            translation_unit: None,
        }
    }
}

impl Default for LanguageExpr {
    fn default() -> Self {
        Self::new()
    }
}

/// [RuleExpr] is parsed from a `rule` attribute and is used to control derivation of the [Rule].
/// The attribute can optionally contain the following named arguments:
/// - `name`: The name of the rule in tree-sitter, expressed as a string literal.
/// - `external`: A bool indicating whether this rule is produced by an [external scanner](https://tree-sitter.github.io/tree-sitter/creating-parsers/4-external-scanners.html). Note that externals must also be registered with the [Language] by use of the `language` attribute.
///
/// ## Example
/// This example_grammars shows the use of the rule attribute:
/// ```rust
/// #[derive(Rule)]
/// #[rule(name="template_args_start", external = true)]
/// struct TemplateArgsStart;
/// ```
#[derive(Debug, Clone)]
pub struct RuleExpr {
    pub name: Option<(Span, String)>,
    pub external: Option<bool>,
}

impl RuleExpr {
    pub fn new() -> Self {
        Self {
            name: None,
            external: None,
        }
    }
}

impl Default for RuleExpr {
    fn default() -> Self {
        Self::new()
    }
}

fn parse_keyed_value_with<T>(
    name: &str,
    args: &Punctuated<NameValueExpr, Token![,]>,
    parser: fn(TokenStream) -> syn::Result<T>,
) -> syn::Result<Option<T>> {
    let filtered: Vec<&NameValueExpr> =
        args.iter().filter(|x| x.path.to_string() == name).collect();
    if filtered.len() > 1 {
        return Err(Error::new(
            filtered.last().unwrap().path.span(),
            format!("Duplicate key for {name}"),
        ));
    }
    if let Some(fst) = filtered.first() {
        let result = parser(fst.expr.clone().into_token_stream())?;
        Ok(Some(result))
    } else {
        Ok(None)
    }
}

fn parse_array<T: Parse>(
    name: &str,
    args: &Punctuated<NameValueExpr, Token![,]>,
) -> syn::Result<Option<Vec<T>>> {
    parse_keyed_value_with(name, &args, |arg| {
        let arr: ExprArray = parse2(arg)?;
        arr.elems
            .iter()
            .map(|x| parse2(x.into_token_stream()))
            .collect()
    })
}

fn parse_array_of_array<T: Parse>(
    name: &str,
    args: &Punctuated<NameValueExpr, Token![,]>,
) -> syn::Result<Option<Vec<Vec<T>>>> {
    parse_keyed_value_with(name, &args, |arg| {
        let arr: ExprArray = parse2(arg)?;
        arr.elems
            .iter()
            .map(|x| {
                let arr2: ExprArray = parse2(x.into_token_stream())?;
                arr2.elems
                    .iter()
                    .map(|y| parse2(y.into_token_stream()))
                    .collect()
            })
            .collect()
    })
}

fn parse_value<T: Parse>(
    name: &str,
    args: &Punctuated<NameValueExpr, Token![,]>,
) -> syn::Result<Option<T>> {
    parse_keyed_value_with(name, &args, parse2)
}

fn parse_spanned_str_value(
    name: &str,
    args: &Punctuated<NameValueExpr, Token![,]>,
) -> syn::Result<Option<(Span, String)>> {
    let result: Option<LitStr> = parse_keyed_value_with(name, &args, parse2)?;
    Ok(result.map(|x| (x.span(), x.value())))
}

fn parse_bool_value(
    name: &str,
    args: &Punctuated<NameValueExpr, Token![,]>,
) -> syn::Result<Option<bool>> {
    let result: Option<LitBool> = parse_keyed_value_with(name, &args, parse2)?;
    Ok(result.map(|x| x.value()))
}

impl LanguageExpr {
    pub fn from_attr(attr: &Attribute) -> syn::Result<Self> {
        let path = attr.path().require_ident()?.clone();
        if path != "language" {
            panic!("Expected language in LanguageExpr, this is a bug in rust-sitter");
        }
        attr.parse_args_with(LanguageExpr::parse)
    }
}

impl Parse for LanguageExpr {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let args = input.parse_terminated(NameValueExpr::parse, Token![,])?;
        Ok(LanguageExpr {
            name: parse_spanned_str_value("name", &args)?,
            extras: parse_array("extras", &args)?,
            word: parse_value("word", &args)?,
            externals: parse_array("externals", &args)?,
            inline: parse_array("inline", &args)?,
            conflicts: parse_array_of_array("conflicts", &args)?,
            precedences: parse_array("precedences", &args)?,
            supertypes: parse_array("supertypes", &args)?,
            translation_unit: parse_value("translation_unit", &args)?,
        })
    }
}

impl Parse for RuleExpr {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let args = input.parse_terminated(NameValueExpr::parse, Token![,])?;
        Ok(RuleExpr {
            name: parse_spanned_str_value("name", &args)?,
            external: parse_bool_value("external", &args)?,
        })
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct NameValueExpr {
    pub path: Ident,
    pub eq_token: Token![=],
    pub expr: Expr,
}

impl Parse for NameValueExpr {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        Ok(NameValueExpr {
            path: input.parse()?,
            eq_token: input.parse()?,
            expr: input.parse()?,
        })
    }
}

/// tree-sitter input parsing.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TsInput {
    pub expr: Expr,
}

impl Parse for TsInput {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        Ok(Self {
            expr: input.parse()?,
        })
    }
}

impl ToTokens for TsInput {
    fn to_tokens(&self, tokens: &mut TokenStream) {
        self.expr.to_tokens(tokens);
    }
}

impl TsInput {
    fn new(expr: &Expr) -> Self {
        Self { expr: expr.clone() }
    }
    pub fn evaluate(&self) -> syn::Result<Expr> {
        fn get_str(e: &Expr) -> syn::Result<String> {
            let s = match e {
                Expr::Lit(ExprLit {
                    attrs: _,
                    lit: Lit::Str(f),
                }) => f,
                _ => return Err(Error::new(e.span(), "expected a string")),
            };
            Ok(s.value())
        }
        fn get_arg(
            p: &Punctuated<Expr, Token![,]>,
            i: usize,
            expected: usize,
        ) -> syn::Result<&Expr> {
            assert!(i < expected);
            if p.len() != expected {
                // TODO: Fix the span
                return Err(Error::new(p.span(), "Too many arguments"));
            }
            Ok(p.get(i).unwrap())
        }
        match &self.expr {
            Expr::Lit(ExprLit {
                attrs: _,
                lit: Lit::Str(s),
            }) => {
                let str_value = s.value();
                Ok(parse_quote!(::rust_sitter::grammar::RuleDef::STRING { value: &#str_value }))
            }
            Expr::Call(ExprCall {
                attrs: _,
                func,
                paren_token: _,
                args,
            }) => {
                let name = match &**func {
                    Expr::Path(ExprPath {
                        attrs: _,
                        qself: _,
                        path,
                    }) => path.require_ident()?.to_string(),
                    k => return Err(Error::new(k.span(), "Expected path")),
                };
                match name.as_str() {
                    "optional" => {
                        let inner = Self::new(get_arg(args, 0, 1)?);
                        let inner = inner.evaluate()?;
                        Ok(parse_quote!(::rust_sitter::grammar::RuleDef::CHOICE {
                            members: ::std::vec::Vec::from(&[#inner, ::rust_sitter::grammar::RuleDef::BLANK])
                        }))
                    }
                    "seq" => {
                        let mut members: ExprArray = parse_quote!([]);
                        for arg in args {
                            let ts = Self::new(arg);
                            members.elems.push(ts.evaluate()?);
                        }
                        Ok(parse_quote!(::rust_sitter::grammar::RuleDef::SEQ {
                                members: ::std::vec::Vec::from(&#members)
                        }))
                    }
                    "choice" => {
                        let mut members: ExprArray = parse_quote!([]);
                        for arg in args {
                            let ts = Self::new(arg);
                            members.elems.push(ts.evaluate()?);
                        }
                        Ok(parse_quote!(::rust_sitter::grammar::RuleDef::CHOICE {
                                members: ::std::vec::Vec::from(&#members)
                        }))
                    }
                    "re" | "pattern" => {
                        let str = get_str(get_arg(args, 0, 1)?)?;
                        let expr = parse_quote!(::rust_sitter::grammar::RuleDef::PATTERN {
                                value: &#str,
                                flags: ::std::option::Option::None,
                        });
                        Ok(expr)
                    }
                    "text" => {
                        let str = get_str(get_arg(args, 0, 1)?)?;
                        Ok(parse_quote!(::rust_sitter::grammar::RuleDef::STRING {
                                value: &#str,
                                flags: ::std::option::Option::None,
                        }))
                    }
                    "token" => {
                        let inner = Self::new(get_arg(args, 0, 1)?);
                        let content = inner.evaluate()?;
                        Ok(parse_quote!(::rust_sitter::grammar::RuleDef::TOKEN {
                                content: ::std::boxed::Box::new(#content)
                        }))
                    }
                    "immediate" => {
                        let inner = Self::new(get_arg(args, 0, 1)?);
                        let content = inner.evaluate()?;
                        Ok(
                            parse_quote!(::rust_sitter::grammar::RuleDef::IMMEDIATE_TOKEN {
                                    content: ::std::boxed::Box::new(#content)
                            }),
                        )
                    }
                    // nodes can be double wrapped in fields, although I'm not sure what happens
                    // when you ask the cursor for the field name? May not be possible to handle
                    // that in this case.
                    "field" => {
                        let name = get_str(get_arg(args, 0, 2)?)?;
                        let inner = Self::new(get_arg(args, 1, 2)?);
                        let content = inner.evaluate()?;
                        Ok(parse_quote!(::rust_sitter::grammar::RuleDef::FIELD {
                                name: &#name,
                                content: ::std::boxed::Box::new(#content)
                        }))
                    }
                    k => Err(Error::new(
                        func.span(),
                        format!("Unexpected function call `{k}`"),
                    )),
                }
            }
            Expr::Path(p) => Ok(parse_quote!(::rust_sitter::grammar::RuleDef::SYMBOL {
                name: &<#p as ::rust_sitter::rule::NamedRule>::RULE_NAME,
            })),
            k => Err(Error::new(
                k.span(),
                format!("Unexpected input type: {k:?}"),
            )),
        }
    }
}

pub fn sitter_attr_matches(attr: &Attribute, name: &str) -> bool {
    let path = attr.path();
    if path.segments.len() == 1 {
        path.segments[0].ident == name
    } else if path.segments.len() == 2 {
        // This is no longer possible, we can clean this up.
        path.segments[0].ident == "rust_sitter" && path.segments[1].ident == name
    } else {
        false
    }
}

pub fn type_is_unit(ty: &Type) -> bool {
    matches!(ty, Type::Tuple(TypeTuple {elems, ..}) if elems.len() == 0)
}

pub fn try_extract_inner_type(
    ty: &Type,
    inner_of: &str,
    skip_over: &HashSet<&str>,
) -> (Type, bool) {
    if let Type::Path(p) = &ty {
        let type_segment = p.path.segments.last().unwrap();
        if type_segment.ident == inner_of {
            let leaf_type = if let PathArguments::AngleBracketed(p) = &type_segment.arguments {
                if let GenericArgument::Type(t) = p.args.first().unwrap().clone() {
                    t
                } else {
                    panic!("Argument in angle brackets must be a type")
                }
            } else {
                panic!("Expected angle bracketed path");
            };

            (leaf_type, true)
        } else if skip_over.contains(type_segment.ident.to_string().as_str()) {
            if let PathArguments::AngleBracketed(p) = &type_segment.arguments {
                if let GenericArgument::Type(t) = p.args.first().unwrap().clone() {
                    try_extract_inner_type(&t, inner_of, skip_over)
                } else {
                    panic!("Argument in angle brackets must be a type")
                }
            } else {
                panic!("Expected angle bracketed path");
            }
        } else {
            (ty.clone(), false)
        }
    } else {
        (ty.clone(), false)
    }
}

pub fn filter_inner_type(ty: &Type, skip_over: &HashSet<&str>) -> Type {
    if let Type::Path(p) = &ty {
        let type_segment = p.path.segments.last().unwrap();
        if skip_over.contains(type_segment.ident.to_string().as_str()) {
            if let PathArguments::AngleBracketed(p) = &type_segment.arguments {
                if let GenericArgument::Type(t) = p.args.first().unwrap().clone() {
                    filter_inner_type(&t, skip_over)
                } else {
                    panic!("Argument in angle brackets must be a type")
                }
            } else {
                panic!("Expected angle bracketed path");
            }
        } else {
            ty.clone()
        }
    } else {
        ty.clone()
    }
}

pub fn wrap_leaf_type(ty: &Type, skip_over: &HashSet<&str>) -> Type {
    let mut ty = ty.clone();
    if let Type::Path(p) = &mut ty {
        let type_segment = p.path.segments.last_mut().unwrap();
        if skip_over.contains(type_segment.ident.to_string().as_str()) {
            if let PathArguments::AngleBracketed(args) = &mut type_segment.arguments {
                for a in args.args.iter_mut() {
                    if let GenericArgument::Type(t) = a {
                        *t = wrap_leaf_type(t, skip_over);
                    }
                }

                ty
            } else {
                panic!("Expected angle bracketed path");
            }
        } else {
            parse_quote!(::rust_sitter::extract::WithLeaf<#ty, _>)
        }
    } else {
        parse_quote!(::rust_sitter::extract::WithLeaf<#ty, _>)
    }
}
