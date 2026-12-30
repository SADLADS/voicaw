//! The spellchecker for every text box of the program: its dictionary is read, off the window's thread, when a box first
//! needs it. Which language it is, if any, is in Settings.

use std::sync::Arc;

use gpui::{App, AppContext, Context, Entity, Global, Task};
use voicaw_client::spelling::{Language, OwnWords, Speller};

use crate::look::Looks;

#[derive(Default)]
pub struct Spelling {
    language: Option<Language>,
    speller: Option<Arc<Speller>>,
    reading: Option<Task<()>>,
    /// Of whoever's logged in.
    words: Option<OwnWords>,
    following: Option<Task<()>>,
}

struct Shared(Entity<Spelling>);

impl Global for Shared {}

/// What says whether a word's right. Cheap to copy, and for any thread.
#[derive(Clone)]
pub struct Checker {
    speller: Arc<Speller>,
    words: Option<OwnWords>,
}

impl Checker {
    pub fn is_right(&self, word: &str) -> bool {
        self.speller.is_right(word) || self.words.as_ref().is_some_and(|words| words.has(word))
    }

    /// Not on the window's thread.
    pub fn corrections(&self, word: &str) -> Vec<String> {
        self.speller.corrections(word)
    }
}

fn wanted(cx: &App) -> Option<Language> {
    let system: Vec<_> = sys_locale::get_locales().collect();
    cx.settings().spelling.resolve(system.iter().map(String::as_str))
}

impl Spelling {
    /// The program's one. It notifies when a dictionary is there, another language is chosen, or a word's added.
    pub fn shared(cx: &mut App) -> Entity<Self> {
        if !cx.has_global::<Shared>() {
            let language = wanted(cx);
            let spelling = cx.new(|_| Self { language, ..Self::default() });
            cx.set_global(Shared(spelling));
        }
        cx.global::<Shared>().0.clone()
    }

    /// Something else may be chosen in Settings.
    pub(crate) fn follow_settings(cx: &mut App) {
        let Some(Shared(spelling)) = cx.try_global::<Shared>() else { return };
        let (spelling, language) = (spelling.clone(), wanted(cx));
        spelling.update(cx, |this, cx| {
            if this.language != language {
                (this.language, this.speller, this.reading) = (language, None, None);
                cx.notify();
            }
        });
    }

    /// Those of whoever logs in. None: they've logged out.
    pub fn set_words(&mut self, words: Option<OwnWords>, cx: &mut Context<Self>) {
        self.following = words.as_ref().map(|words| {
            let mut changes = words.changes();
            cx.spawn(async move |this, cx| {
                while changes.changed().await.is_ok() {
                    if this.update(cx, |_, cx| cx.notify()).is_err() {
                        return;
                    }
                }
            })
        });
        self.words = words;
        cx.notify();
    }

    pub fn words(&self) -> Option<&OwnWords> {
        self.words.as_ref()
    }

    /// None while its dictionary is being read, which this starts, or if nothing's checked.
    pub fn checker(&mut self, cx: &mut Context<Self>) -> Option<Checker> {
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
        Some(Checker { speller: self.speller.clone()?, words: self.words.clone() })
    }
}
