use proc_macro2::{Ident, Span};
use syn::parse::{Parse, ParseStream};
use syn::punctuated::Punctuated;
use syn::{
    parse_quote, token, Error, ExprArray, ExprLit, Fields, Item, ItemEnum, ItemImpl, ItemMod, Lit,
    Token, Variant, Visibility,
};

pub fn expand_externals(mut item_mod: ItemMod, mut input: ItemEnum) -> syn::Result<ItemMod> {
    let with_snake_case: Vec<String> = input
        .variants
        .iter()
        .map(|x| to_snake_case(&x.ident.to_string()))
        .collect();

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
