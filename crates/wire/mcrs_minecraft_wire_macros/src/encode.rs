use proc_macro2::{Literal, TokenStream};
use quote::quote;
use syn::Ident;
use syn::ext::IdentExt;

use crate::shape::{Body, Shape, Slot, local, site};

pub(crate) fn expand(shape: &Shape) -> TokenStream {
    let out = local("out");
    let (parameter, body) = match &shape.body {
        Body::Struct(slots) => {
            let fields = pattern(slots);
            let writes = writes(&shape.owner(), slots, &out);
            let parameter = if slots.is_empty() {
                quote!(_)
            } else {
                quote!(#out)
            };
            (
                parameter,
                quote! {
                    let Self #fields = self;
                    #writes
                },
            )
        }
        Body::Enum(cases) => {
            let arms = cases.iter().map(|case| {
                let variant = &case.name;
                let fields = pattern(&case.slots);
                let tag = Literal::i32_unsuffixed(case.tag);
                let owner = format!("{}::{}", shape.owner(), variant.unraw());
                let writes = writes(&owner, &case.slots, &out);
                quote! {
                    Self::#variant #fields => {
                        ::mcrs_minecraft_wire::__private::Encode::encode(
                            &::mcrs_minecraft_wire::__private::VarInt(#tag),
                            #out,
                        )?;
                        #writes
                    }
                }
            });
            (quote!(#out), quote!(match self { #(#arms)* }))
        }
    };

    let name = &shape.name;
    let generics = shape.bounded_generics(&quote!(::mcrs_minecraft_wire::__private::Encode));
    let (impl_generics, _, where_clause) = generics.split_for_impl();
    let (_, type_generics, _) = shape.generics.split_for_impl();
    quote! {
        #[automatically_derived]
        impl #impl_generics ::mcrs_minecraft_wire::__private::Encode for #name #type_generics
        #where_clause
        {
            #[inline]
            fn encode(
                &self,
                #parameter: &mut impl ::mcrs_minecraft_wire::__private::Sink,
            ) -> ::mcrs_minecraft_wire::__private::Result<()> {
                #body
                ::core::result::Result::Ok(())
            }
        }
    }
}

fn pattern(slots: &[Slot]) -> TokenStream {
    let members = slots.iter().map(|slot| &slot.member);
    let bindings = slots.iter().map(|slot| &slot.binding);
    quote!({ #(#members: #bindings),* })
}

fn writes(owner: &str, slots: &[Slot], out: &Ident) -> TokenStream {
    slots
        .iter()
        .map(|slot| {
            let binding = &slot.binding;
            let site = site(owner, &slot.member);
            quote!(::mcrs_minecraft_wire::__private::write(#binding, #out, #site)?;)
        })
        .collect()
}
