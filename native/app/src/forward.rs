//! Where a message is sent on to (`ForwardDialog.jsx`): it waits there, over the message box, for something to be written
//! to it.

use std::rc::Rc;

use gpui::{
    AnyElement, App, Context, DismissEvent, Entity, EventEmitter, FocusHandle, Focusable,
    ImageSource, ObjectFit, Pixels, Render, Role, ScrollHandle, SharedString, StyledImage, Window,
    div, img, prelude::*, px,
};
use voicaw_client::chat::{Onward, brief};
use voicaw_client::editor::Field;
use voicaw_client::pages::Route;

use crate::assets::icon;
use crate::avatar::avatar;
use crate::button::{own_focus, ring};
use crate::clock::now;
use crate::dialog::{self, Dialog, body};
use crate::form;
use crate::home::Home;
use crate::known::Known;
use crate::look::Looks;
use crate::message_box::{BoxEvent, MessageBox};
use crate::named::Named;
use crate::scroll::{Bar, scrolls};
use crate::ui::{colour, icon, text, tip};

pub const PICTURE: Pixels = px(30.);
const ROW: f32 = 42.;

/// A chat that something can be sent to.
pub struct Place {
    pub route: Route,
    pub name: SharedString,
    /// What it's found by, too: somebody's username.
    pub username: Option<String>,
    /// The guild that a channel's in: the server can read what's sent there.
    pub guild: Option<SharedString>,
    pub picture: Picture,
}

