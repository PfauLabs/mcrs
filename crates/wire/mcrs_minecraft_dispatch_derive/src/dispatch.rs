use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::{
    Data, DeriveInput, Error, Ident, LitStr, Path, Result, Type, WherePredicate, parse_quote,
};

struct Args {
    registry: Path,
    key: LitStr,
    unsupported: Vec<Ident>,
    only: bool,
    key_last: bool,
    mode: Option<Type>,
}

fn args(tokens: proc_macro::TokenStream) -> Result<Args> {
    let mut registry = None;
    let mut key = None;
    let mut unsupported = Vec::new();
    let mut only = false;
    let mut key_last = false;
    let mut mode = None;
    let parser = syn::meta::parser(|meta| {
        if meta.path.is_ident("registry") {
            registry = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("key") {
            key = Some(meta.value()?.parse()?);
        } else if meta.path.is_ident("unsupported") {
            meta.parse_nested_meta(|entry| {
                unsupported.push(entry.path.require_ident()?.clone());
                Ok(())
            })?;
        } else if meta.path.is_ident("only") {
            only = true;
        } else if meta.path.is_ident("key_last") {
            key_last = true;
        } else if meta.path.is_ident("mode") {
            mode = Some(meta.value()?.parse()?);
        } else {
            return Err(meta
                .error("expected `registry`, `key`, `unsupported`, `only`, `key_last` or `mode`"));
        }
        Ok(())
    });
    syn::parse::Parser::parse(parser, tokens)?;
    Ok(Args {
        registry: registry
            .ok_or_else(|| Error::new(proc_macro2::Span::call_site(), "`registry` is required"))?,
        key: key.unwrap_or_else(|| LitStr::new("type", proc_macro2::Span::call_site())),
        unsupported,
        only,
        key_last,
        mode,
    })
}

enum Target {
    Entry(Ident),
    Id(LitStr),
}

fn target(variant: &mut syn::Variant) -> Result<Target> {
    let mut target = Target::Entry(variant.ident.clone());
    let mut kept = Vec::with_capacity(variant.attrs.len());
    for attr in variant.attrs.drain(..) {
        if !attr.path().is_ident("dispatch") {
            kept.push(attr);
            continue;
        }
        attr.parse_nested_meta(|meta| {
            target = if meta.path.is_ident("id") {
                Target::Id(meta.value()?.parse()?)
            } else {
                Target::Entry(meta.path.require_ident()?.clone())
            };
            Ok(())
        })?;
    }
    variant.attrs = kept;
    Ok(target)
}

pub(crate) fn dispatch(
    args_tokens: proc_macro::TokenStream,
    mut input: DeriveInput,
) -> Result<Tokens> {
    let args = args(args_tokens)?;
    let Data::Enum(data) = &mut input.data else {
        return Err(Error::new_spanned(
            &input.ident,
            "a dispatched value is an enum",
        ));
    };
    let mut variants = Vec::with_capacity(data.variants.len());
    for variant in &mut data.variants {
        variants.push((variant.ident.clone(), target(variant)?));
    }

    let named = args.mode.is_some();
    input.attrs.push(parse_quote!(#[serde(remote = "Self")]));

    let registry = &args.registry;
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let de = param_bounds(&input, quote!(::serde::Deserialize<'de>));
    let ser = param_bounds(&input, quote!(::serde::Serialize));
    let (codec_generics, codec_type) = match &args.mode {
        Some(mode) => (quote!(), quote!(#name<#mode>)),
        None => (quote!(#impl_generics), quote!(#name #ty_generics)),
    };
    let predicates = |extra: &[WherePredicate]| {
        if named {
            return quote!();
        }
        let own = where_clause.map(|clause| clause.predicates.iter().cloned().collect::<Vec<_>>());
        let all: Vec<WherePredicate> = own
            .into_iter()
            .flatten()
            .chain(extra.iter().cloned())
            .collect();
        quote!(where #(#all,)*)
    };

    let lookups = lookups(&args, &variants);
    let de_generics = de_generics(input.generics.clone(), named);
    let de_where = predicates(&de);
    let deserialize = deserialize(&args, &lookups, &de_generics, &codec_type, &de_where);
    let ser_where = predicates(&ser);
    let serialize = serialize(&args, &codec_generics, &codec_type, &ser_where);

    let kind = kind(&input, registry, &variants);
    let location = location(registry, &variants);
    Ok(quote! {
        #[derive(::serde::Serialize, ::serde::Deserialize)]
        #input
        #deserialize
        #serialize
        impl #impl_generics #name #ty_generics #where_clause {
            #[must_use]
            pub fn location(&self) -> &'static str {
                #location
            }
        }
        #kind
    })
}

fn deserialize(
    args: &Args,
    lookups: &Tokens,
    de_generics: &Tokens,
    codec_type: &Tokens,
    de_where: &Tokens,
) -> Tokens {
    let Args { registry, key, .. } = args;
    let krate = quote!(::mcrs_minecraft_dispatch);
    let serde = quote!(::serde);
    quote! {
        #[automatically_derived]
        impl #de_generics #serde::Deserialize<'de> for #codec_type #de_where {
            fn deserialize<__D: #serde::Deserializer<'de>>(
                deserializer: __D,
            ) -> ::core::result::Result<Self, __D::Error> {
                struct __Body<__T>(::core::marker::PhantomData<__T>);
                impl #de_generics #serde::de::DeserializeSeed<'de> for __Body<#codec_type> #de_where {
                    type Value = #codec_type;
                    fn deserialize<__B: #serde::Deserializer<'de>>(
                        self,
                        body: __B,
                    ) -> ::core::result::Result<Self::Value, __B::Error> {
                        <#codec_type>::deserialize(body)
                    }
                }
                #lookups
                #krate::read(
                    deserializer,
                    #key,
                    <#registry as #krate::__resource::Registered>::REGISTRY.location(),
                    variant,
                    is_known,
                    __Body(::core::marker::PhantomData),
                )
            }
        }
    }
}

fn serialize(
    args: &Args,
    codec_generics: &Tokens,
    codec_type: &Tokens,
    ser_where: &Tokens,
) -> Tokens {
    let Args { key, key_last, .. } = args;
    let krate = quote!(::mcrs_minecraft_dispatch);
    let write = if *key_last {
        quote!(write_tag_last)
    } else {
        quote!(write)
    };
    quote! {
        #[automatically_derived]
        impl #codec_generics ::serde::Serialize for #codec_type #ser_where {
            fn serialize<__S: ::serde::Serializer>(
                &self,
                serializer: __S,
            ) -> ::core::result::Result<__S::Ok, __S::Error> {
                struct __Body<'__a, __T>(&'__a __T);
                impl #codec_generics ::serde::Serialize for __Body<'_, #codec_type> #ser_where {
                    fn serialize<__B: ::serde::Serializer>(
                        &self,
                        body: __B,
                    ) -> ::core::result::Result<__B::Ok, __B::Error> {
                        <#codec_type>::serialize(self.0, body)
                    }
                }
                let location = <#codec_type>::location(self);
                #krate::#write(serializer, #key, location, &__Body(self))
            }
        }
    }
}

