//! What a search found on YouTube (`WatchPartySearchResults.jsx`) or on the guild's own server (`WatchPartyMediaResults.jsx`),
//! whose shows open to their episodes. Our server asks them; only the pictures come from there, and none of YouTube's if
//! Settings → Privacy has it wait.

use std::collections::HashMap;

use gpui::{
    ClickEvent, Context, Div, Entity, FontWeight, Role, ScrollHandle, SharedString, Stateful, Task,
    Window, div, prelude::*, px,
};
use voicaw_client::watch_party::{Found, Search as Asked, Video, add, clock, search};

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
    /// On the guild's own server.
    is_media: bool,
    /// The episodes of this show.
    show: Option<SharedString>,
    /// What was found before the show was opened.
    back: Option<Box<Search>>,
    /// None until there's an answer.
    found: Option<Vec<Found>>,
    pictures: HashMap<Video, Entity<PictureView>>,
    scrolled: ScrollHandle,
    /// Another search ends it.
    _asking: Task<()>,
}

impl Side {
    pub(super) fn look_for(&mut self, words: String, cx: &mut Context<Self>) {
        let is_media = self.searches_media(cx);
        let asked = if is_media { Asked::Media } else { Asked::Youtube };
        self.added.clear();
        self.ask(asked(words.clone()), (words, is_media, None), cx);
    }

    fn open_show(&mut self, id: String, title: SharedString, cx: &mut Context<Self>) {
        let words = self.search.as_ref().map(|it| it.words.clone()).unwrap_or_default();
        self.trouble = None;
        self.ask(Asked::Episodes(id), (words, true, Some(title)), cx);
    }

    fn ask(
        &mut self,
        wanted: Asked,
        (words, is_media, show): (String, bool, Option<SharedString>),
        cx: &mut Context<Self>,
    ) {
        let Some(server) = Sessions::of(cx).read(cx).server().cloned() else { return };
        let place = self.place;
        let asking = cx.spawn(async move |this, cx| {
            let answer = search(&server, place, &wanted).await;
            // Fails when the page was closed.
            let _ = this.update(cx, |this, cx| {
                match answer {
                    Ok(found) => this.show_found(found, cx),
                    Err(failure) => {
                        this.go_back();
                        this.failed(&failure, cx);
                    }
                }
                cx.notify();
            });
        });
        let back = self.search.take().filter(|_| show.is_some()).map(Box::new);
        self.search = Some(Search {
            words,
            is_media,
            show,
            back,
            found: None,
            pictures: HashMap::new(),
            scrolled: ScrollHandle::new(),
            _asking: asking,
        });
        cx.notify();
    }

    /// To what was found before a show was opened, or to nothing.
    fn go_back(&mut self) {
        self.search = self.search.take().and_then(|search| search.back).map(|back| *back);
    }

    fn show_found(&mut self, found: Vec<Found>, cx: &mut Context<Self>) {
        let may_ask = cx.settings().privacy.youtube;
        let Some(search) = &mut self.search else { return };
        for one in &found {
            let address = match &one.video {
                Video::Youtube(id) if may_ask => {
                    format!("https://i.ytimg.com/vi/{id}/mqdefault.jpg")
                }
                Video::Youtube(_) => continue,
                Video::Media(_) => match &one.media.image_url {
                    Some(address) => address.clone(),
                    None => continue,
                },
            };
            let source = Source::Site(address);
            // The setting for other sites' pictures isn't about these.
            want(&source, cx);
            let of = Picture { source, size: None, name: "".into(), is_spoiler: false };
            let picture = cx.new(|cx| PictureView::new(of, Shape::Found, cx));
            search.pictures.insert(one.video.clone(), picture);
        }
        search.found = Some(found);
    }

    fn add_found(&mut self, video: Video, cx: &mut Context<Self>) {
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
        let words = search.show.clone().unwrap_or_else(|| {
            cx.t_with("voice.watchParty.search.resultsFor", &[("query", &search.words)])
        });
        let front = colour(cx.colours().fg);
        let close = ("close-search", icon::XMARK, front);
        let close = tool(close, cx.t("voice.watchParty.search.close"), None, window, cx);
        let close = close.on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
            this.search = None;
            cx.notify();
        }));
        let back = search.show.is_some().then(|| {
            let back = ("found-back", icon::CHEVRON_LEFT, front);
            let back = tool(back, cx.t("voice.watchParty.media.back"), None, window, cx);
            back.on_click(cx.listener(|this, _: &ClickEvent, _, cx| {
                this.go_back();
                cx.notify();
            }))
        });
        let (searching, none) = match (search.is_media, &search.show) {
            (_, Some(_)) => {
                ("voice.watchParty.media.searching", "voice.watchParty.media.noEpisodes")
            }
            (true, _) => ("voice.watchParty.media.searching", "voice.watchParty.media.none"),
            _ => ("voice.watchParty.search.searching", "voice.watchParty.search.none"),
        };
        let head = div()
            .flex()
            .items_center()
            .justify_between()
            .gap(px(8.))
            .children(back)
            .child(label(words, cx).min_w_0().truncate())
            .child(close);
        let inside = match search.found.as_deref() {
            None => note(cx.t(searching), cx),
            Some([]) => note(cx.t(none), cx).named("found-none"),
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
        let video = one.video.clone();
        let is_added = self.added.contains(&video);
        let is_show = one.media.is_show();
        let plays_now = self.party(cx).is_none();
        let title = title(one.title.as_ref(), cx);
        let (says, words) = match (is_added, plays_now) {
            _ if is_show => {
                ("voice.watchParty.media.episodesOf", "voice.watchParty.media.episodes")
            }
            (true, _) => ("voice.watchParty.search.addedLabel", "voice.watchParty.search.added"),
            (_, true) => ("voice.watchParty.search.playLabel", "voice.watchParty.play"),
            _ => ("voice.watchParty.search.addLabel", "voice.watchParty.search.add"),
        };
        let says = cx.t_with(says, &[("title", &title)]);
        let id = format!("add {}", video.id());
        let button = pressable(id, cx.t(words), says, !is_added && !is_show, window, cx);
        let muted = colour(cx.colours().fg_muted);
        let button = match (is_added, self.adding.is_some()) {
            _ if is_show => {
                let (id, title) = (video.id().to_owned(), title.clone());
                let opens = cx.listener(move |this, _: &ClickEvent, _, cx| {
                    this.open_show(id.clone(), title.clone(), cx);
                });
                let arrow = icon(icon::CHEVRON_RIGHT).size(px(16.)).text_color(muted);
                button.cursor_pointer().child(arrow).on_click(opens)
            }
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
        let made_by = match (search.is_media, &search.show) {
            (_, Some(_)) => one.media.about_in_show(cx.language()),
            (true, _) => one.media.about(cx.language()),
            _ => one.author.clone(),
        };
        let about: Vec<_> = [made_by, long].into_iter().flatten().collect();
        let behind = colour(cx.colours().bg_subtle);
        let picture = search.pictures.get(&one.video).cloned();
        // The guild's server's keep their place without one. Posters are in the middle of it.
        let is_poster = search.is_media && !one.media.is_wide();
        let picture = (search.is_media || picture.is_some()).then(|| {
            let place = div().flex_none().h(px(45.)).rounded(px(4.)).bg(behind);
            let place = if is_poster { place.w(px(30.)).mx(px(25.)) } else { place.w(px(80.)) };
            place.children(picture)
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
            .id(format!("found {}", one.video.id()))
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