pub enum Picture {
    Notes,
    Person(i64, Option<ImageSource>),
    /// Else how many are in it.
    Group(Option<ImageSource>, usize),
    Channel(&'static str),
}

impl Place {
    /// `wanted`: in small letters.
    fn is_found(&self, wanted: &str) -> bool {
        let guild = self.guild.as_deref();
        [Some(&*self.name), self.username.as_deref(), guild]
            .into_iter()
            .flatten()
            .any(|name| name.to_lowercase().contains(wanted))
    }
}

type Pick = Rc<dyn Fn(&Route, Onward, &mut Window, &mut App)>;

type Places = Box<dyn Fn(&App) -> Vec<Place>>;

struct Forwarding {
    what: Onward,
    /// What it says, on a line.
    said: SharedString,
    /// It comes from a chat that the server can't read.
    is_encrypted: bool,
    places: Places,
    search: Entity<MessageBox>,
    pick: Pick,
    list: ScrollHandle,
    scroll: ScrollHandle,
}

impl EventEmitter<DismissEvent> for Forwarding {}

impl Focusable for Forwarding {
    fn focus_handle(&self, cx: &App) -> FocusHandle {
        self.search.focus_handle(cx)
    }
}

/// Asks where to: to one of `places`, which may be others once more is known. `pick`: given where, once the dialog's closed.
pub fn forward(
    what: Onward,
    is_encrypted: bool,
    known: &dyn Known,
    places: impl Fn(&App) -> Vec<Place> + 'static,
    pick: impl Fn(&Route, Onward, &mut Window, &mut App) + 'static,
    window: &mut Window,
    cx: &mut App,
) {
    let said = brief(&what.text, known, &cx.dates(), cx.language(), now()).into();
    let search = form::field(Field::Line, cx.t("chat.forward.search"), None, window, cx);
    let forwarding = cx.new(|cx| {
        cx.subscribe(&search, |this: &mut Forwarding, _, event, cx| {
            if let BoxEvent::Changed { edited: true } = event {
                this.list.set_offset(gpui::Point::default());
                cx.notify();
            }
        })
        .detach();
        if let Some(home) = Home::of(cx) {
            cx.observe(&home, |_, _, cx| cx.notify()).detach();
        }
        let (list, scroll) = (ScrollHandle::new(), ScrollHandle::new());
        let places = Box::new(places);
        Forwarding { what, said, is_encrypted, places, search, pick: Rc::new(pick), list, scroll }
    });
    let title = cx.t("chat.forward.title");
    let dialog = cx.new(|cx| Dialog::new(title, forwarding, cx));
    dialog::open(dialog, window, cx);
}

impl Forwarding {
    fn row(
        &self,
        at: usize,
        place: &Place,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> AnyElement {
        let colours = cx.colours();
        let muted = colour(colours.fg_muted);
        let sign = |inside: AnyElement| {
            div()
                .flex_none()
                .size(PICTURE)
                .rounded_full()
                .flex()
                .items_center()
                .justify_center()
                .bg(colour(colours.bg_elevated_hover))
                .text_size(px(13.))
                .text_color(muted)
                .child(inside)
                .into_any_element()
        };
        let small = |path| icon(path).size(px(13.)).text_color(muted).into_any_element();
        let picture = match &place.picture {
            Picture::Notes => sign(small(icon::NOTE_STICKY)),
            Picture::Channel(path) => sign(small(path)),
            Picture::Person(id, picture) => {
                let username = place.username.clone().unwrap_or_else(|| place.name.to_string());
                avatar(*id, username, picture.clone(), PICTURE)
            }
            Picture::Group(Some(picture), _) => img(picture.clone())
                .flex_none()
                .size(PICTURE)
                .rounded_full()
                .object_fit(ObjectFit::Cover)
                .into_any_element(),
            Picture::Group(None, count) => sign(text(count.to_string()).into_any_element()),
        };
        let guild = place.guild.clone().map(|guild| {
            // On the name's own line.
            let guild = div().flex_none().mt(px(1.4)).text_size(px(12.)).child(text(guild));
            guild.text_color(muted)
        });
        let is_read = self.is_encrypted && place.guild.is_some();
        let warning = is_read.then(|| {
            div()
                .id("not-encrypted")
                .flex_none()
                .text_size(px(12.))
                .text_color(muted)
                .tooltip(tip(cx.t("chat.forward.notEncryptedTitle")))
                .child(text(cx.t("chat.forward.notEncrypted")))
        });
        let focus = own_focus(("place", at).into(), window, cx).tab_stop(true);
        let route = place.route.clone();
        div()
            .id(("place", at))
            .role(Role::Button)
            .aria_label(place.name.clone())
            .track_focus(&focus)
            .relative()
            .h(px(ROW))
            .flex()
            .items_center()
            .gap(px(10.))
            .px(px(8.))
            .rounded(px(6.))
            .cursor_pointer()
            .hover(|it| it.bg(colour(colours.bg_hover)))
            .on_click(cx.listener(move |this, _, window, cx| {
                cx.emit(DismissEvent);
                let (pick, route, what) = (this.pick.clone(), route.clone(), this.what.clone());
                // The dialog gives the keyboard back first.
                window.defer(cx, move |window, cx| pick(&route, what, window, cx));
            }))
            .child(picture)
            .child(
                div()
                    .flex_1()
                    .min_w_0()
                    .flex()
                    .items_center()
                    .gap(px(8.))
                    .child(div().min_w_0().truncate().child(text(place.name.clone())))
                    .children(guild),
            )
            .children(warning)
            .children(ring(&focus, 6., 0., window, cx))
            .into_any_element()
    }
}

impl Render for Forwarding {
    fn render(&mut self, window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let colours = cx.colours();
        let said = div()
            .px(px(10.))
            .py(px(6.))
            .border_l(px(3.))
            .border_color(colour(colours.border_light))
            .text_color(colour(colours.fg_muted))
            .child(div().truncate().child(text(self.said.clone())))
            .into_any_element();
        let search = form::framed(&self.search, window, cx).named("search").into_any_element();
        let wanted = self.search.read(cx).editor().text().trim().to_lowercase();
        let places = (self.places)(cx);
        let found = places.iter().enumerate().filter(|(_, place)| place.is_found(&wanted));
        let mut rows: Vec<_> = found.map(|(at, place)| self.row(at, place, window, cx)).collect();
        if rows.is_empty() {
            let nothing = div().p(px(8.)).text_color(colour(colours.fg_muted));
            rows.push(nothing.child(text(cx.t("chat.forward.empty"))).into_any_element());
        }
        let highest = px(340.).min(window.viewport_size().height * 0.45);
        let rows = div().id("places-inside").role(Role::List).children(rows);
        let rows = scrolls("places", &self.list, Bar::Page, rows, window, cx);
        let rows = rows.max_h(highest).into_any_element();
        let all = div().flex().flex_col().gap(px(10.)).children([said, search, rows]);
        div().min_h_0().flex().flex_col().child(body(
            &self.scroll,
            [all.into_any_element()],
            window,
            cx,
        ))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_places_by_all_their_names() {
        let place = Place {
            route: Route::guild(1, Some(1)),
            name: "General".into(),
            username: Some("ann".into()),
            guild: Some("The Shed".into()),
            picture: Picture::Notes,
        };
        for wanted in ["", "gene", "ann", "shed"] {
            assert!(place.is_found(wanted), "{wanted}");
        }
        assert!(!place.is_found("ben"));
    }
}
