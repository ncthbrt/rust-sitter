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

fn to_snake_case(str: &str) -> String {
    let mut result = String::with_capacity(str.len() * 2);
    let mut curr_next = str.chars().zip(str.chars().skip(1).map(|x| Some(x)).chain(None.into_iter()));
    while let Some((current, next)) = curr_next.next() {
        let next_is_uppercase = if let Some(next) = next {
            next.is_ascii_uppercase()
        } else {
            false
        };
        result.push(current.to_ascii_lowercase());
        if(next_is_uppercase) {
            result.push('_');
        }
    }
    result
}

pub fn expand_externals(mut item_mod: ItemMod, mut input: ItemEnum) -> syn::Result<ItemMod> {
    let with_snake_case: Vec<String> = input.variants.iter().map(|x| to_snake_case(&x.ident.to_string())).collect();
    
    // let variants: Vec<Variant> = with_pascal_case
    //     .map(|(_name, pascal_case)| Variant {
    //         attrs: vec![],
    //         ident: Ident::new(&pascal_case, Span::call_site()),
    //         fields: Fields::Unit,
    //         discriminant: None,
    //     })
    //     .collect();
    // let token_enum: Item = Item::Enum(ItemEnum {
    //     attrs: vec![],
    //     vis: Visibility::Public(Token!(pub)(Span::call_site())),
    //     enum_token: Default::default(),
    //     ident: Ident::new(&"ExternalTokens", Span::call_site()),
    //     generics: Default::default(),
    //     brace_token: Default::default(),
    //     variants: Punctuated::from_iter(variants),
    // });
    // let content = input
    //     .content
    //     .get_or_insert_with(|| (token::Brace::default(), Vec::new()));
    // content.1.push(token_enum);
    // let enum_impl: ItemImpl = parse_quote!({
    //     impl ExternalTokens {
    //         pub fn get_
    //     }
    // });
    // content.1.push(Item::Impl(enum_impl));
    Ok(item_mod)
}
