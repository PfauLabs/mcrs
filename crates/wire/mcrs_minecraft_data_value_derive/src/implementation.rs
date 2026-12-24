use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::punctuated::Punctuated;
use syn::{Data, DeriveInput, Result, Token, Type, WherePredicate, parse_quote};

use crate::held_copy::HeldCopy;
use crate::serde_attrs::{metas, nested, text};

pub(crate) enum Body {
    Streamed(Tokens),
    Held(Tokens),
}

pub(crate) fn deserialize(
    input: &DeriveInput,
    copy: &HeldCopy,
    mode: Option<&Type>,
    body: &Body,
) -> Result<Tokens> {
    let HeldCopy {
        definition,
        check,
        flattened,
    } = copy;
    let name = &input.ident;
    let (impl_generics, ty_generics, _) = input.generics.split_for_impl();
    let mut generics = input.generics.clone();
    let arguments = if let Some(mode) = mode {
        generics.params.clear();
        generics.where_clause = None;
        quote!(<#mode>)
    } else {
        let bounds = de_bounds(input)?;
        generics.make_where_clause().predicates.extend(bounds);
        quote!(#ty_generics)
    };
    generics.params.insert(0, parse_quote!('de));
    let (de_generics, _, de_where) = generics.split_for_impl();
    let body = match body {
        Body::Streamed(body) => body.clone(),
        Body::Held(body) => quote! {
            fn read #de_generics(
                value: ::mcrs_minecraft_data_value::DataValue,
            ) -> ::core::result::Result<#name #arguments, ::mcrs_minecraft_data_value::ReadError>
            #de_where
            {
                #body
            }
            let value =
                <::mcrs_minecraft_data_value::DataValue as ::serde::Deserialize>::deserialize(deserializer)?;
            read(value).map_err(<__D::Error as ::serde::de::Error>::custom)
        },
    };
    let declares_fields = matches!(input.data, Data::Struct(_)).then(|| {
        let mut generics = input.generics.clone();
        (generics.make_where_clause().predicates).extend(flattened.iter().map(
            |ty| -> WherePredicate {
                parse_quote!(for<'__a> #ty: ::mcrs_minecraft_data_value::DeclaresFields)
            },
        ));
        let (_, _, where_clause) = generics.split_for_impl();
        quote! {
            impl #impl_generics ::mcrs_minecraft_data_value::DeclaresFields for #name #ty_generics #where_clause {}
        }
    });
    Ok(quote! {
        const _: () = {
            #definition
            #check
            #declares_fields
            #[automatically_derived]
            impl #de_generics ::serde::Deserialize<'de> for #name #arguments #de_where {
                fn deserialize<__D: ::serde::Deserializer<'de>>(
                    deserializer: __D,
                ) -> ::core::result::Result<Self, __D::Error> {
                    #body
                }
            }
        };
    })
}

fn de_bounds(input: &DeriveInput) -> Result<Vec<WherePredicate>> {
    let bound = nested(&metas(&input.attrs)?, "bound")?;
    if let Some(bound) = text(&bound, "deserialize")? {
        let predicates =
            bound.parse_with(Punctuated::<WherePredicate, Token![,]>::parse_terminated)?;
        return Ok(predicates.into_iter().collect());
    }
    let params = input.generics.type_params().map(|param| &param.ident);
    Ok(params
        .map(|param| parse_quote!(#param: ::serde::Deserialize<'de>))
        .collect())
}
