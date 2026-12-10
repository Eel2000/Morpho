//! Procedural macros of Morpho. Use them through `morpho_core`
//! (`morpho_core::prelude::*` brings in `#[component]`).

use proc_macro::TokenStream;
use proc_macro2::Span;
use proc_macro2::TokenStream as TokenStream2;
use proc_macro_crate::{crate_name, FoundCrate};
use quote::{format_ident, quote, ToTokens};
use syn::spanned::Spanned;
use syn::{
    parse_macro_input, parse_quote, Error, FnArg, ItemFn, Pat, PathArguments, ReturnType, Type,
    TypeParamBound,
};

/// Turns a function into a component whose parameters are compared between
/// passes (docs/architecture.md §4, "Skipping").
///
/// ```ignore
/// #[component]
/// fn row(title: String, on_tap: impl Fn() + 'static) -> impl View {
///     button(title, move || on_tap())
/// }
/// ```
///
/// - Parameters become the component's props. When the parent rebuilds and
///   every parameter compares equal (`PartialEq`), the body is skipped.
///   Parameters whose type is not `PartialEq` count as changed every time.
/// - `impl Fn(..)` parameters are callbacks: they never count as a change, and
///   calling one always calls the closure the parent passed last.
/// - `Rc` and `Arc` parameters compare by pointer first, then by value.
/// - Debug builds report parameters that cannot be compared once, through
///   `morpho_core::view::not_skippable()` and stderr.
/// - Generic components work; type parameters need `'static`, and a
///   parameter of a generic type is compared when the declared bounds make it
///   `PartialEq` (`T: PartialEq` for `Vec<T>`).
/// - Parameters are owned (`String`, not `&str`) and `Clone`: the body may run
///   again later, from state changes, and gets its own copy each time.
/// - State the body reads makes it run again as before.
#[proc_macro_attribute]
pub fn component(attr: TokenStream, item: TokenStream) -> TokenStream {
    if !attr.is_empty() {
        return Error::new(
            TokenStream2::from(attr).span(),
            "#[component] takes no arguments",
        )
        .to_compile_error()
        .into();
    }
    let func = parse_macro_input!(item as ItemFn);
    expand(func)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// A parameter of the component function.
struct Param {
    name: syn::Ident,
    mutable: bool,
    kind: Kind,
}

enum Kind {
    /// A value, compared with `PartialEq` when it has it.
    Value(Type),
    /// An `impl Fn(inputs) -> output` callback.
    Callback { inputs: Vec<Type>, output: Type },
}

fn expand(mut func: ItemFn) -> syn::Result<TokenStream2> {
    let sig = &func.sig;
    if let Some(lt) = sig.generics.lifetimes().next() {
        return Err(Error::new(
            lt.span(),
            "#[component] functions cannot take lifetime parameters: parameters are kept              after the call returns, so they must be owned",
        ));
    }
    if let Some(t) = &sig.asyncness {
        return Err(Error::new(t.span, "#[component] functions cannot be async"));
    }
    if let ReturnType::Default = sig.output {
        return Err(Error::new(
            sig.fn_token.span,
            "#[component] functions return a view: add `-> impl View`",
        ));
    }

    let mut params = Vec::new();
    for input in &sig.inputs {
        params.push(param(input)?);
    }

    // `impl Fn()` becomes `impl Fn() + 'static` in the signature: the closure
    // is kept past the call.
    for input in &mut func.sig.inputs {
        if let FnArg::Typed(pt) = input {
            if let Type::ImplTrait(it) = &mut *pt.ty {
                let has_static = it
                    .bounds
                    .iter()
                    .any(|b| matches!(b, TypeParamBound::Lifetime(l) if l.ident == "static"));
                if !has_static {
                    it.bounds.push(parse_quote!('static));
                }
            }
        }
    }

    let sig = &func.sig;
    let core = core_path();
    // The props struct declares its own copy of the function's type
    // parameters (an item inside a function cannot use the outer ones).
    let (impl_generics, ty_generics, where_clause) = sig.generics.split_for_impl();
    let generics = &sig.generics;
    let static_bound = quote!(__Props #ty_generics: ::core::clone::Clone + 'static);
    let props_where = match where_clause {
        Some(w) => quote!(#w, #static_bound),
        None => quote!(where #static_bound),
    };
    let fn_name = sig.ident.to_string();
    // Keeps type parameters used only outside the parameters (the return
    // type, the body) valid on the struct.
    let type_params: Vec<_> = sig.generics.type_params().map(|t| &t.ident).collect();
    let phantom_field = quote!(__phantom: ::core::marker::PhantomData<fn() -> (#(#type_params,)*)>);
    let phantom_init = quote!(__phantom: ::core::marker::PhantomData);
    let fields = params.iter().map(|p| {
        let name = &p.name;
        match &p.kind {
            Kind::Value(ty) => quote!(#name: #ty),
            Kind::Callback { inputs, output } => {
                quote!(#name: #core::Handler<dyn ::core::ops::Fn(#(#inputs),*) -> #output>)
            }
        }
    });
    let updates = params.iter().map(|p| {
        let name = &p.name;
        match &p.kind {
            Kind::Value(_) => quote! {
                if !(&&#core::__private::EqProbe(&self.#name, &__new.#name)).probe_eq(
                    ::core::concat!(::core::module_path!(), "::", #fn_name, ": `", ::core::stringify!(#name), "`"),
                ) {
                    self.#name = __new.#name;
                    __changed = true;
                }
            },
            Kind::Callback { .. } => quote!(self.#name.set(__new.#name);),
        }
    });
    let inits = params.iter().map(|p| {
        let name = &p.name;
        match &p.kind {
            Kind::Value(_) => quote!(#name),
            Kind::Callback { inputs, output } => quote! {
                #name: #core::Handler::<dyn ::core::ops::Fn(#(#inputs),*) -> #output>::new(
                    ::std::rc::Rc::new(#name),
                )
            },
        }
    });
    let lets = params.iter().map(|p| {
        let name = &p.name;
        let mutability = p.mutable.then(|| quote!(mut));
        match &p.kind {
            Kind::Value(_) => quote! {
                #[allow(unused_variables)]
                let #mutability #name = ::core::clone::Clone::clone(&__props.#name);
            },
            Kind::Callback { inputs, output } => {
                let args: Vec<_> = (0..inputs.len()).map(|i| format_ident!("__a{i}")).collect();
                quote! {
                    #[allow(unused_variables)]
                    let #mutability #name = {
                        let __handler = ::core::clone::Clone::clone(&__props.#name);
                        move |#(#args: #inputs),*| -> #output { (__handler.get())(#(#args),*) }
                    };
                }
            }
        }
    });

    let clones = params.iter().map(|p| {
        let name = &p.name;
        quote!(#name: ::core::clone::Clone::clone(&self.#name))
    });
    let block = &func.block;
    let body = quote! {{
        struct __Props #generics #where_clause { #(#fields,)* #phantom_field }

        // By hand: a derive would require `Clone` of every type parameter.
        impl #impl_generics ::core::clone::Clone for __Props #ty_generics #where_clause {
            fn clone(&self) -> Self {
                Self { #(#clones,)* #phantom_init }
            }
        }

        impl #impl_generics #core::Props for __Props #ty_generics #props_where {
            fn update(&mut self, __new: Self) -> bool {
                #[allow(unused_imports)]
                use #core::__private::{ViaFallback as _, ViaPartialEq as _, ViaPointer as _};
                #[allow(unused_mut)]
                let mut __changed = false;
                #(#updates)*
                __changed
            }
        }

        #core::component_with(
            __Props { #(#inits,)* #phantom_init },
            |__props: &__Props #ty_generics| {
                #(#lets)*
                #block
            },
        )
    }};
    func.block = syn::parse2(body)?;
    Ok(func.into_token_stream())
}

fn param(input: &FnArg) -> syn::Result<Param> {
    let pt = match input {
        FnArg::Receiver(r) => {
            return Err(Error::new(
                r.span(),
                "#[component] functions cannot take `self`",
            ))
        }
        FnArg::Typed(pt) => pt,
    };
    let (name, mutable) = match &*pt.pat {
        Pat::Ident(p) if p.by_ref.is_none() && p.subpat.is_none() => {
            (p.ident.clone(), p.mutability.is_some())
        }
        other => {
            return Err(Error::new(
                other.span(),
                "#[component] parameters must be plain names",
            ))
        }
    };
    let kind = match &*pt.ty {
        Type::Reference(r) => {
            return Err(Error::new(
                r.span(),
                "#[component] parameters must be owned (`String`, not `&str`): \
                 the body may run again after the call returns",
            ))
        }
        Type::ImplTrait(it) => callback(it)?,
        ty => Kind::Value(ty.clone()),
    };
    Ok(Param {
        name,
        mutable,
        kind,
    })
}

/// `impl Fn(A, B) -> R [+ 'static]`.
fn callback(it: &syn::TypeImplTrait) -> syn::Result<Kind> {
    let unsupported = || {
        Error::new(
            it.span(),
            "#[component] takes `impl Fn(..)` callbacks; for other traits use a concrete type",
        )
    };
    let mut found = None;
    for bound in &it.bounds {
        match bound {
            TypeParamBound::Lifetime(l) if l.ident == "static" => {}
            TypeParamBound::Trait(t) if found.is_none() => {
                let last = t.path.segments.last().ok_or_else(unsupported)?;
                if last.ident == "FnMut" || last.ident == "FnOnce" {
                    return Err(Error::new(
                        last.ident.span(),
                        "#[component] callbacks must be `impl Fn(..)`: the component may \
                         call them many times, and from more than one place",
                    ));
                }
                if last.ident != "Fn" {
                    return Err(unsupported());
                }
                let PathArguments::Parenthesized(args) = &last.arguments else {
                    return Err(unsupported());
                };
                let output = match &args.output {
                    ReturnType::Default => parse_quote!(()),
                    ReturnType::Type(_, ty) => (**ty).clone(),
                };
                found = Some(Kind::Callback {
                    inputs: args.inputs.iter().cloned().collect(),
                    output,
                });
            }
            _ => return Err(unsupported()),
        }
    }
    found.ok_or_else(unsupported)
}

/// `morpho_core::view` as the calling crate can name it: through
/// `morpho-core` when it depends on it (or is it), else through `morpho-ui`,
/// which re-exports it, so an app that only depends on `morpho-ui` works.
fn core_path() -> TokenStream2 {
    let named = |name: String| {
        let ident = syn::Ident::new(&name.replace('-', "_"), Span::call_site());
        quote!(::#ident::view)
    };
    match crate_name("morpho-core") {
        // Inside morpho-core, `extern crate self as morpho_core` names it.
        Ok(FoundCrate::Itself) => quote!(::morpho_core::view),
        Ok(FoundCrate::Name(name)) => named(name),
        Err(_) => match crate_name("morpho-ui") {
            Ok(FoundCrate::Name(name)) => named(name),
            _ => quote!(::morpho_core::view),
        },
    }
}
