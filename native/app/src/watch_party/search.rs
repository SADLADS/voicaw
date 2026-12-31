//! What a search of YouTube found (`WatchPartySearchResults.jsx`). The server asks it; only the pictures come from there, so
//! there are none if Settings → Privacy has YouTube wait.

use std::collections::HashMap;

use gpui::{
    ClickEvent, Context, Div, Entity, FontWeight, Role, ScrollHandle, Stateful, Task, Window, div,
    prelude::*, px,
};
use voicaw_client::watch_party::{Found, add, clock, search};

use super::panel::title;
use super::player::tool;
use super::side::{Side, label, note, pressable};
use crate::assets::icon;
use crate::look::Looks;
use crate::named::Named;
use crate::pictures::{Picture, PictureView, Shape, Source, want};
use crate::scroll::{Bar, scrolls};
use crate::session::Sessions;
use crate::ui::{colour, icon, text};

/// Then what was found is scrolled.
const HIGHEST: f32 = 360.;

pub(super) struct Search {
    words: String,
    /// None until YouTube has answered.
    found: Option<Vec<Found>>,
    pictures: HashMap<String, Entity<PictureView>>,
    scrolled: ScrollHandle,
    /// Another search ends it.
    _asking: Task<()>,
}

impl Side {
    pub(super) fn look_for(&mut self, words: String, cx: &mut Context<Self>) {
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
        let (place, wanted) = (self.place, words.clone());
        let asking = cx.spawn(async move |this, cx| {
            let answer = search(&server, place, &wanted).await;
            // Fails when the page was closed.
            let _ = this.update(cx, |this, cx| {
                match answer {
                    Ok(found) => this.show_found(found, cx),
                    Err(failure) => {
                        this.search = None;
                        this.failed(&failure, cx);
                    }
                }
                cx.notify();
            });
        });
        self.added.clear();
        self.search = Some(Search {
            words,
            found: None,
            pictures: HashMap::new(),
            scrolled: ScrollHandle::new(),
            _asking: asking,
        });
        cx.notify();
    }

    fn show_found(&mut self, found: Vec<Found>, cx: &mut Context<Self>) {
        let may_ask = cx.settings().privacy.youtube;
        let Some(search) = &mut self.search else { return };
        for one in found.iter().filter(|_| may_ask) {
            let address = format!("https://i.ytimg.com/vi/{}/mqdefault.jpg", one.video_id);
            let source = Source::Site(address);
            // It's YouTube's setting that counts, not the one for other sites' pictures.
            want(&source, cx);
            let of = Picture { source, size: None, name: "".into(), is_spoiler: false };
            let picture = cx.new(|cx| PictureView::new(of, Shape::Found, cx));
            search.pictures.insert(one.video_id.clone(), picture);
        }
        search.found = Some(found);
    }

    fn add_found(&mut self, video: String, cx: &mut Context<Self>) {
        (self.adding, self.trouble) = (Some(video.clone()), None);
        let (place, wanted) = (self.place, video.clone());
        let done = self.watch.update(cx, |watch, cx| {
            watch.change(place, cx, async move |server| add(&server, place, &wanted).await)
        });
        cx.spawn(async move |this, cx| {
            let done = done.await;
            let _ = this.update(cx, |this, cx| {
                this.adding = None;
                match done {
                    Ok(()) => drop(this.added.insert(video)),
                    Err(failure) => this.failed(&failure, cx),
                }
                cx.notify();
            });
        })
        .detach();
        cx.notify();
    }

    pub(super) fn results(&self, window: &mut Window, cx: &mut Context<Self>) -> Option<Div> {
        let search = self.search.as_ref()?;
        let words = cx.t_with("voice.watchParty.search.resultsFor", &[("query", &search.words)]);
        let front = colour(cx.colours().fg);
        let close = ("close-search", icon::XMARK, front);
        let close = tool(close, cx.t("voice.watchParty.search.close"), None, window, cx);
        let close = close.on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.search = None;
            cx.notify();
        }));
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .child(label(words.clone(), cx).min_w_0().truncate())
            .child(close);
        let inside = match search.found.as_deref() {
            None => note(cx.t("voice.watchParty.search.searching"), cx),
            Some([]) => note(cx.t("voice.watchParty.search.none"), cx).named("found-none"),
            Some(found) => {
                let rows: Vec<_> =
                    found.iter().map(|one| self.found(search, one, window, cx)).collect();
                let list = div().id("party-found").flex().flex_col().gap(px(4.)).children(rows);
                let list = scrolls("party-found", &search.scrolled, Bar::Page, list, window, cx);
                div().child(list.max_h(px(HIGHEST)))
            }
        };
        let whole = div().named("party-results").flex_none().flex().flex_col().gap(px(4.));
        Some(whole.child(head).child(inside))
    }

    fn found(
        &self,
        search: &Search,
        one: &Found,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Stateful<Div> {
        let video = one.video_id.clone();
        let is_added = self.added.contains(&video);
        let plays_now = self.party(cx).is_none();
        let title = title(one.title.as_ref(), cx);
        let (says, words) = match (is_added, plays_now) {
            (true, _) => ("voice.watchParty.search.addedLabel", "voice.watchParty.search.added"),
            (_, true) => ("voice.watchParty.search.playLabel", "voice.watchParty.play"),
            _ => ("voice.watchParty.search.addLabel", "voice.watchParty.search.add"),
        };
        let says = cx.t_with(says, &[("title", &title)]);
        let id = format!("add {video}");
        let button = pressable(id, cx.t(words), says, !is_added, window, cx);
        let muted = colour(cx.colours().fg_muted);
        let button = match (is_added, self.adding.is_some()) {
            (true, _) => {
                let check = icon(icon::CHECK).size(px(16.)).text_color(muted);
                // Before its words.
                button.flex_row_reverse().child(check)
            }
            (_, true) => button.opacity(0.6),
            _ => button.cursor_pointer().on_click(
                cx.listener(move |this, _: &ClickEvent, _, cx| this.add_found(video.clone(), cx)),
            ),
        };
        let long = match one.live {
            true => Some(cx.t("voice.watchParty.search.live").to_string()),
            false => one.duration.filter(|long| *long > 0.).map(clock),
        };
        let about: Vec<_> = [one.author.clone(), long].into_iter().flatten().collect();
        let behind = colour(cx.colours().bg_subtle);
        let picture = search.pictures.get(&one.video_id).map(|picture| {
            let place = div().flex_none().w(px(80.)).h(px(45.)).rounded(px(4.)).bg(behind);
            place.child(picture.clone())
        });
        let name = div()
            .text_size(px(14.4))
            .font_weight(FontWeight::SEMIBOLD)
            .line_clamp(2)
            .text_ellipsis()
            .child(text(title));
        let about =
            div().truncate().text_size(px(12.8)).text_color(muted).child(text(about.join(" · ")));
        div()
            .id(format!("found {}", one.video_id))
            .role(Role::ListItem)
            .flex_none()
            .flex()
            .items_center()
            .gap(px(8.))
            .px(px(8.))
            .py(px(6.))
            .rounded(px(6.))
            .bg(colour(cx.colours().bg_elevated))
            .children(picture)
            .child(div().flex_1().min_w_0().flex().flex_col().child(name).child(about))
            .child(button)
    }
}
