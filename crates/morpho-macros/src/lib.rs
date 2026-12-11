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

/// Shows a component on its own in the VS Code preview panel
/// (docs/preview.md).
///
/// ```ignore
/// #[preview]
/// #[preview(name = "Dark, large text", dark, font_scale = 1.5)]
/// #[preview(device = "iphone-15", look = "cupertino")]
/// fn todo_row_preview() -> impl View {
///     todo_row(Todo::sample())
/// }
/// ```
///
/// - Each `#[preview(..)]` on the function is one preview; the panel shows
///   them side by side under their component: the function's name without
///   `_preview` (or `preview_`), or `component = "todo_row"`.
/// - Options: `name = ".."`, `component = ".."`, `device = "pixel-8"` (see
///   `morpho_core::preview::DEVICES`), `width = 360, height = 200` (logical
///   pixels, instead of a device), `dark` or `light`,
///   `look = "material" | "cupertino"`, `font_scale = 1.3`. What is not set
///   follows the panel's toolbar.
/// - A free function without parameters that returns a view. One whose
///   component reads services returns `app(..).provide(..).into_root()`.
/// - Previews are registered on the desktop only; on Android and iOS the
///   function stays and nothing else is compiled.
#[proc_macro_attribute]
pub fn preview(attr: TokenStream, item: TokenStream) -> TokenStream {
    let mut func = parse_macro_input!(item as ItemFn);
    expand_preview(attr.into(), &mut func)
        .unwrap_or_else(Error::into_compile_error)
        .into()
}

/// The options of one `#[preview(..)]`.
#[derive(Default)]
struct PreviewOptions {
    name: Option<String>,
    component: Option<String>,
    device: Option<String>,
    width: Option<f64>,
    height: Option<f64>,
    dark: Option<bool>,
    look: Option<String>,
    font_scale: Option<f64>,
}

fn parse_preview_options(args: TokenStream2) -> syn::Result<PreviewOptions> {
    use syn::parse::Parser;
    use syn::punctuated::Punctuated;
    use syn::{Expr, Lit, Meta, Token};

    let mut options = PreviewOptions::default();
    let metas = Punctuated::<Meta, Token![,]>::parse_terminated.parse2(args)?;
    for meta in metas {
        let key = meta
            .path()
            .get_ident()
            .map(ToString::to_string)
            .unwrap_or_default();
        match &meta {
            Meta::Path(_) if key == "dark" || key == "light" => {
                options.dark = Some(key == "dark");
            }
            Meta::NameValue(nv) => {
                let Expr::Lit(lit) = &nv.value else {
                    return Err(Error::new(nv.value.span(), "expected a literal"));
                };
                let string = || match &lit.lit {
                    Lit::Str(s) => Ok(s.value()),
                    other => Err(Error::new(other.span(), "expected a string")),
                };
                let number = || match &lit.lit {
                    Lit::Int(i) => i.base10_parse::<f64>(),
                    Lit::Float(f) => f.base10_parse::<f64>(),
                    other => Err(Error::new(other.span(), "expected a number")),
                };
                match key.as_str() {
                    "name" => options.name = Some(string()?),
                    "component" => options.component = Some(string()?),
                    "device" => options.device = Some(string()?),
                    "width" => options.width = Some(number()?),
                    "height" => options.height = Some(number()?),
                    "font_scale" => options.font_scale = Some(number()?),
                    "look" => {
                        let look = string()?;
                        if look != "material" && look != "cupertino" {
                            return Err(Error::new(
                                lit.span(),
                                "look is \"material\" or \"cupertino\"",
                            ));
                        }
                        options.look = Some(look);
                    }
                    _ => return Err(unknown_option(&meta)),
                }
            }
            _ => return Err(unknown_option(&meta)),
        }
    }
    if options.width.is_some() != options.height.is_some() {
        return Err(Error::new(
            Span::call_site(),
            "#[preview] takes width and height together",
        ));
    }
    Ok(options)
}

fn unknown_option(meta: &syn::Meta) -> Error {
    Error::new(
        meta.span(),
        "unknown #[preview] option (expected name, component, device, width, height, \
         dark, light, look or font_scale)",
    )
}

/// Whether `attr` is another `#[preview(..)]` on the same function.
fn is_preview_attr(attr: &syn::Attribute) -> bool {
    attr.path()
        .segments
        .last()
        .is_some_and(|s| s.ident == "preview")
}

