use proc_macro2::{Span, TokenStream, TokenTree};
use quote::{ToTokens, quote};
use syn::ext::IdentExt;
use syn::{
    Data, DeriveInput, Error, Expr, Fields, Generics, Ident, Lit, Member, Result, Type, UnOp,
    Variant, parse_quote,
};

pub(crate) struct Shape {
    pub(crate) name: Ident,
    pub(crate) generics: Generics,
    pub(crate) body: Body,
}

pub(crate) enum Body {
    Struct(Vec<Slot>),
    Enum(Vec<Case>),
}

pub(crate) struct Case {
    pub(crate) name: Ident,
    pub(crate) tag: i32,
    pub(crate) slots: Vec<Slot>,
}

pub(crate) struct Slot {
    pub(crate) member: Member,
    pub(crate) binding: Ident,
    pub(crate) ty: Type,
}

impl Shape {
    pub(crate) fn read(input: DeriveInput) -> Result<Self> {
        let body = match input.data {
            Data::Struct(data) => Body::Struct(slots(data.fields)),
            Data::Enum(data) if data.variants.is_empty() => {
                return Err(Error::new(
                    input.ident.span(),
                    "an enum without variants has no wire form",
                ));
            }
            Data::Enum(data) => Body::Enum(cases(data.variants)?),
            Data::Union(data) => {
                return Err(Error::new(
                    data.union_token.span,
                    "a union has no wire form",
                ));
            }
        };
        Ok(Self {
            name: input.ident,
            generics: input.generics,
            body,
        })
    }

    pub(crate) fn owner(&self) -> String {
        self.name.unraw().to_string()
    }

    pub(crate) fn bounded_generics(&self, bound: &TokenStream) -> Generics {
        let parameters: Vec<&Ident> = self.generics.type_params().map(|p| &p.ident).collect();
        let slots: Vec<&Slot> = match &self.body {
            Body::Struct(slots) => slots.iter().collect(),
            Body::Enum(cases) => cases.iter().flat_map(|case| &case.slots).collect(),
        };
        let mut generics = self.generics.clone();
        let mut seen = Vec::new();
        for slot in slots {
            let ty = &slot.ty;
            let tokens = ty.to_token_stream();
            let text = tokens.to_string();
            if names_any(tokens, &parameters) && !seen.contains(&text) {
                seen.push(text);
                generics
                    .make_where_clause()
                    .predicates
                    .push(parse_quote!(#ty: #bound));
            }
        }
        generics
    }
}

pub(crate) fn local(name: &str) -> Ident {
    Ident::new(name, Span::mixed_site())
}

pub(crate) fn site(owner: &str, member: &Member) -> TokenStream {
    let field = match member {
        Member::Named(name) => name.unraw().to_string(),
        Member::Unnamed(index) => index.index.to_string(),
    };
    quote!(&::mcrs_minecraft_wire::__private::Site { owner: #owner, field: #field })
}

fn names_any(tokens: TokenStream, parameters: &[&Ident]) -> bool {
    let mut colons = 0_u8;
    for tree in tokens {
        let after_path_separator = colons >= 2;
        colons = match &tree {
            TokenTree::Punct(punct) if punct.as_char() == ':' => colons.saturating_add(1),
            _ => 0,
        };
        let found = match tree {
            TokenTree::Ident(ident) => !after_path_separator && parameters.contains(&&ident),
            TokenTree::Group(group) => names_any(group.stream(), parameters),
            TokenTree::Punct(_) | TokenTree::Literal(_) => false,
        };
        if found {
            return true;
        }
    }
    false
}

fn slots(fields: Fields) -> Vec<Slot> {
    let members: Vec<Member> = fields.members().collect();
    members
        .into_iter()
        .zip(fields)
        .enumerate()
        .map(|(index, (member, field))| Slot {
            member,
            binding: local(&format!("f{index}")),
            ty: field.ty,
        })
        .collect()
}

fn cases(variants: impl IntoIterator<Item = Variant>) -> Result<Vec<Case>> {
    let mut next = Some(0_i32);
    variants
        .into_iter()
        .map(|variant| {
            let tag = match &variant.discriminant {
                Some((_, expression)) => literal_tag(expression)?,
                None => next.ok_or_else(|| tag_too_large(variant.ident.span()))?,
            };
            next = tag.checked_add(1);
            Ok(Case {
                name: variant.ident,
                tag,
                slots: slots(variant.fields),
            })
        })
        .collect()
}

fn literal_tag(expression: &Expr) -> Result<i32> {
    let (negative, operand) = match ungrouped(expression) {
        Expr::Unary(unary) if matches!(unary.op, UnOp::Neg(_)) => (true, ungrouped(&unary.expr)),
        other => (false, other),
    };
    let Expr::Lit(syn::ExprLit {
        lit: Lit::Int(literal),
        ..
    }) = operand
    else {
        return Err(Error::new_spanned(
            expression,
            "the discriminant must be an integer literal",
        ));
    };
    literal
        .base10_parse::<i64>()
        .ok()
        .and_then(|magnitude| {
            if negative {
                magnitude.checked_neg()
            } else {
                Some(magnitude)
            }
        })
        .and_then(|value| i32::try_from(value).ok())
        .ok_or_else(|| tag_too_large(literal.span()))
}

fn ungrouped(expression: &Expr) -> &Expr {
    match expression {
        Expr::Group(group) => ungrouped(&group.expr),
        other => other,
    }
}

fn tag_too_large(span: Span) -> Error {
    Error::new(span, "the tag does not fit in a VarInt")
}
