use proc_macro2::{Literal, TokenStream};
use quote::quote;
use syn::ext::IdentExt;
use syn::{Error, GenericParam, Lifetime, LifetimeParam, Member, Result};

use crate::shape::{Body, Shape, Slot, local, site};

pub(crate) fn expand(shape: &Shape) -> Result<TokenStream> {
    let mut lifetimes = shape.generics.lifetimes();
    let declared = lifetimes.next().map(|parameter| parameter.lifetime.clone());
    if let Some(second) = lifetimes.next() {
        return Err(Error::new(
            second.lifetime.span(),
            "the type can borrow with one lifetime only",
        ));
    }
    let added = declared.is_none();
    let lifetime =
        declared.unwrap_or_else(|| Lifetime::new("'__wire", proc_macro2::Span::call_site()));

    let input = local("input");
    let owner = shape.owner();
    let (parameter, body) = match &shape.body {
        Body::Struct(slots) => {
            let fields = reads(&owner, slots, &input);
            let parameter = if slots.is_empty() {
                quote!(_)
            } else {
                quote!(#input)
            };
            (parameter, quote!(::core::result::Result::Ok(Self #fields)))
        }
        Body::Enum(cases) => {
            let tag = local("tag");
            let tag_site = site(&owner, &Member::Named(tag.clone()));
            let arms = cases.iter().map(|case| {
                let variant = &case.name;
                let value = Literal::i32_unsuffixed(case.tag);
                let owner = format!("{owner}::{}", variant.unraw());
                let fields = reads(&owner, &case.slots, &input);
                quote!(#value => Self::#variant #fields,)
            });
            (
                quote!(#input),
                quote! {
                    let ::mcrs_minecraft_wire::__private::VarInt(#tag) =
                        ::mcrs_minecraft_wire::__private::read(#input, #tag_site)?;
                    ::core::result::Result::Ok(match #tag {
                        #(#arms)*
                        #tag => {
                            return ::core::result::Result::Err(::core::convert::From::from(
                                ::mcrs_minecraft_wire::__private::ErrorKind::UnknownTag {
                                    ty: #owner,
                                    tag: #tag,
                                },
                            ));
                        }
                    })
                },
            )
        }
    };

    let name = &shape.name;
    let mut generics =
        shape.bounded_generics(&quote!(::mcrs_minecraft_wire::__private::Decode<#lifetime>));
    if added {
        generics.params.insert(
            0,
            GenericParam::Lifetime(LifetimeParam::new(lifetime.clone())),
        );
    }
    let (impl_generics, _, where_clause) = generics.split_for_impl();
    let (_, type_generics, _) = shape.generics.split_for_impl();
    Ok(quote! {
        #[automatically_derived]
        impl #impl_generics ::mcrs_minecraft_wire::__private::Decode<#lifetime>
            for #name #type_generics
        #where_clause
        {
            fn decode(
                #parameter: &mut &#lifetime [u8],
            ) -> ::mcrs_minecraft_wire::__private::Result<Self> {
                #body
            }
        }
    })
}

fn reads(owner: &str, slots: &[Slot], input: &syn::Ident) -> TokenStream {
    let reads = slots.iter().map(|slot| {
        let member = &slot.member;
        let site = site(owner, member);
        quote!(#member: ::mcrs_minecraft_wire::__private::read(#input, #site)?)
    });
    quote!({ #(#reads),* })
}