fn lookups(args: &Args, variants: &[(Ident, Target)]) -> Tokens {
    let Args {
        registry,
        unsupported,
        only,
        ..
    } = args;
    let entry_arms = variants
        .iter()
        .filter_map(|(variant, target)| match target {
            Target::Entry(entry) => {
                let label = variant.to_string();
                Some(quote!(<#registry>::#entry => ::core::option::Option::Some(#label),))
            }
            Target::Id(_) => None,
        });
    let id_arms = variants
        .iter()
        .filter_map(|(variant, target)| match target {
            Target::Id(id) => {
                let label = variant.to_string();
                Some(quote!(#id => ::core::option::Option::Some(#label),))
            }
            Target::Entry(_) => None,
        });
    let rest = only.then(|| quote!(_ => ::core::option::Option::None,));
    quote! {
        fn variant(location: &str) -> ::core::option::Option<&'static str> {
            match <#registry>::read(location) {
                ::core::option::Option::Some(entry) => match entry {
                    #(#entry_arms)*
                    #(<#registry>::#unsupported => ::core::option::Option::None,)*
                    #rest
                },
                ::core::option::Option::None => match location {
                    #(#id_arms)*
                    _ => ::core::option::Option::None,
                },
            }
        }

        fn is_known(location: &str) -> bool {
            <#registry>::read(location).is_some()
        }
    }
}

fn kind(input: &DeriveInput, registry: &Path, variants: &[(Ident, Target)]) -> Option<Tokens> {
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let entries: Option<Vec<(&Ident, &Ident)>> = variants
        .iter()
        .map(|(variant, target)| match target {
            Target::Entry(entry) => Some((variant, entry)),
            Target::Id(_) => None,
        })
        .collect();
    entries.map(|entries| {
        let kinds = entries.iter().map(|(_, entry)| quote!(<#registry>::#entry));
        let arms = entries
            .iter()
            .map(|(variant, entry)| quote!(Self::#variant { .. } => <#registry>::#entry,));
        quote! {
            impl #impl_generics #name #ty_generics #where_clause {
                pub const KINDS: &'static [#registry] = &[#(#kinds),*];

                pub fn kind(&self) -> #registry {
                    match self {
                        #(#arms)*
                    }
                }
            }
        }
    })
}

fn location(registry: &Path, variants: &[(Ident, Target)]) -> Tokens {
    let arms = variants.iter().map(|(variant, target)| match target {
        Target::Entry(entry) => {
            quote!(Self::#variant { .. } => <#registry>::#entry.as_static_str(),)
        }
        Target::Id(id) => quote!(Self::#variant { .. } => #id,),
    });
    quote!(match self { #(#arms)* })
}

fn param_bounds(input: &DeriveInput, of: Tokens) -> Vec<WherePredicate> {
    let params = input.generics.type_params().map(|param| &param.ident);
    params.map(|param| parse_quote!(#param: #of)).collect()
}

fn de_generics(mut generics: syn::Generics, named: bool) -> Tokens {
    if named {
        return quote!(<'de>);
    }
    generics.params.insert(0, parse_quote!('de));
    let (impl_generics, _, _) = generics.split_for_impl();
    quote!(#impl_generics)
}