fn expand_preview(attr: TokenStream2, func: &mut ItemFn) -> syn::Result<TokenStream2> {
    if !func.sig.inputs.is_empty() {
        return Err(Error::new(
            func.sig.inputs.span(),
            "a #[preview] function takes no parameters",
        ));
    }
    if matches!(func.sig.output, ReturnType::Default) {
        return Err(Error::new(
            func.sig.ident.span(),
            "a #[preview] function returns the view it shows",
        ));
    }
    if !func.sig.generics.params.is_empty() || func.sig.asyncness.is_some() {
        return Err(Error::new(
            func.sig.ident.span(),
            "a #[preview] function is neither generic nor async",
        ));
    }
    // This attribute, then the other #[preview(..)] still on the function:
    // each is one preview, and they are all expanded here, once.
    let mut all = vec![parse_preview_options(attr)?];
    let mut kept = Vec::new();
    for a in std::mem::take(&mut func.attrs) {
        if is_preview_attr(&a) {
            let args = match &a.meta {
                syn::Meta::Path(_) => TokenStream2::new(),
                syn::Meta::List(list) => list.tokens.clone(),
                syn::Meta::NameValue(nv) => {
                    return Err(Error::new(nv.span(), "use #[preview(..)]"))
                }
            };
            all.push(parse_preview_options(args)?);
        } else {
            kept.push(a);
        }
    }
    func.attrs = kept;

    let root = core_root();
    let ident = &func.sig.ident;
    let function = ident.to_string();
    let span = ident.span();
    let line = quote::quote_spanned!(span=> ::core::line!());
    let file = quote::quote_spanned!(span=> ::core::file!());
    let some_str = |v: &Option<String>| match v {
        Some(v) => quote!(::core::option::Option::Some(#v)),
        None => quote!(::core::option::Option::None),
    };
    let some_f32 = |v: Option<f64>| match v {
        Some(v) => {
            let v = v as f32;
            quote!(::core::option::Option::Some(#v))
        }
        None => quote!(::core::option::Option::None),
    };
    let entries = all.iter().map(|o| {
        let name = o.name.clone().unwrap_or_else(|| function.clone());
        let component = o
            .component
            .clone()
            .unwrap_or_else(|| component_of(&function));
        let device = some_str(&o.device);
        let size = match (o.width, o.height) {
            (Some(w), Some(h)) => {
                let (w, h) = (w as f32, h as f32);
                quote!(::core::option::Option::Some((#w, #h)))
            }
            _ => quote!(::core::option::Option::None),
        };
        let dark = match o.dark {
            Some(d) => quote!(::core::option::Option::Some(#d)),
            None => quote!(::core::option::Option::None),
        };
        let look = match o.look.as_deref() {
            Some("cupertino") => quote!(::core::option::Option::Some(#root::env::Look::Cupertino)),
            Some(_) => quote!(::core::option::Option::Some(#root::env::Look::Material)),
            None => quote!(::core::option::Option::None),
        };
        let font_scale = some_f32(o.font_scale);
        quote! {
            #root::__inventory::submit! {
                #root::preview::Preview {
                    component: #component,
                    name: #name,
                    function: #function,
                    module: ::core::module_path!(),
                    file: #file,
                    line: #line,
                    device: #device,
                    size: #size,
                    dark: #dark,
                    look: #look,
                    font_scale: #font_scale,
                    build: __morpho_preview_build,
                }
            }
        }
    });
    Ok(quote! {
        // Nothing calls it on the phones.
        #[cfg_attr(any(target_os = "android", target_os = "ios"), allow(dead_code))]
        #func

        #[cfg(not(any(target_os = "android", target_os = "ios")))]
        const _: () = {
            fn __morpho_preview_build(
                text: ::std::rc::Rc<dyn #root::text::TextSystem>,
            ) -> #root::app::App {
                #root::app::App::new(#ident(), text)
            }
            #(#entries)*
        };
    })
}

/// The component a preview function shows, from its name:
/// `todo_row_preview` and `preview_todo_row` show `todo_row`.
fn component_of(function: &str) -> String {
    function
        .strip_suffix("_preview")
        .or_else(|| function.strip_prefix("preview_"))
        .filter(|c| !c.is_empty())
        .unwrap_or(function)
        .to_string()
}

/// The `morpho_core` crate as the calling crate can name it (see
/// [`core_path`]).
fn core_root() -> TokenStream2 {
    let named = |name: String| {
        let ident = syn::Ident::new(&name.replace('-', "_"), Span::call_site());
        quote!(::#ident)
    };
    match crate_name("morpho-core") {
        Ok(FoundCrate::Itself) => quote!(::morpho_core),
        Ok(FoundCrate::Name(name)) => named(name),
        Err(_) => match crate_name("morpho-ui") {
            Ok(FoundCrate::Name(name)) => named(name),
            _ => quote!(::morpho_core),
        },
    }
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
