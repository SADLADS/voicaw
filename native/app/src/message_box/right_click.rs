//! What a right click in a text box offers (`PageMenus.jsx`, `utils/editActions.js`): corrections of the word that's
//! under it, the clipboard, and whether spelling is checked at all.

use std::ops::Range;
use std::time::Duration;

use futures::future::{Either, select};
use gpui::{Context, MouseDownEvent, Pixels, Point, Window, prelude::*};
use voicaw_client::editor::Content;
use voicaw_client::spelling::word_beside;

use super::MessageBox;
use crate::assets::icon;
use crate::look::Looks;
use crate::menu::{self, Entry, Item};
use crate::spelling::Spelling;

/// How long it waits for corrections before it opens without them.
const WAITS: Duration = Duration::from_millis(400);

/// A word that isn't right.
struct Wrong {
    at: Range<usize>,
    word: String,
    corrections: Vec<String>,
}

impl MessageBox {
    pub(super) fn right_click(
        &mut self,
        event: &MouseDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        window.focus(&self.focus, cx);
        window.prevent_default();
        let place = self.place_at(event.position);
        let selected = self.editor.selection().range();
        // What's selected stays so if it's what was clicked.
        if selected.is_empty() || !(selected.start..=selected.end).contains(&place.0) {
            self.move_to(place, false, window, cx);
        }
        let position = event.position;
        // One that's still being asked for isn't wanted any more.
        self.right_clicked = None;
        let Some((at, word)) = self.word_beside(place.0) else {
            return self.open_menu(position, None, window, cx);
        };
        let checker = Spelling::shared(cx).update(cx, |spelling, cx| spelling.checker(cx));
        let Some(checker) = checker.filter(|checker| !checker.is_right(&word)) else {
            return self.open_menu(position, None, window, cx);
        };
        let asked = word.clone();
        let corrections = cx.background_spawn(async move { checker.corrections(&asked) });
        let late = cx.background_executor().timer(WAITS);
        self.right_clicked = Some(cx.spawn_in(window, async move |this, cx| {
            let wrong = match select(corrections, late).await {
                Either::Left((corrections, _)) => Some(Wrong { at, word, corrections }),
                Either::Right(_) => None,
            };
            // It may be gone.
            let _ =
                this.update_in(cx, |this, window, cx| this.open_menu(position, wrong, window, cx));
        }));
    }

    /// One that's checked, and what it says.
    fn word_beside(&self, at: usize) -> Option<(Range<usize>, String)> {
        if self.is_secret() {
            return None;
        }
        let line = self.editor.line_at(at);
        let text = &self.editor.text()[line.clone()];
        let word = word_beside(text, at - line.start)?;
        let said = text[word.clone()].to_owned();
        Some((line.start + word.start..line.start + word.end, said))
    }

    fn open_menu(
        &self,
        at: Point<Pixels>,
        wrong: Option<Wrong>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        type Does = fn(&mut MessageBox, &mut Window, &mut Context<MessageBox>);
        let this = cx.weak_entity();
        let does = |item: Item, does: Does| {
            let this = this.clone();
            Entry::from(item.on_pick(move |window, cx| {
                let _ = this.update(cx, |this, cx| {
                    window.focus(&this.focus, cx);
                    does(this, window, cx);
                });
            }))
        };
        let mut entries = Vec::new();
        if let Some(Wrong { at, word, corrections }) = wrong {
            if corrections.is_empty() {
                let none = Item::new(cx.t("app.pageMenus.noSuggestions")).disabled(true);
                entries.push(none.into());
            }
            for one in corrections {
                let (this, at, word) = (this.clone(), at.clone(), word.clone());
                let item = Item::new(one.clone()).on_pick(move |window, cx| {
                    let _ = this.update(cx, |this, cx| {
                        window.focus(&this.focus, cx);
                        this.correct(&at, &word, &one, window, cx);
                    });
                });
                entries.push(item.into());
            }
            // Whoever's logged in has them once their account is there.
            if Spelling::shared(cx).read(cx).words().is_some() {
                let add = Item::new(cx.t("app.pageMenus.addToDictionary")).icon(icon::BOOK);
                let add = add.on_pick(move |_, cx| {
                    if let Some(words) = Spelling::shared(cx).read(cx).words() {
                        words.add(&word);
                    }
                });
                entries.push(add.into());
            }
            entries.push(Entry::Line);
        }
        let has_selection = !self.editor.selection().is_empty();
        if has_selection && !self.is_secret() {
            if !self.editor.is_fixed() {
                let cut = Item::new(cx.t("app.pageMenus.cut")).icon(icon::SCISSORS);
                entries.push(does(cut, |this, window, cx| this.cut(window, cx)));
            }
            let copy = Item::new(cx.t("common.copy")).icon(icon::COPY);
            entries.push(does(copy, |this, _, cx| this.copy(cx)));
        }
        if !self.editor.is_fixed() {
            let paste = Item::new(cx.t("app.pageMenus.paste")).icon(icon::PASTE);
            entries.push(does(paste, |this, window, cx| {
                if let Some(item) = cx.read_from_clipboard() {
                    this.paste_item(&item, window, cx);
                }
            }));
        }
        let all = Item::new(cx.t("app.pageMenus.selectAll"));
        entries.push(does(all, |this, window, cx| this.select_all(window, cx)));
        if !self.is_secret() {
            let is_on = !cx.settings().spelling.is_off;
            entries.push(Entry::Line);
            let check = Item::new(cx.t("app.pageMenus.spellcheck")).chosen(is_on);
            let check = check.on_pick(move |_, cx| {
                cx.change_settings(|settings| settings.spelling.is_off = is_on);
            });
            entries.push(check.into());
        }
        menu::open(cx.t("app.pageMenus.text"), menu::at(at), entries, window, cx);
    }

    /// Unless something else is there by now.
    fn correct(
        &mut self,
        at: &Range<usize>,
        word: &str,
        with: &str,
        window: &Window,
        cx: &mut Context<Self>,
    ) {
        if self.editor.text().get(at.clone()) != Some(word) {
            return;
        }
        self.editor.end_step();
        self.editor.replace(at.clone(), &Content::plain(with));
        self.editor.end_step();
        self.changed(true, window, cx);
    }
}
