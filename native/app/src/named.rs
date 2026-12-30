//! Names for parts of the window, so compare/drive.mjs can find and click them. Only with the
//! `drive` feature: without it, naming something does nothing at all.

use gpui::{AnyElement, AnyView, IntoElement, ParentElement, StyleRefinement, Styled};

/// Drawn again only when something in it changed. Not while driving, as its parts would go without their names, unless
/// `VOICAW_CACHED` is set.
pub fn cached(view: impl Into<AnyView>) -> AnyElement {
    let view = view.into();
    #[cfg(feature = "drive")]
    if std::env::var_os("VOICAW_CACHED").is_none() {
        return view.into_any_element();
    }
    view.cached(StyleRefinement::default().size_full()).into_any_element()
}

#[cfg(not(feature = "drive"))]
pub trait Named: Sized {
    fn named(self, _: &'static str) -> Self {
        self
    }
    fn named_as(self, _: impl FnOnce() -> String) -> Self {
        self
    }
}

#[cfg(feature = "drive")]
pub trait Named: ParentElement + Styled + Sized {
    /// Tells the driver where this is, each time it moves. The element becomes `relative`.
    fn named(self, name: &'static str) -> Self {
        self.relative().child(places::Place(name))
    }

    /// One of several, with a name that's made for it.
    fn named_as(self, name: impl FnOnce() -> String) -> Self {
        self.named(places::kept(name()))
    }
}

impl<E: ParentElement + Styled> Named for E {}

#[cfg(feature = "drive")]
mod places {
    use std::{
        cell::RefCell,
        collections::{HashMap, HashSet},
        io::Write,
        rc::Rc,
    };

    use gpui::{
        App, Bounds, Global, IntoElement, Pixels, RenderOnce, Window, WindowId, canvas, prelude::*,
    };

    #[derive(IntoElement)]
    pub struct Place(pub &'static str);

    /// Where each name was drawn in the last frame and in this one.
    #[derive(Default)]
    struct Places {
        told: HashMap<&'static str, Bounds<Pixels>>,
        drawn: HashMap<&'static str, Bounds<Pixels>>,
    }

    /// Each once, however often it's drawn.
    pub fn kept(name: String) -> &'static str {
        thread_local!(static NAMES: RefCell<HashSet<&'static str>> = RefCell::default());
        NAMES.with_borrow_mut(|names| {
            names.get(name.as_str()).copied().unwrap_or_else(|| {
                let name: &'static str = name.leak();
                names.insert(name);
                name
            })
        })
    }

    #[derive(Default)]
    struct Shared(Vec<(WindowId, Rc<RefCell<Places>>)>);
    impl Global for Shared {}

    impl RenderOnce for Place {
        fn render(self, _: &mut Window, _: &mut App) -> impl IntoElement {
            canvas(move |bounds, window, cx| draw(self.0, bounds, window, cx), |_, _, _, _| {})
                .absolute()
                .inset_0()
        }
    }

    fn draw(name: &'static str, bounds: Bounds<Pixels>, window: &mut Window, cx: &mut App) {
        let id = window.window_handle().window_id();
        let all = &mut cx.default_global::<Shared>().0;
        let at = all.iter().position(|(one, _)| *one == id).unwrap_or_else(|| {
            all.push((id, Rc::default()));
            all.len() - 1
        });
        let places = all[at].1.clone();
        // In another window than the first: where it is on the screen.
        let (name, bounds) = match at {
            0 => (name, bounds),
            _ => (kept(format!("other {name}")), bounds + window.bounds().origin),
        };
        let first = places.borrow().drawn.is_empty();
        places.borrow_mut().drawn.insert(name, bounds);
        if first {
            // Once the whole frame is laid out.
            window.defer(cx, move |_, _| places.borrow_mut().tell());
        }
    }

    impl Places {
        fn tell(&mut self) {
            let mut out = std::io::stdout().lock();
            for (name, at) in &self.drawn {
                if self.told.get(name) != Some(at) {
                    let (x, y) = (f32::from(at.origin.x), f32::from(at.origin.y));
                    let (w, h) = (f32::from(at.size.width), f32::from(at.size.height));
                    let _ = writeln!(out, "at\t{name}\t{x}\t{y}\t{w}\t{h}");
                }
            }
            for name in self.told.keys().filter(|name| !self.drawn.contains_key(*name)) {
                let _ = writeln!(out, "gone\t{name}");
            }
            self.told = std::mem::take(&mut self.drawn);
        }
    }
}
