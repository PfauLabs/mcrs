use proc_macro::TokenStream;
use proc_macro2::{Span, TokenStream as Tokens, TokenTree};
use quote::{ToTokens, format_ident, quote};
use syn::meta::ParseNestedMeta;
use syn::punctuated::Punctuated;
use syn::visit::Visit;
use syn::visit_mut::VisitMut;
use syn::{
    Attribute, Data, DeriveInput, Error, Expr, Field, Fields, GenericParam, Ident, LitStr, Meta,
    Result, Token, Type, TypeParamBound, parse_macro_input, parse_quote,
};

#[proc_macro_attribute]
pub fn registry_value(args: TokenStream, item: TokenStream) -> TokenStream {
    parse_macro_input!(args as syn::parse::Nothing);
    let mut input = parse_macro_input!(item as DeriveInput);
    match bound_serde(&mut input) {
        Ok(()) => input.into_token_stream().into(),
        Err(error) => error.into_compile_error().into(),
    }
}

#[proc_macro_derive(Resolve)]
pub fn derive_resolve(item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as DeriveInput);
    resolve(&input, &RESOLVE)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

#[proc_macro_derive(FromWire)]
pub fn derive_from_wire(item: TokenStream) -> TokenStream {
    let input = parse_macro_input!(item as DeriveInput);
    resolve(&input, &FROM_WIRE)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

struct Form {
    krate: &'static str,
    trait_name: &'static str,
    mode: &'static str,
    to_resolved: &'static str,
    from_resolved: &'static str,
    resolver: &'static str,
    namer: &'static [&'static str],
}

