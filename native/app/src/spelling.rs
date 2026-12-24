//! The spellchecker for every text box of the program: its dictionary is read, off the window's
//! thread, when a box first needs it.

use std::sync::Arc;

use gpui::{App, AppContext, Context, Entity, Global, Task};
use voicaw_client::spelling::{Language, Speller};

#[derive(Default)]
pub struct Spelling {
    language: Option<Language>,
    speller: Option<Arc<Speller>>,
    reading: Option<Task<()>>,
}

struct Shared(Entity<Spelling>);

impl Global for Shared {}

impl Spelling {
    /// The program's one. It notifies when a dictionary is there or another language is chosen.
    pub fn shared(cx: &mut App) -> Entity<Self> {
        if !cx.has_global::<Shared>() {
            let spelling = cx.new(|_| Self::default());
            cx.set_global(Shared(spelling));
        }
        cx.global::<Shared>().0.clone()
    }

    /// None: nothing is checked.
    pub fn set_language(&mut self, language: Option<Language>, cx: &mut Context<Self>) {
        if self.language != language {
            *self = Self { language, ..Self::default() };
            cx.notify();
        }
    }

    /// None while its dictionary is being read, which this starts.
    pub fn speller(&mut self, cx: &mut Context<Self>) -> Option<Arc<Speller>> {
        if let (Some(language), None, None) = (self.language, &self.speller, &self.reading) {
            let read = cx.background_spawn(async move { Arc::new(Speller::new(language)) });
            self.reading = Some(cx.spawn(async move |this, cx| {
                let speller = read.await;
                // It fails only when the program is ending.
                let _ = this.update(cx, |this, cx| {
                    this.speller = Some(speller);
                    this.reading = None;
                    cx.notify();
                });
            }));
        }
        self.speller.clone()
    }
}
