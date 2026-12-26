use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::punctuated::Punctuated;
use syn::{Data, DeriveInput, Result, Token, Type, WherePredicate, parse_quote};

use crate::held_copy::{HeldCopy, held_type};
use crate::serde_attrs::{metas, nested, text};

pub(crate) enum Body {
    Streamed(Tokens),
    NullRefused(Tokens),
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
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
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
    let krate = quote!(::mcrs_minecraft_data_value);
    let null_refused = matches!(body, Body::NullRefused(_));
    let (body, read_held) = match body {
        Body::Streamed(body) | Body::NullRefused(body) => (body.clone(), None),
        Body::Held(body) => {
            let held = held_type(input, mode);
            let (chosen, chosen_arguments) = if mode.is_some() {
                (quote!(struct Chosen(#name #arguments);), None)
            } else {
                (
                    quote!(struct Chosen #impl_generics (#name #ty_generics) #where_clause;),
                    Some(&ty_generics),
                )
            };
            let read_held = quote! {
                #chosen
                #[automatically_derived]
                impl #de_generics ::serde::Deserialize<'de> for Chosen #chosen_arguments #de_where {
                    fn deserialize<__D: ::serde::Deserializer<'de>>(
                        deserializer: __D,
                    ) -> ::core::result::Result<Self, __D::Error> {
                        #held::deserialize(deserializer).map(Self)
                    }
                }
                #[automatically_derived]
                impl #de_generics #krate::ReadHeld<'de> for #name #arguments #de_where {
                    fn read_held<__A: ::serde::de::SeqAccess<'de>>(
                        held: #krate::Held<__A>,
                    ) -> ::core::result::Result<Self, __A::Error> {
                        { #body }.map(|Chosen(value)| value)
                    }

                    fn read_root(
                        root: #krate::DataValueRef<'_>,
                    ) -> ::core::result::Result<Self, #krate::ReadError> {
                        <Self as ::serde::Deserialize<'de>>::deserialize(root.into_deserializer())
                    }
                }
            };
            (quote!(#krate::read_held(deserializer)), Some(read_held))
        }
    };
    let can_flatten = matches!(input.data, Data::Struct(_)) && !null_refused;
    let declares_fields = can_flatten.then(|| {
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
            #read_held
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