impl Form {
    fn home(&self) -> Tokens {
        let krate = format_ident!("{}", self.krate);
        quote!(::mcrs_minecraft_registries::#krate)
    }
}

const RESOLVE: Form = Form {
    krate: "__resource_id",
    trait_name: "Resolve",
    mode: "Named",
    to_resolved: "resolve",
    from_resolved: "name",
    resolver: "Resolver",
    namer: &["Namer", "Resolver"],
};

const FROM_WIRE: Form = Form {
    krate: "__wire",
    trait_name: "FromWire",
    mode: "Wire",
    to_resolved: "from_wire",
    from_resolved: "to_wire",
    resolver: "WireNames",
    namer: &["WireNames"],
};

fn has_serde_bound(attrs: &[Attribute]) -> Result<bool> {
    let mut bound = false;
    for attr in attrs.iter().filter(|attr| attr.path().is_ident("serde")) {
        attr.parse_nested_meta(|meta| {
            bound |= meta.path.is_ident("bound");
            skip_meta_value(&meta)
        })?;
    }
    Ok(bound)
}

fn skip_meta_value(meta: &ParseNestedMeta) -> Result<()> {
    if meta.input.peek(Token![=]) {
        meta.value()?.parse::<Expr>()?;
    } else if meta.input.peek(syn::token::Paren) {
        meta.parse_nested_meta(|inner| {
            if inner.input.peek(Token![=]) {
                inner.value()?.parse::<Expr>()?;
            }
            Ok(())
        })?;
    }
    Ok(())
}

fn bound_serde(input: &mut DeriveInput) -> Result<()> {
    let mode = mode_param(&input.generics)?;
    if !has_serde_bound(&input.attrs)? {
        let bound = serde_bound(&input.data, &mode);
        let after_derives = input
            .attrs
            .iter()
            .rposition(|attr| attr.path().is_ident("derive"))
            .map_or(0, |at| at + 1);
        insert_attr(&mut input.attrs, after_derives, bound);
    }
    insert_attr(
        &mut input.attrs,
        0,
        parse_quote!(#[derive(::mcrs_minecraft_registries::Resolve)]),
    );
    name_mode(&mut input.attrs);
    Ok(())
}

fn name_mode(attrs: &mut [Attribute]) {
    for attr in attrs {
        if let Meta::List(list) = &mut attr.meta
            && let Some(segment) = list.path.segments.last()
            && segment.ident == "data_value"
            && reads_registry(&list.tokens)
        {
            let args = &list.tokens;
            list.tokens = quote!(mode = ::mcrs_minecraft_registries::Named, #args);
        }
    }
}

fn reads_registry(args: &Tokens) -> bool {
    let mut args = args.clone().into_iter();
    args.any(|token| matches!(token, TokenTree::Ident(name) if name == "registry"))
}

fn insert_attr(attrs: &mut Vec<Attribute>, at: usize, attr: Attribute) {
    let mut rest = std::mem::take(attrs).into_iter();
    attrs.extend(rest.by_ref().take(at));
    attrs.push(attr);
    attrs.extend(rest);
}

fn serde_bound(data: &Data, mode: &Ident) -> Attribute {
    let mut types: Vec<String> = Vec::new();
    for field in all_fields(data) {
        if mentions(&field.ty, mode) {
            let ty = field.ty.to_token_stream().to_string();
            if !types.contains(&ty) {
                types.push(ty);
            }
        }
    }
    let bounds = |of: &str| {
        let bounds: Vec<String> = types.iter().map(|ty| format!("{ty}: {of}")).collect();
        LitStr::new(&bounds.join(", "), Span::call_site())
    };
    let serialize = bounds("::serde::Serialize");
    let deserialize = bounds("::serde::Deserialize<'de>");
    parse_quote!(#[serde(bound(serialize = #serialize, deserialize = #deserialize))])
}

fn all_fields(data: &Data) -> Vec<&Field> {
    match data {
        Data::Struct(data) => data.fields.iter().collect(),
        Data::Enum(data) => data.variants.iter().flat_map(|v| v.fields.iter()).collect(),
        Data::Union(_) => Vec::new(),
    }
}

fn is_refs(bound: &TypeParamBound) -> bool {
    matches!(bound, TypeParamBound::Trait(bound)
        if bound.path.segments.last().is_some_and(|segment| segment.ident == "Refs"))
}

fn mode_param(generics: &syn::Generics) -> Result<Ident> {
    let mut mode = None;
    for param in &generics.params {
        match param {
            GenericParam::Type(param) if param.bounds.iter().any(is_refs) && mode.is_none() => {
                mode = Some(param.ident.clone());
            }
            other => {
                return Err(Error::new_spanned(
                    other,
                    "a registry value takes one generic parameter, its mode `M: Refs`",
                ));
            }
        }
    }
    mode.ok_or_else(|| {
        Error::new(
            Span::call_site(),
            "a registry value takes a mode parameter `M: Refs`",
        )
    })
}

struct Mentions<'a> {
    mode: &'a Ident,
    found: bool,
}

impl Visit<'_> for Mentions<'_> {
    fn visit_ident(&mut self, ident: &Ident) {
        self.found |= self.mode == ident;
    }
}

fn mentions(ty: &Type, mode: &Ident) -> bool {
    let mut visit = Mentions { mode, found: false };
    visit.visit_type(ty);
    visit.found
}

struct Substitute<'a> {
    mode: &'a Ident,
    with: Type,
}

impl VisitMut for Substitute<'_> {
    fn visit_type_mut(&mut self, ty: &mut Type) {
        if let Type::Path(path) = ty
            && path.qself.is_none()
            && path.path.leading_colon.is_none()
            && let Some(first) = path.path.segments.first()
            && first.ident == *self.mode
            && first.arguments.is_none()
        {
            let rest: Punctuated<syn::PathSegment, Token![::]> =
                path.path.segments.iter().skip(1).cloned().collect();
            let with = &self.with;
            *ty = if rest.is_empty() {
                with.clone()
            } else {
                parse_quote!(<#with as ::mcrs_minecraft_registries::Refs>::#rest)
            };
        }
        syn::visit_mut::visit_type_mut(self, ty);
    }
}

fn substitute(ty: &Type, mode: &Ident, with: &Type) -> Type {
    let mut ty = ty.clone();
    Substitute {
        mode,
        with: with.clone(),
    }
    .visit_type_mut(&mut ty);
    ty
}

fn renamed(field: &Field) -> Result<Option<String>> {
    let mut rename = None;
    for attr in field
        .attrs
        .iter()
        .filter(|attr| attr.path().is_ident("serde"))
    {
        attr.parse_nested_meta(|meta| {
            if meta.path.is_ident("rename") && meta.input.peek(Token![=]) {
                rename = Some(meta.value()?.parse::<LitStr>()?.value());
                Ok(())
            } else {
                skip_meta_value(&meta)
            }
        })?;
    }
    Ok(rename)
}

fn label(field: &Field, at: usize) -> Result<String> {
    Ok(renamed(field)?.unwrap_or_else(|| match &field.ident {
        Some(ident) => ident.to_string(),
        None => at.to_string(),
    }))
}

struct Conversion {
    pattern: Tokens,
    resolved: Tokens,
    named: Tokens,
}

fn convert(fields: &Fields, mode: &Ident, resolved_mode: &Type, form: &Form) -> Result<Conversion> {
    let home = form.home();
    let trait_name = format_ident!("{}", form.trait_name);
    let to_resolved_fn = format_ident!("{}", form.to_resolved);
    let from_resolved_fn = format_ident!("{}", form.from_resolved);
    let mut patterns = Vec::new();
    let mut resolved = Vec::new();
    let mut named = Vec::new();
    for (at, field) in fields.iter().enumerate() {
        let binding = format_ident!("__field{at}");
        let label = label(field, at)?;
        let (to_resolved, to_named) = if mentions(&field.ty, mode) {
            let ty = substitute(&field.ty, mode, resolved_mode);
            (
                quote!(<#ty as #home::#trait_name>::#to_resolved_fn(#binding, ctx).map_err(|e| e.at(#label))?),
                quote!(<#ty as #home::#trait_name>::#from_resolved_fn(#binding, names).map_err(|e| e.at(#label))?),
            )
        } else {
            (
                quote!(#binding),
                quote!(::core::clone::Clone::clone(#binding)),
            )
        };
        if let Some(ident) = &field.ident {
            patterns.push(quote!(#ident: #binding));
            resolved.push(quote!(#ident: #to_resolved));
            named.push(quote!(#ident: #to_named));
        } else {
            patterns.push(quote!(#binding));
            resolved.push(to_resolved);
            named.push(to_named);
        }
    }
    let wrap = |items: Vec<Tokens>| match fields {
        Fields::Named(_) => quote!({ #(#items),* }),
        Fields::Unnamed(_) => quote!(( #(#items),* )),
        Fields::Unit => quote!(),
    };
    Ok(Conversion {
        pattern: wrap(patterns),
        resolved: wrap(resolved),
        named: wrap(named),
    })
}

fn resolve(input: &DeriveInput, form: &Form) -> Result<Tokens> {
    let mode = mode_param(&input.generics)?;
    let krate = quote!(::mcrs_minecraft_registries);
    let resolved_mode: Type = parse_quote!(#krate::Resolved);
    let home = form.home();
    let other = format_ident!("{}", form.mode);
    let trait_name = format_ident!("{}", form.trait_name);
    let to_resolved_fn = format_ident!("{}", form.to_resolved);
    let from_resolved_fn = format_ident!("{}", form.from_resolved);
    let resolver = format_ident!("{}", form.resolver);
    let namer = form.namer.iter().map(|bound| format_ident!("{}", bound));
    let name = &input.ident;
    let resolved_ty = quote!(#name<#krate::Resolved>);
    let other_ty = quote!(#name<#krate::#other>);
    let mut resolve_arms = Vec::new();
    let mut name_arms = Vec::new();
    match &input.data {
        Data::Struct(data) => {
            let c = convert(&data.fields, &mode, &resolved_mode, form)?;
            let (pattern, resolved, named) = (&c.pattern, &c.resolved, &c.named);
            resolve_arms.push(
                quote!(#name::<#krate::#other> #pattern => #name::<#krate::Resolved> #resolved),
            );
            name_arms
                .push(quote!(#name::<#krate::Resolved> #pattern => #name::<#krate::#other> #named));
        }
        Data::Enum(data) => {
            for variant in &data.variants {
                let v = &variant.ident;
                let c = convert(&variant.fields, &mode, &resolved_mode, form)?;
                let (pattern, resolved, named) = (&c.pattern, &c.resolved, &c.named);
                resolve_arms.push(quote!(#name::<#krate::#other>::#v #pattern => #name::<#krate::Resolved>::#v #resolved));
                name_arms.push(quote!(#name::<#krate::Resolved>::#v #pattern => #name::<#krate::#other>::#v #named));
            }
        }
        Data::Union(_) => {
            return Err(Error::new_spanned(
                input,
                "a registry value is a struct or an enum",
            ));
        }
    }
    Ok(quote! {
        #[automatically_derived]
        impl #home::#trait_name for #resolved_ty {
            type #other = #other_ty;

            fn #to_resolved_fn<C: #home::#resolver>(
                named: #other_ty,
                ctx: &C,
            ) -> ::core::result::Result<Self, #krate::__resource_id::ResolveError> {
                let _ = ctx;
                ::core::result::Result::Ok(match named { #(#resolve_arms,)* })
            }

            fn #from_resolved_fn<C: #(#home::#namer)+*>(
                &self,
                names: &C,
            ) -> ::core::result::Result<#other_ty, #krate::__resource_id::ResolveError> {
                let _ = names;
                ::core::result::Result::Ok(match self { #(#name_arms,)* })
            }
        }
    })
}
