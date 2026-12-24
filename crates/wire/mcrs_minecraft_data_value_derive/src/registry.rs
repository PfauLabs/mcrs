use proc_macro2::TokenStream as Tokens;
use quote::quote;
use syn::{Data, DeriveInput, Error, Ident, LitStr, Path, Result, WherePredicate, parse_quote};

use crate::args::RegistryArgs;
use crate::held_copy::{held_copy, held_type};
use crate::implementation::deserialize;

enum Target {
    Entry(Ident),
    Id(LitStr),
}

fn target(variant: &mut syn::Variant) -> Result<Target> {
    let mut target = Target::Entry(variant.ident.clone());
    for attr in (variant.attrs).extract_if(.., |attr| attr.path().is_ident("data_value")) {
        attr.parse_nested_meta(|meta| {
            target = if meta.path.is_ident("id") {
                Target::Id(meta.value()?.parse()?)
            } else {
                Target::Entry(meta.path.require_ident()?.clone())
            };
            Ok(())
        })?;
    }
    Ok(target)
}

pub(crate) fn registry(args: &RegistryArgs, mut input: DeriveInput) -> Result<Tokens> {
    let Data::Enum(data) = &mut input.data else {
        return Err(Error::new_spanned(
            &input.ident,
            "a value read by a registry is an enum",
        ));
    };
    let mut variants = Vec::with_capacity(data.variants.len());
    for variant in &mut data.variants {
        variants.push((variant.ident.clone(), target(variant)?));
    }

    let deserialize = read(args, &input, &variants)?;
    input.attrs.push(parse_quote!(#[serde(remote = "Self")]));
    let serialize = serialize(args, &input);

    let registry = &args.registry;
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let kind = kind(&input, registry, &variants);
    let location = location(registry, &variants);
    Ok(quote! {
        #[derive(::serde::Serialize)]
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

fn read(args: &RegistryArgs, input: &DeriveInput, variants: &[(Ident, Target)]) -> Result<Tokens> {
    let RegistryArgs {
        registry,
        key,
        mode,
        ..
    } = args;
    let krate = quote!(::mcrs_minecraft_data_value);
    let copy = held_copy(input, &[], None)?;
    let held = held_type(input, mode.as_ref());
    let lookups = lookups(args, variants);
    let body = quote! {
        #lookups
        let value = <#krate::DataValue as ::serde::Deserialize>::deserialize(deserializer)?;
        let chosen = #krate::by_registry::<__D::Error>(
            value,
            #key,
            <#registry as #krate::__resource::Registered>::REGISTRY.location(),
            variant,
            is_known,
        )?;
        #held::deserialize(chosen).map_err(<__D::Error as ::serde::de::Error>::custom)
    };
    deserialize(input, &copy, mode.as_ref(), &body)
}

fn serialize(args: &RegistryArgs, input: &DeriveInput) -> Tokens {
    let RegistryArgs {
        key,
        key_last,
        mode,
        ..
    } = args;
    let krate = quote!(::mcrs_minecraft_data_value);
    let write = if *key_last {
        quote!(write_tag_last)
    } else {
        quote!(write)
    };
    let name = &input.ident;
    let (impl_generics, ty_generics, where_clause) = input.generics.split_for_impl();
    let (codec_generics, codec_type, ser_where) = match mode {
        Some(mode) => (quote!(), quote!(#name<#mode>), quote!()),
        None => {
            let own = where_clause
                .into_iter()
                .flat_map(|clause| &clause.predicates);
            let params = input.generics.type_params().map(|param| &param.ident);
            let bounds =
                params.map(|param| -> WherePredicate { parse_quote!(#param: ::serde::Serialize) });
            (
                quote!(#impl_generics),
                quote!(#name #ty_generics),
                quote!(where #(#own,)* #(#bounds,)*),
            )
        }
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

fn lookups(args: &RegistryArgs, variants: &[(Ident, Target)]) -> Tokens {
    let RegistryArgs {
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
