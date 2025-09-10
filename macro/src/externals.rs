use proc_macro2::{Ident, Span};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{
    parse_quote, token, Error, ExprArray, ExprLit, Fields, Item, ItemEnum, ItemImpl, ItemMod, Lit,
    Token, Variant, Visibility,
};

struct ExternalsInput {
    pub values: Vec<String>,
}

impl Parse for ExternalsInput {
    fn parse(input: ParseStream) -> syn::Result<Self> {
        let arr: ExprArray = input.parse()?;
        let mut result = Vec::new();
        for elem in arr.elems {
            match elem {
                syn::Expr::Lit(ExprLit {
                    attrs: _,
                    lit: Lit::Str(str),
                }) => {
                    result.push(str.value());
                }
                _ => {
                    return Err(Error::new(
                        Span::call_site(),
                        "Must be only string literals",
                    ))?;
                }
            }
        }
        Ok(ExternalsInput { values: result })
    }
}

fn to_pascal_case(str: &str) -> String {
    let mut result = String::with_capacity(str.len());
    let mut str_iter = str.chars();
    // Initial underscores
    while let Some(current) = str_iter.next() {
        if current != '_' {
            result.push(current.to_ascii_uppercase().into());
            break;
        } else {
            result.push(current);
        }
    }
    // Rest
    let mut last_underscore = false;
    while let Some(current) = str_iter.next() {
        if current == '_' {
            last_underscore = true;
            continue;
        }

        if last_underscore {
            result.push(current.to_ascii_uppercase().into());
            continue;
        }
        result.push(current);
    }
    result
}

pub fn expand_externals(mut input: ItemMod, attr: &ExternalsInput) -> syn::Result<ItemMod> {
    let with_pascal_case = attr.values.iter().map(|x| (x.clone(), to_pascal_case(x)));
    let variants: Vec<Variant> = with_pascal_case
        .map(|(_name, pascal_case)| Variant {
            attrs: vec![],
            ident: Ident::new(&pascal_case, Span::call_site()),
            fields: Fields::Unit,
            discriminant: None,
        })
        .collect();
    let token_enum: Item = Item::Enum(ItemEnum {
        attrs: vec![],
        vis: Visibility::Public(Token!(pub)(Span::call_site())),
        enum_token: Default::default(),
        ident: Ident::new(&"ExternalTokens", Span::call_site()),
        generics: Default::default(),
        brace_token: Default::default(),
        variants: Punctuated::from_iter(variants),
    });
    let content = input
        .content
        .get_or_insert_with(|| (token::Brace::default(), Vec::new()));
    content.1.push(token_enum);
    let enum_impl: ItemImpl = parse_quote!({
        impl ExternalTokens {
            pub fn get_
        }
    });
    content.1.push(Item::Impl(enum_impl));
    Ok(input)
}
