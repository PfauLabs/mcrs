use proc_macro2::{Span, TokenStream as Tokens};
use quote::quote;
use syn::{Data, DeriveInput, Error, Fields, Ident, LitStr, Result, Type, parse_quote};

enum Mode {
    Fields,
    Untagged { expecting: Option<LitStr> },
    Tagged { tag: LitStr, text: Option<Ident> },
}

fn mode(tokens: proc_macro::TokenStream) -> Result<Mode> {
    let mut untagged = false;
    let mut expecting = None;
    let mut tag = None;
    let mut text = None;
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("untagged") {
            untagged = true;
        } else if meta.path.is_ident("expecting") {
            expecting = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("tag") {
            tag = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("text") {
            text = Some(meta.value()?.parse()?);
        } else {
            return Err(meta.error("expected `untagged`, `expecting`, `tag` or `text`"));
        }
        Ok(())
    });
    syn::parse::Parser::parse(parser, tokens)?;
    match (untagged, tag) {
        (true, None) if text.is_none() => Ok(Mode::Untagged { expecting }),
        (false, Some(tag)) if expecting.is_none() => Ok(Mode::Tagged { tag, text }),
        (false, None) if expecting.is_none() && text.is_none() => Ok(Mode::Fields),
        _ => Err(Error::new(
            Span::call_site(),
            "these arguments do not go together",
        )),
    }
}

pub(crate) fn buffered(args: proc_macro::TokenStream, mut input: DeriveInput) -> Result<Tokens> {
    let mode = mode(args)?;
    let name = input.ident.clone();
    let mut generics = input.generics.clone();
    for param in generics.type_params_mut() {
        param.bounds.push(parse_quote!(::serde::Deserialize<'de>));
    }
    generics.params.insert(0, parse_quote!('de));
    let (impl_generics, _, _) = generics.split_for_impl();
    let declared = input.generics.clone();
    let (_, ty_generics, where_clause) = declared.split_for_impl();
    let codec_type = quote!(#name #ty_generics);
    let implement = |body: Tokens| {
        quote! {
            #[automatically_derived]
            impl #impl_generics ::serde::Deserialize<'de> for #codec_type #where_clause {
                fn deserialize<__D: ::serde::Deserializer<'de>>(
                    deserializer: __D,
                ) -> ::core::result::Result<Self, __D::Error> {
                    #body
                }
            }
        }
    };

    let deserialize = match &mode {
        Mode::Untagged { expecting } => implement(untagged(&input, expecting.as_ref())?),
        Mode::Fields => implement(quote! {
            let value = <::mcrs_minecraft_dispatch::BufferedValue as ::serde::Deserialize>::deserialize(
                deserializer,
            )?;
            <#codec_type>::deserialize(value.into_struct_deserializer::<__D::Error>())
        }),
        Mode::Tagged { tag, text } => {
            let text = text
                .as_ref()
                .map(|variant| text_variant(&mut input, variant))
                .transpose()?;
            let (body_generics, _, _) = generics.split_for_impl();
            let read = quote! {
                struct __Body<__T>(::core::marker::PhantomData<__T>);
                impl #body_generics ::serde::de::DeserializeSeed<'de> for __Body<#codec_type> #where_clause {
                    type Value = #codec_type;
                    fn deserialize<__B: ::serde::Deserializer<'de>>(
                        self,
                        body: __B,
                    ) -> ::core::result::Result<Self::Value, __B::Error> {
                        <#codec_type>::deserialize(body)
                    }
                }
            };
            let body = quote!(__Body::<#codec_type>(::core::marker::PhantomData));
            implement(match text {
                None => quote! {
                    #read
                    ::mcrs_minecraft_dispatch::read_tagged(deserializer, #tag, #body)
                },
                Some((variant, field)) => quote! {
                    #read
                    let human_readable = deserializer.is_human_readable();
                    let value = <::mcrs_minecraft_dispatch::Buffered as ::serde::Deserialize>::deserialize(
                        deserializer,
                    )?;
                    let is_text = ::core::matches!(value, ::mcrs_minecraft_dispatch::Buffered::Str(_));
                    let buffered = ::mcrs_minecraft_dispatch::BufferedDeserializer::<__D::Error>::new(
                        value,
                        human_readable,
                    );
                    if is_text {
                        <#field as ::serde::Deserialize>::deserialize(buffered).map(Self::#variant)
                    } else {
                        ::mcrs_minecraft_dispatch::read_tagged(buffered, #tag, #body)
                    }
                },
            })
        }
    };

    if !matches!(mode, Mode::Untagged { .. }) {
        input.attrs.push(parse_quote!(#[serde(remote = "Self")]));
    }
    Ok(quote! {
        #input
        #deserialize
    })
}

fn untagged(input: &DeriveInput, expecting: Option<&LitStr>) -> Result<Tokens> {
    let Data::Enum(data) = &input.data else {
        return Err(Error::new_spanned(
            &input.ident,
            "an untagged value is an enum",
        ));
    };
    let attempts = data
        .variants
        .iter()
        .map(|variant| {
            let ident = &variant.ident;
            let field = only_field(&variant.fields)
                .ok_or_else(|| Error::new_spanned(variant, "expected one unnamed field"))?;
            Ok(quote! {
                if let ::core::result::Result::Ok(read) = <#field as ::serde::Deserialize>::deserialize(
                    ::mcrs_minecraft_dispatch::BufferedDeserializer::<__D::Error>::new(
                        ::core::clone::Clone::clone(&value),
                        human_readable,
                    ),
                ) {
                    return ::core::result::Result::Ok(Self::#ident(read));
                }
            })
        })
        .collect::<Result<Vec<_>>>()?;
    let message = expecting.map_or_else(
        || {
            format!(
                "data did not match any variant of untagged enum {}",
                input.ident
            )
        },
        LitStr::value,
    );
    Ok(quote! {
        let human_readable = deserializer.is_human_readable();
        let value = <::mcrs_minecraft_dispatch::Buffered as ::serde::Deserialize>::deserialize(
            deserializer,
        )?;
        #(#attempts)*
        ::core::result::Result::Err(<__D::Error as ::serde::de::Error>::custom(#message))
    })
}

fn only_field(fields: &Fields) -> Option<&Type> {
    match fields {
        Fields::Unnamed(fields) if fields.unnamed.len() == 1 => {
            fields.unnamed.first().map(|field| &field.ty)
        }
        _ => None,
    }
}

fn text_variant(input: &mut DeriveInput, name: &Ident) -> Result<(Ident, Type)> {
    let Data::Enum(data) = &mut input.data else {
        return Err(Error::new_spanned(
            &input.ident,
            "a tagged value is an enum",
        ));
    };
    let variant = data
        .variants
        .iter_mut()
        .find(|variant| variant.ident == *name)
        .ok_or_else(|| Error::new_spanned(name, "no variant of this name"))?;
    let field = only_field(&variant.fields)
        .cloned()
        .ok_or_else(|| Error::new_spanned(name, "expected one unnamed field"))?;
    variant.attrs.push(parse_quote!(#[serde(skip)]));
    Ok((variant.ident.clone(), field))
}
